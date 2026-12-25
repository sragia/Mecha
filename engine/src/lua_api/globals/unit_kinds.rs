//! What kind of unit a token names: the colour that marks it, a battle pet, a creature that
//! belongs to other players.

use super::group_queries::{is_attackable_unit, relationships, set_global};
use super::unit_api::{active_group_member_index, canonical_unit, is_absent};
use super::unit_misc::{existing_guid_for_unit, unit_is_player_controlled};
use super::unit_stats::unit_reaction_in_state;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, create_string};
use crate::lua_api::state::SimState;
use crate::lua_bridge::{FromStack, stack_val};
use rilua::vm::closure::RustFn;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};
use sim_input::TargetInfo;

/// The number that `UnitSelectionType` gives for a kind of unit, and the colour that
/// `UnitSelectionColor` gives. <https://warcraft.wiki.gg/wiki/API_UnitSelectionColor>
type Mark = (u8, [u8; 3]);

const HOSTILE: Mark = (0, [255, 0, 0]);
const UNFRIENDLY: Mark = (1, [255, 128, 0]);
const NEUTRAL: Mark = (2, [255, 255, 0]);
const FRIENDLY: Mark = (3, [0, 255, 0]);
const PLAYER: Mark = (4, [0, 0, 255]);
const PLAYER_EXTENDED: Mark = (5, [96, 96, 255]);
const PARTY: Mark = (6, [170, 170, 255]);
const PARTY_PVP: Mark = (7, [170, 255, 170]);
const DEAD: Mark = (9, [128, 128, 128]);

