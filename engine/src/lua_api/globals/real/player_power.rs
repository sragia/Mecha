//! The player's power on 12.2: a cast spends and generates it, and it recharges or fades by itself.
//! See `docs/specs/player-power.md`.

use super::runes;
use crate::c_api::action_usability::{ActionUsability, classify_action};
use crate::c_api::spell_affordability::{applicable_costs, total_cost_points};
use crate::lua_api::SimState;
use crate::lua_api::globals::spellbook_data;
use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
use crate::lua_api::methods::{
    borrow_state_mut, create_string, create_table_with_capacity, table_set_num, table_set_static,
};
use crate::lua_api::state::PlayerState;
use crate::lua_api::state_types::PowerRegen;
use crate::lua_bridge::FromStack;
use crate::spell_power::{power_type_name, units_per_point};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};
use std::collections::{BTreeMap, HashMap};

// Enum.PowerType, and the power type of a cost in health.
const HEALTH: i32 = -2;
const MANA: i32 = 0;
const RAGE: i32 = 1;
const FOCUS: i32 = 2;
const ENERGY: i32 = 3;
const COMBO_POINTS: i32 = 4;
const RUNES: i32 = 5;
const RUNIC_POWER: i32 = 6;
const SOUL_SHARDS: i32 = 7;
const LUNAR_POWER: i32 = 8;
const HOLY_POWER: i32 = 9;
const MAELSTROM: i32 = 11;
const CHI: i32 = 12;
const INSANITY: i32 = 13;
const ARCANE_CHARGES: i32 = 16;
const FURY: i32 = 17;
const ESSENCE: i32 = 19;

/// The spell effect that gives power.
const ENERGIZE: u16 = 30;

/// Seconds between two events of a power that recharges: `UNIT_POWER_FREQUENT` and
/// `UNIT_POWER_UPDATE`. INFERRED: the numbers; the second event is known to be the rare one.
const FREQUENT_INTERVAL: f64 = 0.1;
const UPDATE_INTERVAL: f64 = 2.0;

/// The seconds that a rune takes, without haste.
const RUNE_RECHARGE: f64 = 10.0;

/// How a power changes by itself, in displayed points per second.
struct Flow {
    power: i32,
    /// Out of combat and in combat.
    rates: (f64, f64),
    /// Where a power that fades comes to rest.
    rest: i32,
    /// Seconds without a change, out of combat, before it fades.
    pause: f64,
}

const fn flow(power: i32, rates: (f64, f64), rest: i32, pause: f64) -> Flow {
    Flow {
        power,
        rates,
        rest,
        pause,
    }
}

/// Table PowerType of 12.2.0.71601: `RegenPeace`, `RegenCombat`, `CenterPower` and
/// `RegenInterruptTimeMS`, divided by `DisplayModifier`. Essence has a file of its own.
const FLOWS: [Flow; 13] = [
    flow(RAGE, (-1.25, 0.0), 0, 0.0),
    flow(FOCUS, (5.0, 5.0), 0, 0.0),
    flow(ENERGY, (10.0, 10.0), 0, 0.0),
    flow(COMBO_POINTS, (-0.1, 0.0), 0, 10.0),
    flow(RUNIC_POWER, (-1.25, 0.0), 0, 0.0),
    flow(SOUL_SHARDS, (-0.5, 0.0), 3, 12.0),
    flow(LUNAR_POWER, (-4.0, 0.0), 0, 20.0),
    flow(HOLY_POWER, (-0.1, 0.0), 0, 10.0),
    flow(MAELSTROM, (-1.0, 0.0), 0, 0.0),
    flow(CHI, (-0.1, 0.0), 0, 10.0),
    flow(INSANITY, (-1.0, 0.0), 0, 30.0),
    flow(ARCANE_CHARGES, (-0.2, 0.0), 0, 30.0),
    flow(FURY, (-1.0, 0.0), 0, 10.0),
];

/// The part of its maximum that mana regains per second. INFERRED: the table has no rate. A healer
/// regains 4 % in 5 seconds.
const MANA_PER_SECOND: f64 = 0.008;

/// What spell descriptions call the powers, with the end that a plural takes off.
const NAMES: [(&str, i32); 15] = [
    ("Holy Power", HOLY_POWER),
    ("Rage", RAGE),
    ("Energy", ENERGY),
    ("Focus", FOCUS),
    ("combo point", COMBO_POINTS),
    ("Combo Point", COMBO_POINTS),
    ("Runic Power", RUNIC_POWER),
    ("Soul Shard", SOUL_SHARDS),
    ("Astral Power", LUNAR_POWER),
    ("Maelstrom", MAELSTROM),
    ("Chi", CHI),
    ("Insanity", INSANITY),
    ("Arcane Charge", ARCANE_CHARGES),
    ("Fury", FURY),
    ("Essence", ESSENCE),
];

