//! Cast completion, healing, and spec change logic.

use super::SimState;
use super::game_data::CastingState;
use super::globals::combat_verbs::{self, recovery::CooldownNotice};
use super::methods::{borrow_state, borrow_state_mut, create_string};
use super::script_helpers::{fire_named_event_state, root_dispatch_values};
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

/// Ends a cast whose time is over, gives charges back, and starts a cast that waited for its
/// cooldown. Runs in every frame, so that this also happens without a window.
pub(crate) fn tick(state: &mut LuaState) -> LuaResult<()> {
    // Taken with its recipient before a callback can start the next one.
    let completed = take_completed_cast(&mut *borrow_state_mut(state)?);
    match completed {
        Some(cast) => complete(state, &cast)?,
        None => update_cooldowns(state, None)?,
    }
    combat_verbs::run_queued_cast(state)
}

fn complete(state: &mut LuaState, cast: &CastingState) -> LuaResult<()> {
    publish_completed(state, cast.cast_id, cast.spell_id);
    // Some channeled spells have a cast time too (Mind Control).
    combat_verbs::start_spell_channel(state, cast)?;
    update_cooldowns(state, Some(cast))?;
    // Ghost Wolf has a cast time.
    super::globals::real::shapeshift::cast_form_spell(state, cast.spell_id)?;
    // The action button of the spell is no longer the current one.
    #[cfg(feature = "retail-12-2-0")]
    fire_named_event_state(state, "ACTIONBAR_UPDATE_STATE", &[]);
    let recipient = cast.target.as_ref().map(|target| target.guid.as_str());
    combat_verbs::dispatch_spell_effect(state, cast.spell_id, recipient)?;
    crate::c_api::mount_summon::finish_mount_spell(state, cast.spell_id)?;
    complete_spec_change(state)
}

/// Give back the charges whose recovery ended, start the cooldowns of the completed cast, and send
/// one notice for both.
///
/// INFERRED: the cooldown of a spell with a cast time starts when the cast is complete (clean room
/// answer 147, item 6).
fn update_cooldowns(state: &mut LuaState, completed: Option<&CastingState>) -> LuaResult<()> {
    let mut notice = CooldownNotice::default();
    {
        let mut sim = borrow_state_mut(state)?;
        notice.recover_charges(&mut sim);
        if let Some(cast) = completed {
            notice.finish_cast(&mut sim, cast.spell_id, cast.item.as_ref());
        }
    }
    notice.publish(state);
    Ok(())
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

/// The end events of a completed cast. The Classic order is INFERRED from Mists (clean room
/// request 106, item 6). The order of Retail, PTR and Forever is not traced.
const COMPLETION_EVENTS: [&str; 2] = if crate::client_profile::ACTIVE.shares_retail_12_api() {
    ["UNIT_SPELLCAST_STOP", "UNIT_SPELLCAST_SUCCEEDED"]
} else {
    ["UNIT_SPELLCAST_SUCCEEDED", "UNIT_SPELLCAST_STOP"]
};

fn publish_completed(state: &mut LuaState, cast_id: u32, spell_id: u32) {
    let args = super::spellcast_events::build_player_cast_event_args(
        "UNIT_SPELLCAST_STOP",
        cast_id,
        spell_id,
        |text| create_string(state, text),
    );
    // A listener can collect garbage: the Lua stack keeps the strings for the second event.
    let saved_top = root_dispatch_values(state, &[], &args);
    for event in COMPLETION_EVENTS {
        fire_named_event_state(state, event, &args);
    }
    state.top = saved_top;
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
    let pending = borrow_state_mut(state)?.player.pending_spec_change.take();
    let Some(index) = pending else {
        return Ok(());
    };
    #[cfg(all(feature = "retail-12-0-5", not(feature = "client-retail")))]
    switch_spec_talents(&mut *borrow_state_mut(state)?, index);
    super::globals::admin::change_specialization(state, index)?;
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

#[cfg(all(feature = "retail-12-0-5", not(feature = "client-retail")))]
fn switch_spec_talents(sim: &mut SimState, index: i32) {
    let spec_id = crate::specializations::specs_for_class(sim.player.class_index as u32)
        .nth((index - 1) as usize)
        .expect("pending specialization was validated at cast initiation")
        .id;
    sim.talents.switch_to_spec(spec_id);
}

#[cfg(test)]
pub(crate) fn apply_spec_change(
    _state: &std::rc::Rc<std::cell::RefCell<SimState>>,
    env: &crate::lua_api::WowLuaEnv,
) {
    complete_spec_change(env.rilua_mut().state_mut()).expect("specialization change");
}
