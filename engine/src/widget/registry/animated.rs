//! What running animation groups show of the regions they animate, over the regions' own values.
use super::WidgetRegistry;
use crate::widget::motion::Motion;
use rustc_hash::FxHashMap;

#[derive(Debug, Default)]
pub(super) struct Animated {
    /// Per region, the motion that each animation group gives it.
    motions: FxHashMap<u64, Vec<(u64, Motion)>>,
    /// Per animation group, the regions that it moves.
    moved_by: FxHashMap<u64, Vec<u64>>,
    /// Regions that show the alpha of an animation instead of their own.
    alphas: FxHashMap<u64, CoveredAlpha>,
}

#[derive(Debug)]
struct CoveredAlpha {
    own: f32,
    /// The alpha of each animation group. INFERRED: the group that came last shows.
    shown: Vec<(u64, f32)>,
}

impl WidgetRegistry {
    /// Whether any animation moves anything, to skip the search through the ancestors.
    pub fn has_motions(&self) -> bool {
        !self.animated.motions.is_empty()
    }

    /// The motions of a region itself. Those of its ancestors come on top.
    pub fn motions_of(&self, id: u64) -> impl Iterator<Item = &Motion> {
        let motions = self.animated.motions.get(&id);
        motions.into_iter().flatten().map(|(_, motion)| motion)
    }

    /// Replace all motions that an animation group gives to regions.
    pub(crate) fn set_group_motions(&mut self, group: u64, motions: Vec<(u64, Motion)>) {
        for id in self.animated.moved_by.remove(&group).unwrap_or_default() {
            if motions.iter().all(|(moved, _)| *moved != id) {
                self.set_motion(id, group, Motion::default());
            }
        }
        if motions.is_empty() {
            return;
        }
        let moved = motions.iter().map(|(id, _)| *id).collect();
        self.animated.moved_by.insert(group, moved);
        for (id, motion) in motions {
            self.set_motion(id, group, motion);
        }
    }

    fn set_motion(&mut self, id: u64, group: u64, motion: Motion) {
        let motions = self.animated.motions.entry(id).or_default();
        let place = motions.iter().position(|(other, _)| *other == group);
        let before = place.map(|place| motions.remove(place).1);
        let changed = before.unwrap_or_default() != motion;
        if !motion.is_still() {
            motions.insert(place.unwrap_or(motions.len()), (group, motion));
        }
        let shifts = motions.iter().map(|(_, motion)| motion.texture_shift);
        let texture_shift = shifts.fold([0.0; 2], |[u, v], shift| [u + shift[0], v + shift[1]]);
        if motions.is_empty() {
            self.animated.motions.remove(&id);
        }
        if changed {
            if let Some(region) = self.widgets.get_mut(&id) {
                region.anim_tex_coord_shift = texture_shift;
            }
            self.mark_subtree_visual_dirty(id);
        }
    }

    /// A frame inside another one can be in another strata, which a mark on the outer one does
    /// not reach.
    fn mark_subtree_visual_dirty(&self, id: u64) {
        let mut subtree = Vec::new();
        Self::collect_subtree_ids(&self.widgets, id, &mut subtree);
        for id in subtree {
            self.record_visual_dirty(id);
        }
    }

    /// Replace all alphas that an animation group shows instead of the regions' own.
    pub(crate) fn set_group_alphas(&mut self, group: u64, alphas: &[(u64, f32)]) {
        let covered = &self.animated.alphas;
        let covers = |covered: &CoveredAlpha| covered.shown.iter().any(|(id, _)| *id == group);
        let still_covered = |id| alphas.iter().any(|(other, _)| *other == id);
        let uncovered: Vec<u64> = (covered.iter())
            .filter(|&(&id, covered)| covers(covered) && !still_covered(id))
            .map(|(id, _)| *id)
            .collect();
        for id in uncovered {
            self.uncover_alpha(group, id);
        }
        for &(id, alpha) in alphas {
            self.cover_alpha(group, id, alpha);
        }
    }

    fn cover_alpha(&mut self, group: u64, id: u64, alpha: f32) {
        let Some(region) = self.widgets.get(&id) else {
            return;
        };
        let covered = self.animated.alphas.entry(id);
        let covered = covered.or_insert_with(|| CoveredAlpha {
            own: region.alpha,
            shown: Vec::new(),
        });
        match covered.shown.iter_mut().find(|(other, _)| *other == group) {
            Some((_, shown)) => *shown = alpha,
            None => covered.shown.push((group, alpha)),
        }
        self.show_alpha(id);
    }

    fn uncover_alpha(&mut self, group: u64, id: u64) {
        if let Some(covered) = self.animated.alphas.get_mut(&id) {
            covered.shown.retain(|(other, _)| *other != group);
            self.show_alpha(id);
        }
    }

    /// Make the alphas that an animation group shows the regions' own ones.
    pub(crate) fn keep_group_alphas(&mut self, group: u64) {
        for covered in self.animated.alphas.values_mut() {
            if let Some((_, shown)) = covered.shown.iter().find(|(other, _)| *other == group) {
                covered.own = *shown;
            }
        }
    }

    /// INFERRED: the alpha that a script sets below an animation shows when the animation ends.
    pub(crate) fn set_own_alpha(&mut self, id: u64, alpha: f32) {
        if let Some(covered) = self.animated.alphas.get_mut(&id) {
            covered.own = alpha;
        }
    }

    /// Marks only what looks different afterwards: a pulse inside a transparent frame does not
    /// have to be drawn again.
    fn show_alpha(&mut self, id: u64) {
        let Some(covered) = self.animated.alphas.get(&id) else {
            return;
        };
        let last = covered.shown.last().map(|(_, alpha)| *alpha);
        let alpha = last.unwrap_or(covered.own);
        if last.is_none() {
            self.animated.alphas.remove(&id);
        }
        let Some(region) = self.widgets.get_mut(&id) else {
            return;
        };
        if region.alpha == alpha {
            return;
        }
        region.alpha = alpha;
        let parent = region
            .parent_id
            .and_then(|parent| self.widgets.get(&parent));
        let parent_alpha = parent.map_or(1.0, |parent| parent.effective_alpha);
        self.propagate_effective_alpha(id, parent_alpha);
    }
}
