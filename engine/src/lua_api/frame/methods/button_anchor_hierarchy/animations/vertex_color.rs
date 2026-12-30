//! RGBA endpoint snapshots and texture application. Lifecycle and smoothing
//! policies are modeled inferences; native parity beyond the literal example is unknown.
use super::fields::with_animation_state_mut;
use super::{resolve_anim_target_id, sampled_target_id};
use crate::lua_api::animation::{AnimGroupState, AnimState, AnimationType};
use crate::lua_api::frame::methods::widgets::texture::store_texture_vertex_color_bytes;
use crate::lua_api::globals::font_strings_collection::colors::make_rilua_color_table;
use crate::lua_api::methods::{borrow_state, frame_id_from_stack, table_get};
use crate::lua_bridge::stack_val;
use crate::widget::{WidgetType, texture_alpha_byte};
use rilua::vm::closure::RustFn;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};
use std::cmp::Ordering;
use std::collections::BTreeMap;

pub(super) const VERTEX_COLOR_METHODS: &[(&str, RustFn)] = &[
    ("SetStartColor", set_start_color),
    ("SetEndColor", set_end_color),
    ("GetStartColor", get_start_color),
    ("GetEndColor", get_end_color),
];

fn set_start_color(state: &mut LuaState) -> LuaResult<u32> {
    let color = read_rgba_argument(state)?;
    with_animation_state_mut(state, |animation| animation.start_color = color)?;
    Ok(0)
}

fn set_end_color(state: &mut LuaState) -> LuaResult<u32> {
    let color = read_rgba_argument(state)?;
    with_animation_state_mut(state, |animation| animation.end_color = color)?;
    Ok(0)
}

fn read_rgba_argument(state: &mut LuaState) -> LuaResult<[f64; 4]> {
    let input = stack_val(state, 2);
    if !matches!(input, Val::Table(_)) {
        return Err(rilua::runtime_error(
            "colorRGBA must be a table with numeric RGBA channels",
        ));
    }
    let mut color = [0.0; 4];
    for (index, channel) in ["r", "g", "b", "a"].iter().enumerate() {
        let Val::Num(value) = table_get(state, input, channel) else {
            return Err(rilua::runtime_error(format!(
                "colorRGBA.{channel} must be numeric"
            )));
        };
        color[index] = value;
    }
    Ok(color)
}

fn get_start_color(state: &mut LuaState) -> LuaResult<u32> {
    push_endpoint_color(state, |animation| animation.start_color)
}

fn get_end_color(state: &mut LuaState) -> LuaResult<u32> {
    push_endpoint_color(state, |animation| animation.end_color)
}

fn push_endpoint_color(
    state: &mut LuaState,
    select: impl FnOnce(&AnimState) -> [f64; 4],
) -> LuaResult<u32> {
    let frame_id = frame_id_from_stack(state, 1)?;
    let channels = {
        let sim = borrow_state(state)?;
        let animation = sim
            .anim_frame_to_anim
            .get(&frame_id)
            .and_then(|(group_id, index)| {
                sim.animation_groups.get(group_id)?.animations.get(*index)
            })
            .ok_or_else(|| rilua::runtime_error("expected an animation"))?;
        select(animation)
    };
    let [r, g, b, a] = channels;
    let color = make_rilua_color_table(state, r, g, b, a)?;
    state.push(color);
    Ok(1)
}

pub(super) fn apply_group_vertex_color_state(sim: &mut crate::lua_api::SimState, group_id: u64) {
    let Some(group) = sim.animation_groups.get(&group_id) else {
        return;
    };
    if group.playing && !group.paused {
        write_group_vertex_color_sample(sim, group_id);
    }
}

pub(super) fn write_group_vertex_color_sample(sim: &mut crate::lua_api::SimState, group_id: u64) {
    let Some(group) = sim.animation_groups.get(&group_id) else {
        return;
    };
    let timeline = GroupTimeline::new(group);
    let updates: Vec<_> = timeline
        .started_animations()
        .into_iter()
        .filter_map(|animation| resolve_vertex_color_update(sim, &timeline, animation))
        .collect();
    for (target_id, [r, g, b, a]) in updates {
        store_texture_vertex_color_bytes(sim, target_id, [r, g, b], Some(a));
    }
}

