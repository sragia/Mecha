//! What running animations do to the place of a region on the screen.
//!
//! INFERRED: animations move the picture only. The layout of the region, frames that are anchored
//! to it and the mouse keep its own place, and a frame takes everything inside it along
//! (LoadingSpinnerTemplate turns a frame that holds two textures).
use super::AnchorPoint;

/// The place that a turn or a change of size leaves where it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Origin {
    /// A point of the region's own rectangle.
    pub point: AnchorPoint,
    /// From there, in units of the region, y up.
    pub offset: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    pub origin: Origin,
    /// Counterclockwise.
    pub radians: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub origin: Origin,
    pub factor: [f32; 2],
}

/// The part of one animation group in the place of one region: first the changes of size, then
/// the turns, then the move.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Motion {
    /// In units of the region, y up.
    pub offset: [f32; 2],
    pub turns: Vec<Turn>,
    pub stretches: Vec<Stretch>,
    /// The same along and across a Line, whose start is the left end.
    pub line_offset: [f32; 2],
    pub line_stretches: Vec<Stretch>,
    /// Added to the texture coordinates, for a pattern that wanders through its region.
    pub texture_shift: [f32; 2],
}

impl Motion {
    pub fn is_still(&self) -> bool {
        *self == Self::default()
    }
}
