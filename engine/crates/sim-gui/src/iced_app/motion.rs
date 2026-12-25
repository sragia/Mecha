//! Where a region shows while animations move, turn or stretch it or a frame around it.

use iced::{Point, Rectangle, Size};

use wow_ui_sim::LayoutRect;
use wow_ui_sim::render::QuadVertex;
use wow_ui_sim::render::shader::{FLAG_SNAP_X, FLAG_SNAP_Y};
use wow_ui_sim::render::texture::UI_SCALE;
use wow_ui_sim::widget::motion::{Motion, Origin, Stretch};
use wow_ui_sim::widget::{Frame, TextJustify, WidgetRegistry, WidgetType};

use super::layout::anchor_position;
use super::strata_emit::{layout_rect_to_screen_rect, line_endpoint_bounds};

/// Takes a point of the canvas to `linear * point + offset`. Y points down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Transform {
    linear: [[f32; 2]; 2],
    offset: [f32; 2],
}

impl Transform {
    pub const STILL: Self = Self::shift([0.0; 2]);

    const fn shift(offset: [f32; 2]) -> Self {
        Self {
            linear: [[1.0, 0.0], [0.0, 1.0]],
            offset,
        }
    }

    /// The change around `centre`, which stays where it is.
    fn about(centre: [f32; 2], linear: [[f32; 2]; 2]) -> Self {
        let [x, y] = apply(linear, centre);
        Self {
            linear,
            offset: [centre[0] - x, centre[1] - y],
        }
    }

    pub fn point(&self, at: [f32; 2]) -> [f32; 2] {
        let [x, y] = apply(self.linear, at);
        [x + self.offset[0], y + self.offset[1]]
    }

    pub fn move_points(&self, vertices: &mut [QuadVertex]) {
        if *self != Self::STILL {
            for vertex in vertices {
                vertex.position = self.point(vertex.position);
            }
        }
    }

    /// The upright box around a rectangle that was moved.
    pub fn box_around(&self, rect: Rectangle) -> Rectangle {
        if self.is_shift() {
            let [x, y] = self.point([rect.x, rect.y]);
            return Rectangle::new(Point::new(x, y), rect.size());
        }
        let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
        let corners = [
            [rect.x, rect.y],
            [right, rect.y],
            [right, bottom],
            [rect.x, bottom],
        ]
        .map(|corner| self.point(corner));
        let low = |axis: usize| (corners.iter().map(|at| at[axis])).fold(f32::INFINITY, f32::min);
        let high =
            |axis: usize| (corners.iter().map(|at| at[axis])).fold(f32::NEG_INFINITY, f32::max);
        Rectangle::new(
            Point::new(low(0), low(1)),
            Size::new(high(0) - low(0), high(1) - low(1)),
        )
    }

    /// This change first, `outer` afterwards.
    fn then(self, outer: Self) -> Self {
        let [[a, b], [c, d]] = self.linear;
        let (across, down) = (apply(outer.linear, [a, c]), apply(outer.linear, [b, d]));
        Self {
            linear: [[across[0], down[0]], [across[1], down[1]]],
            offset: outer.point(self.offset),
        }
    }

    /// None for a change that leaves nothing of the size.
    pub fn inverse(&self) -> Option<Self> {
        let [[a, b], [c, d]] = self.linear;
        let determinant = a * d - b * c;
        if !determinant.is_normal() {
            return None;
        }
        let linear = [
            [d / determinant, -b / determinant],
            [-c / determinant, a / determinant],
        ];
        let [x, y] = apply(linear, self.offset);
        Some(Self {
            linear,
            offset: [-x, -y],
        })
    }

    fn is_shift(&self) -> bool {
        self.linear == Self::STILL.linear
    }

    /// Whether rectangles stay upright and the right way round.
    pub fn is_upright(&self) -> bool {
        let [[across, b], [c, down]] = self.linear;
        b == 0.0 && c == 0.0 && across > 0.0 && down > 0.0
    }
}

fn apply(linear: [[f32; 2]; 2], [x, y]: [f32; 2]) -> [f32; 2] {
    linear.map(|[across, down]| across * x + down * y)
}

/// Where animations show a region that they move, or that is inside a frame that they move.
pub(super) fn animated_place(registry: &WidgetRegistry, id: u64) -> Option<Transform> {
    if !registry.has_motions() {
        return None;
    }
    let mut place = None;
    let mut next = registry.get(id);
    while let Some(region) = next {
        if let Some(own) = own_place(registry, region) {
            place = Some(place.map_or(own, |inner: Transform| inner.then(own)));
        }
        next = region.parent_id.and_then(|parent| registry.get(parent));
    }
    place
}

