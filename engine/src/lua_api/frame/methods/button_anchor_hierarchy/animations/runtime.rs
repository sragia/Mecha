use super::{animation_group_frame_id, current_group_total_duration};
use crate::lua_api::animation::LoopType;

fn finish_group_now(group: &mut crate::lua_api::animation::AnimGroupState, total_duration: f64) {
    group.elapsed = total_duration.max(0.0);
    group.playing = false;
    group.paused = false;
    group.done = true;
    group.pending_finish = false;
    sync_animation_elapsed(group);
}

pub(crate) fn advance_animation_groups(
    env: &crate::lua_api::env::WowLuaEnv,
    elapsed: f64,
) -> crate::Result<()> {
    use rilua::LuaApiMut;
    advance_animation_groups_state(env.rilua_mut().state_mut(), elapsed)
}

pub(crate) fn advance_animation_groups_state(
    state: &mut rilua::vm::state::LuaState,
    elapsed: f64,
) -> crate::Result<()> {
    // In the order of their creation, so that every run gives the same picture and the same calls.
    let mut group_ids: Vec<u64> = {
        let sim = crate::lua_api::methods::borrow_state(state)?;
        sim.active_animation_groups.iter().copied().collect()
    };
    group_ids.sort_unstable();
    for group_id in group_ids {
        advance_group(state, group_id, elapsed)?;
    }
    Ok(())
}

/// How far a group got in one go.
struct Step {
    frame_id: u64,
    new_order: bool,
    /// The seconds that are left when the group came to its end.
    left: Option<f64>,
}

/// Move one group on, through all its loops.
///
/// MEASURED (12.2.0.71601, `anim.life.*`): at the end, and at the end of every loop, `OnFinished` of
/// the animations runs first and still sees the last values and a playing group. Then `OnLoop` runs
/// with the same values, or the group ends and `OnFinished` of the group sees the region as it was.
fn advance_group(
    state: &mut rilua::vm::state::LuaState,
    group_id: u64,
    elapsed: f64,
) -> crate::Result<()> {
    let speed = {
        let sim = crate::lua_api::methods::borrow_state(state)?;
        let group = sim.animation_groups.get(&group_id);
        group.map_or(0.0, |group| group.speed_multiplier.max(0.0))
    };
    let mut seconds = elapsed * speed;
    loop {
        let step = {
            let mut sim = crate::lua_api::methods::borrow_state_mut(state)?;
            step_group(&mut sim, group_id, seconds)
        };
        let Some(step) = step else {
            return Ok(());
        };
        if step.new_order {
            resolve_new_order_targets(state, vec![(group_id, step.frame_id)])?;
        }
        let Some(left) = step.left else {
            return Ok(());
        };
        let animations = {
            let sim = crate::lua_api::methods::borrow_state(state)?;
            animation_frame_ids_for_group(&sim, group_id)
        };
        fire_animation_group_scripts(state, "OnFinished", animations)?;
        let loops = {
            let mut sim = crate::lua_api::methods::borrow_state_mut(state)?;
            leave_end(&mut sim, group_id)
        };
        match loops {
            None => return Ok(()),
            Some(true) => fire_animation_group_scripts(state, "OnLoop", vec![step.frame_id])?,
            Some(false) => {
                return fire_animation_group_scripts(state, "OnFinished", vec![step.frame_id]);
            }
        }
        seconds = left;
    }
}

/// Move a group on to its end at most, and show its values.
fn step_group(
    sim: &mut crate::lua_api::state::SimState,
    group_id: u64,
    seconds: f64,
) -> Option<Step> {
    let group = sim.animation_groups.get_mut(&group_id)?;
    if !group.playing || group.paused {
        return None;
    }
    let started_before = started_count(group);
    let total = current_group_total_duration(group);
    let (position, end) = if group.reverse {
        (total - group.elapsed, 0.0)
    } else {
        (group.elapsed, total)
    };
    let left = position + seconds - total;
    let ends = total <= 0.0 || left >= 0.0;
    group.elapsed = match (ends, group.reverse) {
        (true, _) => end,
        (false, true) => group.elapsed - seconds,
        (false, false) => group.elapsed + seconds,
    };
    sync_animation_elapsed(group);
    let step = Step {
        frame_id: animation_group_frame_id(group),
        new_order: started_count(group) != started_before,
        left: ends.then_some(left.max(0.0)),
    };
    show_group_values(sim, group_id);
    Some(step)
}

