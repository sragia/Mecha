//! `TextureCoordTranslation` animations shift the part of its file that a texture shows.
//!
//! INFERRED: shifts of successive orders add, like those of a Translation. They only change what is
//! drawn, so the texture shows its own part again when the group has ended or was stopped.
use super::vertex_color::GroupTimeline;
use crate::lua_api::SimState;
use crate::lua_api::animation::AnimationType;

pub(super) fn apply_group_texture_shift(sim: &mut SimState, group_id: u64) {
    let Some(group) = sim.animation_groups.get(&group_id) else {
        return;
    };
    let runs = group.playing || group.paused;
    let timeline = GroupTimeline::new(group);
    let updates: Vec<_> = timeline
        .started_by_target(sim, AnimationType::TextureCoordTranslation)
        .into_iter()
        .map(|(target, started)| {
            let started = started.iter().filter(|_| runs);
            let shift = started.fold([0.0; 2], |[across, down], animation| {
                let progress = timeline.progress(animation);
                let [x, y] = animation.translation_offset;
                [across + (x * progress) as f32, down + (y * progress) as f32]
            });
            (target, shift)
        })
        .collect();
    for (target_id, shift) in updates {
        let changed = (sim.widgets.get(target_id))
            .is_some_and(|texture| texture.anim_tex_coord_shift != shift);
        if changed && let Some(texture) = sim.widgets.get_mut_visual(target_id) {
            texture.anim_tex_coord_shift = shift;
        }
    }
}
