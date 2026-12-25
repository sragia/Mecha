//! Which textures and lines a mask cuts, because they look different when the mask moves or
//! changes, whatever strata they are in.
use super::WidgetRegistry;
use rustc_hash::FxHashSet;

impl WidgetRegistry {
    pub(crate) fn add_mask_texture(&mut self, texture: u64, mask: u64) {
        let Some(frame) = self.widgets.get(&texture) else {
            return;
        };
        let mut masks = frame.mask_textures.clone();
        if !masks.contains(&mask) {
            masks.push(mask);
        }
        self.set_mask_textures(texture, masks);
    }

    /// Replace the masks of a texture.
    pub(crate) fn set_mask_textures(&mut self, texture: u64, masks: Vec<u64>) {
        let Some(frame) = self.widgets.get_mut(&texture) else {
            return;
        };
        for mask in &frame.mask_textures {
            if let Some(users) = self.mask_users.get_mut(mask) {
                users.remove(&texture);
            }
        }
        for mask in &masks {
            self.mask_users.entry(*mask).or_default().insert(texture);
        }
        frame.mask_textures = masks;
        self.record_visual_dirty(texture);
    }

    /// A change of a frame around a mask can move the mask.
    pub(super) fn add_textures_of_changed_masks(&self, changed: &mut FxHashSet<u64>) {
        let is_changed = |mask: u64| {
            let around = |id: &u64| self.widgets.get(id).and_then(|frame| frame.parent_id);
            std::iter::successors(Some(mask), around).any(|id| changed.contains(&id))
        };
        let textures: Vec<u64> = (self.mask_users.iter())
            .filter(|(mask, users)| !users.is_empty() && is_changed(**mask))
            .flat_map(|(_, users)| users.iter().copied())
            .collect();
        changed.extend(textures);
    }
}
