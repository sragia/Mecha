//! `SecureCmdOptionParse(options)` returns the first option with a matching
//! condition group and the explicit unit selector from that group.

#[path = "cmd_option_player.rs"]
mod player;

use std::cell::RefCell;

use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};

use crate::lua_api::globals::group_queries::{unit_exists_in_state, visible_party_member};
use crate::lua_api::globals::unit_api::{canonical_unit, is_raid_group, unit_record};
use crate::lua_api::methods::borrow_state;

pub(super) fn secure_cmd_option_parse(state: &mut LuaState) -> LuaResult<u32> {
    let arg = state.stack_get(state.base);
    let Val::Str(s_ref) = arg else {
        state.push(Val::Nil);
        return Ok(1);
    };
    let text = {
        let lua_str = state
            .gc
            .string_arena
            .get(s_ref)
            .ok_or_else(|| runtime_error("SecureCmdOptionParse: invalid string"))?;
        std::str::from_utf8(lua_str.data())
            .map_err(|_| runtime_error("SecureCmdOptionParse: non-UTF8 string"))?
            .to_owned()
    };
    let unknown = Unknown::default();
    let selected = {
        let sim = borrow_state(state)?;
        select_option(&text, &sim, &unknown)
            .map(|(value, unit)| (value.to_owned(), unit.map(str::to_owned)))
    };
    // MEASURED (12.2.0.71601): one yellow line in the chat for each unknown condition that is read.
    // INFERRED: that it is a system message.
    for name in unknown.take() {
        crate::lua_api::globals::channel_verbs::publish_system_line(
            state,
            "ERR_UNKNOWN_MACRO_OPTION_S",
            Some(&name),
        )?;
    }
    Ok(push_cmd_option_results(state, selected))
}

/// The conditions that the client does not know, as its message names them.
type Unknown = RefCell<Vec<String>>;

fn push_cmd_option_results(
    state: &mut LuaState,
    selected: Option<(String, Option<String>)>,
) -> u32 {
    let Some((value, unit)) = selected else {
        return 0;
    };
    let value = Val::Str(state.gc.intern_string(value.as_bytes()));
    state.push(value);
    let unit = unit.map_or(Val::Nil, |unit| {
        Val::Str(state.gc.intern_string(unit.as_bytes()))
    });
    state.push(unit);
    2
}

#[cfg(feature = "retail-12-0-5")]
/// Select one clause using the existing condition grammar and unit selector.
pub(crate) fn resolve_cmd_option_with_unit<'a>(
    text: &'a str,
    sim: &crate::lua_api::SimState,
) -> Option<(&'a str, &'a str)> {
    resolve_cmd_option_with_explicit_unit(text, sim)
        .map(|(value, unit)| (value, unit.unwrap_or("target")))
}

pub(crate) fn resolve_cmd_option_with_explicit_unit<'a>(
    text: &'a str,
    sim: &crate::lua_api::SimState,
) -> Option<(&'a str, Option<&'a str>)> {
    select_option(text, sim, &Unknown::default())
}

fn select_option<'a>(
    text: &'a str,
    sim: &crate::lua_api::SimState,
    unknown: &Unknown,
) -> Option<(&'a str, Option<&'a str>)> {
    text.split(';')
        .find_map(|clause| match_cmd_option_clause(clause, sim, unknown))
}

fn match_cmd_option_clause<'a>(
    clause: &'a str,
    sim: &crate::lua_api::SimState,
    unknown: &Unknown,
) -> Option<(&'a str, Option<&'a str>)> {
    let clause = clause.trim();
    let mut value = clause;
    let mut matched_group = None;
    while let Some(group) = value.strip_prefix('[') {
        let (conditions, rest) = match group.split_once(']') {
            Some(parts) => parts,
            // MEASURED (12.2.0.71601): "[nocombat a" is a condition "combat a" up to the end.
            None if crate::client_profile::is_active_retail_12_2_0() => (group, ""),
            None => break,
        };
        if matched_group.is_none() && condition_list_matches(conditions, sim, unknown) {
            matched_group = Some(conditions);
        }
        value = rest.trim_start();
    }

    if value.len() == clause.len() {
        return Some((value, None));
    }
    matched_group.map(|conditions| (value, explicit_condition_unit(conditions)))
}

fn condition_list_matches(
    conditions: &str,
    sim: &crate::lua_api::SimState,
    unknown: &Unknown,
) -> bool {
    let unit = canonical_unit(sim, condition_unit(conditions));
    conditions
        .split(',')
        .map(str::trim)
        .all(|condition| condition_matches(condition, unit, sim, unknown))
}

