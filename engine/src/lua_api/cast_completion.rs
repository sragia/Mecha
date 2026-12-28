//! Cast completion, healing, and spec change logic.

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
use super::SimState;
use super::game_data::CastingState;
use super::globals::combat_verbs::{self, recovery::CooldownNotice};
use super::methods::{borrow_state, borrow_state_mut, create_string};
use super::script_helpers::fire_named_event_state;
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};
=======
use crate::lua_api::game_data::CastingState;
use crate::lua_api::globals::combat_verbs::recovery::CooldownNotice;
use crate::lua_api::script_helpers::root_dispatch_values;
use rilua::{LuaApiMut, Val};
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151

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

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// Ends a cast whose time is over, gives charges back, and starts a cast that waited for its
/// cooldown. Runs in every frame, so that this also happens without a window.
pub(crate) fn tick(state: &mut LuaState) -> LuaResult<()> {
    // Taken with its recipient before a callback can start the next one.
    let completed = take_completed_cast(&mut *borrow_state_mut(state)?);
    match completed {
        Some(cast) => complete(state, &cast)?,
        None => update_cooldowns(state, None)?,
=======
/// Take the completed cast and its resolved recipient before dispatching callbacks.
fn take_completed_cast(
    state: &std::rc::Rc<std::cell::RefCell<crate::lua_api::SimState>>,
) -> Option<CastingState> {
    let mut s = state.borrow_mut();
    let c = s.casting.as_ref()?;
    let now = s.clock_elapsed().as_secs_f64();
    if now < c.end_time() {
        return None;
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    }
    combat_verbs::run_queued_cast(state)
}

fn complete(state: &mut LuaState, cast: &CastingState) -> LuaResult<()> {
    publish_completed(state, cast.cast_id, cast.spell_id);
    // Some channeled spells have a cast time too (Mind Control).
    combat_verbs::start_spell_channel(state, cast)?;
    update_cooldowns(state, Some(cast.spell_id))?;
    // The action button of the spell is no longer the current one.
    #[cfg(feature = "retail-12-2-0")]
    fire_named_event_state(state, "ACTIONBAR_UPDATE_STATE", &[]);
    let recipient = cast.target.as_ref().map(|target| target.guid.as_str());
    combat_verbs::dispatch_spell_effect(state, cast.spell_id, recipient)?;
    complete_spec_change(state)
}

/// Give back the charges whose recovery ended, start the cooldowns of the completed cast, and send
/// one notice for both.
///
/// INFERRED: the cooldown of a spell with a cast time starts when the cast is complete (clean room
/// answer 147, item 6).
fn update_cooldowns(state: &mut LuaState, completed_spell: Option<u32>) -> LuaResult<()> {
    let mut notice = CooldownNotice::default();
    {
        let mut sim = borrow_state_mut(state)?;
        notice.recover_charges(&mut sim);
        if let Some(spell_id) = completed_spell {
            notice.start_spell_cooldowns(&mut sim, spell_id);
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
    for event in COMPLETION_EVENTS {
        fire_named_event_state(state, event, &args);
    }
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
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    publish_completed(env.rilua_mut().state_mut(), cast_id, spell_id);
}

/// A specialization that was chosen becomes active with the end of its cast.
fn complete_spec_change(state: &mut LuaState) -> LuaResult<()> {
    if !take_spec_change(&mut *borrow_state_mut(state)?) {
        return Ok(());
=======
    let args = crate::lua_api::spellcast_events::build_player_cast_event_args(
        "UNIT_SPELLCAST_STOP",
        cast_id,
        spell_id,
        |text| env.lua_string(text),
    );
    // A listener can collect garbage: the Lua stack keeps the strings for the second event.
    let saved_top = root_dispatch_values(env.rilua_mut().state_mut(), &[], &args);
    for event in COMPLETION_EVENTS {
        let _ = env.fire_event_with_args(event, &args);
    }
    env.rilua_mut().state_mut().top = saved_top;
    if crate::lua_api::globals::profession_data::get_recipe(spell_id as i32).is_some() {
        let _ = env.fire_event_with_args("UPDATE_TRADESKILL_CAST_STOPPED", &[Val::Bool(false)]);
    }
}

/// Apply spell effects (damage or healing) based on spell target type.
fn apply_spell_effect(
    state: &std::rc::Rc<std::cell::RefCell<crate::lua_api::SimState>>,
    env: &crate::lua_api::WowLuaEnv,
    spell_id: u32,
    recipient: Option<&str>,
) {
    match crate::lua_api::game_data::apply_spell_to_state(state, spell_id, recipient) {
        Some(crate::lua_api::game_data::SpellEffectResult::UnitHealthChanged(unit_id)) => {
            let _ = env.fire_event_with_args("UNIT_HEALTH", &[env.lua_string(&unit_id)]);
        }
        #[cfg(not(modern_retail_api))]
        Some(crate::lua_api::game_data::SpellEffectResult::TrackingChanged) => {
            let _ = env.fire_event(crate::c_api::classic_tracking::UPDATE_EVENT);
        }
        None => {}
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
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

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
fn take_spec_change(sim: &mut SimState) -> bool {
    let Some(index) = sim.player.pending_spec_change.take() else {
        return false;
    };
    sim.player.active_spec_index = index;
    #[cfg(feature = "client-retail")]
    sim.sync_talents();
    #[cfg(all(feature = "retail-12-0-5", not(feature = "client-retail")))]
=======
/// If a spec change was pending, apply it and fire PLAYER_SPECIALIZATION_CHANGED.
pub(crate) fn apply_spec_change(
    state: &std::rc::Rc<std::cell::RefCell<crate::lua_api::SimState>>,
    env: &crate::lua_api::WowLuaEnv,
) {
    let pending = state.borrow_mut().player.pending_spec_change.take();
    let Some(index) = pending else {
        return;
    };
    #[cfg(feature = "retail-12-0-5")]
    switch_spec_talents(&mut state.borrow_mut(), index);
    let changed =
        crate::lua_api::globals::admin::change_specialization(env.rilua_mut().state_mut(), index);
    if let Err(error) = changed {
        tracing::error!(%error, "failed to publish the spells of the specialization");
    }
    let _ = env.fire_event_with_args("PLAYER_SPECIALIZATION_CHANGED", &[env.lua_string("player")]);
    #[cfg(feature = "retail-12-0-5")]
    if let Err(error) = env.fire_event("ACTIVE_PLAYER_SPECIALIZATION_CHANGED") {
        eprintln!("Failed to publish completed specialization refresh: {error}");
    }
}

#[cfg(feature = "retail-12-0-5")]
fn switch_spec_talents(sim: &mut crate::lua_api::SimState, index: i32) {
    let spec_id = crate::specializations::specs_for_class(sim.player.class_index as u32)
        .nth((index - 1) as usize)
        .expect("pending specialization was validated at cast initiation")
        .id;
    sim.talents.switch_to_spec(spec_id);
}

/// Some channeled spells have a cast time too (Mind Control).
fn start_channel_after_cast(env: &crate::lua_api::WowLuaEnv, spell_id: u32) {
    let mut lua = env.rilua_mut();
    let state = lua.state_mut();
    if let Err(error) = crate::lua_api::globals::combat_verbs::start_spell_channel(state, spell_id)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    {
        let spec_id = crate::specializations::specs_for_class(sim.player.class_index as u32)
            .nth((index - 1) as usize)
            .expect("pending specialization was validated at cast initiation")
            .id;
        sim.talents.switch_to_spec(spec_id);
    }
    true
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
#[cfg(test)]
pub(crate) fn apply_spec_change(
    _state: &std::rc::Rc<std::cell::RefCell<SimState>>,
    env: &crate::lua_api::WowLuaEnv,
) {
    complete_spec_change(env.rilua_mut().state_mut()).expect("specialization change");
=======
/// Ghost Wolf has a cast time.
fn change_form_after_cast(env: &crate::lua_api::WowLuaEnv, spell_id: u32) {
    use crate::lua_api::globals::real::shapeshift::cast_form_spell;
    if let Err(error) = cast_form_spell(env.rilua_mut().state_mut(), spell_id) {
        tracing::error!(%error, spell_id, "failed to change the form after the cast");
    }
}

fn mount_after_cast(env: &crate::lua_api::WowLuaEnv, spell_id: u32) {
    let mut lua = env.rilua_mut();
    if let Err(error) = crate::c_api::mount_summon::finish_mount_spell(lua.state_mut(), spell_id) {
        tracing::error!(%error, spell_id, "failed to mount after the cast");
    }
}

/// Give back the charges whose recovery ended, start the cooldowns of the completed cast, and send
/// one notice for both.
///
/// INFERRED: the cooldown of a spell with a cast time starts when the cast is complete (clean room
/// answer 147, item 6).
fn update_cooldowns(env: &crate::lua_api::WowLuaEnv, completed: Option<&CastingState>) {
    let mut notice = CooldownNotice::default();
    {
        let mut sim = env.state().borrow_mut();
        notice.recover_charges(&mut sim);
        if let Some(cast) = completed {
            notice.finish_cast(&mut sim, cast.spell_id, cast.item.as_ref());
        }
    }
    notice.publish(env.rilua_mut().state_mut());
}

/// Advance the modeled cast lifecycle. GUI and headless callers share this
/// producer; callers may tick before the deadline without completing a cast.
pub fn tick_casting(env: &crate::lua_api::WowLuaEnv) {
    if let Some(cast) = take_completed_cast(env.state()) {
        fire_cast_complete_events(env, cast.cast_id, cast.spell_id);
        start_channel_after_cast(env, cast.spell_id);
        update_cooldowns(env, Some(&cast));
        change_form_after_cast(env, cast.spell_id);
        let recipient = cast.target.as_ref().map(|target| target.guid.as_str());
        apply_spell_effect(env.state(), env, cast.spell_id, recipient);
        mount_after_cast(env, cast.spell_id);
        apply_spec_change(env.state(), env);
    } else {
        update_cooldowns(env, None);
    }
    start_queued_cast(env);
}

fn start_queued_cast(env: &crate::lua_api::WowLuaEnv) {
    let mut lua = env.rilua_mut();
    let result = crate::lua_api::globals::combat_verbs::run_queued_cast(lua.state_mut());
    if let Err(error) = result {
        tracing::error!(%error, "failed to start the queued cast");
    }
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}
