//! Playback state is committed before dispatching reentrant OnPlay handlers.
use super::alpha::apply_group_alpha;
use super::runtime::sync_animation_elapsed;
use super::{
    apply_group_flipbook_state, apply_group_motion_state, apply_group_radial_progress,
    apply_group_texture_shift, apply_group_vertex_color_state, cache_path_targets,
    refresh_active_animation_group, refresh_target_paths, resolve_animation_group_id,
    sync_action_bar_busy_for_group,
};
use crate::lua_api::methods::{borrow_state, borrow_state_mut, frame_id_from_stack, frame_ref};
use crate::lua_api::script_helpers::{
    for_each_dispatch_script, get_scripts_for_dispatch, run_script_entry, run_script_state,
};
use crate::lua_bridge::stack_val;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

pub(crate) fn animation_group_play(state: &mut LuaState) -> LuaResult<u32> {
    let caller_id = frame_id_from_stack(state, 1)?;
    let (reverse, offset) = playback_arguments(state);
    if !is_playing(&*borrow_state(state)?, caller_id) {
        refresh_target_paths(state, caller_id)?;
    }
    let notification = start_group(state, caller_id, reverse, offset)?;
    if let Some(frame_id) = notification {
        let frame = frame_ref(state, frame_id)?;
        let handlers = get_scripts_for_dispatch(state, frame_id, "OnPlay");
        for_each_dispatch_script(state, &handlers, &[frame], |state, handler| {
            run_script_entry(state, handler, &[frame], run_script_state);
            Ok(())
        })?;
    }
    show_first_values(state, caller_id)?;
    Ok(0)
}

/// MEASURED (12.2.0.71601, `anim.life.*`): `OnPlay` still sees the region as it was.
fn show_first_values(state: &LuaState, caller_id: u64) -> LuaResult<()> {
    if !is_playing(&*borrow_state(state)?, caller_id) {
        return Ok(());
    }
    let mut sim = borrow_state_mut(state)?;
    let Some(group_id) = resolve_animation_group_id(&sim, caller_id) else {
        return Ok(());
    };
    apply_group_alpha(&mut sim, group_id);
    apply_group_flipbook_state(&mut sim, group_id);
    apply_group_vertex_color_state(&mut sim, group_id);
    apply_group_motion_state(&mut sim, group_id);
    apply_group_radial_progress(&mut sim, group_id);
    apply_group_texture_shift(&mut sim, group_id);
    Ok(())
}

/// `Restart(reverse, offset)` begins anew, whatever the group does at the time.
pub(in crate::lua_api::frame::methods::button_anchor_hierarchy) fn animation_group_restart(
    state: &mut LuaState,
) -> LuaResult<u32> {
    let caller_id = frame_id_from_stack(state, 1)?;
    let (reverse, offset) = playback_arguments(state);
    refresh_target_paths(state, caller_id)?;
    {
        let mut sim = borrow_state_mut(state)?;
        let group_id = resolve_animation_group_id(&sim, caller_id);
        if let Some(group) = group_id.and_then(|id| sim.animation_groups.get_mut(&id)) {
            group.playing = false;
            group.paused = false;
        }
    }
    start_group(state, caller_id, reverse, offset)?;
    show_first_values(state, caller_id)?;
    Ok(0)
}

fn playback_arguments(state: &LuaState) -> (Option<bool>, f64) {
    let reverse = match stack_val(state, 2) {
        Val::Nil => None,
        value => Some(!matches!(value, Val::Bool(false))),
    };
    let offset = match stack_val(state, 3) {
        Val::Num(value) => value,
        _ => 0.0,
    };
    (reverse, offset)
}

/// A `Play` on a playing group does not resolve its targets again.
fn is_playing(sim: &crate::lua_api::SimState, caller_id: u64) -> bool {
    let group_id = resolve_animation_group_id(sim, caller_id);
    group_id
        .and_then(|id| sim.animation_groups.get(&id))
        .is_some_and(|group| group.playing && !group.paused)
}

fn start_group(
    state: &LuaState,
    caller_id: u64,
    reverse: Option<bool>,
    offset: f64,
) -> LuaResult<Option<u64>> {
    let mut sim = borrow_state_mut(state)?;
    let Some(group_id) = resolve_animation_group_id(&sim, caller_id) else {
        return Ok(None);
    };
    if !is_playing(&sim, caller_id) {
        cache_path_targets(&mut sim, group_id);
    }
    let notification = sim
        .animation_groups
        .get_mut(&group_id)
        .map(|group| update_group_playback(group, reverse, offset))
        .unwrap_or(None);
    refresh_active_animation_group(&mut sim, group_id);
    sync_action_bar_busy_for_group(&mut sim, group_id);
    Ok(notification)
}

/// MEASURED (12.2.0.71601, `anim.alpha.*`): a group of a thousand seconds that is played or repeated
/// from 100, 250 or 900 seconds starts at exactly 60. INFERRED for `Restart` and the other clients.
const LATEST_START: f64 = 60.0;

fn update_group_playback(
    group: &mut crate::lua_api::animation::AnimGroupState,
    requested_reverse: Option<bool>,
    offset: f64,
) -> Option<u64> {
    let started = !group.playing;
    let resuming = group.paused;
    let reverse = requested_reverse.unwrap_or(resuming && group.reverse);
    if started && !resuming {
        // INFERRED (R88g7): offset is elapsed timeline time; reverse mirrors it.
        group.elapsed = animation_group_start_elapsed(group, offset.min(LATEST_START), reverse);
        // VERIFIED (clean-room 136): reverse play starts with every animation at
        // progress 1.
        sync_animation_elapsed(group);
    }
    group.playing = true;
    group.paused = false;
    group.done = false;
    group.pending_finish = false;
    group.reverse = reverse;
    if started { group.frame_id } else { None }
}

fn animation_group_start_elapsed(
    group: &crate::lua_api::animation::AnimGroupState,
    offset: f64,
    reverse: bool,
) -> f64 {
    let duration = group.total_duration().max(0.0);
    if duration == 0.0 {
        return 0.0;
    }
    let elapsed = match group.looping {
        crate::lua_api::animation::LoopType::None => offset.clamp(0.0, duration),
        _ => offset.rem_euclid(duration),
    };
    if reverse { duration - elapsed } else { elapsed }
}
