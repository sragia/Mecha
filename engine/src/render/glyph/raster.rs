//! Glyph bitmaps as the client draws them.
//!
//! MEASURED on 12.2.0.71601 (tests/render/reference): glyphs are FreeType's
//! unhinted outlines at a whole pixel size with 16 levels of coverage. An
//! outlined glyph and its outline are one picture, tinted together.

use cosmic_text::{CacheKey, CacheKeyFlags, SwashContent};
use swash::zeno::{Command, Format, Mask, Origin, PathData, Placement, Point};

use crate::render::font::WowFontSystem;
use crate::widget::TextOutline;

/// How a font string draws its glyphs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct GlyphStyle {
    pub outline: TextOutline,
    pub monochrome: bool,
}

impl From<TextOutline> for GlyphStyle {
    fn from(outline: TextOutline) -> Self {
        Self {
            outline,
            monochrome: false,
        }
    }
}

impl GlyphStyle {
    pub fn of(frame: &crate::widget::Frame) -> Self {
        Self {
            outline: frame.font_outline,
            monochrome: frame.font_flags.0 & crate::widget::FontFlags::MONOCHROME != 0,
        }
    }

    fn radius(self) -> usize {
        match self.outline {
            TextOutline::None => 0,
            TextOutline::Outline => 1,
            TextOutline::ThickOutline => 2,
        }
    }
}

/// A picture and where it goes: its left edge right of the pen and its top
/// edge above the baseline, in pixels.
pub(super) struct GlyphImage {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    pub content: SwashContent,
}

/// Coverage of 0 to 255 per pixel.
struct Coverage {
    placement: Placement,
    data: Vec<u8>,
}

impl WowFontSystem {
    pub(super) fn glyph_image(&mut self, key: CacheKey, style: GlyphStyle) -> Option<GlyphImage> {
        // Slanted by cosmic-text because the family has no italic face, and
        // colour glyphs: neither is a plain outline.
        let outline = (!key.flags.contains(CacheKeyFlags::FAKE_ITALIC))
            .then(|| self.glyph_outline(key))
            .flatten();
        let Some(path) = outline else {
            let image = self
                .swash_cache
                .get_image(&mut self.font_system, key)
                .as_ref()?;
            return Some(GlyphImage {
                left: image.placement.left,
                top: image.placement.top,
                width: image.placement.width,
                height: image.placement.height,
                data: image.data.clone(),
                content: image.content,
            });
        };
        let mut coverage = if style.monochrome {
            one_bit_coverage(&path)
        } else {
            let (data, placement) = Mask::new(&path[..])
                .format(Format::Alpha)
                .origin(Origin::BottomLeft)
                // Makes zeno work out the size first: without it, the placement's
                // top is the glyph's bottom edge.
                .inspect(|_, _, _| {})
                .render();
            Coverage { placement, data }
        };
        let radius = style.radius();
        if radius > 0 {
            return Some(outlined_image(&coverage, radius, style.monochrome));
        }
        for value in &mut coverage.data {
            *value = sixteen_levels(*value);
        }
        Some(GlyphImage {
            left: coverage.placement.left,
            top: coverage.placement.top,
            width: coverage.placement.width,
            height: coverage.placement.height,
            data: coverage.data,
            content: SwashContent::Mask,
        })
    }

    /// The right edge of a glyph's bitmap in pixels from the pen.
    pub(crate) fn glyph_right(&mut self, key: CacheKey) -> Option<i32> {
        let points = self
            .glyph_outline(key)?
            .into_iter()
            .flat_map(command_points)
            .map(|point| point.x)
            .reduce(f32::max)?;
        Some(points.ceil() as i32)
    }

