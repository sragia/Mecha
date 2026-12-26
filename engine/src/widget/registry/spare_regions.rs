//! Regions that a widget makes and drops itself, such as the texts of an HTML page. The registry
//! never removes a widget, so a new region takes the place of a dropped one.

use super::WidgetRegistry;
use crate::widget::Frame;

impl WidgetRegistry {
    /// Take a region away from its frame. It shows nothing until `reuse_region`.
    pub(crate) fn drop_region(&mut self, id: u64) {
        self.replace_anchors(id, None);
        let Some(region) = self.get_mut_visual(id) else {
            return;
        };
        region.visible = false;
        let Some(parent) = region.parent_id.take() else {
            return;
        };
        self.child_links.remove(&(parent, id));
        if let Some(parent) = self.get_mut_visual(parent) {
            parent.forget_child(id);
        }
        self.note_content_change(parent);
    }

    /// Put a new region in the place of a dropped one.
    pub(crate) fn reuse_region(&mut self, id: u64, mut region: Frame) {
        region.id = id;
        self.inherit_creation_state(&mut region);
        self.register(region);
        self.mark_visual_dirty(id);
    }
}