/// Finish a group at its end, or begin its next loop: whether it goes on. `None` when a script
/// stopped, paused or restarted it.
fn leave_end(sim: &mut crate::lua_api::state::SimState, group_id: u64) -> Option<bool> {
    let group = sim.animation_groups.get_mut(&group_id)?;
    let total = current_group_total_duration(group);
    let end = if group.reverse { 0.0 } else { total };
    if !group.playing || group.paused || group.elapsed != end {
        return None;
    }
    if group.pending_finish || group.looping == LoopType::None || total <= 0.0 {
        finish_group_now(group, end);
        show_group_values(sim, group_id);
        return Some(false);
    }
    match group.looping {
        LoopType::Bounce => group.reverse = !group.reverse,
        _ => group.elapsed = total - end,
    }
    sync_animation_elapsed(group);
    Some(true)
}

/// A new order reads the key paths again. Its first sample still has the
/// regions of the earlier resolve.
fn resolve_new_order_targets(
    state: &mut rilua::vm::state::LuaState,
    groups: Vec<(u64, u64)>,
) -> crate::Result<()> {
    for (group_id, frame_id) in groups {
        super::refresh_target_paths(state, frame_id)?;
        let mut sim = crate::lua_api::methods::borrow_state_mut(state)?;
        super::cache_path_targets(&mut sim, group_id);
    }
    Ok(())
}

/// Seconds until the running animations that end within `limit` have ended.
pub(crate) fn animation_time_left(sim: &crate::lua_api::state::SimState, limit: f64) -> f64 {
    let running = sim
        .active_animation_groups
        .iter()
        .filter_map(|group_id| sim.animation_groups.get(group_id))
        .filter(|group| group.playing && !group.paused && group.speed_multiplier > 0.0)
        .filter(|group| group.pending_finish || group.looping == LoopType::None);
    let seconds_left = running.map(|group| {
        let left = if group.reverse {
            group.elapsed
        } else {
            current_group_total_duration(group) - group.elapsed
        };
        left / group.speed_multiplier
    });
    seconds_left
        .filter(|&left| left <= limit)
        .fold(0.0, f64::max)
}

/// The number of animations that playback has reached; it changes with the order.
fn started_count(group: &crate::lua_api::animation::AnimGroupState) -> usize {
    let timeline = super::vertex_color::GroupTimeline::new(group);
    timeline.started_animations().len()
}

fn show_group_values(sim: &mut crate::lua_api::state::SimState, group_id: u64) {
    super::alpha::apply_group_alpha(sim, group_id);
    super::apply_group_flipbook_state(sim, group_id);
    super::vertex_color::write_group_vertex_color_sample(sim, group_id);
    super::apply_group_motion_state(sim, group_id);
    super::apply_group_radial_progress(sim, group_id);
    super::apply_group_texture_shift(sim, group_id);
    sync_action_bar_busy_for_group(sim, group_id);
    super::refresh_active_animation_group(sim, group_id);
}

pub(crate) fn stop_animation_groups_for_hidden_subtree(
    sim: &mut crate::lua_api::state::SimState,
    root_id: u64,
) {
    let group_ids: Vec<u64> = sim
        .active_animation_groups
        .iter()
        .filter_map(|&group_id| {
            let group = sim.animation_groups.get(&group_id)?;
            let owner_is_hidden = frame_is_in_subtree(&sim.widgets, group.owner_frame_id, root_id);
            (animation_group_needs_stop(group) && owner_is_hidden).then_some(group_id)
        })
        .collect();

    for group_id in group_ids {
        if let Some(group) = sim.animation_groups.get_mut(&group_id) {
            stop_group(group);
        }
        super::release_group_alpha(sim, group_id);
        super::apply_group_motion_state(sim, group_id);
        super::apply_group_radial_progress(sim, group_id);
        super::apply_group_texture_shift(sim, group_id);
        sync_action_bar_busy_for_group(sim, group_id);
        super::refresh_active_animation_group(sim, group_id);
    }
}