fn own_place(registry: &WidgetRegistry, region: &Frame) -> Option<Transform> {
    let motions: Vec<&Motion> = registry.motions_of(region.id).collect();
    if motions.is_empty() {
        return None;
    }
    let bounds = layout_bounds(registry, region)?;
    let scale = region.effective_scale * UI_SCALE;
    let stretch_origin = |stretch: &Stretch| match region.widget_type {
        WidgetType::FontString => justified_point(bounds, region),
        _ => origin_in(bounds, stretch.origin, scale),
    };
    let stretches = (motions.iter())
        .filter(|_| !stretches_font(region))
        .flat_map(|motion| &motion.stretches)
        .map(|stretch| stretched_about(stretch_origin(stretch), stretch));
    let turns = (motions.iter().flat_map(|motion| &motion.turns))
        .map(|turn| turned_about(origin_in(bounds, turn.origin, scale), turn.radians));
    let shifts = (motions.iter()).map(|motion| shifted_by(motion.offset, scale));
    (stretches.chain(turns).chain(shifts))
        .reduce(Transform::then)
        .filter(|place| *place != Transform::STILL)
}

fn layout_bounds(registry: &WidgetRegistry, region: &Frame) -> Option<Rectangle> {
    let rect = match region.widget_type {
        WidgetType::Line => line_endpoint_bounds(region, registry),
        _ => region.layout_rect,
    };
    let rect = wow_ui_sim::layout::apply_scroll_offsets(registry, region.id, rect?);
    Some(layout_rect_to_screen_rect(rect))
}

fn origin_in(bounds: Rectangle, origin: Origin, scale: f32) -> [f32; 2] {
    let Rectangle {
        x,
        y,
        width,
        height,
    } = bounds;
    let (x, y) = anchor_position(origin.point, x, y, width, height);
    let [right, up] = origin.offset;
    [x + right * scale, y - up * scale]
}

fn stretched_about(centre: [f32; 2], stretch: &Stretch) -> Transform {
    let [across, down] = stretch.factor;
    Transform::about(centre, [[across, 0.0], [0.0, down]])
}

/// Counterclockwise, with y pointing down.
fn turned_about(centre: [f32; 2], radians: f32) -> Transform {
    let (sin, cos) = radians.sin_cos();
    Transform::about(centre, [[cos, sin], [-sin, cos]])
}

fn shifted_by([right, up]: [f32; 2], scale: f32) -> Transform {
    Transform::shift([right * scale, -up * scale])
}

/// "Scale animations apply to the height of the font" by default, and otherwise "to the vertices"
/// (Blizzard's API documentation, `FontStringScaleAnimationMode`).
fn stretches_font(region: &Frame) -> bool {
    const FONT_SIZE: u8 = 0;
    region.widget_type == WidgetType::FontString
        && region.font_string_scale_animation_mode == FONT_SIZE
}

/// "The direction of scaling respects horizontal and vertical justification settings (eg. text at
/// the bottom-right scaling up grows toward the top-left)" (the same documentation).
fn justified_point(bounds: Rectangle, fontstring: &Frame) -> [f32; 2] {
    let share = |justify| match justify {
        TextJustify::Left => 0.0,
        TextJustify::Center => 0.5,
        TextJustify::Right => 1.0,
    };
    [
        bounds.x + bounds.width * share(fontstring.justify_h),
        bounds.y + bounds.height * share(fontstring.justify_v),
    ]
}

/// How much higher animations make the font of a FontString. INFERRED: its text is laid out again
/// in its own box, and that box only grows with the frames around it.
pub(super) fn font_stretch(registry: &WidgetRegistry, fontstring: &Frame) -> f32 {
    if !registry.has_motions() || !stretches_font(fontstring) {
        return 1.0;
    }
    let own: f32 = (registry.motions_of(fontstring.id))
        .flat_map(|motion| &motion.stretches)
        .map(|stretch| stretch.factor[1])
        .product();
    let around = animated_place(registry, fontstring.id).filter(|place| place.is_upright());
    own * around.map_or(1.0, |place| place.linear[1][1])
}

/// Whether a region looks best when it is drawn at its new place right away: text stays sharp, and
/// slices keep their rounding to pixels.
pub(super) fn can_be_drawn_at(region: &Frame, place: &Transform) -> bool {
    // A Line is drawn between its ends, whatever its box is.
    let shifted = place.is_shift() && region.widget_type != WidgetType::Line;
    shifted || place.is_upright() && stretches_font(region)
}

