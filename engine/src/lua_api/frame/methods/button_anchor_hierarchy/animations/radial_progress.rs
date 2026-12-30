//! `RadialProgress` animations drive how much of its circle a texture shows.
//!
//! MEASURED (12.2.0.71601, `radial.animation`): the animation sets the texture's own percent, which
//! stays after the end. INFERRED: also after `Stop`.
use super::vertex_color::GroupTimeline;
use crate::lua_api::SimState;
use crate::lua_api::animation::AnimationType;

pub(super) fn apply_group_radial_progress(sim: &mut SimState, group_id: u64) {
    let Some(group) = sim.animation_groups.get(&group_id) else {
        return;
    };
    let runs = group.playing || group.paused;
    let timeline = GroupTimeline::new(group);
    let updates: Vec<_> = timeline
        .started_by_target(sim, AnimationType::RadialProgress)
        .into_iter()
        .map(|(target, started)| {
            let current = started.last().filter(|_| runs);
            let percent = current.map(|animation| {
                timeline.between(animation, animation.from_percent, animation.to_percent)
            });
            (target, percent)
        })
        .collect();
    for (target_id, percent) in updates {
        show_percent(sim, target_id, percent);
    }
}

/// `None` when the group does not run: the drawn override goes, the own percent stays.
fn show_percent(sim: &mut SimState, target_id: u64, percent: Option<f64>) {
    let changed =
        (sim.widgets.get(target_id)).is_some_and(|texture| texture.anim_radial_percent != percent);
    if !changed {
        return;
    }
    if let Some(texture) = sim.widgets.get_mut_visual(target_id) {
        texture.anim_radial_percent = percent;
        if let Some(percent) = percent {
            let own = f64::from(percent as f32).clamp(0.0, 1.0);
            texture.radial_progress.get_or_insert_default().percent = own;
        }
    }
}
