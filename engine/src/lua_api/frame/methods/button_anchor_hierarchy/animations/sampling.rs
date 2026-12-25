//! Which animations of a group show something at its present time, and how far each one is.
//!
//! INFERRED: an animation changes nothing before its own start, after the earlier orders and its
//! start delay. Then it holds its end value until the whole group has ended or was stopped.
use super::resolve_anim_target_id;
use crate::lua_api::SimState;
use crate::lua_api::animation::{AnimGroupState, AnimState, AnimationType};

pub(super) struct Sample<'a> {
    pub animation: &'a AnimState,
    /// From 0 to 1, with the smoothing of the animation.
    pub progress: f64,
}

impl Sample<'_> {
    pub fn between(&self, from: f64, to: f64) -> f64 {
        from + (to - from) * self.progress
    }
}

/// The animations that have begun.
pub(super) fn begun_animations(group: &AnimGroupState) -> impl Iterator<Item = Sample<'_>> {
    animation_starts(group)
        .filter(|(_, start)| *start <= group.elapsed)
        .map(|(animation, start)| sample(animation, group.elapsed - start))
}

/// The regions that animations of one type write a value on, each with the animation that
/// decides about it now.
///
/// INFERRED: the one that began last decides. When a group runs backwards, the first one holds
/// the value that it starts from until the group ends.
pub(super) fn deciding_animations<'a>(
    sim: &SimState,
    group: &'a AnimGroupState,
    anim_type: AnimationType,
) -> Vec<(u64, Option<Sample<'a>>)> {
    let mut by_target: Vec<(u64, Vec<(&AnimState, f64)>)> = Vec::new();
    let of_type = |(animation, _): &(&AnimState, f64)| animation.anim_type == anim_type;
    for (animation, start) in animation_starts(group).filter(of_type) {
        let owner = group.owner_frame_id;
        let Some(target) = resolve_anim_target_id(sim, owner, &animation.target) else {
            continue;
        };
        match by_target.iter_mut().find(|(id, _)| *id == target) {
            Some((_, animations)) => animations.push((animation, start)),
            None => by_target.push((target, vec![(animation, start)])),
        }
    }
    let decide = |(target, animations): (u64, Vec<_>)| (target, deciding(group, &animations));
    by_target.into_iter().map(decide).collect()
}

fn deciding<'a>(group: &AnimGroupState, animations: &[(&'a AnimState, f64)]) -> Option<Sample<'a>> {
    let begun = animations
        .iter()
        .filter(|(_, start)| *start <= group.elapsed);
    let last = begun.max_by(|(_, a), (_, b)| a.total_cmp(b));
    let first = || animations.iter().min_by(|(_, a), (_, b)| a.total_cmp(b));
    let &(animation, start) = last.or_else(|| first().filter(|_| group.reverse))?;
    Some(sample(animation, group.elapsed - start))
}

/// The animations with the time on the clock of the group at which they start.
fn animation_starts(group: &AnimGroupState) -> impl Iterator<Item = (&AnimState, f64)> {
    let order_starts = group.order_starts();
    group.animations.iter().map(move |animation| {
        let start = order_starts[&animation.order] + animation.start_delay;
        (animation, start)
    })
}

fn sample(animation: &AnimState, elapsed: f64) -> Sample<'_> {
    let progress = if animation.duration > 0.0 {
        (elapsed / animation.duration).clamp(0.0, 1.0)
    } else {
        1.0
    };
    Sample {
        animation,
        progress: smooth(progress, &animation.smoothing),
    }
}

/// INFERRED: quadratic curves. OUT_IN brakes in the middle, where IN_OUT is fastest.
pub(super) fn smooth(progress: f64, smoothing: &str) -> f64 {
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
    use super::smooth;

    #[test]
    fn smoothing_brakes_and_speeds_up() {
        let quarters = |smoothing| [0.0, 0.25, 0.75, 1.0].map(|part| smooth(part, smoothing));
        assert_eq!(quarters("NONE"), [0.0, 0.25, 0.75, 1.0]);
        assert_eq!(quarters("IN"), [0.0, 0.0625, 0.5625, 1.0]);
        assert_eq!(quarters("OUT"), [0.0, 0.4375, 0.9375, 1.0]);
        assert_eq!(quarters("IN_OUT"), [0.0, 0.125, 0.875, 1.0]);
        assert_eq!(quarters("OUT_IN"), [0.0, 0.375, 0.625, 1.0]);
    }
}