fn resolve_vertex_color_update(
    sim: &crate::lua_api::SimState,
    timeline: &GroupTimeline,
    animation: &AnimState,
) -> Option<(u64, [u8; 4])> {
    if animation.anim_type != AnimationType::VertexColor {
        return None;
    }
    let group = timeline.group;
    let target_id = sampled_target_id(sim, group.owner_frame_id, animation)?;
    let frame = sim.widgets.get(target_id)?;
    if frame.widget_type != WidgetType::Texture {
        return None;
    }
    let forward_completion = group.done && !group.playing && !group.reverse;
    let bytes = if forward_completion {
        color_bytes(animation.end_color)
    } else {
        interpolate_rgba_bytes(animation, timeline.progress(animation))
    };
    Some((target_id, bytes))
}

/// The times of a group's orders. They are built once for a pass over the group,
/// not once for each of its animations.
pub(super) struct GroupTimeline<'a> {
    pub(super) group: &'a AnimGroupState,
    /// Group times at which the orders start.
    order_starts: BTreeMap<u32, f64>,
}

impl<'a> GroupTimeline<'a> {
    pub(super) fn new(group: &'a AnimGroupState) -> Self {
        Self {
            group,
            order_starts: group.order_starts(),
        }
    }

    /// The group times at which the animation leaves its start value and reaches its end value.
    fn active_span(&self, animation: &AnimState) -> (f64, f64) {
        let start = self.order_starts[&animation.order] + animation.start_delay;
        (start, start + animation.duration)
    }

    /// How far the animation is, with its smoothing. One without a duration has
    /// passed its whole change as soon as it has started.
    pub(super) fn progress(&self, animation: &AnimState) -> f64 {
        let (start, _) = self.active_span(animation);
        let progress = if animation.duration > 0.0 {
            ((self.group.elapsed - start) / animation.duration).clamp(0.0, 1.0)
        } else if self.group.reverse {
            0.0
        } else {
            1.0
        };
        smooth_progress(progress, &animation.smoothing)
    }

    /// The value of the animation between two endpoints now.
    pub(super) fn between(&self, animation: &AnimState, from: f64, to: f64) -> f64 {
        from + (to - from) * self.progress(animation)
    }

    /// Whether playback has reached the animation. A delay before it applies nothing:
    /// hundreds of Blizzard's groups fade a texture in and out again within one order, and the
    /// second Alpha waits with its start delay. In reverse play that is the end delay, or the
    /// wait for a longer animation of the order.
    ///
    /// A Scale already has its first size while it waits for its start delay (measured in
    /// 12.2.0.71601, cell 9 of /animationcard). An Alpha does not (`anim.alpha.delay`).
    /// INFERRED: the other kinds wait like Alpha, and reverse play has no such rule.
    fn has_started(&self, animation: &AnimState) -> bool {
        let (mut start, end) = self.active_span(animation);
        if animation.anim_type == AnimationType::Scale {
            start -= animation.start_delay;
        }
        match self.group.reverse {
            true => self.group.elapsed <= end,
            false => self.group.elapsed >= start,
        }
    }

    /// Animations that apply to their targets, in the order of playback.
    ///
    /// VERIFIED (clean-room 132): in forward play a later order applies nothing
    /// while an earlier one plays, and finished orders keep their final values.
    /// VERIFIED (clean-room 136): reverse play starts at the highest order; the
    /// higher orders apply at progress 0, and a lower order applies nothing.
    /// VERIFIED (clean-room 157): a reverse delay can keep an order from writing.
    pub(super) fn started_animations(&self) -> Vec<&'a AnimState> {
        let mut started: Vec<&AnimState> = self
            .group
            .animations
            .iter()
            .filter(|animation| self.has_started(animation))
            .collect();
        // The one that began last comes last: its changes are the current ones.
        started.sort_by(|a, b| self.playback_order(a, b));
        started
    }

    fn playback_order(&self, a: &AnimState, b: &AnimState) -> Ordering {
        let ((start_a, end_a), (start_b, end_b)) = (self.active_span(a), self.active_span(b));
        match self.group.reverse {
            true => (b.order.cmp(&a.order)).then(end_b.total_cmp(&end_a)),
            false => (a.order.cmp(&b.order)).then(start_a.total_cmp(&start_b)),
        }
    }

    /// The regions that animations of one type are for, each with those of them
    /// that apply now, the current one last.
    pub(super) fn started_by_target(
        &self,
        sim: &crate::lua_api::SimState,
        anim_type: AnimationType,
    ) -> Vec<(u64, Vec<&'a AnimState>)> {
        let of_type = |animation: &&AnimState| animation.anim_type == anim_type;
        let mut animations: Vec<_> = self.group.animations.iter().filter(of_type).collect();
        animations.sort_by(|a, b| self.playback_order(a, b));
        let mut by_target: Vec<(u64, Vec<&AnimState>)> = Vec::new();
        for animation in animations {
            let owner = self.group.owner_frame_id;
            let Some(target) = resolve_anim_target_id(sim, owner, &animation.target) else {
                continue;
            };
            let place = by_target.iter().position(|(id, _)| *id == target);
            let place = place.unwrap_or_else(|| {
                by_target.push((target, Vec::new()));
                by_target.len() - 1
            });
            if self.has_started(animation) {
                by_target[place].1.push(animation);
            }
        }
        by_target
    }
}