fn animation_group_needs_stop(group: &crate::lua_api::animation::AnimGroupState) -> bool {
    group.playing || group.paused || group.pending_finish
}

fn frame_is_in_subtree(
    widgets: &crate::widget::WidgetRegistry,
    frame_id: u64,
    root_id: u64,
) -> bool {
    let mut current_id = Some(frame_id);
    while let Some(frame_id) = current_id {
        if frame_id == root_id {
            return true;
        }
        current_id = widgets.get(frame_id).and_then(|frame| frame.parent_id);
    }
    false
}

pub(super) fn stop_group(group: &mut crate::lua_api::animation::AnimGroupState) {
    group.playing = false;
    group.paused = false;
    group.done = true;
    group.pending_finish = false;
    group.elapsed = 0.0;
    for animation in &mut group.animations {
        animation.elapsed = 0.0;
    }
}

fn animation_frame_ids_for_group(sim: &crate::lua_api::state::SimState, group_id: u64) -> Vec<u64> {
    let mut frame_ids: Vec<(usize, u64)> = sim
        .anim_frame_to_anim
        .iter()
        .filter_map(|(&frame_id, &(mapped_group_id, animation_index))| {
            (mapped_group_id == group_id).then_some((animation_index, frame_id))
        })
        .collect();
    frame_ids.sort_unstable_by_key(|(animation_index, _)| *animation_index);
    frame_ids
        .into_iter()
        .map(|(_, frame_id)| frame_id)
        .collect()
}

fn fire_animation_group_scripts(
    state: &mut rilua::vm::state::LuaState,
    handler_name: &str,
    frame_ids: Vec<u64>,
) -> crate::Result<()> {
    for frame_id in frame_ids {
        crate::lua_api::env_events::fire_script_handler_state(
            state,
            frame_id,
            handler_name,
            Vec::new(),
        )?;
    }
    Ok(())
}

pub(super) fn sync_action_bar_busy_for_group(
    sim: &mut crate::lua_api::state::SimState,
    group_id: u64,
) {
    let Some(group) = sim.animation_groups.get(&group_id) else {
        return;
    };
    if is_override_action_bar_slideout(sim, group) {
        sim.action_bar_state.busy = group.playing;
    }
}

fn is_override_action_bar_slideout(
    sim: &crate::lua_api::state::SimState,
    group: &crate::lua_api::animation::AnimGroupState,
) -> bool {
    let owner_is_override_bar = sim
        .widgets
        .get(group.owner_frame_id)
        .and_then(|owner| owner.name.as_deref())
        == Some("OverrideActionBar");
    if !owner_is_override_bar {
        return false;
    }

    let Some(group_frame_id) = group.frame_id else {
        return false;
    };
    let owner_child_key_matches = sim
        .widgets
        .get(group.owner_frame_id)
        .and_then(|owner| owner.children_keys.get("slideOut"))
        .copied()
        == Some(group_frame_id);
    let group_parent_key_matches = sim
        .widgets
        .get(group_frame_id)
        .and_then(|frame| frame.parent_key.as_deref())
        == Some("slideOut");
    owner_child_key_matches || group_parent_key_matches
}

/// VERIFIED (clean-room 136): every order takes its timer from the group time,
/// so a new `REPEAT` cycle sets all of them back.
pub(super) fn sync_animation_elapsed(group: &mut crate::lua_api::animation::AnimGroupState) {
    let order_starts = group.order_starts();
    for animation in &mut group.animations {
        let start = order_starts[&animation.order] + animation.start_delay.max(0.0);
        animation.elapsed = (group.elapsed - start).clamp(0.0, animation.duration.max(0.0));
    }
}
