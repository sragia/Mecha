//! `RadialProgress` animations drive how much of its circle a texture shows.
//!
//! INFERRED: like the other animations they only change what is drawn, so the texture has its own
//! percent again when the group has ended or was stopped.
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
        let changed = (sim.widgets.get(target_id))
            .is_some_and(|texture| texture.anim_radial_percent != percent);
        if changed && let Some(texture) = sim.widgets.get_mut_visual(target_id) {
            texture.anim_radial_percent = percent;
        }
    }
}
