//! The regions that a widget itself works with, such as the textures and the text of a button.
//! The client keeps them apart from the fields of the Lua object: only a `parentKey` in the XML
//! makes a field. See docs/specs/button-regions.md.

/// The FontString with the text of a button. The names of the places are those of the XML elements.
pub const BUTTON_TEXT: &str = "ButtonText";

/// Which region has which place. A region can have several.
#[derive(Clone, Debug, Default)]
pub struct NativeRegions(Vec<(&'static str, u64)>);

impl NativeRegions {
    pub fn get(&self, place: &str) -> Option<u64> {
        let mut places = self.0.iter();
        places.find(|(name, _)| *name == place).map(|&(_, id)| id)
    }

    /// Gives the region that had the place before.
    pub fn put(&mut self, place: &'static str, region: u64) -> Option<u64> {
        let old = self.remove(place);
        self.0.push((place, region));
        old
    }

    pub fn remove(&mut self, place: &str) -> Option<u64> {
        let index = self.0.iter().position(|(name, _)| *name == place)?;
        Some(self.0.remove(index).1)
    }

    /// A region that gets another parent loses its places: MEASURED on Retail (wowless,
    /// `addon/Wowless/test.lua`).
    pub fn forget(&mut self, region: u64) {
        self.0.retain(|&(_, id)| id != region);
    }

    /// The first place of a region.
    pub fn place_of(&self, region: u64) -> Option<&'static str> {
        let mut places = self.0.iter();
        places.find(|&&(_, id)| id == region).map(|&(name, _)| name)
    }

    /// Take the regions of another widget for the places that are still empty.
    pub fn adopt(&mut self, other: Self) {
        for (place, region) in other.0 {
            if self.get(place).is_none() {
                self.0.push((place, region));
            }
        }
    }

    pub(super) fn storage_bytes(&self) -> usize {
        self.0.capacity() * std::mem::size_of::<(&'static str, u64)>()
    }
}

/// What the textures of a button show: the place for its state, and the texture that is visible.
#[derive(Clone, Copy, Debug)]
pub struct ShownState {
    pub place: &'static str,
    pub texture: Option<u64>,
}

impl Default for ShownState {
    fn default() -> Self {
        Self {
            place: "NormalTexture",
            texture: None,
        }
    }
}