/// Where animations show a layout rectangle of a region, as the upright box around it.
pub(super) fn animated_rect(registry: &WidgetRegistry, id: u64, rect: LayoutRect) -> LayoutRect {
    let Some(place) = animated_place(registry, id) else {
        return rect;
    };
    let shown = place.box_around(layout_rect_to_screen_rect(rect));
    LayoutRect {
        x: shown.x / UI_SCALE,
        y: shown.y / UI_SCALE,
        width: shown.width / UI_SCALE,
        height: shown.height / UI_SCALE,
    }
}

/// Take what was drawn for the layout place of a region to where animations show it.
///
/// MEASURED on 12.2.0.71601 (tests/render/reference): the corners of a turned texture are rounded
/// to pixels one by one, and the pieces of one keep their place.
pub(super) fn move_vertices(vertices: &mut [QuadVertex], place: &Transform) {
    place.move_points(vertices);
    if !place.is_upright() && vertices.len() != 4 {
        for vertex in vertices {
            vertex.flags &= !(FLAG_SNAP_X | FLAG_SNAP_Y);
        }
    }
}

/// From where a texture draws its vertices, before they go to `place`, to the layout place of a
/// mask, and back. None when animations leave nothing of the mask.
pub(super) fn ways_to_mask(
    registry: &WidgetRegistry,
    place: &Transform,
    mask: u64,
) -> Option<[Transform; 2]> {
    let mask_place = animated_place(registry, mask).unwrap_or(Transform::STILL);
    if mask_place == *place {
        return Some([Transform::STILL; 2]);
    }
    let there = place.then(mask_place.inverse()?);
    Some([there, mask_place.then(place.inverse()?)])
}

/// Whether animations turn a mask against its texture.
pub(super) fn has_turned_mask(registry: &WidgetRegistry, place: &Transform, masks: &[u64]) -> bool {
    let is_turned = |&mask: &u64| {
        ways_to_mask(registry, place, mask).is_some_and(|[there, _]| !there.is_upright())
    };
    registry.has_motions() && masks.iter().any(is_turned)
}

/// What LineScale and LineTranslation do to a line, seen along it: it starts at zero, runs to
/// `length` on the x axis and has half its thickness on either side.
///
/// INFERRED from Blizzard's flight paths, which grow from their start with the origin LEFT.
pub(super) fn place_along_line(
    registry: &WidgetRegistry,
    line: &Frame,
    length: f32,
    thickness: f32,
) -> Transform {
    let bounds = Rectangle::new(
        Point::new(0.0, -thickness / 2.0),
        Size::new(length, thickness),
    );
    let scale = line.effective_scale * UI_SCALE;
    let stretches = (registry.motions_of(line.id))
        .flat_map(|motion| &motion.line_stretches)
        .map(|stretch| stretched_about(origin_in(bounds, stretch.origin, scale), stretch));
    let shifts = registry.motions_of(line.id);
    let shifts = shifts.map(|motion| shifted_by(motion.line_offset, scale));
    (stretches.chain(shifts))
        .reduce(Transform::then)
        .unwrap_or(Transform::STILL)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn around(point: [f32; 2], factor: [f32; 2]) -> Transform {
        let [across, down] = factor;
        Transform::about(point, [[across, 0.0], [0.0, down]])
    }

    #[test]
    fn changes_follow_each_other_and_their_inverse_leads_back() {
        let quarter = turned_about([10.0, 10.0], std::f32::consts::FRAC_PI_2);
        let there = around([0.0, 0.0], [2.0, 4.0])
            .then(quarter)
            .then(Transform::shift([1.0, 0.0]));
        let close = |[x, y]: [f32; 2], to: [f32; 2]| {
            assert!(
                (x - to[0]).abs() < 0.001 && (y - to[1]).abs() < 0.001,
                "{x} {y}"
            );
        };
        // To (20, 10), then to the top of the turn, then one to the right.
        close(there.point([10.0, 2.5]), [11.0, 0.0]);
        close(there.inverse().unwrap().point([11.0, 0.0]), [10.0, 2.5]);
        assert_eq!(around([5.0, 5.0], [0.0, 1.0]).inverse(), None);
    }

    #[test]
    fn a_box_holds_the_moved_rectangle() {
        let rect = Rectangle::new(Point::new(0.0, 0.0), Size::new(20.0, 10.0));
        let upside_down = around([0.0, 0.0], [1.0, -1.0]);
        let below = Rectangle::new(Point::new(0.0, -10.0), rect.size());
        assert_eq!(upside_down.box_around(rect), below);
        assert!(!upside_down.is_upright());
    }
}
