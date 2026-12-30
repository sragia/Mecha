//! Regions that show the alpha of a running animation group instead of their own.
use super::WidgetRegistry;
use rustc_hash::FxHashMap;

/// By region.
#[derive(Debug, Default)]
pub(super) struct AnimatedAlphas(FxHashMap<u64, CoveredAlpha>);

#[derive(Debug)]
struct CoveredAlpha {
    own: f32,
    /// The region's alpha when the first group covered it.
    before: f32,
    /// The alpha of each animation group. INFERRED: the group that came last shows.
    shown: Vec<(u64, f32)>,
}

impl WidgetRegistry {
    /// Replace all alphas that an animation group shows instead of the regions' own.
    pub(crate) fn set_group_alphas(&mut self, group: u64, alphas: &[(u64, f32)]) {
        let covered = &self.animated_alphas.0;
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
        let covered = self.animated_alphas.0.entry(id);
        let covered = covered.or_insert_with(|| CoveredAlpha {
            own: region.alpha,
            before: region.alpha,
            shown: Vec::new(),
        });
        match covered.shown.iter_mut().find(|(other, _)| *other == group) {
            Some((_, shown)) => *shown = alpha,
            None => covered.shown.push((group, alpha)),
        }
        self.show_alpha(id);
    }

    fn uncover_alpha(&mut self, group: u64, id: u64) {
        if let Some(covered) = self.animated_alphas.0.get_mut(&id) {
            covered.shown.retain(|(other, _)| *other != group);
            self.show_alpha(id);
        }
    }

    /// Make the alphas that an animation group shows the regions' own ones.
    pub(crate) fn keep_group_alphas(&mut self, group: u64) {
        for covered in self.animated_alphas.0.values_mut() {
            if let Some((_, shown)) = covered.shown.iter().find(|(other, _)| *other == group) {
                covered.own = *shown;
                covered.before = *shown;
            }
        }
    }

    /// Forget what a script set below the animation of this group, if no other group covers
    /// the region.
    pub(crate) fn restore_alphas_before(&mut self, group: u64) {
        for covered in self.animated_alphas.0.values_mut() {
            if matches!(covered.shown.as_slice(), [(only, _)] if *only == group) {
                covered.own = covered.before;
            }
        }
    }

    /// INFERRED: the alpha that a script sets below an animation shows when the animation ends.
    pub(crate) fn set_own_alpha(&mut self, id: u64, alpha: f32) {
        if let Some(covered) = self.animated_alphas.0.get_mut(&id) {
            covered.own = alpha;
        }
    }

    /// Marks only what looks different afterwards: a pulse inside a transparent frame does not
    /// have to be drawn again.
    fn show_alpha(&mut self, id: u64) {
        let Some(covered) = self.animated_alphas.0.get(&id) else {
            return;
        };
        let last = covered.shown.last().map(|(_, alpha)| *alpha);
        let alpha = last.unwrap_or(covered.own);
        if last.is_none() {
            self.animated_alphas.0.remove(&id);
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
