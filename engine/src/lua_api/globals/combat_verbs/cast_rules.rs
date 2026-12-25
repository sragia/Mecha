//! What the client checks before the player casts, and what a cast uses up (12.2).
//!
//! A cast that starts raises UNIT_SPELLCAST_SENT, an instant or channelled one also
//! UNIT_SPELLCAST_SUCCEEDED. A refused one raises UNIT_SPELLCAST_FAILED and the red text.
//! INFERRED: the order of the events.
//! Nothing waits for the end of the global cooldown, as SpellQueueWindow allows in the game.

use super::*;
use crate::c_api::{charge_state, cooldown_duration::own_cooldown};
use crate::lua_api::SimState;
use crate::lua_api::globals::real::game_message_info::dispatch_named_game_error;
use crate::lua_api::spellcast_events::player_cast_args;

/// The globals with the number and the text of a red message.
#[derive(Clone, Copy)]
pub(super) struct Refusal(&'static str, &'static str);

const NOT_READY: Refusal = Refusal("LE_GAME_ERR_SPELL_COOLDOWN", "ERR_SPELL_COOLDOWN");
const IN_PROGRESS: Refusal = Refusal(
    "LE_GAME_ERR_SPELL_FAILED_S",
    "SPELL_FAILED_SPELL_IN_PROGRESS",
);
const NO_TARGET: Refusal = Refusal("LE_GAME_ERR_SPELL_FAILED_S", "ERR_GENERIC_NO_TARGET");
const BAD_TARGET: Refusal = Refusal("LE_GAME_ERR_SPELL_FAILED_S", "SPELL_FAILED_BAD_TARGETS");

/// Why the client does not cast the spell now. `allowed` says whether the target fits.
pub(super) fn refusal(sim: &SimState, spell_id: u32, allowed: bool) -> Option<Refusal> {
    let now = sim.clock_elapsed().as_secs_f64();
    if own_cooldown(sim, spell_id, now).is_some() {
        return Some(NOT_READY);
    }
    if global_cooldown_seconds(spell_id) > 0.0 {
        let cast = sim.casting.as_ref();
        if cast.is_some_and(|cast| cast.end_time().is_finite() && now < cast.end_time()) {
            return Some(IN_PROGRESS);
        }
        if (sim.gcd).is_some_and(|(start, seconds)| now < start + seconds) {
            return Some(NOT_READY);
        }
    }
    let no_target = sim.current_target.is_none();
    (!allowed).then_some(if no_target { NO_TARGET } else { BAD_TARGET })
}

pub(super) fn refuse(state: &mut LuaState, spell_id: u32, refusal: Refusal) -> LuaResult<()> {
    let cast_id = take_cast_id(state)?;
    fire_without_bar(state, "UNIT_SPELLCAST_FAILED", cast_id, spell_id);
    dispatch_named_game_error(state, refusal.0, refusal.1)
}

pub(super) fn sent(
    state: &mut LuaState,
    cast_id: u32,
    spell_id: u32,
    recipient: Option<&TargetInfo>,
) -> LuaResult<()> {
    let target = target_name(&*borrow_state(state)?, spell_id, recipient);
    let [unit, guid, spell, _] =
        player_cast_args(cast_id, spell_id, |text| create_string(state, text));
    let target = create_string(state, &target);
    fire_named_event_state(state, "UNIT_SPELLCAST_SENT", &[unit, target, guid, spell]);
    Ok(())
}

/// Empty for a spell without a target.
fn target_name(sim: &SimState, spell_id: u32, recipient: Option<&TargetInfo>) -> String {
    let target = recipient.or(sim.current_target.as_ref());
    let name = target.map(|unit| unit.name.clone());
    match game_data::spell_target_type(spell_id) {
        SpellTargetType::Harmful => name.unwrap_or_default(),
        SpellTargetType::Helpful => target
            .filter(|unit| !unit.is_enemy)
            .and(name)
            .unwrap_or_else(|| sim.player.name.clone()),
        SpellTargetType::SelfOnly => String::new(),
    }
}