    /// The glyph's outline in pixels, y up, its points on FreeType's 1/64 pixel
    /// grid. `None` for colour glyphs.
    fn glyph_outline(&mut self, key: CacheKey) -> Option<Vec<Command>> {
        let size = f32::from_bits(key.font_size_bits);
        let font = self.font_system.get_font(key.font_id, key.font_weight)?;
        let font = font.as_swash();
        let weight = u32::from_be_bytes(*b"wght");
        let mut builder = self.scale_context.builder(font).size(size).hint(false);
        if let Some(axis) = font.variations().find_by_tag(weight) {
            builder = builder.variations(std::iter::once(swash::Setting {
                tag: weight,
                value: f32::from(key.font_weight.0).clamp(axis.min_value(), axis.max_value()),
            }));
        }
        let mut scaler = builder.build();
        if scaler.has_color_outlines() || scaler.has_color_bitmaps() {
            return None;
        }
        let outline = scaler.scale_outline(key.glyph_id)?;
        let (x, y) = (key.x_bin.as_float(), key.y_bin.as_float());
        let grid = |value: f32| (value * 64.0).round() / 64.0;
        let place = |point: Point| Point::new(grid(point.x + x), grid(point.y + y));
        Some(
            outline
                .path()
                .commands()
                .map(|command| match command {
                    Command::MoveTo(to) => Command::MoveTo(place(to)),
                    Command::LineTo(to) => Command::LineTo(place(to)),
                    Command::QuadTo(a, to) => Command::QuadTo(place(a), place(to)),
                    Command::CurveTo(a, b, to) => Command::CurveTo(place(a), place(b), place(to)),
                    Command::Close => Command::Close,
                })
                .collect(),
        )
    }
}

fn command_points(command: Command) -> impl Iterator<Item = Point> {
    let points = match command {
        Command::MoveTo(to) | Command::LineTo(to) => [Some(to), None, None],
        Command::QuadTo(a, to) => [Some(a), Some(to), None],
        Command::CurveTo(a, b, to) => [Some(a), Some(b), Some(to)],
        Command::Close => [None; 3],
    };
    points.into_iter().flatten()
}

fn sixteen_levels(coverage: u8) -> u8 {
    (coverage >> 4) * 17
}

/// The straight edges of a path, close enough to its curves for whole pixels,
/// contour by contour.
fn contours(path: &[Command]) -> Vec<Vec<(Point, Point)>> {
    const STEPS: u16 = 16;
    let (mut contours, mut edges) = (Vec::new(), Vec::new());
    let (mut start, mut at) = (Point::ZERO, Point::ZERO);
    let mut finish = |edges: &mut Vec<(Point, Point)>, at: Point, start: Point| {
        if !edges.is_empty() {
            edges.push((at, start));
            contours.push(std::mem::take(edges));
        }
    };
    for command in path {
        let curve = match *command {
            Command::MoveTo(to) => {
                finish(&mut edges, at, start);
                (start, at) = (to, to);
                continue;
            }
            Command::Close => {
                finish(&mut edges, at, start);
                at = start;
                continue;
            }
            Command::LineTo(to) => {
                edges.push((at, to));
                at = to;
                continue;
            }
            Command::QuadTo(a, to) => [
                at,
                at + (a - at) * (2.0 / 3.0),
                to + (a - to) * (2.0 / 3.0),
                to,
            ],
            Command::CurveTo(a, b, to) => [at, a, b, to],
        };
        for step in 1..=STEPS {
            let t = f32::from(step) / f32::from(STEPS);
            let s = 1.0 - t;
            let next = curve[0] * (s * s * s)
                + curve[1] * (3.0 * s * s * t)
                + curve[2] * (3.0 * s * t * t)
                + curve[3] * (t * t * t);
            edges.push((at, next));
            at = next;
        }
    }
    finish(&mut edges, at, start);
    contours
}

/// MONOCHROME, as FreeType's monochrome rasteriser draws an unhinted outline: a
/// pixel is set when its centre is inside. A stroke that misses every centre
/// sets the pixel before it, unless it is only the tip of a stroke.
fn one_bit_coverage(path: &[Command]) -> Coverage {
    let contours = contours(path);
    let mut points = path.iter().copied().flat_map(command_points);
    let Some(first) = points.next() else {
        return Coverage {
            placement: Placement::default(),
            data: Vec::new(),
        };
    };
    let (low, high) = points.fold((first, first), |(low, high), point| {
        (
            Point::new(low.x.min(point.x), low.y.min(point.y)),
            Point::new(high.x.max(point.x), high.y.max(point.y)),
        )
    });
    let (left, width) = one_bit_box(low.x, high.x);
    let (bottom, height) = one_bit_box(low.y, high.y);
    let mut set = vec![false; width * height];
    for row in 0..height {
        for span in inside_spans(&contours, bottom as f32 + row as f32 + 0.5, |point| {
            (point.x, point.y)
        }) {
            for column in span.pixels(left, width, |column| set[row * width + column]) {
                set[row * width + column] = true;
            }
        }
    }
    for column in 0..width {
        for span in inside_spans(&contours, left as f32 + column as f32 + 0.5, |point| {
            (point.y, point.x)
        }) {
            // The rows have set the pixels whose centres are inside.
            if span.misses_centres() {
                for row in span.pixels(bottom, height, |row| set[row * width + column]) {
                    set[row * width + column] = true;
                }
            }
        }
    }
    let data = set
        .chunks_exact(width)
        .rev()
        .flatten()
        .map(|set| if *set { u8::MAX } else { 0 })
        .collect();
    Coverage {
        placement: Placement {
            // MEASURED: the bitmap goes to the pixel that holds the outline's
            // left edge, even where the bitmap begins at the next one.
            left: low.x.floor() as i32,
            top: bottom + height as i32,
            width: width as u32,
            height: height as u32,
        },
        data,
    }
}

