//! Cost, range, cast time, cooldown and charges in the tooltip of a spell, from the client's tables.
//!
//! INFERRED: which of them share a line, and that the charges come after them.

use super::{format_global_numeric, format_global_pair, format_global_text, global_text};
use crate::c_api::spell_affordability::{cost_applies, min_cost_points, points_per_second};
use crate::lua_api::methods::borrow_state;
use crate::spell_description_resolver::grouped;
use crate::spell_power::{get_spell_power, power_type_name};
use crate::spell_recovery::{base_cooldown_ms, charges_of};
use rilua::LuaResult;
use rilua::vm::state::LuaState;
use sim_data::client_catalog::{self, SpellTimes};

/// `Enum.TooltipDataLineType`.
const NONE: f64 = 0.0;
const SPELL_PASSIVE: f64 = 33.0;

/// Ranges from here on are written as unlimited.
const UNLIMITED_YARDS: f32 = 50_000.0;

const MINUTE: f64 = 60.0;
const HOUR: f64 = 60.0 * MINUTE;
const DAY: f64 = 24.0 * HOUR;

pub(super) struct FactLine {
    pub line_type: f64,
    pub left: String,
    pub right: Option<String>,
}

pub(super) fn lines(state: &mut LuaState, spell_id: u32) -> LuaResult<Vec<FactLine>> {
    if sim_data::class_spells::is_passive(spell_id) {
        let passive = global_text(state, "SPELL_PASSIVE").unwrap_or_default();
        return Ok(line(SPELL_PASSIVE, Some(passive), None)
            .into_iter()
            .collect());
    }
    let Some(times) = client_catalog::spell_times(spell_id) else {
        return Ok(Vec::new());
    };
    let cost = costs(state, spell_id)?;
    let range = range(state, times)?;
    let cast = cast(state, times)?;
    let (recast, charges) = recast(state, spell_id)?;
    let lines = [(cost, range), (Some(cast), recast), (charges, None)];
    let lines = lines.into_iter();
    Ok(lines
        .filter_map(|(left, right)| line(NONE, left, right))
        .collect())
}

/// A text without another on its left stands there itself.
fn line(line_type: f64, left: Option<String>, right: Option<String>) -> Option<FactLine> {
    let (left, right) = match (left, right) {
        (Some(left), right) => (left, right),
        (None, right) => (right?, None),
    };
    Some(FactLine {
        line_type,
        left,
        right,
    })
}

/// `3 Holy Power`, `2,500 Mana, plus 500 per sec`.
fn costs(state: &mut LuaState, spell_id: u32) -> LuaResult<Option<String>> {
    let mut texts = Vec::new();
    for cost in get_spell_power(spell_id).unwrap_or_default() {
        let (applies, amount, per_second) = {
            let sim = borrow_state(state)?;
            (
                cost_applies(&sim, cost),
                min_cost_points(&sim, cost),
                points_per_second(&sim, cost),
            )
        };
        if !applies || (amount == 0 && per_second == 0) {
            continue;
        }
        let kind = match power_type_name(cost.power_type) {
            "RUNES" => "RUNE",
            kind => kind,
        };
        let (amount, per_second) = (f64::from(amount), f64::from(per_second));
        let written = grouped(amount, 0);
        let text = if per_second == 0.0 {
            format_global_text(state, &format!("{kind}_COST"), &written)
        } else if amount == 0.0 {
            let key = format!("{kind}_COST_PER_TIME_NO_BASE");
            format_global_text(state, &key, &grouped(per_second, 0))
        } else {
            format_global_pair(state, &format!("{kind}_COST_PER_TIME"), amount, per_second)
        };
        // Some powers have no text of their own.
        texts.extend(text.ok());
    }
    Ok((!texts.is_empty()).then(|| texts.join(", ")))
}

/// `40 yd range`, `8-25 yd range`, `Melee Range`; none for the caster itself.
fn range(state: &mut LuaState, times: SpellTimes) -> LuaResult<Option<String>> {
    let (nearest, farthest) = times.range;
    if times.melee {
        return Ok(global_text(state, "MELEE_RANGE"));
    }
    if farthest >= UNLIMITED_YARDS {
        return Ok(global_text(state, "SPELL_RANGE_UNLIMITED"));
    }
    if farthest <= 0.0 {
        return Ok(None);
    }
    let yards = if nearest > 0.0 {
        format!("{nearest}-{farthest}")
    } else {
        farthest.to_string()
    };
    format_global_text(state, "SPELL_RANGE", &yards).map(Some)
}

fn cast(state: &mut LuaState, times: SpellTimes) -> LuaResult<String> {
    let seconds = f64::from(times.cast_ms) / 1000.0;
    if times.channel_ms > 0 {
        Ok(global_text(state, "SPELL_CAST_CHANNELED").unwrap_or_default())
    } else if seconds >= MINUTE {
        format_global_numeric(state, "SPELL_CAST_TIME_MIN", seconds / MINUTE)
    } else if seconds > 0.0 {
        format_global_numeric(state, "SPELL_CAST_TIME_SEC", seconds)
    } else {
        Ok(global_text(state, "SPELL_CAST_TIME_INSTANT").unwrap_or_default())
    }
}

/// `12 sec cooldown`; of a spell with several charges `12 sec recharge` and `Max 2 Charges`.
fn recast(state: &mut LuaState, spell_id: u32) -> LuaResult<(Option<String>, Option<String>)> {
    let charges = charges_of(&*borrow_state(state)?, spell_id);
    let recharge = charges.as_ref().map_or(0.0, |charges| charges.seconds);
    let most = charges
        .map(|charges| charges.max_charges)
        .filter(|most| *most > 1);
    // A spell with a single charge is ready when that one is back.
    let cooldown = (f64::from(base_cooldown_ms(spell_id).0) / 1000.0).max(recharge);
    let (key, seconds) = match most {
        Some(_) => ("SPELL_RECAST_TIME_CHARGES", recharge),
        None => ("SPELL_RECAST_TIME", cooldown),
    };
    let (unit, length) = match seconds {
        ..MINUTE => ("SEC", 1.0),
        ..HOUR => ("MIN", MINUTE),
        ..DAY => ("HOURS", HOUR),
        _ => ("DAYS", DAY),
    };
    let time = (seconds > 0.0)
        .then(|| format_global_numeric(state, &format!("{key}_{unit}"), seconds / length))
        .transpose()?;
    let most = most
        .map(|most| format_global_numeric(state, "SPELL_MAX_CHARGES", f64::from(most)))
        .transpose()?;
    Ok((time, most))
}
