//! Font property groups that a frame with text can own instead of inheriting.

use super::{Frame, WidgetType};
use crate::render::font::LineRule;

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
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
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
=======
    /// The line rule of the text of this frame, for a size in units of
    /// `px_per_unit` screen pixels.
    pub fn line_rule(&self, px_per_unit: f32) -> LineRule {
        LineRule::new(self.font_string_exact_line_height, px_per_unit)
    }

    /// `SetSmoothScaling` and XML `smoothScaling`. Only `true` changes the line
    /// rule: `false` does not turn the pixel rounding on again (answer 211).
    pub fn set_smooth_scaling(&mut self, enabled: bool) {
        self.font_string_smooth_scaling = enabled;
        self.font_string_exact_line_height |= enabled;
    }

    /// [`Self::line_rule`] for a size that is measured in frame units before
    /// the text scale, on a screen of `ppu` pixels per unit.
    pub fn measured_line_rule(&self, ppu: f32) -> LineRule {
        self.line_rule(ppu * self.effective_scale * self.text_scale as f32)
    }

    /// The spacing this widget stores for a given `spacing`. A FontString stores
    /// 0 for a negative one, also from its Font object, which keeps the negative
    /// value itself (answer 277 a).
    pub fn stored_line_spacing(&self, spacing: f32) -> f32 {
        match self.widget_type {
            WidgetType::FontString => spacing.max(0.0),
            _ => spacing,
        }
    }

    /// The line spacing in the units of measurement, which the text scale
    /// multiplies afterwards: the text scale does not apply to the spacing
    /// (answer 213).
    pub fn spacing_before_text_scale(&self) -> f32 {
        self.text_line_spacing / (self.text_scale as f32).max(f32::MIN_POSITIVE)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    }

    /// Record a direct setter call: the linked Font no longer supplies `group`.
    /// A message frame has one style group for both justifications, which
    /// `SetJustifyH` ends (VERIFIED for Retail and Mists MessageFrame).
    /// INFERRED: `SetJustifyV` ends it too.
    pub fn own_font_property(&mut self, group: FontProperties) {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        if self.follows_font_object() {
            self.explicit_font_properties.insert(group);
=======
        let justify = group == FontProperties::JUSTIFY_H || group == FontProperties::JUSTIFY_V;
        match self.widget_type {
            WidgetType::FontString | WidgetType::EditBox => {
                self.explicit_font_properties.insert(group);
            }
            WidgetType::MessageFrame if justify => {
                self.explicit_font_properties
                    .insert(FontProperties::JUSTIFY_H);
                self.explicit_font_properties
                    .insert(FontProperties::JUSTIFY_V);
            }
            _ => {}
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        }
    }
}
