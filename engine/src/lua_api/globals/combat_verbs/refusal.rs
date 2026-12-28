//! The local reasons to refuse a cast, and what the player hears of them.
//! See `docs/specs/spell-cast-times.md`.

use crate::c_api::action_usability::ActionUsability;
use crate::c_api::cooldown_duration::{global_cooldown_of, running_spell_cooldown};
use crate::c_api::item_spell::item_cast::running_item_cooldown;
use crate::c_api::spell_affordability::lacks_power;
use crate::lua_api::SimState;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
use rilua::LuaResult;
use rilua::vm::state::LuaState;
use sim_input::TargetInfo;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    NoTarget,
    BadTarget,
    InProgress,
    /// The global cooldown or that of the spell runs.
    NotReady,
    /// Too little of this power type.
    Power(i8),
    OutOfRange,
}

impl Refusal {
    /// VERIFIED on Retail and Mists (clean room answer 119): a spell in progress gives
    /// FAILED_QUIET, an ordinary failure FAILED.
    pub(super) fn event(self) -> &'static str {
        match self {
            Self::InProgress => "UNIT_SPELLCAST_FAILED_QUIET",
            _ => "UNIT_SPELLCAST_FAILED",
        }
    }

    /// The red message of 12.2. The other clients send none (known gap).
    pub(super) fn tell_player(self, state: &mut LuaState) -> LuaResult<()> {
        #[cfg(feature = "retail-12-2-0")]
        return message::send(state, self);
        #[cfg(not(feature = "retail-12-2-0"))]
        {
            let _ = state;
            Ok(())
        }
    }
}

/// The messages that `Blizzard_UIErrorsFrame/UIErrorsFrame.lua` lists for a failed cast.
/// INFERRED: which of them belongs to which reason.
#[cfg(feature = "retail-12-2-0")]
mod message {
    use super::Refusal;
    use crate::c_api::global_val;
    use crate::lua_api::globals::state_backed_queries::{
        dispatch_game_error, dispatch_named_game_error,
    };
    use crate::lua_api::methods::{create_string, val_to_string};
    use crate::spell_power::power_type_name;
    use rilua::vm::state::LuaState;
    use rilua::{LuaResult, Val};

    pub(super) fn send(state: &mut LuaState, reason: Refusal) -> LuaResult<()> {
        let (number, text) = match reason {
            Refusal::NoTarget => ("LE_GAME_ERR_SPELL_FAILED_S", "ERR_GENERIC_NO_TARGET"),
            Refusal::BadTarget => ("LE_GAME_ERR_SPELL_FAILED_S", "SPELL_FAILED_BAD_TARGETS"),
            Refusal::InProgress => (
                "LE_GAME_ERR_SPELL_FAILED_ANOTHER_IN_PROGRESS",
                "ERR_SPELL_FAILED_ANOTHER_IN_PROGRESS",
            ),
            Refusal::NotReady => ("LE_GAME_ERR_SPELL_COOLDOWN", "ERR_SPELL_COOLDOWN"),
            Refusal::OutOfRange => ("LE_GAME_ERR_SPELL_OUT_OF_RANGE", "ERR_SPELL_OUT_OF_RANGE"),
            Refusal::Power(power_type) => return out_of_power(state, power_type_name(power_type)),
        };
        dispatch_named_game_error(state, number, text)
    }

    /// `Not enough rage`. A power without a text of its own is put into a common one.
    fn out_of_power(state: &mut LuaState, power: &str) -> LuaResult<()> {
        let text = global_val(state, &format!("ERR_OUT_OF_{power}"));
        if !matches!(text, Val::Nil) {
            return dispatch_game_error(state, &format!("LE_GAME_ERR_OUT_OF_{power}"), text);
        }
        let mut read = |name: &str| {
            let text = global_val(state, name);
            val_to_string(state, text).unwrap_or_default()
        };
        let text = read("ERR_OUT_OF_POWER_DISPLAY").replace("%s", &read(power));
        let text = create_string(state, &text);
        dispatch_game_error(state, "LE_GAME_ERR_OUT_OF_POWER_DISPLAY", text)
    }
}