pub(super) fn register(state: &mut LuaState) {
    const QUERIES: &[(&'static str, RustFn)] = &[
        ("UnitSelectionColor", unit_selection_color),
        ("UnitIsTapDenied", unit_is_tap_denied),
        ("UnitIsOtherPlayersPet", unit_is_other_players_pet),
        ("UnitIsBattlePet", unit_is_battle_pet),
        ("UnitIsBattlePetCompanion", unit_is_battle_pet_companion),
        ("UnitIsWildBattlePet", unit_is_wild_battle_pet),
        ("UnitBattlePetLevel", unit_battle_pet_level),
    ];
    for &(name, query) in QUERIES {
        set_global(state, name, query);
    }
    // The classic clients do not have it.
    if crate::client_profile::ACTIVE.shares_retail_12_api() {
        set_global(state, "UnitSelectionType", unit_selection_type);
    }
}

fn unit_argument(state: &mut LuaState) -> LuaResult<String> {
    Ok(Option::<String>::from_stack(state, 1)?.unwrap_or_default())
}

/// `UnitSelectionType(unit [, useExtendedColors])`
fn unit_selection_type(state: &mut LuaState) -> LuaResult<u32> {
    let (kind, _) = mark(state)?;
    state.push(Val::Num(f64::from(kind)));
    Ok(1)
}

/// `UnitSelectionColor(unit [, useExtendedColors])`
fn unit_selection_color(state: &mut LuaState) -> LuaResult<u32> {
    let (_, colour) = mark(state)?;
    for channel in colour.into_iter().chain([255]) {
        state.push(Val::Num(f64::from(channel) / 255.0));
    }
    Ok(4)
}

fn mark(state: &mut LuaState) -> LuaResult<Mark> {
    let unit = unit_argument(state)?;
    let extended = Option::<bool>::from_stack(state, 2)?.unwrap_or(false);
    let attackable = is_attackable_unit(state, &unit)?;
    Ok(mark_of(&*borrow_state(state)?, &unit, extended, attackable))
}

/// The client counts a unit that does not exist as a player and shows the dead only in the
/// extended colours. INFERRED: a creature is marked by its reaction. A player is marked as in
/// `TargetFrame_CheckFaction` of the first client: red for an enemy, green with the PvP flag,
/// else blue.
fn mark_of(sim: &SimState, unit: &str, extended: bool, attackable: bool) -> Mark {
    let player = if extended { PLAYER_EXTENDED } else { PLAYER };
    if is_absent(sim, unit) {
        return player;
    }
    if extended && relationships::is_unit_dead(sim, unit) {
        return DEAD;
    }
    if !unit_is_player_controlled(sim, unit) {
        return match unit_reaction_in_state(sim, unit) {
            ..=2 => HOSTILE,
            3 => UNFRIENDLY,
            4 => NEUTRAL,
            _ => FRIENDLY,
        };
    }
    let in_group = active_group_member_index(sim, unit).is_some();
    match relationships::is_flagged_for_pvp(sim, unit) {
        _ if attackable => HOSTILE,
        true if extended && in_group => PARTY_PVP,
        true => FRIENDLY,
        false if extended && in_group => PARTY,
        false => player,
    }
}

/// `UnitIsTapDenied(unit)`: others attacked the creature first. See [`set_unit_tap_denied`].
fn unit_is_tap_denied(state: &mut LuaState) -> LuaResult<u32> {
    let unit = unit_argument(state)?;
    let denied = {
        let sim = borrow_state(state)?;
        existing_guid_for_unit(&sim, &unit).is_some_and(|guid| sim.tap_denied_units.contains(&guid))
    };
    state.push(Val::Bool(denied));
    Ok(1)
}

/// `A_Admin.SetUnitTapDenied(unit, denied)`: whether a creature belongs to players outside of the
/// group, who attacked it first. INFERRED: `UNIT_FACTION` tells the interface, whose target frame
/// checks it at this event.
pub(super) fn set_unit_tap_denied(state: &mut LuaState) -> LuaResult<u32> {
    let unit = String::from_stack(state, 1)?;
    let denied = !matches!(stack_val(state, 2), Val::Nil | Val::Bool(false));
    let changed = {
        let mut sim = borrow_state_mut(state)?;
        let Some(guid) = existing_guid_for_unit(&sim, &unit) else {
            return Err(rilua::runtime_error(format!(
                "A_Admin.SetUnitTapDenied: no unit {unit:?}"
            )));
        };
        if denied {
            sim.tap_denied_units.insert(guid)
        } else {
            sim.tap_denied_units.remove(&guid)
        }
    };
    if changed {
        let unit = create_string(state, &unit);
        super::state_backed_queries::dispatch_event_now(state, "UNIT_FACTION", &[unit])?;
    }
    Ok(0)
}

/// `UnitIsOtherPlayersPet(unit)`: the other players of the simulator have no pets.
fn unit_is_other_players_pet(state: &mut LuaState) -> LuaResult<u32> {
    state.push(Val::Bool(false));
    Ok(1)
}

/// How a battle pet is on the field: as a creature of the wild or with a player.
#[derive(Clone, Copy, PartialEq)]
enum BattlePet {
    Wild,
    Companion,
}

fn battle_pet(sim: &SimState, unit: &str) -> Option<(BattlePet, i32)> {
    let unit = selected_unit(sim, unit)?;
    let kind = match unit.creature_type.as_str() {
        "Wild Pet" => BattlePet::Wild,
        "Non-combat Pet" => BattlePet::Companion,
        _ => return None,
    };
    Some((kind, unit.level))
}

fn selected_unit<'a>(sim: &'a SimState, unit: &str) -> Option<&'a TargetInfo> {
    match canonical_unit(sim, unit) {
        "target" => sim.current_target.as_ref(),
        "focus" => sim.current_focus.as_ref(),
        _ => None,
    }
}

fn push_battle_pet_answer(
    state: &mut LuaState,
    answer: impl FnOnce(Option<(BattlePet, i32)>) -> Val,
) -> LuaResult<u32> {
    let unit = unit_argument(state)?;
    let pet = battle_pet(&*borrow_state(state)?, &unit);
    state.push(answer(pet));
    Ok(1)
}

fn unit_is_battle_pet(state: &mut LuaState) -> LuaResult<u32> {
    push_battle_pet_answer(state, |pet| Val::Bool(pet.is_some()))
}

fn unit_is_battle_pet_companion(state: &mut LuaState) -> LuaResult<u32> {
    push_battle_pet_answer(state, |pet| {
        Val::Bool(pet.is_some_and(|(kind, _)| kind == BattlePet::Companion))
    })
}

fn unit_is_wild_battle_pet(state: &mut LuaState) -> LuaResult<u32> {
    push_battle_pet_answer(state, |pet| {
        Val::Bool(pet.is_some_and(|(kind, _)| kind == BattlePet::Wild))
    })
}

/// INFERRED: nil for a unit that is no battle pet.
fn unit_battle_pet_level(state: &mut LuaState) -> LuaResult<u32> {
    push_battle_pet_answer(state, |pet| {
        pet.map_or(Val::Nil, |(_, level)| Val::Num(f64::from(level)))
    })
}