fn interpolate_rgba_bytes(animation: &AnimState, progress: f64) -> [u8; 4] {
    let progress = progress as f32;
    let weight = (progress * 255.0) as i32;
    let end = color_bytes(animation.end_color);
    if weight == 255 {
        return end;
    }
    let start = color_bytes(animation.start_color);
    std::array::from_fn(|index| blend_channel(start[index], end[index], weight))
}

fn color_bytes(channels: [f64; 4]) -> [u8; 4] {
    std::array::from_fn(|index| texture_alpha_byte(channels[index] as f32))
}

fn blend_channel(start: u8, end: u8, weight: i32) -> u8 {
    let difference = (i32::from(end) - i32::from(start)) * weight;
    (i32::from(start) + (difference >> 8)) as u8
}

/// INFERRED: quadratic curves. OUT_IN brakes in the middle, where IN_OUT is fastest.
fn smooth_progress(progress: f64, smoothing: &str) -> f64 {
    let speeding_up = |progress: f64| progress * progress;
    let braking = |progress: f64| 1.0 - speeding_up(1.0 - progress);
    let halves = |first: &dyn Fn(f64) -> f64, second: &dyn Fn(f64) -> f64| {
        if progress < 0.5 {
            first(progress * 2.0) / 2.0
        } else {
            0.5 + second(progress * 2.0 - 1.0) / 2.0
        }
    };
    match smoothing {
        "IN" => speeding_up(progress),
        "OUT" => braking(progress),
        "IN_OUT" => halves(&speeding_up, &braking),
        "OUT_IN" => halves(&braking, &speeding_up),
        _ => progress,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothing_brakes_and_speeds_up() {
        let quarters =
            |smoothing| [0.0, 0.25, 0.75, 1.0].map(|part| smooth_progress(part, smoothing));
        assert_eq!(quarters("NONE"), [0.0, 0.25, 0.75, 1.0]);
        assert_eq!(quarters("IN"), [0.0, 0.0625, 0.5625, 1.0]);
        assert_eq!(quarters("OUT"), [0.0, 0.4375, 0.9375, 1.0]);
        assert_eq!(quarters("IN_OUT"), [0.0, 0.125, 0.875, 1.0]);
        assert_eq!(quarters("OUT_IN"), [0.0, 0.375, 0.625, 1.0]);
    }

    /// A fade in and, after a delay in the same order, the fade out that the
    /// group lists first: `(from, to, start delay)`, each half a second long.
    fn fade_in_and_out(reverse: bool) -> AnimGroupState {
        let mut group = AnimGroupState::new(1);
        group.reverse = reverse;
        for (from, to, start_delay) in [(1.0, 0.0, 1.0), (0.0, 1.0, 0.0)] {
            let mut fade = AnimState::new(AnimationType::Alpha);
            (fade.from_alpha, fade.to_alpha) = (from, to);
            (fade.duration, fade.start_delay) = (0.5, start_delay);
            group.animations.push(fade);
        }
        group
    }

    fn current_alpha(group: &AnimGroupState) -> Option<f64> {
        let timeline = GroupTimeline::new(group);
        let current = timeline.started_animations().pop()?;
        Some(timeline.between(current, current.from_alpha, current.to_alpha))
    }

    #[test]
    fn a_delayed_animation_waits_and_then_decides() {
        for (reverse, times) in [
            (false, [(0.25, 0.5), (0.75, 1.0), (1.25, 0.5)]),
            (true, [(1.25, 0.5), (0.75, 1.0), (0.25, 0.5)]),
        ] {
            let mut group = fade_in_and_out(reverse);
            for (elapsed, alpha) in times {
                group.elapsed = elapsed;
                assert_eq!(current_alpha(&group), Some(alpha), "{reverse} at {elapsed}");
            }
        }
    }

    #[test]
    fn an_animation_without_duration_has_passed_its_change_at_once() {
        let mut group = fade_in_and_out(false);
        group.animations.truncate(1);
        group.animations[0].duration = 0.0;
        assert_eq!(current_alpha(&group), None);
        group.elapsed = 1.0;
        assert_eq!(current_alpha(&group), Some(0.0));
        group.reverse = true;
        assert_eq!(current_alpha(&group), Some(1.0));
    }
}
