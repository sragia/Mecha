//! Alpha animations show their alpha instead of the region's own.
//!
//! INFERRED: the own alpha is back when the group has ended or was stopped. MEASURED (12.2.0.71601,
//! `anim.alpha.set-stopped`): `Stop` brings back the alpha from before the animation, also after a
//! `SetAlpha` during it. `SetToFinalAlpha` makes
//! the last one the region's own, but only when the group has reached its end: Blizzard's pulses
//! have this setting and are simply stopped, after which their glow must be gone (`readyLoopAnim` of
//! the warlock's soul shards).
use super::vertex_color::GroupTimeline;
use crate::lua_api::SimState;
use crate::lua_api::animation::AnimationType;

pub(super) fn apply_group_alpha(sim: &mut SimState, group_id: u64) {
    let Some(group) = sim.animation_groups.get(&group_id) else {
        return;
    };
    let ended = !group.playing && !group.paused;
    let keeps_alpha = ended && group.set_to_final_alpha;
    let timeline = GroupTimeline::new(group);
    let alphas: Vec<_> = timeline
        .started_by_target(sim, AnimationType::Alpha)
        .into_iter()
        .filter_map(|(target, started)| {
            let current = started.last()?;
            let alpha = timeline.between(current, current.from_alpha, current.to_alpha);
            Some((target, alpha as f32))
        })
        .collect();
    sim.widgets.set_group_alphas(group_id, &alphas);
    if keeps_alpha {
        sim.widgets.keep_group_alphas(group_id);
    }
    if ended {
        release_group_alpha(sim, group_id);
    }
}

/// The group was stopped before its end. INFERRED for a hidden owner, which stops it as well.
pub(super) fn stop_group_alpha(sim: &mut SimState, group_id: u64) {
    sim.widgets.restore_alphas_before(group_id);
    release_group_alpha(sim, group_id);
}

pub(super) fn release_group_alpha(sim: &mut SimState, group_id: u64) {
    sim.widgets.set_group_alphas(group_id, &[]);
}
