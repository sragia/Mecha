<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
use super::{animation_group_frame_id, current_group_total_duration};
=======
use super::{
    animation_group_frame_id, current_group_total_duration, resolve_anim_target_id,
    sampled_target_id,
};
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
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
    let mut scripts = TickScripts::default();
    let mut sim = crate::lua_api::methods::borrow_state_mut(state)?;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    // In the order of their creation, so that every run gives the same picture and the same calls.
    let mut group_ids: Vec<u64> = sim.active_animation_groups.iter().copied().collect();
    group_ids.sort_unstable();
=======
    let new_orders = advance_active_groups(&mut sim, elapsed, &mut scripts);
    drop(sim);
    resolve_new_order_targets(state, new_orders)?;
    fire_tick_scripts(state, scripts)
}

/// The frames whose group scripts run after the update.
#[derive(Default)]
struct TickScripts {
    loops: Vec<u64>,
    finished_animations: Vec<u64>,
    finished_groups: Vec<u64>,
}

/// Returns the groups that reached a new order, with their frame IDs.
fn advance_active_groups(
    sim: &mut crate::lua_api::state::SimState,
    elapsed: f64,
    scripts: &mut TickScripts,
) -> Vec<(u64, u64)> {
    let group_ids: Vec<u64> = sim.active_animation_groups.iter().copied().collect();
    let mut new_orders = Vec::new();
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    for group_id in group_ids {
        let Some(result) = advance_animation_group(
            sim,
            group_id,
            elapsed,
            &mut scripts.finished_groups,
            &mut scripts.finished_animations,
        ) else {
            continue;
        };
        new_orders.extend(result.new_order.then_some((group_id, result.frame_id)));
        apply_group_tick_outcome(sim, group_id, &result, &mut scripts.loops);
    }
    new_orders
}