/// First pixel and length of a one bit picture: the pixels whose centres are in
/// the range, or the one that holds its middle.
fn one_bit_box(low: f32, high: f32) -> (i32, usize) {
    let (first, end) = ((low - 0.5).ceil() as i32, (high - 0.5).floor() as i32 + 1);
    if end > first {
        (first, (end - first) as usize)
    } else {
        (((low + high) / 2.0).floor() as i32, 1)
    }
}

/// Part of a line that is inside an outline.
struct Span {
    from: f32,
    to: f32,
    /// The outline turns back before the next line on one side.
    tip: bool,
}

impl Span {
    fn misses_centres(&self) -> bool {
        (self.from - 0.5).ceil() > (self.to - 0.5).floor()
    }

    /// The pixels to set of the `length` ones from `first` on.
    fn pixels(
        &self,
        first: i32,
        length: usize,
        is_set: impl Fn(usize) -> bool,
    ) -> std::ops::Range<usize> {
        let index = |pixel: f32| pixel as i32 - first;
        let (low, high) = (
            index((self.from - 0.5).ceil()),
            index((self.to - 0.5).floor()),
        );
        if high >= low {
            return low.max(0) as usize..((high + 1).max(0) as usize).min(length);
        }
        let holds = |pixel: i32| (0..length as i32).contains(&pixel);
        let (pixel, other) = if holds(high) {
            (high, low)
        } else {
            (low, high)
        };
        if self.tip || !holds(pixel) || holds(other) && is_set(other as usize) {
            return 0..0;
        }
        pixel as usize..pixel as usize + 1
    }
}

/// Where a line at `level` runs inside the outline, by the non-zero rule.
/// `along` gives a point as (position on the line, position across it).
fn inside_spans(
    contours: &[Vec<(Point, Point)>],
    level: f32,
    along: impl Fn(Point) -> (f32, f32),
) -> Vec<Span> {
    struct Crossing {
        at: f32,
        direction: i32,
        contour: usize,
        edge: usize,
    }
    let mut crossings = Vec::new();
    for (contour, edges) in contours.iter().enumerate() {
        for (edge, (from, to)) in edges.iter().enumerate() {
            let ((a, from), (b, to)) = (along(*from), along(*to));
            let direction =
                i32::from(from <= level && to > level) - i32::from(to <= level && from > level);
            if direction != 0 {
                let at = a + (b - a) * (level - from) / (to - from);
                crossings.push(Crossing {
                    at,
                    direction,
                    contour,
                    edge,
                });
            }
        }
    }
    // How far the outline goes from the line between one crossing and another,
    // when it does not cross the line in between.
    let reach = |from: &Crossing, to: &Crossing| {
        let edges = &contours[from.contour];
        let (mut edge, mut reach) = (from.edge, 0.0_f32);
        loop {
            reach = reach.max((along(edges[edge].1).1 - level).abs());
            edge = (edge + 1) % edges.len();
            if edge == to.edge {
                return Some(reach);
            }
            if crossings
                .iter()
                .any(|other| other.contour == from.contour && other.edge == edge)
            {
                return None;
            }
        }
    };
    let is_tip = |a: &Crossing, b: &Crossing| {
        let wide = (b.at - a.at).abs() >= 0.5;
        a.contour == b.contour
            && [reach(a, b), reach(b, a)]
                .into_iter()
                .flatten()
                .any(|reach| reach < 1.0 && !(wide && reach >= 0.5))
    };
    let mut order: Vec<&Crossing> = crossings.iter().collect();
    order.sort_by(|a, b| a.at.total_cmp(&b.at));
    let (mut spans, mut winding, mut start) = (Vec::new(), 0, None);
    for crossing in order {
        let first = *start.get_or_insert(crossing);
        winding += crossing.direction;
        if winding == 0 {
            spans.push(Span {
                from: first.at,
                to: crossing.at,
                tip: is_tip(first, crossing),
            });
            start = None;
        }
    }
    spans
}

