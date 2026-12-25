//! Which frames have links in their texts, so that the mouse needs not look at every text.
use super::{Frame, WidgetRegistry};

impl WidgetRegistry {
    /// `SetHyperlinksEnabled`.
    pub(crate) fn set_hyperlinks_enabled(&mut self, frame: u64, enabled: bool) {
        self.change_link_settings(frame, |frame| frame.hyperlinks_enabled = enabled);
    }

    /// `SetHyperlinkPropagateToParent`.
    pub(crate) fn set_hyperlink_propagation(&mut self, frame: u64, enabled: bool) {
        self.change_link_settings(frame, |frame| {
            frame.propagate_hyperlinks_to_parent = enabled;
        });
    }

    fn change_link_settings(&mut self, id: u64, change: impl FnOnce(&mut Frame)) {
        if let Some(frame) = self.widgets.get_mut(&id) {
            change(frame);
            let has_links = frame.may_have_links();
            self.index_link_frame(id, has_links);
        }
    }

    pub(super) fn sync_link_index(&mut self, id: u64, frame: &Frame) {
        self.index_link_frame(id, frame.may_have_links());
    }

    fn index_link_frame(&mut self, id: u64, has_links: bool) {
        if has_links {
            self.link_frames.insert(id);
        } else {
            self.link_frames.remove(&id);
        }
    }

    /// Frames whose texts may have links for the mouse.
    pub fn link_frames(&self) -> impl Iterator<Item = u64> + '_ {
        self.link_frames.iter().copied()
    }

    /// The frames whose scripts hear of a link in a text of `owner`.
    ///
    /// INFERRED from Blizzard's scrolling message frame: its texts are in a child without a
    /// link setting of its own, which hands links on to the message frame, and
    /// `SetHyperlinksEnabled(false)` on that one stops them.
    pub fn link_listeners(&self, owner: u64) -> Vec<u64> {
        let mut listeners = Vec::new();
        let mut current = Some(owner);
        while let Some((id, frame)) = current.and_then(|id| Some((id, self.widgets.get(&id)?))) {
            if frame.hyperlinks_enabled {
                listeners.push(id);
            }
            let goes_on = frame.propagate_hyperlinks_to_parent;
            current = frame.parent_id.filter(|parent| goes_on && *parent != id);
        }
        listeners
    }
}