/// What stops a cast that has a valid target. INFERRED: the order.
pub(super) fn obstacle(
    sim: &SimState,
    spell_id: u32,
    target: Option<&TargetInfo>,
) -> Option<Refusal> {
    if remaining_cooldown(sim, spell_id) > 0.0 {
        return Some(Refusal::NotReady);
    }
    lasting_obstacle(sim, spell_id, target)
=======
use crate::lua_api::game_data::CastRequest;
use sim_input::TargetInfo;

pub(super) fn cast_is_ready(
    sim: &SimState,
    request: &CastRequest,
    target: Option<&TargetInfo>,
) -> bool {
    remaining_cooldown(sim, request) <= 0.0 && !is_obstructed(sim, request.spell_id, target)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

/// Only a cooldown that ends inside the queue window stops the cast. An item does not wait: the
/// check of its cooldown does not read the window (clean room answer 306, A).
pub(super) fn cast_can_wait(
    sim: &SimState,
    request: &CastRequest,
    target: Option<&TargetInfo>,
) -> bool {
    if request.item.is_some() {
        return false;
    }
    let remaining_ms = remaining_cooldown(sim, request) * 1000.0;
    crate::c_api::c_spell::spell_queue_window_ms(sim).is_some_and(|window| remaining_ms <= window)
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        && lasting_obstacle(sim, spell_id, target).is_none()
=======
        && !is_obstructed(sim, request.spell_id, target)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

fn lasting_obstacle(sim: &SimState, spell_id: u32, target: Option<&TargetInfo>) -> Option<Refusal> {
    let is_far = target.is_some_and(|unit| is_out_of_range(sim, spell_id, unit));
    missing_power(sim, spell_id)
        .map(Refusal::Power)
        .or(is_far.then_some(Refusal::OutOfRange))
}

/// The seconds until the global cooldown and the cooldown of the spell or of the item are over.
pub(super) fn remaining_cooldown(sim: &SimState, request: &CastRequest) -> f64 {
    let spell_id = request.spell_id;
    let now = sim.clock_elapsed().as_secs_f64();
    let running = match &request.item {
        Some(item) => [running_item_cooldown(sim, item.item_id), None],
        None => [
            global_cooldown_of(sim, spell_id),
            running_spell_cooldown(sim, spell_id, now),
        ],
    };
    running
        .into_iter()
        .flatten()
        .map(|(start, duration)| start + duration - now)
        .fold(0.0, f64::max)
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// The type of the power that is too low. A type without a pool in the simulator does not refuse
/// the cast.
fn missing_power(sim: &SimState, spell_id: u32) -> Option<i8> {
    let is_short = |power_type, points| {
        power_pool(sim, power_type).is_some_and(|(current, _)| current < points)
    };
    let supplied = sim.spell_action_usability.get(&spell_id);
    let is_supplied_short = supplied == Some(&ActionUsability::InsufficientPower);
    applicable_costs(sim, spell_id)
        .find(|cost| is_supplied_short || is_short(cost.power_type, min_cost_points(sim, cost)))
        .map(|cost| cost.power_type)
        .or_else(|| is_supplied_short.then_some(sim.player.power_type as i8))
=======
fn power_is_short(sim: &SimState, spell_id: u32) -> bool {
    sim.spell_action_usability.get(&spell_id) == Some(&ActionUsability::InsufficientPower)
        || lacks_power(sim, spell_id)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

/// Only a supplied range fact refuses a cast.
#[cfg(feature = "action-spell-range")]
fn is_out_of_range(sim: &SimState, spell_id: u32, unit: &TargetInfo) -> bool {
    crate::c_api::action_spell_range::supplied_range(sim, spell_id, &unit.guid) == Some(false)
}

#[cfg(not(feature = "action-spell-range"))]
fn is_out_of_range(_sim: &SimState, _spell_id: u32, _unit: &TargetInfo) -> bool {
    false
}
