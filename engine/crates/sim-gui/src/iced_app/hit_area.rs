//! Where the pointer can reach a frame.
//!
//! A Line is not hit in its layout rect. VERIFIED (clean-room 154): its area is a
//! rectangle along the set segment, `D` = thickness x effective scale + hit
//! thickness wide, `D / 2` past each end, edges included, both ends necessary.
//! UNKNOWN: the axis of coincident ends (here: screen x).

use std::f32::consts::FRAC_1_SQRT_2;

use iced::{Point, Rectangle, Size};
use wow_ui_sim::LayoutRect;
use wow_ui_sim::render::texture::UI_SCALE;
use wow_ui_sim::widget::{Frame, WidgetRegistry, WidgetType};

use super::frame_collect::scaled_hit_rect_insets;
use super::quad_builders_line::{set_line_ends, set_thickness};

/// The pointer area of a Line, in screen pixels.
struct LineHit {
    start: Point,
    end: Point,
    width: f32,
}

impl LineHit {
    fn of(registry: &WidgetRegistry, line: &Frame) -> Option<Self> {
        let (start, end) = set_line_ends(line, registry)?;
        Some(Self {
            start: start.into(),
            end: end.into(),
            width: set_thickness(line) + line.line_hit_thickness * UI_SCALE,
        })
    }

    fn contains(&self, point: Point) -> bool {
        let (dx, dy) = (self.end.x - self.start.x, self.end.y - self.start.y);
        let length = dx.hypot(dy);
        let (ux, uy) = if length > 0.0 {
            (dx / length, dy / length)
        } else {
            (1.0, 0.0)
        };
        let (px, py) = (point.x - self.start.x, point.y - self.start.y);
        let along = px * ux + py * uy;
        let across = py * ux - px * uy;
        let half = self.width / 2.0;
        along >= -half && along <= length + half && across.abs() <= half
    }

    /// A rect for the hit grid that holds the whole area.
    fn bounds(&self) -> Rectangle {
        // A corner is at most D / sqrt(2) from its end. One pixel more, because
        // `Rectangle::contains` excludes the far edges.
        let reach = self.width * FRAC_1_SQRT_2 + 1.0;
        let left = self.start.x.min(self.end.x) - reach;
        let top = self.start.y.min(self.end.y) - reach;
        let right = self.start.x.max(self.end.x) + reach;
        let bottom = self.start.y.max(self.end.y) + reach;
        Rectangle::new(Point::new(left, top), Size::new(right - left, bottom - top))
    }
}

/// The screen rect the hit grid holds for a frame. A Line without both ends has
/// none.
pub(super) fn hit_grid_rect(
    registry: &WidgetRegistry,
    id: u64,
    rect: LayoutRect,
) -> Option<Rectangle> {
    let frame = registry.get(id)?;
    if frame.widget_type == WidgetType::Line {
        return LineHit::of(registry, frame).map(|hit| hit.bounds());
    }
    let (left, right, top, bottom) = scaled_hit_rect_insets(frame);
    Some(Rectangle::new(
        Point::new((rect.x + left) * UI_SCALE, (rect.y + top) * UI_SCALE),
        Size::new(
            (rect.width - left - right).max(0.0) * UI_SCALE,
            (rect.height - top - bottom).max(0.0) * UI_SCALE,
        ),
    ))
}

/// The precise test behind the grid rect. Only a Line has an area smaller than
/// its grid rect; every other frame passes.
pub(super) fn passes_line_test(registry: &WidgetRegistry, frame: &Frame, point: Point) -> bool {
    frame.widget_type != WidgetType::Line || line_contains(registry, frame, point)
}

/// Whether the pointer area of the Line `line` holds `point`.
pub(super) fn line_contains(registry: &WidgetRegistry, line: &Frame, point: Point) -> bool {
    LineHit::of(registry, line).is_some_and(|hit| hit.contains(point))
}