/// Words in front of an amount that a spell gives.
const GIVING: [&str; 4] = ["generates ", "generating ", "generate ", "awards "];

/// The last amount of each power in an event, and when that was.
type Told = HashMap<i32, (i32, f64)>;

/// What passes with time, and what the interface knows.
#[derive(Default)]
pub(crate) struct PowerClock {
    /// Parts of a point that a power has gained or lost.
    parts: HashMap<i32, f64>,
    /// When a power last changed at once, not by its flow.
    changed_at: HashMap<i32, f64>,
    /// When the player left combat.
    resting_since: Option<f64>,
    /// What the interface was told with `UNIT_POWER_FREQUENT` and with `UNIT_POWER_UPDATE`.
    /// Nothing before the first frame: it reads the amounts of the start by itself.
    told: Option<[Told; 2]>,
    /// The spells of the action bars as the interface knows them.
    usable: Option<BTreeMap<u32, ActionUsability>>,
}

/// The rates of a power, for `GetPowerRegen` too. INFERRED: haste counts for the powers that
/// recharge.
pub(crate) fn regen(player: &PlayerState, power: i32) -> PowerRegen {
    let haste = 1.0 + player.stats.haste_pct().max(0.0) / 100.0;
    if power == MANA {
        let maximum = pools(player).get(&MANA).map_or(0, |pool| pool.1);
        let rate = f64::from(maximum) * MANA_PER_SECOND;
        return PowerRegen {
            base: rate,
            casting: rate,
        };
    }
    let rates = FLOWS.iter().find(|flow| flow.power == power);
    let (base, casting) = rates.map_or((0.0, 0.0), |flow| flow.rates);
    let scale = |rate: f64| if rate > 0.0 { rate * haste } else { rate };
    PowerRegen {
        base: scale(base),
        casting: scale(casting),
    }
}

/// Current amount and maximum of each power.
fn pools(player: &PlayerState) -> HashMap<i32, (i32, i32)> {
    let mut pools: HashMap<_, _> = (player.secondary_powers.iter())
        .map(|(&kind, pool)| (kind, (pool.current, pool.max)))
        .collect();
    pools.insert(player.power_type, (player.power, player.power_max));
    pools
}

/// Add to a power, or take from it. Nothing happens if the player lacks the power.
fn change(player: &mut PlayerState, kind: i32, points: i32) {
    let (current, maximum) = if kind == player.power_type {
        (&mut player.power, player.power_max)
    } else if let Some(pool) = player.secondary_powers.get_mut(&kind) {
        (&mut pool.current, pool.max)
    } else {
        return;
    };
    *current = (*current + points).clamp(0, maximum.max(0));
}

/// A cast succeeded: its cost goes and what it generates comes. INFERRED: the place of the events
/// between those of the cast.
pub(crate) fn settle_cast(state: &mut LuaState, spell_id: u32) -> LuaResult<()> {
    let costs = {
        let mut sim = borrow_state_mut(state)?;
        let costs: Vec<(i32, i32)> = applicable_costs(&sim, spell_id)
            .map(|cost| (cost.power_type.into(), total_cost_points(&sim, cost)))
            .collect();
        let given = given_power(&sim, spell_id);
        let paid = costs.iter().map(|&(kind, points)| (kind, -points));
        for (kind, points) in paid.chain(given).filter(|(kind, _)| *kind != RUNES) {
            change(&mut sim.player, kind, points);
        }
        costs
    };
    for (kind, points) in costs {
        match kind {
            RUNES => runes::spend_ready_runes(state, points, RUNE_RECHARGE)?,
            HEALTH => pay_with_health(state, points)?,
            _ => {}
        }
    }
    announce(state, true)
}

/// A cost never kills.
fn pay_with_health(state: &mut LuaState, points: i32) -> LuaResult<()> {
    {
        let player = &mut borrow_state_mut(state)?.player;
        player.health = (player.health - points).max(1);
    }
    let unit = create_string(state, "player");
    dispatch_event_now(state, "UNIT_HEALTH", &[unit])
}

