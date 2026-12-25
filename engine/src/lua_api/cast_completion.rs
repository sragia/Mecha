//! Cast completion, healing, and spec change logic.

use super::SimState;
use super::game_data::CastingState;
use super::globals::combat_verbs;
use super::methods::{borrow_state, borrow_state_mut, create_string};
use super::script_helpers::fire_named_event_state;
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};

#[cfg(all(test, feature = "player-cast-durations"))]
#[path = "cast_completion/duration_tests.rs"]
mod duration_tests;
#[cfg(all(test, feature = "retail-12-1-0"))]
#[path = "cast_completion/input_tests.rs"]
mod input_tests;
#[cfg(all(test, feature = "retail-12-1-0"))]
#[path = "cast_completion/interrupted_tests.rs"]
mod interrupted_tests;
#[cfg(all(test, feature = "retail-12-1-0"))]
#[path = "cast_completion/tests.rs"]
mod tests;

/// Ends a cast whose time is over. Runs in every frame, so that a cast also ends without a window.
pub(crate) fn tick(state: &mut LuaState) -> LuaResult<()> {
    // Taken with its recipient before a callback can start the next one.
    let completed = take_completed_cast(&mut *borrow_state_mut(state)?);
    let Some(cast) = completed else {
        return Ok(());
    };
    publish_completed(state, cast.cast_id, cast.spell_id);
    #[cfg(feature = "retail-12-2-0")]
    combat_verbs::cast_rules::finish_timed_cast(state, cast.spell_id)?;
    let recipient = cast.target.as_ref().map(|target| target.guid.as_str());
    combat_verbs::dispatch_spell_effect(state, cast.spell_id, recipient)?;
    complete_spec_change(state)
}

/// The same for callers without the Lua state at hand; a tick before the end does nothing.
pub fn tick_casting(env: &crate::lua_api::WowLuaEnv) {
    let mut lua = env.rilua_mut();
    if let Err(error) = tick(lua.state_mut()) {
        eprintln!("Failed to complete a cast: {error}");
    }
}

fn take_completed_cast(sim: &mut SimState) -> Option<CastingState> {
    let now = sim.clock_elapsed().as_secs_f64();
    sim.casting.take_if(|cast| now >= cast.end_time())
}

#[cfg(all(test, feature = "player-cast-durations"))]
fn extract_completed_cast(state: &std::rc::Rc<std::cell::RefCell<SimState>>) -> Option<(u32, u32)> {
    take_completed_cast(&mut state.borrow_mut()).map(|cast| (cast.cast_id, cast.spell_id))
}

/// UNIT_SPELLCAST_STOP and UNIT_SPELLCAST_SUCCEEDED.
fn publish_completed(state: &mut LuaState, cast_id: u32, spell_id: u32) {
    let args = super::spellcast_events::build_player_cast_event_args(
        "UNIT_SPELLCAST_STOP",
        cast_id,
        spell_id,
        |text| create_string(state, text),
    );
    fire_named_event_state(state, "UNIT_SPELLCAST_STOP", &args);
    fire_named_event_state(state, "UNIT_SPELLCAST_SUCCEEDED", &args);
    if super::globals::profession_data::get_recipe(spell_id as i32).is_some() {
        fire_named_event_state(state, "UPDATE_TRADESKILL_CAST_STOPPED", &[Val::Bool(false)]);
    }
}

#[cfg(test)]
pub(crate) fn fire_cast_complete_events(
    env: &crate::lua_api::WowLuaEnv,
    cast_id: u32,
    spell_id: u32,
) {
    publish_completed(env.rilua_mut().state_mut(), cast_id, spell_id);
}

/// A specialization that was chosen becomes active with the end of its cast.
fn complete_spec_change(state: &mut LuaState) -> LuaResult<()> {
    if !take_spec_change(&mut *borrow_state_mut(state)?) {
        return Ok(());
    }
    let player = create_string(state, "player");
    fire_named_event_state(state, "PLAYER_SPECIALIZATION_CHANGED", &[player]);
    #[cfg(feature = "retail-12-0-5")]
    fire_named_event_state(state, "ACTIVE_PLAYER_SPECIALIZATION_CHANGED", &[]);
    #[cfg(feature = "client-retail")]
    super::globals::missing_surface::traits::retail::publish_talent_switch(state);
    let role_follows_spec = cfg!(any(feature = "client-retail", feature = "client-ptr"));
    if role_follows_spec && super::globals::real::unit_roles::in_group(&*borrow_state(state)?) {
        fire_named_event_state(state, "GROUP_ROSTER_UPDATE", &[]);
        fire_named_event_state(state, "PLAYER_ROLES_ASSIGNED", &[]);
    }
    Ok(())
}

fn take_spec_change(sim: &mut SimState) -> bool {
    let Some(index) = sim.player.pending_spec_change.take() else {
        return false;
    };
    sim.player.active_spec_index = index;
    #[cfg(feature = "client-retail")]
    sim.sync_talents();
    #[cfg(all(feature = "retail-12-0-5", not(feature = "client-retail")))]
    {
        let spec_id = crate::specializations::specs_for_class(sim.player.class_index as u32)
            .nth((index - 1) as usize)
            .expect("pending specialization was validated at cast initiation")
            .id;
        sim.talents.switch_to_spec(spec_id);
    }
    true
}

#[cfg(test)]
pub(crate) fn apply_spec_change(
    _state: &std::rc::Rc<std::cell::RefCell<SimState>>,
    env: &crate::lua_api::WowLuaEnv,
) {
    complete_spec_change(env.rilua_mut().state_mut()).expect("specialization change");
}