fn fire_tick_scripts(
    state: &mut rilua::vm::state::LuaState,
    scripts: TickScripts,
) -> crate::Result<()> {
    fire_animation_group_scripts(state, "OnLoop", scripts.loops)?;
    fire_animation_group_scripts(state, "OnFinished", scripts.finished_animations)?;
    fire_animation_group_scripts(state, "OnFinished", scripts.finished_groups)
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

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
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
=======
/// The number of animations that playback has reached; it changes with the order.
fn started_count(group: &crate::lua_api::animation::AnimGroupState) -> usize {
    let timeline = super::vertex_color::GroupTimeline::new(group);
    timeline.started_animations().len()
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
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
    new_order: bool,
}

fn advance_animation_group(
    sim: &mut crate::lua_api::state::SimState,
    group_id: u64,
    elapsed: f64,
    finished_scripts: &mut Vec<u64>,
    finished_animation_scripts: &mut Vec<u64>,
) -> Option<AnimationGroupAdvance> {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    let group = sim.animation_groups.get_mut(&group_id)?;
=======
    let targets = active_group_targets(sim, group_id)?;
    let (group_finished, advance) =
        advance_targeted_group(sim, group_id, targets, elapsed, finished_scripts)?;
    if group_finished {
        finished_animation_scripts.extend(animation_frame_ids_for_group(sim, group_id));
    }
    Some(advance)
}

/// Returns whether the group finished, and the updates of its targets.
fn advance_targeted_group(
    sim: &mut crate::lua_api::state::SimState,
    group_id: u64,
    targets: AnimationGroupTargets,
    elapsed: f64,
    finished_scripts: &mut Vec<u64>,
) -> Option<(bool, AnimationGroupAdvance)> {
    let saved_alphas = saved_alphas_for_targets(sim, &targets.unique_alpha_target_ids);
    let group = sim.animation_groups.get_mut(&group_id)?;
    let started_before = started_count(group);
    let mut loop_count = 0u32;
    let (group_finished, alpha_updates, flipbook_updates, frame_id) = advance_group_state(
        group,
        elapsed,
        &mut loop_count,
        &targets.unique_alpha_target_ids,
        &targets.alpha_target_ids_by_animation,
        &saved_alphas,
        finished_scripts,
    );
    let advance = AnimationGroupAdvance {
        new_order: group.playing && started_count(group) != started_before,
        owner_id: targets.owner_id,
        alpha_updates,
        flipbook_updates,
        loop_count,
        frame_id,
    };
    Some((group_finished, advance))
}

fn active_group_targets(
    sim: &crate::lua_api::state::SimState,
    group_id: u64,
) -> Option<AnimationGroupTargets> {
    let group = sim.animation_groups.get(&group_id)?;
    // Most registered animation groups are idle; avoid any expensive
    // target-resolution work unless the group is actively ticking.
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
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

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
=======
fn resolve_group_alpha_targets(
    sim: &crate::lua_api::state::SimState,
    group: &crate::lua_api::animation::AnimGroupState,
) -> Vec<Option<u64>> {
    group
        .animations
        .iter()
        .map(|animation| {
            if !matches!(
                animation.anim_type,
                crate::lua_api::animation::AnimationType::Alpha
            ) {
                return None;
            }
            sampled_target_id(sim, group.owner_frame_id, animation)
        })
        .collect()
}

fn unique_alpha_targets(alpha_targets_by_animation: &[Option<u64>]) -> Vec<u64> {
    let mut seen = std::collections::HashSet::new();
    let mut unique = Vec::new();
    for target_id in alpha_targets_by_animation.iter().flatten().copied() {
        if seen.insert(target_id) {
            unique.push(target_id);
        }
    }
    unique
}

/// Animation indices of each order and how long that order lasts, lowest order
/// first.
fn animations_by_order(
    group: &crate::lua_api::animation::AnimGroupState,
) -> Vec<(f64, Vec<usize>)> {
    let mut orders = std::collections::BTreeMap::<u32, (f64, Vec<usize>)>::new();
    for (index, animation) in group.animations.iter().enumerate() {
        let (duration, indices) = orders.entry(animation.order).or_default();
        *duration = duration.max(animation.total_time());
        indices.push(index);
    }
    orders.into_values().collect()
}

/// The orders as playback passes them and the time that it has spent on them.
fn orders_in_playback_direction(
    group: &crate::lua_api::animation::AnimGroupState,
    elapsed: f64,
) -> (Vec<(f64, Vec<usize>)>, f64) {
    let mut orders = animations_by_order(group);
    if !group.reverse {
        return (orders, elapsed);
    }
    orders.reverse();
    (orders, group.total_duration() - elapsed)
}

fn group_current_alpha_for_target(
    group: &crate::lua_api::animation::AnimGroupState,
    elapsed: f64,
    target_id: u64,
    alpha_targets_by_animation: &[Option<u64>],
) -> Option<f64> {
    // VERIFIED (clean-room 132, 136): orders that the playback has passed keep
    // the value it left them at; orders ahead of it write nothing.
    let (orders, mut remaining) = orders_in_playback_direction(group, elapsed);
    let mut current = None;
    for (order_duration, animation_indices) in orders {
        let finished = remaining > order_duration;
        let played = if finished { f64::INFINITY } else { remaining };
        let within_order = match group.reverse {
            true => (order_duration - played).max(0.0),
            false => played,
        };
        let on_target = animation_indices.into_iter().filter(|&index| {
            alpha_targets_by_animation.get(index).copied().flatten() == Some(target_id)
        });
        current = last_written_alpha(group, on_target, within_order).or(current);
        if !finished {
            break;
        }
        remaining -= order_duration;
    }
    current
}

fn last_written_alpha(
    group: &crate::lua_api::animation::AnimGroupState,
    indices: impl Iterator<Item = usize>,
    within_order: f64,
) -> Option<f64> {
    indices
        .filter_map(|index| {
            current_animation_alpha(&group.animations[index], within_order, group.reverse)
        })
        .last()
}

fn current_animation_alpha(
    animation: &crate::lua_api::animation::AnimState,
    within_order: f64,
    reverse: bool,
) -> Option<f64> {
    if !matches!(
        animation.anim_type,
        crate::lua_api::animation::AnimationType::Alpha
    ) {
        return None;
    }

    let start = animation.start_delay.max(0.0);
    let end = start + animation.duration.max(0.0);
    // VERIFIED (clean-room 157): a reverse delay can keep an order from writing.
    // INFERRED: that delay is what reverse play passes before the active interval.
    if reverse && within_order > end {
        return None;
    }
    let alpha = if within_order <= start {
        animation.from_alpha
    } else if within_order >= end || animation.duration <= 0.0 {
        animation.to_alpha
    } else {
        let progress = ((within_order - start) / animation.duration).clamp(0.0, 1.0);
        animation.from_alpha + (animation.to_alpha - animation.from_alpha) * progress
    };
    Some(alpha)
}

pub(super) fn apply_group_flipbook_state(sim: &mut crate::lua_api::state::SimState, group_id: u64) {
    let Some(group) = sim.animation_groups.get(&group_id) else {
        return;
    };
    let owner_id = group.owner_frame_id;
    let updates = collect_group_flipbook_updates(group);
    apply_group_flipbook_updates(sim, owner_id, &updates);
}

fn collect_group_flipbook_updates(
    group: &crate::lua_api::animation::AnimGroupState,
) -> Vec<FlipbookUpdate> {
    super::vertex_color::GroupTimeline::new(group)
        .started_animations()
        .into_iter()
        .filter_map(|animation| {
            let target = match super::kept_path_target(animation) {
                Some(kept) => crate::lua_api::animation::AnimationTarget::Object(kept?),
                None => animation.target.clone(),
            };
            flipbook_frame_index(animation).map(|frame_index| FlipbookUpdate {
                target,
                frame_index,
                grid: animation.flipbook,
            })
        })
        .collect()
}

>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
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