/// What a cast gives, by power type. An amount that a script of the server gives is in no effect
/// but in the description: "Generates 1 Holy Power."
fn given_power(sim: &SimState, spell_id: u32) -> Vec<(i32, i32)> {
    let Some(spell) = sim_data::client_spell_texts::get(spell_id) else {
        return Vec::new();
    };
    let effects = spell.effects.iter().filter(|e| e.kind == ENERGIZE);
    let given: Vec<(i32, i32)> = effects
        .map(|e| {
            (
                e.misc_value,
                e.base as i32 / units_per_point(e.misc_value as i8),
            )
        })
        .filter(|&(_, points)| points > 0)
        .collect();
    if !given.is_empty() {
        return given;
    }
    let text = crate::spell_description_resolver::resolve_spell_description_or_empty(sim, spell_id);
    told_power(&text)
}

/// The amounts in a sentence such as "Awards 2 combo points.", the first of each power. What comes
/// over time is an aura's.
fn told_power(text: &str) -> Vec<(i32, i32)> {
    let mut found: Vec<(i32, i32)> = Vec::new();
    let small = text.to_ascii_lowercase();
    for word in GIVING {
        for (start, _) in small.match_indices(word) {
            let rest = &text[start + word.len()..];
            let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let Ok(points) = rest[..digits].parse::<i32>() else {
                continue;
            };
            let name = rest[digits..].trim_start();
            let named = NAMES.iter().find(|(power, _)| name.starts_with(power));
            let sentence = name.split(['.', '\n']).next().unwrap_or(name);
            let Some(&(_, kind)) = named.filter(|_| !sentence.contains(" over ")) else {
                continue;
            };
            if points > 0 && found.iter().all(|&(other, _)| other != kind) {
                found.push((kind, points));
            }
        }
    }
    found
}

/// Let the powers recharge or fade, and tell the interface what changed.
pub(crate) fn tick(state: &mut LuaState, elapsed: f64) -> LuaResult<()> {
    // Whatever else changed a power did it at once.
    announce(state, true)?;
    advance(&mut *borrow_state_mut(state)?, elapsed);
    announce(state, false)
}

fn advance(sim: &mut SimState, elapsed: f64) {
    let now = sim.clock_elapsed().as_secs_f64();
    let clock = &mut sim.player_power;
    if sim.player.in_combat {
        clock.resting_since = None;
    } else {
        clock.resting_since.get_or_insert(now);
    }
    for (kind, (current, maximum)) in pools(&sim.player) {
        if matches!(kind, RUNES | ESSENCE) {
            continue;
        }
        let supplied = sim.player.power_regen.get(&kind).copied();
        let regen = supplied.unwrap_or_else(|| regen(&sim.player, kind));
        let flow = FLOWS.iter().find(|flow| flow.power == kind);
        let mut rate = if sim.player.in_combat {
            regen.casting
        } else {
            regen.base
        };
        let mut goal = maximum;
        if rate < 0.0 {
            let (rest, pause) = flow.map_or((0, 0.0), |flow| (flow.rest.min(maximum), flow.pause));
            let changed_at = clock.changed_at.get(&kind).copied().unwrap_or(0.0);
            let quiet_since = clock.resting_since.unwrap_or(now).max(changed_at);
            if now - quiet_since < pause {
                rate = 0.0;
            }
            goal = rest;
            if current < goal {
                rate = -rate;
            }
        }
        let part = clock.parts.entry(kind).or_default();
        if rate == 0.0 || current == goal {
            *part = 0.0;
            continue;
        }
        *part += rate * elapsed;
        let whole = part.trunc();
        *part -= whole;
        let left = goal - current;
        let points = if left > 0 {
            (whole as i32).min(left)
        } else {
            (whole as i32).max(left)
        };
        change(&mut sim.player, kind, points);
    }
}

