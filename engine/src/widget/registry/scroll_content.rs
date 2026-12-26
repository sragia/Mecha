//! What has changed inside scroll frames, which then measure their content again.

use rustc_hash::FxHashSet;

use super::WidgetRegistry;
use super::size_changes::supports_scripts;
use crate::layout::CachedFrameLayout;
use crate::widget::Frame;

impl WidgetRegistry {
    /// The size of a frame, its regions, or whether it shows has changed.
    pub(crate) fn note_content_change(&mut self, frame: u64) {
        self.changed_contents.insert(frame);
    }

    /// The scroll frames that must measure their content again since the last call: the nearest
    /// one around each changed frame, and a changed one itself.
    pub(crate) fn take_changed_scroll_frames(&mut self) -> FxHashSet<u64> {
        let changed = std::mem::take(&mut self.changed_contents);
        let has_child = |id: &u64| {
            let frame = self.get(*id);
            frame.is_some_and(|frame| frame.scroll_child_id.is_some())
        };
        let scroll_frames = changed
            .into_iter()
            .flat_map(|id| [Some(id).filter(has_child), self.scroll_frame_around(id)]);
        scroll_frames.flatten().collect()
    }

    /// The nearest scroll frame that has this frame in its content.
    pub(crate) fn scroll_frame_around(&self, id: u64) -> Option<u64> {
        let mut child = self.get(id)?;
        loop {
            let parent = self.get(child.parent_id?)?;
            if parent.scroll_child_id == Some(child.id) {
                return Some(parent.id);
            }
            child = parent;
        }
    }
}

/// The frame whose content differs with a new layout: a frame with another size, or the owner of
/// a region with another place (3.3.5: whoa, the callers of `CSimpleFrame::NotifyScrollParent`).
pub(super) fn content_changed_by(frame: &Frame, new: &CachedFrameLayout) -> Option<u64> {
    let old = frame.layout_rect.filter(|_| frame.rect_valid);
    let new = Some(new.rect).filter(|_| new.rect_valid);
    if supports_scripts(frame.widget_type) {
        let size = |rect: crate::LayoutRect| (rect.width, rect.height);
        (old.map(size) != new.map(size)).then_some(frame.id)
    } else {
        frame.parent_id.filter(|_| old != new)
    }
}
