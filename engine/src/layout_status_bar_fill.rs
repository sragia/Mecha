//! Where the fill of a StatusBar is.
//!
//! `StatusBarRenderMode.Radial` works "by driving the managed texture's radial progress fill
//! percent instead of resizing the texture anchors" (Blizzard's API documentation). So a linear
//! bar keeps its texture on the filled part, and whatever is anchored to the texture, such as the
//! spark of a cast bar or predicted healing, moves with the value. INFERRED: the bar replaces the
//! points and the size that the texture had before.

use crate::LayoutRect;
use crate::widget::{Frame, WidgetRegistry};

// Enum.StatusBarFillStyle
const STANDARD_NO_RANGE_FILL: u8 = 1;
const CENTER: u8 = 2;
const REVERSE: u8 = 3;

/// The bar that places `frame` on its filled part.
pub(super) fn filled_bar<'a>(registry: &'a WidgetRegistry, frame: &Frame) -> Option<&'a Frame> {
    bar_of_texture(registry, frame).filter(|bar| !bar.statusbar_new_texture)
}

/// The bar that shows its value with `frame`.
pub(crate) fn bar_of_texture<'a>(registry: &'a WidgetRegistry, frame: &Frame) -> Option<&'a Frame> {
    let bar = registry.get(frame.parent_id?)?;
    (bar.statusbar_bar_id == Some(frame.id)).then_some(bar)
}

pub(super) fn status_bar_fill_rect(
    registry: &WidgetRegistry,
    frame: &Frame,
    bar_rect: LayoutRect,
) -> Option<LayoutRect> {
    let bar = filled_bar(registry, frame)?;
    if bar.statusbar_radial {
        return Some(bar_rect);
    }
    let vertical = bar.is_vertical_bar();
    let length = if vertical {
        bar_rect.height
    } else {
        bar_rect.width
    };
    let filled = length * status_bar_fill_fraction(bar, bar_rect);
    let reverse = bar.statusbar_reverse_fill || bar.statusbar_fill_style == REVERSE;
    // From the left end, or the top end of a vertical bar.
    let start = if bar.statusbar_fill_style == CENTER {
        (length - filled) / 2.0
    } else if reverse != vertical {
        length - filled
    } else {
        0.0
    };
    let mut rect = bar_rect;
    if vertical {
        rect.y += start;
        rect.height = filled;
    } else {
        rect.x += start;
        rect.width = filled;
    }
    Some(rect)
}

/// Where the shown value of a bar lies between its ends, from 0 to 1.
pub fn status_bar_value_fraction(bar: &Frame) -> f32 {
    if let Some(part) = bar.statusbar_held_part {
        return part;
    }
    let range = bar.statusbar_max - bar.statusbar_min;
    let fraction = if range > 0.0 {
        ((bar.statusbar_interpolated_value - bar.statusbar_min) / range) as f32
    } else if bar.statusbar_fill_style == STANDARD_NO_RANGE_FILL && bar.statusbar_max != 0.0 {
        // "if the range between the min and max values is zero instead render as-if the bar were
        // 100% full. If the min and max values are both zero, will render as 0% full"
        1.0
    } else {
        0.0
    };
    fraction.clamp(0.0, 1.0)
}

/// The filled part of a bar with this rect. MEASURED on 12.2.0.71601 (tests/render/reference):
/// the fill is a whole number of the bar's own units long.
pub fn status_bar_fill_fraction(bar: &Frame, bar_rect: LayoutRect) -> f32 {
    let fraction = status_bar_value_fraction(bar);
    let length = if bar.is_vertical_bar() {
        bar_rect.height
    } else {
        bar_rect.width
    };
    let units = length / bar.effective_scale;
    if units > 0.0 && units.is_finite() {
        ((fraction * units).round() / units).min(1.0)
    } else {
        fraction
    }
}