fn condition_unit(conditions: &str) -> &str {
    explicit_condition_unit(conditions).unwrap_or("target")
}

fn explicit_condition_unit(conditions: &str) -> Option<&str> {
    // VERIFIED R88h175 (Retail 70688): a later @unit replaces an earlier one.
    conditions
        .rsplit(',')
        .find_map(|condition| parse_unit_override(condition.trim()))
}

fn parse_unit_override(condition: &str) -> Option<&str> {
    condition
        .strip_prefix('@')
        .or_else(|| condition.strip_prefix("target="))
        .or_else(|| condition.strip_prefix("unit="))
        .map(str::trim)
        .filter(|unit| !unit.is_empty())
}

/// MEASURED (12.2.0.71601, `macro.*`): names are in lower case, "no" in front turns any condition
/// around, and one that the client does not know counts as true: `[COMBAT]` holds outside combat,
/// `[nosuchcondition]` is "no" and an unknown "suchcondition", which does not hold.
fn condition_matches(
    condition: &str,
    unit: &str,
    sim: &crate::lua_api::SimState,
    unknown: &Unknown,
) -> bool {
    if condition.is_empty() || parse_unit_override(condition).is_some() {
        return true;
    }
    let is_measured_client = crate::client_profile::is_active_retail_12_2_0();
    let lower = condition.to_ascii_lowercase();
    let spelled = if is_measured_client {
        condition
    } else {
        lower.as_str()
    };
    let (name, argument) = spelled.split_once(':').unwrap_or((spelled, ""));
    let argument = argument.to_ascii_lowercase();
    let (name, expected) = match name.strip_prefix("no") {
        Some(name) => (name, false),
        None => (name, true),
    };
    match known_condition(name, &argument, unit, sim) {
        Some(holds) => holds == expected,
        None if is_measured_client => {
            unknown.borrow_mut().push(name.to_owned());
            expected
        }
        None => false,
    }
}

/// Whether a condition holds without its "no", or nothing for one that the client does not know.
fn known_condition(
    name: &str,
    argument: &str,
    unit: &str,
    sim: &crate::lua_api::SimState,
) -> Option<bool> {
    let movement = &sim.player.movement;
    Some(match name {
        "combat" => sim.player.in_combat,
        "vehicleui" => sim.player.has_vehicle_ui,
        "unithasvehicleui" => match unit {
            "player" => sim.player.has_vehicle_ui,
            _ => unit_target_info(unit, sim).is_some_and(|target| target.has_vehicle_ui),
        },
        "mod" | "modifier" => modifier_condition_matches(argument, sim),
        "button" | "btn" => button_condition_matches(argument, sim),
        "harm" => unit_is_harmful(unit, sim),
        "help" => unit_is_helpful(unit, sim),
        "exists" => unit_exists_in_state(sim, unit),
        "dead" => unit_is_dead(unit, sim),
        "stance" | "form" => number_matches(argument, sim.active_form_index()),
        "bonusbar" => bonus_bar_matches(argument, sim),
        // INFERRED: the bar behind `HasTempShapeshiftActionBar`. Addons use `[shapeshift]` in their pagers.
        "shapeshift" => sim.has_temp_shapeshift_action_bar,
        "bar" | "actionbar" => number_matches(argument, sim.action_bar_page as usize),
        "stealth" => sim.is_stealthed(),
        "group" => group_condition_matches(argument, sim),
        "mounted" => movement.mounted,
        "flying" => movement.flying,
        "swimming" => movement.swimming,
        "flyable" | "advflyable" => sim.world.flyable_area,
        "resting" => sim.player.is_resting,
        // As `IsOutdoors()`: the simulator's world has no buildings.
        "outdoors" => true,
        "spec" => any_number(argument, sim.player.active_spec_index.max(1)),
        "known" => player::knows(argument, sim),
        "pet" => player::has_pet(argument, sim),
        "channeling" => player::channels(argument, sim),
        "equipped" | "worn" => player::wears(argument, sim),
        "party" => player::unit_in_party(unit, sim),
        "raid" => player::unit_in_raid(unit, sim),
        "petbattle" => !matches!(sim.pet_battles.battle_state, 0 | 6),
        "pvpcombat" => player::may_use_pvp_talents(sim),
        "house" => player::in_house(argument, sim),
        "extrabar" => sim.extra_action_button.spell_id.is_some(),
        "possessbar" => sim.action_bar_state.possess_bar_visible,
        "overridebar" => sim.has_override_action_bar,
        // As `CanExitVehicle()`.
        "canexitvehicle" => sim.player.has_vehicle_ui || sim.player.on_taxi,
        // As `GetCursorInfo()`.
        "cursor" => sim.cursor_item.is_some(),
        // As `IsIndoors()`, see "outdoors".
        "indoors" => false,
        // The client still knows them (`macro.talent:1/1` brought no message), but the talents by
        // row and column are gone since 10.0 (warcraft.wiki.gg, "Macro conditionals").
        "talent" | "pvptalent" => false,
        _ => return None,
    })
}

