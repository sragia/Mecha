//! `RadialProgress` animations drive how much of its circle a texture shows.
//!
//! INFERRED: like the other animations they only change what is drawn, so the texture has its own
//! percent again when the group has ended or was stopped.
use super::resolve_anim_target_id;
use super::vertex_color::{animation_progress, elapsed_within_order};
use crate::lua_api::SimState;
use crate::lua_api::animation::AnimationType;

pub(super) fn apply_group_radial_progress(sim: &mut SimState, group_id: u64) {
    let Some(group) = sim.animation_groups.get(&group_id) else {
        return;
    };
    let runs = group.playing || group.paused;
    let updates: Vec<_> = group
        .animations
        .iter()
        .filter(|animation| animation.anim_type == AnimationType::RadialProgress)
        .filter_map(|animation| {
            let target_id = resolve_anim_target_id(sim, group.owner_frame_id, &animation.target)?;
            let elapsed = elapsed_within_order(group, animation.order);
            let progress = animation_progress(animation, elapsed);
            let [from, to] = [animation.from_percent, animation.to_percent];
            Some((target_id, runs.then_some(from + (to - from) * progress)))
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