/// Send the events for the powers that changed, and for the spells that became usable or lost it.
/// `at_once` is a change that is no flow.
fn announce(state: &mut LuaState, at_once: bool) -> LuaResult<()> {
    let news = {
        let mut sim = borrow_state_mut(state)?;
        let now = sim.clock_elapsed().as_secs_f64();
        let pools = BTreeMap::from_iter(pools(&sim.player));
        let clock = &mut sim.player_power;
        let Some(told) = &mut clock.told else {
            let start: Told = pools
                .iter()
                .map(|(&kind, pool)| (kind, (pool.0, now)))
                .collect();
            clock.told = Some([start.clone(), start]);
            return Ok(());
        };
        let mut changed = [FREQUENT_INTERVAL, UPDATE_INTERVAL].into_iter().zip(told);
        let news = [(); 2].map(|()| {
            let (interval, told) = changed.next().expect("two events");
            let is_due = |kind: i32, (amount, maximum): (i32, i32)| {
                let (before, at) = told.get(&kind).copied().unwrap_or((-1, f64::MIN));
                before != amount && (at_once || amount == maximum || now - at >= interval)
            };
            let due: Vec<i32> = (pools.iter())
                .filter_map(|(&kind, &pool)| is_due(kind, pool).then_some(kind))
                .collect();
            for kind in &due {
                told.insert(*kind, (pools[kind].0, now));
            }
            due
        });
        if at_once {
            clock
                .changed_at
                .extend(news[0].iter().map(|kind| (*kind, now)));
        }
        news
    };
    for (event, kinds) in ["UNIT_POWER_FREQUENT", "UNIT_POWER_UPDATE"]
        .iter()
        .zip(&news)
    {
        for kind in kinds {
            // `essence` sends the frequent one.
            if *kind == ESSENCE && *event == "UNIT_POWER_FREQUENT" {
                continue;
            }
            let unit = create_string(state, "player");
            let token = create_string(state, power_type_name(*kind as i8));
            dispatch_event_now(state, event, &[unit, token])?;
        }
    }
    if news[0].is_empty() {
        return Ok(());
    }
    announce_usable_spells(state)
}

/// `ACTION_USABLE_CHANGED` carries the slots that changed (ActionBarSharedDocumentation.lua,
/// ActionUsableState); Blizzard's buttons take their colour from it.
fn announce_usable_spells(state: &mut LuaState) -> LuaResult<()> {
    let changes: Vec<(u32, ActionUsability)> = {
        let mut sim = borrow_state_mut(state)?;
        let slots = sim.action_bars.keys();
        let usable: BTreeMap<u32, ActionUsability> = slots
            .map(|slot| (*slot, classify_action(&sim, *slot)))
            .collect();
        let before = sim.player_power.usable.replace(usable.clone());
        let is_new = |slot: &u32, usable: &ActionUsability| match &before {
            Some(before) => before.get(slot) != Some(usable),
            // The buttons asked at the start, when every spell was affordable or not. They are told
            // again, because nothing says what they know.
            None => true,
        };
        usable
            .into_iter()
            .filter(|(slot, usable)| is_new(slot, usable))
            .collect()
    };
    if changes.is_empty() {
        return Ok(());
    }
    dispatch_event_now(state, "SPELL_UPDATE_USABLE", &[])?;
    dispatch_event_now(state, "ACTIONBAR_UPDATE_USABLE", &[])?;
    let Val::Table(list) = create_table_with_capacity(state, changes.len()) else {
        unreachable!("table constructor")
    };
    for (index, (slot, usable)) in changes.into_iter().enumerate() {
        let entry = create_table_with_capacity(state, 3);
        table_set_num(state, list, (index + 1) as f64, entry);
        let is = |wanted: ActionUsability| Val::Bool(usable == wanted);
        table_set_static(state, entry, "slot", Val::Num(slot.into()));
        table_set_static(state, entry, "usable", is(ActionUsability::Usable));
        table_set_static(
            state,
            entry,
            "noMana",
            is(ActionUsability::InsufficientPower),
        );
    }
    dispatch_event_now(state, "ACTION_USABLE_CHANGED", &[Val::Table(list)])
}

/// `A_Admin.GiveSpellCost(spellID)`: the player gets what is missing to cast the spell.
pub(crate) fn give_cost(state: &mut LuaState) -> LuaResult<u32> {
    let spell_id = u32::from_stack(state, 1)?;
    {
        let mut sim = borrow_state_mut(state)?;
        let spell_id = spellbook_data::override_spell(&sim, spell_id);
        let costs: Vec<(i32, i32)> = applicable_costs(&sim, spell_id)
            .map(|cost| {
                let points = crate::c_api::spell_affordability::min_cost_points(&sim, cost);
                (cost.power_type.into(), points)
            })
            .collect();
        for (kind, points) in costs {
            let current = pools(&sim.player).get(&kind).map_or(points, |pool| pool.0);
            change(&mut sim.player, kind, (points - current).max(0));
        }
    }
    announce(state, true)?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_tells_what_a_spell_gives() {
        assert_eq!(
            told_power("|cFFFFFFFFGenerates 1 Holy Power."),
            [(HOLY_POWER, 1)]
        );
        assert_eq!(told_power("Awards 2 combo points."), [(COMBO_POINTS, 2)]);
        assert_eq!(
            told_power("Enrages you and generates 20 Rage."),
            [(RAGE, 20)]
        );
        assert_eq!(told_power("Generates 30 Energy over 6 sec."), []);
        assert_eq!(told_power("Generates high threat."), []);
        assert_eq!(told_power("Generates 0 Rage."), []);
    }
}
