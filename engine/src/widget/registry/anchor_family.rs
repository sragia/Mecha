//! Regions that hang together by their anchors.
//!
//! The client calls them an "anchor family". A family may hang on the screen in one place only:
//! at `UIParent`, `WorldFrame`, a nameplate, or a region that is itself anchored to the screen,
//! such as a window that the player has dragged. `SetPoint` refuses an anchor that would tie two
//! such families together. VERIFIED by the wiki (`SetPoint`, "Anchor family") and by addon
//! authors who took their case apart in the game: a dragged button that gets a second point at
//! `UIParent` (ItemRack), a text on the screen and a point of its bar (conUI), the navigation
//! frame on `WorldFrame` and `UIParent` (EllesmereUI), two nameplates (Questie).

use rustc_hash::FxHashSet;

use super::WidgetRegistry;
use crate::widget::clamp_geometry::COORDINATE_ROOT;
use crate::widget::{Anchor, Frame};

/// The target of an anchor to the screen, which has no widget.
const SCREEN: u64 = COORDINATE_ROOT as u64;

impl WidgetRegistry {
    /// Whether an anchor of `id` to `target` would tie two families together that both hang on
    /// the screen. `replaced` tells which present anchors of `id` it takes the place of.
    pub(crate) fn connects_anchor_families(
        &self,
        id: u64,
        target: u64,
        replaced: impl Fn(&Anchor) -> bool,
    ) -> bool {
        // The client places nameplates itself, whatever hangs on them.
        if self.widgets.get(&id).is_some_and(is_nameplate) {
            return false;
        }
        let before = Families {
            widgets: self,
            without: None,
        };
        let after = Families {
            widgets: self,
            without: Some((id, &replaced)),
        };
        if after.is_alone(id) {
            return false;
        }
        if target == SCREEN {
            return !before.hangs_on_screen(id) && after.root(id).is_some_and(|root| root != id);
        }
        // Most anchors stay within one family. This also spares a window that is still without
        // an anchor from a search through everything on it.
        let above = before.above(id);
        if before.above(target).iter().any(|id| above.contains(id)) {
            return false;
        }
        // Reaching the target means that it is one family already, whichever root it has.
        let Some(own) = after.root_before(id, Some(target)) else {
            return false;
        };
        before.root(target).is_some_and(|root| root != own)
    }

    /// Whether the anchors of a region lead to a nameplate, whose family is closed to others. The
    /// restriction follows the anchors, not the parents.
    pub(crate) fn is_anchoring_restricted(&self, id: u64) -> bool {
        let families = Families {
            widgets: self,
            without: None,
        };
        let above = families.above(id);
        above
            .iter()
            .any(|id| self.widgets.get(id).is_some_and(is_nameplate))
    }

    /// Whether a line between the two regions would lead from a nameplate to another family, the
    /// reason for which the client got this rule ("to disable drawing lines to nameplates").
    pub(crate) fn line_leaves_nameplate(&self, from: u64, to: u64) -> bool {
        if !self.is_anchoring_restricted(from) && !self.is_anchoring_restricted(to) {
            return false;
        }
        let families = Families {
            widgets: self,
            without: None,
        };
        families.root(from) != families.root(to)
    }
}

fn is_nameplate(frame: &Frame) -> bool {
    frame.anchor_propagation && frame.anchor_propagation_guard
}

/// The families as they are, or as they are without some anchors of one region.
struct Families<'a> {
    widgets: &'a WidgetRegistry,
    without: Option<(u64, &'a dyn Fn(&Anchor) -> bool)>,
}

impl<'a> Families<'a> {
    fn frame(&self, id: u64) -> Option<&'a Frame> {
        self.widgets.widgets.get(&id)
    }

    /// What the anchors of a region or the ends of a line lead to. The client itself places a
    /// nameplate, so nothing is above one.
    fn targets(&self, id: u64) -> impl Iterator<Item = u64> {
        let frame = self
            .frame(id)
            .filter(|frame| !frame.anchor_propagation_guard);
        let without = self.without.filter(|(changed, _)| *changed == id);
        frame.into_iter().flat_map(move |frame| {
            let kept = frame
                .anchors
                .iter()
                .filter(move |anchor| !without.is_some_and(|(_, replaced)| replaced(anchor)));
            let ends = frame.line_start.iter().chain(&frame.line_end);
            kept.filter_map(move |anchor| target_of(frame, anchor))
                .chain(ends.filter_map(|end| end.target_id))
        })
    }

    fn dependents(&self, id: u64) -> impl Iterator<Item = u64> {
        let dependents = self.widgets.ordered_anchor_dependents.get(&id);
        let dependents = dependents.into_iter().flatten().copied();
        dependents.filter(move |dependent| self.targets(*dependent).any(|target| target == id))
    }

    fn is_alone(&self, id: u64) -> bool {
        self.targets(id).next().is_none() && self.dependents(id).next().is_none()
    }

    fn hangs_on_screen(&self, id: u64) -> bool {
        self.frame(id)
            .is_some_and(|frame| frame.anchor_propagation_guard)
            || self.targets(id).any(|target| target == SCREEN)
    }

    /// The region itself and all that its anchors lead to.
    fn above(&self, id: u64) -> FxHashSet<u64> {
        let mut seen = FxHashSet::from_iter([id]);
        let mut pending = vec![id];
        while let Some(id) = pending.pop() {
            for target in self.targets(id) {
                if target != SCREEN && seen.insert(target) {
                    pending.push(target);
                }
            }
        }
        seen
    }

    /// The region by which the family of `id` hangs on the screen.
    fn root(&self, id: u64) -> Option<u64> {
        self.root_before(id, None)
    }

    /// The same, or `None` when the search comes to `end` first.
    fn root_before(&self, id: u64, end: Option<u64>) -> Option<u64> {
        let mut seen = FxHashSet::from_iter([id]);
        let mut pending = vec![id];
        while let Some(id) = pending.pop() {
            if Some(id) == end {
                return None;
            }
            if self.hangs_on_screen(id) {
                return Some(id);
            }
            // The last ones come first: the way up is short.
            for next in self.dependents(id).chain(self.targets(id)) {
                if seen.insert(next) {
                    pending.push(next);
                }
            }
        }
        None
    }
}

fn target_of(frame: &Frame, anchor: &Anchor) -> Option<u64> {
    match anchor.relative_to_id {
        Some(target) => Some(target as u64),
        None => Some(frame.parent_id.unwrap_or(SCREEN)),
    }
}
