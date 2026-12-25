//! How animations move, turn and stretch the regions that they are for.
//!
//! INFERRED from Blizzard's own animations, which only come out right in this way: changes of size
//! multiply (a countdown number starts at 0.25 and grows by 4), turns and moves add up, and all of
//! it is gone when the group has ended or was stopped.
use super::resolve_anim_target_id;
use super::sampling::{Sample, begun_animations};
use crate::lua_api::SimState;
use crate::lua_api::animation::{AnimGroupState, AnimState, AnimationType};
use crate::widget::AnchorPoint;
use crate::widget::motion::{Motion, Origin, Stretch, Turn};

pub(super) fn apply_group_motion_state(sim: &mut SimState, group_id: u64) {
    let Some(group) = sim.animation_groups.get(&group_id) else {
        return;
    };
    let motions = if group.playing || group.paused {
        group_motions(sim, group)
    } else {
        Vec::new()
    };
    sim.widgets.set_group_motions(group_id, motions);
}

fn group_motions(sim: &SimState, group: &AnimGroupState) -> Vec<(u64, Motion)> {
    let mut motions: Vec<(u64, Motion)> = Vec::new();
    for sample in begun_animations(group) {
        let target = &sample.animation.target;
        let Some(target) = resolve_anim_target_id(sim, group.owner_frame_id, target) else {
            continue;
        };
        let place = motions.iter().position(|(id, _)| *id == target);
        let place = place.unwrap_or_else(|| {
            motions.push((target, Motion::default()));
            motions.len() - 1
        });
        add_to_motion(&mut motions[place].1, &sample);
    }
    motions.retain(|(_, motion)| !motion.is_still());
    motions
}

fn add_to_motion(motion: &mut Motion, sample: &Sample) {
    let animation = sample.animation;
    let part = |offset: [f64; 2]| offset.map(|length| length * sample.progress);
    match animation.anim_type {
        AnimationType::Translation => add(&mut motion.offset, part(animation.translation_offset)),
        AnimationType::Path => add(
            &mut motion.offset,
            place_on_path(animation, sample.progress),
        ),
        AnimationType::Rotation => motion.turns.extend(turn(sample)),
        AnimationType::Scale => motion.stretches.extend(stretch(sample)),
        AnimationType::LineTranslation => {
            add(&mut motion.line_offset, part(animation.translation_offset))
        }
        AnimationType::LineScale => motion.line_stretches.extend(stretch(sample)),
        AnimationType::TextureCoordTranslation => add(
            &mut motion.texture_shift,
            part(animation.translation_offset),
        ),
        _ => {}
    }
}

fn add(sum: &mut [f32; 2], offset: [f64; 2]) {
    for (sum, length) in sum.iter_mut().zip(offset) {
        *sum += length as f32;
    }
}

fn turn(sample: &Sample) -> Option<Turn> {
    let radians = sample.between(0.0, sample.animation.rotation_degrees.to_radians());
    (radians != 0.0).then(|| Turn {
        origin: origin(sample.animation),
        radians: radians as f32,
    })
}

fn stretch(sample: &Sample) -> Option<Stretch> {
    let animation = sample.animation;
    let factor = std::array::from_fn(|axis| {
        let from_to = sample.between(animation.scale_from[axis], animation.scale_to[axis]);
        (from_to * sample.between(1.0, animation.scale[axis])) as f32
    });
    (factor != [1.0; 2]).then(|| Stretch {
        origin: origin(animation),
        factor,
    })
}

fn origin(animation: &AnimState) -> Origin {
    Origin {
        point: AnchorPoint::from_str(&animation.origin_point).unwrap_or(AnchorPoint::Center),
        offset: animation.origin_offset.map(|length| length as f32),
    }
}

/// INFERRED: the way starts at the region's own place, as the icon that flies to its bag needs it
/// (played backwards, it ends there), and takes the same time from each point to the next one.
/// SMOOTH is a uniform Catmull-Rom curve.
fn place_on_path(animation: &AnimState, progress: f64) -> [f64; 2] {
    let points = animation.ordered_control_points();
    let ways: Vec<_> = std::iter::once([0.0; 2])
        .chain(points.iter().map(|point| point.offset))
        .collect();
    let last = ways.len() - 1;
    let position = progress * last as f64;
    let index = (position as usize).min(last.saturating_sub(1));
    let around = [index.saturating_sub(1), index, index + 1, index + 2];
    let around = around.map(|index| ways[index.min(last)]);
    let fraction = position - index as f64;
    std::array::from_fn(|axis| {
        let [before, start, end, after] = around.map(|point| point[axis]);
        match animation.curve.as_str() {
            "SMOOTH" => catmull_rom([before, start, end, after], fraction),
            _ => start + (end - start) * fraction,
        }
    })
}

fn catmull_rom([p0, p1, p2, p3]: [f64; 4], t: f64) -> f64 {
    0.5 * (2.0 * p1
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t * t * t)
}
