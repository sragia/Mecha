use crate::widget::clamp_geometry::COORDINATE_ROOT;
use crate::widget::{Anchor, Frame, WidgetRegistry, WidgetType};
use rustc_hash::FxHashMap;

pub fn frame_has_layout_anchor(registry: &WidgetRegistry, frame: &Frame, id: u64) -> bool {
    !frame.anchors.is_empty()
        || is_root_screen_frame(frame, id)
        || is_layout_owned_child(registry, frame)
        || super::resolved_slider_thumb_rect(registry, frame).is_some()
}

/// Which frames have a place on the screen, for drawing and for the mouse. This is the rule of
/// `GetRect`: a frame's own points decide, one point that leads to the screen is enough, and the
/// parent counts only where a point refers to it or where it places the frame itself.
#[derive(Default)]
pub struct RenderLayouts(FxHashMap<u64, bool>);

impl RenderLayouts {
    pub fn contains(&mut self, registry: &WidgetRegistry, id: u64) -> bool {
        if let Some(&placed) = self.0.get(&id) {
            return placed;
        }
        // Points that lead in a circle never reach the screen.
        self.0.insert(id, false);
        let placed = id == COORDINATE_ROOT as u64
            || registry
                .get(id)
                .is_some_and(|frame| self.is_placed(registry, frame, id));
        self.0.insert(id, placed);
        placed
    }

    fn is_placed(&mut self, registry: &WidgetRegistry, frame: &Frame, id: u64) -> bool {
        if is_root_screen_frame(frame, id) {
            return true;
        }
        if let Some([start, end]) = line_endpoint_targets(frame) {
            return self.contains(registry, start) && self.contains(registry, end);
        }
        if let Some(bar) = super::layout_status_bar_fill::filled_bar(registry, frame) {
            return self.contains(registry, bar.id);
        }
        if frame.anchors.is_empty() {
            return frame_has_layout_anchor(registry, frame, id)
                && frame
                    .parent_id
                    .is_some_and(|parent_id| self.contains(registry, parent_id));
        }
        let mut skipped = 0;
        for (index, anchor) in frame.anchors.iter().enumerate() {
            if !self.reaches_screen(registry, frame, anchor) {
                skipped |= 1 << index;
            }
        }
        let usable = super::anchors_without(frame, skipped);
        !usable.is_empty() && !super::has_single_anchor_without_size(frame, &usable)
    }

    fn reaches_screen(
        &mut self,
        registry: &WidgetRegistry,
        frame: &Frame,
        anchor: &Anchor,
    ) -> bool {
        if anchor.relative_to_id.is_none() && anchor.relative_to.is_some() {
            return false;
        }
        let target = anchor.relative_to_id.map(|target_id| target_id as u64);
        target
            .or(frame.parent_id)
            .is_none_or(|target_id| self.contains(registry, target_id))
    }
}

fn line_endpoint_targets(frame: &Frame) -> Option<[u64; 2]> {
    if frame.widget_type != WidgetType::Line {
        return None;
    }
    let start = frame.line_start.as_ref()?.target_id?;
    let end = frame.line_end.as_ref()?.target_id?;
    Some([start, end])
}

fn is_root_screen_frame(frame: &Frame, id: u64) -> bool {
    (frame.parent_id.is_none() && id == 1) || frame.name.as_deref() == Some("UIParent")
}

fn is_layout_owned_child(registry: &WidgetRegistry, frame: &Frame) -> bool {
    let Some(parent_id) = frame.parent_id else {
        return false;
    };
    let Some(parent) = registry.get(parent_id) else {
        return false;
    };
    parent.statusbar_bar_id == Some(frame.id) || parent.scroll_child_id == Some(frame.id)
}