/// Starts a channelled spell, or answers false. INFERRED: it succeeds as soon as the channel
/// runs, and its cooldown starts then too. Empowered spells channel for their full length.
pub(super) fn channel(
    state: &mut LuaState,
    spell_id: u32,
    recipient: Option<&TargetInfo>,
) -> LuaResult<bool> {
    let times = sim_data::client_catalog::spell_times(spell_id).unwrap_or_default();
    let Ok(length @ 1..) = i32::try_from(times.channel_ms) else {
        return Ok(false);
    };
    // The channel takes this number when it starts.
    let cast_id = borrow_state(state)?.next_cast_id;
    sent(state, cast_id, spell_id, recipient)?;
    start_gcd(state, global_cooldown_seconds(spell_id));
    let mut cast = timed_cast_payload(spell_id, &spell_name(spell_id), length, recipient);
    cast.start_time = borrow_state(state)?.clock_elapsed().as_secs_f64();
    crate::lua_api::channeling::replace(state, cast)?;
    let charged = spend(state, spell_id)?;
    fire_without_bar(state, "UNIT_SPELLCAST_SUCCEEDED", cast_id, spell_id);
    publish_spent(state, charged);
    Ok(true)
}

/// An instant spell has an ID of its own, but no cast bar. It ends a channel, unless it ignores
/// the global cooldown.
pub(super) fn cast_instantly(
    state: &mut LuaState,
    spell_id: u32,
    recipient: Option<&TargetInfo>,
) -> LuaResult<()> {
    let global_cooldown = global_cooldown_seconds(spell_id);
    if global_cooldown > 0.0 {
        crate::lua_api::channeling::cancel_for_cast(state)?;
    }
    let cast_id = take_cast_id(state)?;
    sent(state, cast_id, spell_id, recipient)?;
    start_gcd(state, global_cooldown);
    let charged = spend(state, spell_id)?;
    fire_without_bar(state, "UNIT_SPELLCAST_SUCCEEDED", cast_id, spell_id);
    publish_spent(state, charged);
    Ok(())
}

/// The end of a cast with a cast bar. Its global cooldown began with the cast.
pub(crate) fn finish_timed_cast(state: &mut LuaState, spell_id: u32) -> LuaResult<()> {
    let charged = spend(state, spell_id)?;
    publish_spent(state, charged);
    fire_named_event_state(state, "ACTIONBAR_UPDATE_STATE", &[]);
    Ok(())
}

/// Takes one of several charges, and starts the cooldown that a spell can also have between two
/// charges. Answers whether a charge was taken.
fn spend(state: &mut LuaState, spell_id: u32) -> LuaResult<bool> {
    let charged = charge_state::use_charge(&mut *borrow_state_mut(state)?, spell_id);
    let cooldown = cooldown_seconds(&*borrow_state(state)?, spell_id);
    start_spell_cooldown(state, spell_id, cooldown);
    Ok(charged)
}

fn publish_spent(state: &mut LuaState, charged: bool) {
    if charged {
        fire_named_event_state(state, "SPELL_UPDATE_CHARGES", &[]);
    }
    publish_cooldowns(state);
}

/// Once per frame: charges come back.
pub(crate) fn tick(state: &mut LuaState) -> LuaResult<()> {
    let recharged = charge_state::recharge(&mut *borrow_state_mut(state)?);
    if recharged {
        publish_spent(state, true);
    }
    Ok(())
}

/// Everything is ready again.
pub(in crate::lua_api::globals) fn clear_cooldowns(state: &mut LuaState) -> LuaResult<u32> {
    {
        let mut sim = borrow_state_mut(state)?;
        if sim.spell_cooldowns.is_empty() && sim.used_charges.is_empty() && sim.gcd.is_none() {
            return Ok(0);
        }
        sim.spell_cooldowns.clear();
        sim.used_charges.clear();
        sim.gcd = None;
    }
    publish_spent(state, true);
    Ok(0)
}

fn take_cast_id(state: &mut LuaState) -> LuaResult<u32> {
    let mut sim = borrow_state_mut(state)?;
    let cast_id = sim.next_cast_id;
    sim.next_cast_id = cast_id.wrapping_add(1);
    Ok(cast_id)
}

fn fire_without_bar(state: &mut LuaState, event: &str, cast_id: u32, spell_id: u32) {
    let [unit, guid, spell, _] =
        player_cast_args(cast_id, spell_id, |text| create_string(state, text));
    fire_named_event_state(state, event, &[unit, guid, spell, Val::Nil]);
}
