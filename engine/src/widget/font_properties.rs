//! Font property groups that a FontString can own instead of inheriting.

use super::{Frame, WidgetType};

/// A set of font property groups.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FontProperties(u16);

impl FontProperties {
    /// Font file, height and flags.
    pub const FONT: Self =
        Self(Self::FONT_FILE.0 | Self::FONT_HEIGHT.0 | Self::FONT_FLAGS.0);
    /// The three parts of `FONT`: a Font from XML can set one and inherit the others.
    pub const FONT_FILE: Self = Self(1 << 0);
    pub const FONT_HEIGHT: Self = Self(1 << 7);
    pub const FONT_FLAGS: Self = Self(1 << 8);
    pub const JUSTIFY_H: Self = Self(1 << 1);
    pub const JUSTIFY_V: Self = Self(1 << 2);
    pub const TEXT_COLOR: Self = Self(1 << 3);
    /// Shadow colour and offset share one group.
    pub const SHADOW: Self = Self(1 << 4);
    pub const SPACING: Self = Self(1 << 5);
    pub const INDENTED_WORD_WRAP: Self = Self(1 << 6);
    pub const ALL: Self = Self(0x1ff);

    pub fn contains(self, group: Self) -> bool {
        self.0 & group.0 == group.0
    }

    pub fn insert(&mut self, group: Self) {
        self.0 |= group.0;
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The groups of `self` that `other` does not have.
    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub fn bits(self) -> u16 {
        self.0
    }

    pub fn from_bits(bits: u16) -> Self {
        Self(bits & Self::ALL.0)
    }

    pub fn complement(self) -> Self {
        Self(Self::ALL.0 & !self.0)
    }
}

impl Frame {
    /// Screen units per unit of this frame, for laying out its text.
    pub fn text_layout_scale(&self) -> f32 {
        if self.effective_scale.is_finite() && self.effective_scale > 0.0 {
            self.effective_scale
        } else {
            1.0
        }
    }

    /// Whether later changes of the Font reach this frame. Measured for FontString and, in
    /// probe6, EditBox. INFERRED for the message frames.
    pub fn follows_font_object(&self) -> bool {
        matches!(
            self.widget_type,
            WidgetType::FontString
                | WidgetType::EditBox
                | WidgetType::MessageFrame
        )
    }

    /// Record a direct setter call: the linked Font no longer supplies `group`.
    pub fn own_font_property(&mut self, group: FontProperties) {
        if self.follows_font_object() {
            self.explicit_font_properties.insert(group);
        }
    }
}