/// The glyph in white on its black outline.
///
/// The outline reaches `radius` pixels around every pixel the glyph touches.
/// Its opacity follows from how many pixels of the 3x3 block around a pixel
/// belong to the outlined shape: (2n - 3) / 15.
fn outlined_image(glyph: &Coverage, radius: usize, solid: bool) -> GlyphImage {
    let source_width = glyph.placement.width as usize;
    let width = source_width + 2 * radius;
    let height = glyph.placement.height as usize + 2 * radius;
    let mut shape = vec![false; width * height];
    for (index, _) in glyph
        .data
        .iter()
        .enumerate()
        .filter(|(_, value)| **value > 0)
    {
        let (x, y) = (index % source_width, index / source_width);
        for row in y..=y + 2 * radius {
            shape[row * width + x..=row * width + x + 2 * radius].fill(true);
        }
    }
    let alpha = |x: usize, y: usize| {
        let covered = (y.saturating_sub(1)..(y + 2).min(height))
            .flat_map(|row| {
                let columns = x.saturating_sub(1)..(x + 2).min(width);
                columns.map(move |column| row * width + column)
            })
            .filter(|index| shape[*index])
            .count();
        (2 * covered).saturating_sub(3).min(15) as u8 * 17
    };
    let mut data = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let inner = x
                .checked_sub(radius)
                .filter(|x| *x < source_width)
                .zip(y.checked_sub(radius))
                .and_then(|(x, y)| glyph.data.get(y * source_width + x).copied())
                .unwrap_or(0);
            let opacity = match (shape[y * width + x], inner > 0 || solid) {
                (false, _) => 0,
                (true, true) => u8::MAX,
                (true, false) => alpha(x, y),
            };
            // MEASURED: one of 255 less than in a glyph without an outline.
            let shade = sixteen_levels(inner.saturating_sub(u8::from(!solid)));
            data.extend([shade, shade, shade, opacity]);
        }
    }
    let radius = radius as i32;
    GlyphImage {
        // MEASURED: the picture starts at the pen, so the glyph itself moves
        // right by the outline. A thick outline also sits a pixel higher.
        left: glyph.placement.left,
        top: glyph.placement.top + radius + (radius - 1),
        width: width as u32,
        height: height as u32,
        data,
        content: SwashContent::Color,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(from: f32, to: f32) -> Vec<Command> {
        vec![
            Command::MoveTo(Point::new(from, 0.0)),
            Command::LineTo(Point::new(from, 3.0)),
            Command::LineTo(Point::new(to, 3.0)),
            Command::LineTo(Point::new(to, 0.0)),
            Command::Close,
        ]
    }

    #[test]
    fn one_bit_glyphs_keep_strokes_thinner_than_a_pixel_without_their_tips() {
        for (from, to, pixels) in [(0.6, 0.9, 1), (0.1, 0.3, 1), (0.2, 1.2, 3)] {
            let coverage = one_bit_coverage(&square(from, to));
            let set = coverage.data.iter().filter(|value| **value > 0).count();
            assert_eq!(set, pixels, "stroke from {from} to {to}");
        }
    }

    #[test]
    fn outline_is_opaque_at_the_glyph_and_fades_outside() {
        let coverage = Coverage {
            placement: Placement {
                left: 2,
                top: 5,
                width: 1,
                height: 1,
            },
            data: vec![200],
        };
        let image = outlined_image(&coverage, 1, false);
        assert_eq!((image.left, image.top), (2, 6));
        assert_eq!((image.width, image.height), (3, 3));
        // A corner has four pixels of the shape around it, an edge six.
        assert_eq!(&image.data[..8], [0, 0, 0, 85, 0, 0, 0, 153]);
        assert_eq!(&image.data[16..20], [204, 204, 204, 255]);
    }
}
