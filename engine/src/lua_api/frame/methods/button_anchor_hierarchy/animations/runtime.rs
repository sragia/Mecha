use super::{animation_group_frame_id, current_group_total_duration};
use crate::lua_api::animation::LoopType;

fn finish_group_now(
    group: &mut crate::lua_api::animation::AnimGroupState,
    total_duration: f64,
) -> u64 {
    group.elapsed = total_duration.max(0.0);
    group.playing = false;
    group.paused = false;
    group.done = true;
    group.pending_finish = false;
    sync_animation_elapsed(group);
    animation_group_frame_id(group)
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
    let mut finished_scripts = Vec::new();
    let mut finished_animation_scripts = Vec::new();
    let mut loop_scripts = Vec::new();
    let mut sim = crate::lua_api::methods::borrow_state_mut(state)?;
    // In the order of their creation, so that every run gives the same picture and the same calls.
    let mut group_ids: Vec<u64> = sim.active_animation_groups.iter().copied().collect();
    group_ids.sort_unstable();
    for group_id in group_ids {
        let Some(result) = advance_animation_group(
            &mut sim,
            group_id,
            elapsed,
            &mut finished_scripts,
            &mut finished_animation_scripts,
        ) else {
            continue;
        };
        apply_group_tick_outcome(&mut sim, group_id, &result, &mut loop_scripts);
    }
    drop(sim);

    fire_animation_group_scripts(state, "OnLoop", loop_scripts)?;
    fire_animation_group_scripts(state, "OnFinished", finished_animation_scripts)?;
    fire_animation_group_scripts(state, "OnFinished", finished_scripts)?;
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

fn apply_group_tick_outcome(
    sim: &mut crate::lua_api::state::SimState,
    group_id: u64,
    result: &AnimationGroupAdvance,
    loop_scripts: &mut Vec<u64>,
) {
    super::alpha::apply_group_alpha(sim, group_id);
    super::apply_group_flipbook_state(sim, group_id);
    super::vertex_color::write_group_vertex_color_sample(sim, group_id);
    super::apply_group_motion_state(sim, group_id);
    super::apply_group_radial_progress(sim, group_id);
    super::apply_group_texture_shift(sim, group_id);
    sync_action_bar_busy_for_group(sim, group_id);
    super::refresh_active_animation_group(sim, group_id);
    loop_scripts.extend(std::iter::repeat_n(
        result.frame_id,
        result.loop_count as usize,
    ));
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

struct AnimationGroupAdvance {
    loop_count: u32,
    frame_id: u64,
}

fn advance_animation_group(
    sim: &mut crate::lua_api::state::SimState,
    group_id: u64,
    elapsed: f64,
    finished_scripts: &mut Vec<u64>,
    finished_animation_scripts: &mut Vec<u64>,
) -> Option<AnimationGroupAdvance> {
    let group = sim.animation_groups.get_mut(&group_id)?;
    if !group.playing || group.paused {
        return None;
    }
    let mut loop_count = 0;
    let total_duration = current_group_total_duration(group);
    advance_group_elapsed(
        group,
        elapsed,
        total_duration,
        &mut loop_count,
        finished_scripts,
    );
    sync_animation_elapsed(group);
    let finished = group.done && !group.playing;
    let frame_id = animation_group_frame_id(group);
    if finished {
        finished_animation_scripts.extend(animation_frame_ids_for_group(sim, group_id));
    }
    Some(AnimationGroupAdvance {
        loop_count,
        frame_id,
    })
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

fn advance_group_elapsed(
    group: &mut crate::lua_api::animation::AnimGroupState,
    elapsed: f64,
    total_duration: f64,
    loop_count: &mut u32,
    finished_scripts: &mut Vec<u64>,
) {
    let advance = elapsed * group.speed_multiplier.max(0.0);
    group.elapsed += if group.reverse { -advance } else { advance };

    if total_duration <= 0.0 {
        finished_scripts.push(finish_group_now(group, total_duration));
        return;
    }

    match (group.pending_finish, group.looping) {
        (true, _) | (false, LoopType::None) => {
            finish_group_at_boundary(group, total_duration, finished_scripts)
        }
        (false, LoopType::Repeat) => {
            wrap_repeating_group_elapsed(group, total_duration, loop_count)
        }
        (false, LoopType::Bounce) => {
            bounce_group_elapsed_at_boundaries(group, total_duration, loop_count)
        }
    }
}

fn finish_group_at_boundary(
    group: &mut crate::lua_api::animation::AnimGroupState,
    total_duration: f64,
    finished_scripts: &mut Vec<u64>,
) {
    let finish_elapsed = if group.reverse && group.elapsed <= 0.0 {
        Some(0.0)
    } else if !group.reverse && group.elapsed >= total_duration {
        Some(total_duration)
    } else {
        None
    };

    if let Some(elapsed) = finish_elapsed {
        finished_scripts.push(finish_group_now(group, elapsed));
    }
}

fn wrap_repeating_group_elapsed(
    group: &mut crate::lua_api::animation::AnimGroupState,
    total_duration: f64,
    loop_count: &mut u32,
) {
    if group.reverse {
        wrap_reverse_repeating_group(group, total_duration, loop_count);
    } else {
        wrap_forward_repeating_group(group, total_duration, loop_count);
    }
}

fn wrap_reverse_repeating_group(
    group: &mut crate::lua_api::animation::AnimGroupState,
    total_duration: f64,
    loop_count: &mut u32,
) {
    while group.elapsed < 0.0 {
        group.elapsed += total_duration;
        *loop_count += 1;
    }
}

fn wrap_forward_repeating_group(
    group: &mut crate::lua_api::animation::AnimGroupState,
    total_duration: f64,
    loop_count: &mut u32,
) {
    while group.elapsed >= total_duration {
        group.elapsed -= total_duration;
        *loop_count += 1;
    }
}

fn bounce_group_elapsed_at_boundaries(
    group: &mut crate::lua_api::animation::AnimGroupState,
    total_duration: f64,
    loop_count: &mut u32,
) {
    while reached_bounce_boundary(group, total_duration) {
        reflect_bouncing_group_elapsed(group, total_duration);
        group.reverse = !group.reverse;
        *loop_count += 1;
    }
}

fn reached_bounce_boundary(
    group: &crate::lua_api::animation::AnimGroupState,
    total_duration: f64,
) -> bool {
    if group.reverse {
        group.elapsed <= 0.0
    } else {
        group.elapsed >= total_duration
    }
}

fn reflect_bouncing_group_elapsed(
    group: &mut crate::lua_api::animation::AnimGroupState,
    total_duration: f64,
) {
    group.elapsed = if group.reverse {
        -group.elapsed
    } else {
        2.0 * total_duration - group.elapsed
    };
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