fn any_number(argument: &str, actual: i32) -> bool {
    argument
        .split('/')
        .any(|wanted| wanted.trim().parse() == Ok(actual))
}

/// `/` separates the numbers. Without a number, every value but 0 matches.
fn number_matches(argument: &str, value: usize) -> bool {
    if argument.is_empty() {
        return value != 0;
    }
    lists_number(argument, value)
}

fn lists_number(argument: &str, value: usize) -> bool {
    argument
        .split('/')
        .any(|number| number.trim().parse() == Ok(value))
}

/// VERIFIED on Mists and Retail (clean room answer 292): the client compares only the given
/// numbers with the offset, and only while there is a bonus bar.
fn bonus_bar_matches(argument: &str, sim: &crate::lua_api::SimState) -> bool {
    let offset = crate::lua_api::globals::action_bar_api::bonus_bar_offset(sim.bonus_bar_index);
    offset != 0 && lists_number(argument, offset as usize)
}

fn modifier_condition_matches(argument: &str, sim: &crate::lua_api::SimState) -> bool {
    if argument.is_empty() {
        sim.modifier_keys.any_modifier()
    } else {
        argument.split('/').any(|key| modifier_key_down(key, sim))
    }
}

/// VERIFIED on Mists and Retail (clean room answer 113): the click button or the button of the
/// active macro can match, a number names a button, and `LeftButton` is the default without both.
/// INFERRED: the other clients, and the match of a button name.
fn button_condition_matches(argument: &str, sim: &crate::lua_api::SimState) -> bool {
    let click = sim.mouse_buttons.script_button.map(mouse_button_name);
    let mut pressed: Vec<String> = click
        .into_iter()
        .chain(sim.macro_run.button.clone())
        .collect();
    if pressed.is_empty() {
        pressed.push(mouse_button_name(1));
    }
    argument.split('/').map(str::trim).any(|wanted| {
        let wanted = wanted
            .parse()
            .map_or_else(|_| wanted.to_owned(), mouse_button_name);
        pressed
            .iter()
            .any(|button| button.eq_ignore_ascii_case(&wanted))
    })
}

fn mouse_button_name(number: u8) -> String {
    match number {
        1 => "LeftButton".to_owned(),
        2 => "RightButton".to_owned(),
        3 => "MiddleButton".to_owned(),
        _ => format!("Button{number}"),
    }
}

fn modifier_key_down(key: &str, sim: &crate::lua_api::SimState) -> bool {
    match key.trim() {
        "shift" => sim.modifier_keys.shift,
        "ctrl" | "control" => sim.modifier_keys.control,
        "alt" => sim.modifier_keys.alt,
        "meta" => sim.modifier_keys.meta,
        _ => false,
    }
}

fn group_condition_matches(argument: &str, sim: &crate::lua_api::SimState) -> bool {
    match argument {
        "" => sim.party_group_active,
        "party" => sim.party_group_active && !is_raid_group(sim),
        "raid" => is_raid_group(sim),
        _ => false,
    }
}

fn unit_is_harmful(unit: &str, sim: &crate::lua_api::SimState) -> bool {
    match unit_target_info(unit, sim) {
        Some(target) => target.is_enemy || target.reaction < 4,
        None => false,
    }
}

fn unit_is_helpful(unit: &str, sim: &crate::lua_api::SimState) -> bool {
    match unit_target_info(unit, sim) {
        Some(target) => !target.is_enemy || target.reaction >= 4,
        None => {
            visible_party_member(sim, unit).is_some()
                || matches!(unit, "player" | "pet" | "vehicle")
        }
    }
}

fn unit_is_dead(unit: &str, sim: &crate::lua_api::SimState) -> bool {
    match unit_target_info(unit, sim) {
        Some(target) => target.health <= 0,
        None => visible_party_member(sim, unit).is_some_and(|member| member.dead_since.is_some()),
    }
}

fn unit_target_info<'a>(
    unit: &str,
    sim: &'a crate::lua_api::SimState,
) -> Option<&'a sim_input::TargetInfo> {
    unit_record(sim, unit)
}
