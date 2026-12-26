//! Text with inline texture and atlas escapes (`|T...|t`, `|A...|a`).
//!
//! The client draws these escapes as images in the line and makes room for
//! them, so text after an icon moves right by the icon's width. Text runs and
//! icons are laid out here piece by piece: text pieces are shaped and drawn by
//! [`emit_text_quads`], icons become textured quads centered on their line.

use crate::render::inline_markup::{
    InlineIcon, InlineIconSource, InlinePiece, split_inline_markup,
};
use iced::{Point, Rectangle, Size};
use sim_render::links;

use super::text_emit::{emit_text_quads, lines_that_start_inside};
use super::{GlyphAtlas, next_pixel};
use crate::render::font::WowFontSystem;
use crate::render::shader::{BlendMode, FLAG_SNAP_X, FLAG_SNAP_Y, QuadBatch};
use crate::widget::TextJustify;

/// Text in one color, escapes included.
pub struct InlineTextRun<'a> {
    pub text: &'a str,
    pub color: [f32; 4],
}

/// Everything [`emit_inline_markup_quads`] needs besides the runs.
pub struct InlineTextRequest<'a> {
    pub runs: &'a [InlineTextRun<'a>],
    pub bounds: Rectangle,
    pub font_path: Option<&'a str>,
    /// Font size in screen pixels.
    pub font_size: f32,
    /// Screen pixels per UI unit, for the icon sizes and offsets the escapes
    /// give in UI units.
    pub icon_scale: f32,
    pub justify_h: TextJustify,
    pub justify_v: TextJustify,
    pub word_wrap: bool,
    pub max_lines: u32,
    /// End text that does not fit the bounds with "..." instead of letting it overflow.
    pub truncate: bool,
    /// Whether text goes on at a whole pixel after an icon.
    pub snap_icon_edge: bool,
    pub spacing: f32,
    pub smooth_scaling: bool,
    pub glyph_tex_index: i32,
    pub shadow_color: Option<[f32; 4]>,
    /// Physical pixels, y down.
    pub shadow_offset: (f32, f32),
    pub glyph_style: super::GlyphStyle,
    /// Alpha the icons are drawn with.
    pub alpha: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum InlineItem {
    Text { text: String, color: [f32; 4] },
    Icon(InlineIcon),
}

/// A laid-out item: its x within the line and its size in screen pixels.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlacedItem {
    pub(crate) item: InlineItem,
    /// The link whose label the item belongs to.
    pub(crate) link: Option<usize>,
    pub(crate) x: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct InlineLine {
    pub(crate) items: Vec<PlacedItem>,
    /// Without the space at which the line was wrapped.
    pub(crate) width: f32,
    /// The width of the space at the end of the items.
    pub(crate) space: f32,
    /// Whether the next line goes on with the same line of the text.
    pub(crate) is_wrapped: bool,
}

/// Text and icons in lines, as far as they are drawn.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct InlineText {
    pub(crate) lines: Vec<InlineLine>,
    /// Whether it ends with "..." because it has no room.
    pub(crate) truncated: bool,
}

impl InlineText {
    pub(crate) fn height(&self, line_height: f32, spacing: f32) -> f32 {
        let gaps = self.lines.len().saturating_sub(1) as f32;
        line_box_heights(&self.lines, line_height)
            .iter()
            .sum::<f32>()
            + gaps * spacing
    }
}

/// An item and where it is drawn.
pub(super) struct DrawnItem {
    item: InlineItem,
    pub(super) link: Option<usize>,
    pub(super) line: usize,
    pub(super) bounds: Rectangle,
}

/// Lay the runs out in lines and emit their glyph and icon quads.
///
/// R88e.6 verifies taller-icon line-height growth. R88f.L.2 verifies that
/// FontString drawing snaps each icon's absolute right edge and advances later text
/// from that cursor. Tooltip use remains UNKNOWN and does not enable the snap.
pub fn emit_inline_markup_quads(
    batch: &mut QuadBatch,
    font_system: &mut WowFontSystem,
    glyph_atlas: &mut GlyphAtlas,
    request: &InlineTextRequest<'_>,
) {
    font_system.set_raster_scale(glyph_atlas.raster_scale);
    for drawn in drawn_items(font_system, request) {
        match &drawn.item {
            InlineItem::Text { text, color } => emit_text_piece(
                batch,
                font_system,
                glyph_atlas,
                request,
                text,
                drawn.bounds,
                *color,
            ),
            InlineItem::Icon(icon) => {
                let start = batch.vertices.len();
                push_inline_icon(batch, icon, drawn.bounds, request.alpha);
                // MEASURED on 12.2.0.71601 (tests/render/reference): the
                // icon's edges are rounded to whole pixels.
                for vertex in &mut batch.vertices[start..] {
                    vertex.flags |= FLAG_SNAP_X | FLAG_SNAP_Y;
                }
            }
        }
    }
}

/// Lay the runs out in the font of the request.
pub(super) fn inline_text(
    font_system: &mut WowFontSystem,
    request: &InlineTextRequest<'_>,
) -> InlineText {
    let Some(line_height) = font_system.line_height(request.font_size, request.smooth_scaling)
    else {
        return InlineText::default();
    };
    let pixel = 1.0 / font_system.raster_scale();
    let letter = request.glyph_style.outline.advance_in_pixels() * pixel;
    layout_inline_runs(request, line_height, pixel, |text| {
        font_system.measure_text_advance(text, request.font_path, request.font_size)
            + text.chars().count() as f32 * letter
    })
}

/// Lay the runs out and place their items on the screen.
pub(super) fn drawn_items(
    font_system: &mut WowFontSystem,
    request: &InlineTextRequest<'_>,
) -> Vec<DrawnItem> {
    let Some(line_height) = font_system.line_height(request.font_size, request.smooth_scaling)
    else {
        return Vec::new();
    };
    let text = inline_text(font_system, request);
    let total_height = text.height(line_height, request.spacing);
    let heights = line_box_heights(&text.lines, line_height);
    let mut y = request.bounds.y
        + match request.justify_v {
            TextJustify::Left => 0.0,
            TextJustify::Center => (request.bounds.height - total_height) / 2.0,
            TextJustify::Right => request.bounds.height - total_height,
        };
    let mut drawn = Vec::new();
    for (index, (line, &height)) in text.lines.into_iter().zip(&heights).enumerate() {
        let x = line_start_x(request, line.width, font_system.raster_scale());
        for placed in line.items {
            let bounds = match &placed.item {
                InlineItem::Text { .. } => Rectangle::new(
                    Point::new(x + placed.x, y + (height - line_height) / 2.0),
                    Size::new(placed.width.max(1.0), line_height),
                ),
                // INFERRED simulator placement: mode 1 centers on the caller metric,
                // but the native default mode and the 0/1/2 mapping are UNKNOWN.
                InlineItem::Icon(icon) => Rectangle::new(
                    Point::new(
                        x + placed.x + icon.offset_x * request.icon_scale,
                        y + (height - placed.height) / 2.0 - icon.offset_y * request.icon_scale,
                    ),
                    Size::new(placed.width, placed.height),
                ),
            };
            drawn.push(DrawnItem {
                item: placed.item,
                link: placed.link,
                line: index,
                bounds,
            });
        }
        y += height + request.spacing;
    }
    drawn
}

/// Height of each laid-out line: the text's line height, or its tallest
/// icon when that is taller. R88e.6 verifies this height increase. The
/// centering here is simulator policy; the native default vertical mode is UNKNOWN.
pub(crate) fn line_box_heights(lines: &[InlineLine], line_height: f32) -> Vec<f32> {
    lines
        .iter()
        .map(|line| {
            line.items
                .iter()
                .filter(|placed| matches!(placed.item, InlineItem::Icon(_)))
                .fold(line_height, |height, placed| height.max(placed.height))
        })
        .collect()
}

/// Break the runs into lines and shorten them where the request asks for it. A line ends at a
/// line break and, with word wrap, before a word or icon that would cross the right edge of the
/// bounds. R88e.6 verifies that accepted icon width enters the wrap check.
/// `measure` gives the width of escape-free text, `pixel` is that of a physical pixel.
pub(crate) fn layout_inline_runs(
    request: &InlineTextRequest<'_>,
    line_height: f32,
    pixel: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> InlineText {
    let mut lines = break_runs(request, line_height, pixel, &mut measure);
    let mut truncated = false;
    if request.truncate {
        truncated = shorten(&mut lines, request, line_height, pixel, measure);
        let heights = line_box_heights(&lines, line_height);
        let inside = lines_that_start_inside(heights, request.spacing, request.bounds.height);
        lines.truncate(inside);
    } else if request.max_lines > 0 {
        lines.truncate(request.max_lines as usize);
    }
    InlineText { lines, truncated }
}

fn break_runs(
    request: &InlineTextRequest<'_>,
    line_height: f32,
    pixel: f32,
    measure: &mut impl FnMut(&str) -> f32,
) -> Vec<InlineLine> {
    let icon_line_height = line_height / request.icon_scale;
    let mut lines = vec![InlineLine::default()];
    for run in request.runs {
        let (_, changes) = sim_render::wow_markup::strip_markup_with_colors(run.text);
        let mut colors = RunColors {
            changes: &changes,
            position: 0,
            base: run.color,
            color: run.color,
        };
        for part in links::split(run.text, &links::links(run.text)) {
            for piece in split_inline_markup(part.text) {
                match piece {
                    InlinePiece::Text(text) => {
                        for (text, color) in colors.split(&text) {
                            for (index, paragraph) in text.split('\n').enumerate() {
                                if index > 0 {
                                    lines.push(InlineLine::default());
                                }
                                for chunk in text_chunks(paragraph, request, measure) {
                                    let item = PlacedItem {
                                        item: InlineItem::Text {
                                            text: chunk.to_string(),
                                            color,
                                        },
                                        link: part.link,
                                        x: 0.0,
                                        width: measure(chunk),
                                        height: 0.0,
                                    };
                                    let word = chunk.trim_end();
                                    let space = match chunk.len() - word.len() {
                                        0 => 0.0,
                                        _ => item.width - measure(word),
                                    };
                                    place(&mut lines, request, item, space);
                                }
                            }
                        }
                    }
                    InlinePiece::Icon(icon) => {
                        let (width, height) = icon.size(icon_line_height);
                        let item = PlacedItem {
                            item: InlineItem::Icon(icon),
                            link: part.link,
                            x: 0.0,
                            width: width * request.icon_scale,
                            height: height * request.icon_scale,
                        };
                        place(&mut lines, request, item, 0.0);
                        if request.snap_icon_edge {
                            let line = lines.last_mut().expect("layout keeps one line");
                            line.width = snapped(line.width, pixel);
                        }
                    }
                }
            }
        }
    }
    lines
}

/// The nearest whole pixel, with halves up.
fn snapped(x: f32, pixel: f32) -> f32 {
    (x / pixel + 0.5).floor() * pixel
}

/// The `|c` colors of a run, by position in its visible text.
struct RunColors<'a> {
    changes: &'a [sim_render::wow_markup::InlineColorChange],
    position: usize,
    base: [f32; 4],
    color: [f32; 4],
}

impl RunColors<'_> {
    /// The next visible text of the run in parts of one color.
    fn split<'t>(&mut self, text: &'t str) -> Vec<(&'t str, [f32; 4])> {
        let mut parts = Vec::new();
        let mut start = 0;
        for (index, _) in text.char_indices() {
            let before = self.color;
            while let Some(change) = self
                .changes
                .first()
                .filter(|change| change.scalar_position <= self.position)
            {
                self.color = change.rgb.map_or(self.base, |[r, g, b]| {
                    let [r, g, b] = [r, g, b].map(|byte| f32::from(byte) / 255.0);
                    [r, g, b, self.base[3]]
                });
                self.changes = &self.changes[1..];
            }
            if self.color != before && index > start {
                parts.push((&text[start..index], before));
                start = index;
            }
            self.position += 1;
        }
        if start < text.len() {
            parts.push((&text[start..], self.color));
        }
        parts
    }
}

/// The parts of a line that stay together: words, or letters where a word is too wide for a line
/// of its own.
fn text_chunks<'t>(
    text: &'t str,
    request: &InlineTextRequest<'_>,
    measure: &mut impl FnMut(&str) -> f32,
) -> Vec<&'t str> {
    if text.is_empty() {
        return Vec::new();
    }
    if !request.word_wrap || request.bounds.width <= 0.0 {
        return vec![text];
    }
    let mut chunks = Vec::new();
    for mut word in text.split_inclusive(char::is_whitespace) {
        while measure(word.trim_end()) > request.bounds.width + WRAP_TOLERANCE {
            let fits = |&(start, letter): &(usize, char)| {
                let end = start + letter.len_utf8();
                start == 0 || measure(&word[..end]) <= request.bounds.width
            };
            let end = word
                .char_indices()
                .take_while(fits)
                .last()
                .map_or(word.len(), |(start, letter)| start + letter.len_utf8());
            let (start, rest) = word.split_at(end);
            chunks.push(start);
            word = rest;
        }
        if !word.is_empty() {
            chunks.push(word);
        }
    }
    chunks
}

/// A region as wide as its text must not wrap it over a rounding error.
const WRAP_TOLERANCE: f32 = 0.01;

/// Put an item, which ends with a space of the given width, at the end of the text.
fn place(
    lines: &mut Vec<InlineLine>,
    request: &InlineTextRequest<'_>,
    mut item: PlacedItem,
    space: f32,
) {
    let line = lines.last_mut().expect("layout keeps one line");
    let is_space = space >= item.width;
    let right = line.width + item.width - space;
    let too_wide = right > request.bounds.width + WRAP_TOLERANCE;
    if request.word_wrap && !is_space && line.width > 0.0 && too_wide {
        line.is_wrapped = true;
        line.width -= line.space;
        lines.push(InlineLine::default());
    }
    let line = lines.last_mut().expect("layout keeps one line");
    line.space = if is_space { line.space + space } else { space };
    item.x = line.width;
    line.width += item.width;
    line.items.push(item);
}

/// End the text with "..." where it leaves the bounds or the line limit, and tell whether it does.
fn shorten(
    lines: &mut Vec<InlineLine>,
    request: &InlineTextRequest<'_>,
    line_height: f32,
    pixel: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> bool {
    // As in a text without icons: up to a pixel outside after rounding to pixels.
    let outline = request.glyph_style.outline.width_in_pixels() * pixel;
    let room = match request.bounds.width {
        width if width <= 0.0 => f32::INFINITY,
        width if request.word_wrap => width + WRAP_TOLERANCE,
        width => width - outline + pixel,
    };
    let mut needed = -request.spacing;
    let mut last = None;
    let heights = line_box_heights(lines, line_height);
    for (index, (line, height)) in lines.iter().zip(heights).enumerate() {
        needed += height + request.spacing;
        let too_many = if request.max_lines > 0 {
            index >= request.max_lines as usize
        } else {
            index > 0 && needed > request.bounds.height + (index + 1) as f32 * pixel
        };
        if too_many {
            last = Some(index - 1);
            break;
        }
        if !request.word_wrap && line.width > room {
            last = Some(index);
            break;
        }
    }
    let Some(last) = last else {
        return false;
    };
    lines.truncate(last + 1);
    end_with_dots(&mut lines[last], room, &mut measure);
    true
}

/// Drop letters and icons from the end of a line until the rest and three dots have room.
fn end_with_dots(line: &mut InlineLine, room: f32, measure: &mut impl FnMut(&str) -> f32) {
    const DOTS: &str = "...";
    line.is_wrapped = false;
    line.space = 0.0;
    let mut color = [1.0; 4];
    let mut dots = None;
    while let Some(last) = line.items.last_mut() {
        let end = last.x + last.width;
        match &mut last.item {
            InlineItem::Text { text, color: own } => {
                color = *own;
                let shortened = format!("{text}{DOTS}");
                let width = measure(&shortened);
                if last.x + width <= room {
                    *text = shortened;
                    last.width = width;
                    line.width = last.x + width;
                    return;
                }
                if text.pop().is_none() {
                    line.items.pop();
                }
            }
            InlineItem::Icon(_) => {
                let width = measure(DOTS);
                if end + width <= room {
                    dots = Some((end, width, last.link));
                    break;
                }
                line.items.pop();
            }
        }
    }
    let (x, width, link) = dots.unwrap_or_else(|| (0.0, measure(DOTS), None));
    line.items.push(PlacedItem {
        item: InlineItem::Text {
            text: DOTS.to_string(),
            color,
        },
        link,
        x,
        width,
        height: 0.0,
    });
    line.width = x + width;
}

/// Where a line starts, on a whole pixel in a FontString.
fn line_start_x(request: &InlineTextRequest<'_>, line_width: f32, pixels: f32) -> f32 {
    let outline = request.glyph_style.outline.width_in_pixels() / pixels;
    let room = (request.bounds.width - line_width - outline).max(0.0);
    let x = request.bounds.x
        + match request.justify_h {
            TextJustify::Left => 0.0,
            TextJustify::Center => room / 2.0,
            TextJustify::Right => room,
        };
    if request.snap_icon_edge {
        next_pixel(x * pixels) / pixels
    } else {
        x
    }
}

fn emit_text_piece(
    batch: &mut QuadBatch,
    font_system: &mut WowFontSystem,
    glyph_atlas: &mut GlyphAtlas,
    request: &InlineTextRequest<'_>,
    text: &str,
    bounds: Rectangle,
    color: [f32; 4],
) {
    emit_text_quads(
        batch,
        font_system,
        glyph_atlas,
        crate::render::glyph::StyledTextRequest {
            shape: crate::render::glyph::TextLayoutCacheRequest {
                text,
                bounds,
                font_path: request.font_path,
                font_size: request.font_size,
                word_wrap: false,
                max_lines: 0,
                spacing: 0.0,
                smooth_scaling: request.smooth_scaling,
                truncate: None,
            },
            style: crate::render::glyph::TextStyle {
                color,
                justify_h: TextJustify::Left,
                justify_v: TextJustify::Center,
                shadow: request.shadow_color,
                shadow_offset: request.shadow_offset,
                glyph_style: request.glyph_style,
                alpha_gradient: None,
            },
            pre_stripped: Some(text),
        },
        request.glyph_tex_index,
    );
}

/// Push the icon's textured quad. Its texture loads like any other texture
/// path; unknown atlas and file IDs draw no quad in this simulator, while
/// their native result remains UNKNOWN (R88d). R88f.L.2 verifies that the
/// FontString path snaps the absolute right edge while keeping this quad's width unchanged.
pub(crate) fn push_inline_icon(
    batch: &mut QuadBatch,
    icon: &InlineIcon,
    bounds: Rectangle,
    alpha: f32,
) {
    let [r, g, b] = icon.vertex_color.unwrap_or([1.0, 1.0, 1.0]);
    let tint = [r, g, b, alpha];
    match &icon.source {
        InlineIconSource::File(path) => push_file_icon(batch, path, icon.tex_coords, bounds, tint),
        InlineIconSource::FileId(id) => {
            if let Some(path) = crate::manifest_interface_data::get_texture_path(*id) {
                let path = format!("Interface\\{}", path.replace('/', "\\"));
                push_file_icon(batch, &path, icon.tex_coords, bounds, tint);
            }
        }
        InlineIconSource::Atlas(name) => {
            if let Some(lookup) = crate::atlas::get_render_atlas_info(name) {
                let info = lookup.info;
                // The atlas region gets a texture of its own, as for an atlas
                // set on a Texture, so filtering cannot bleed in its neighbours.
                let path = format!(
                    "{}@crop:{:.6},{:.6},{:.6},{:.6}",
                    info.file,
                    info.left_tex_coord,
                    info.right_tex_coord,
                    info.top_tex_coord,
                    info.bottom_tex_coord
                );
                batch.push_textured_path(bounds, &path, tint, BlendMode::Alpha);
            }
        }
    }
}

fn push_file_icon(
    batch: &mut QuadBatch,
    path: &str,
    tex_coords: Option<(f32, f32, f32, f32)>,
    bounds: Rectangle,
    tint: [f32; 4],
) {
    match tex_coords {
        Some((left, right, top, bottom)) => {
            let uvs = Rectangle::new(Point::new(left, top), Size::new(right - left, bottom - top));
            batch.push_textured_path_uv(bounds, uvs, path, tint, BlendMode::Alpha);
        }
        None => batch.push_textured_path(bounds, path, tint, BlendMode::Alpha),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request<'a>(
        runs: &'a [InlineTextRun<'a>],
        width: f32,
        word_wrap: bool,
    ) -> InlineTextRequest<'a> {
        InlineTextRequest {
            runs,
            bounds: Rectangle::new(Point::ORIGIN, Size::new(width, 100.0)),
            font_path: None,
            font_size: 24.0,
            icon_scale: 2.0,
            justify_h: TextJustify::Left,
            justify_v: TextJustify::Left,
            word_wrap,
            max_lines: 0,
            truncate: false,
            snap_icon_edge: false,
            spacing: 0.0,
            smooth_scaling: false,
            glyph_tex_index: 0,
            shadow_color: None,
            shadow_offset: (0.0, 0.0),
            glyph_style: super::super::GlyphStyle::default(),
            alpha: 1.0,
        }
    }

    /// Five pixels per character.
    fn measure(text: &str) -> f32 {
        text.chars().count() as f32 * 5.0
    }

    /// With lines of 29 and pixels of one unit.
    fn lines(request: &InlineTextRequest<'_>) -> Vec<InlineLine> {
        layout_inline_runs(request, 29.0, 1.0, measure).lines
    }

    /// Each line as text, with `*` for an icon.
    fn shown(request: &InlineTextRequest<'_>) -> Vec<String> {
        let text = |placed: &PlacedItem| match &placed.item {
            InlineItem::Text { text, .. } => text.clone(),
            InlineItem::Icon(_) => "*".to_string(),
        };
        lines(request)
            .iter()
            .map(|line| line.items.iter().map(text).collect())
            .collect()
    }

    fn summary(lines: &[InlineLine]) -> Vec<Vec<(String, f32, f32)>> {
        lines
            .iter()
            .map(|line| {
                line.items
                    .iter()
                    .map(|placed| {
                        let label = match &placed.item {
                            InlineItem::Text { text, .. } => text.clone(),
                            InlineItem::Icon(_) => "<icon>".to_string(),
                        };
                        (label, placed.x, placed.width)
                    })
                    .collect()
            })
            .collect()
    }

    // R88e.6 verifies width participation; the explicit-size outputs are INFERRED.
    #[test]
    fn icons_take_room_in_the_line() {
        let runs = [InlineTextRun {
            text: "|A:hud-backpack:14:14|a 3 |A:banker:0:0|a 2",
            color: [1.0; 4],
        }];
        let lines = lines(&request(&runs, 500.0, false));
        // 14 UI units at two pixels per unit; size 0 is the 29 px line of
        // the 24 px font.
        assert_eq!(
            summary(&lines),
            vec![vec![
                ("<icon>".into(), 0.0, 28.0),
                (" 3 ".into(), 28.0, 15.0),
                ("<icon>".into(), 43.0, 29.0),
                (" 2".into(), 72.0, 10.0),
            ]]
        );
        assert_eq!(lines[0].width, 82.0);
        let InlineItem::Icon(_) = &lines[0].items[0].item else {
            panic!("icon first");
        };
        assert_eq!(lines[0].items[0].height, 28.0);
    }

    // R88e.6 verifies line-height growth; the exact 32-unit size is INFERRED.
    #[test]
    fn a_tall_icon_raises_its_line() {
        let runs = [InlineTextRun {
            text: "a|T133784:32|t|nb",
            color: [1.0; 4],
        }];
        let lines = lines(&request(&runs, 500.0, false));
        assert_eq!(line_box_heights(&lines, 29.0), vec![64.0, 29.0]);
    }

    // R88e.6 verifies accepted icon width enters the wrap check; exact size is INFERRED.
    #[test]
    fn word_wrap_moves_an_icon_to_the_next_line() {
        let runs = [InlineTextRun {
            text: "abcd |T133784:10|t",
            color: [1.0; 4],
        }];
        let lines = lines(&request(&runs, 30.0, true));
        assert_eq!(
            summary(&lines),
            vec![
                vec![("abcd ".into(), 0.0, 25.0)],
                vec![("<icon>".into(), 0.0, 20.0)]
            ]
        );
    }

    // An icon of this text is 10 wide, as two letters.
    const ICON: &str = "|T133784:5|t";

    fn shown_in(text: &str, size: (f32, f32), change: fn(&mut InlineTextRequest<'_>)) -> String {
        let text = text.replace('*', ICON);
        let runs = [InlineTextRun {
            text: &text,
            color: [1.0; 4],
        }];
        let mut request = request(&runs, size.0, true);
        request.bounds.height = size.1;
        request.truncate = true;
        change(&mut request);
        shown(&request).join("/")
    }

    #[test]
    fn a_text_with_icons_ends_with_dots_where_it_has_no_room() {
        let in_one_line =
            |text, width| shown_in(text, (width, 29.0), |request| request.word_wrap = false);
        assert_eq!(in_one_line("*abcdefgh", 50.0), "*abcdefgh");
        assert_eq!(in_one_line("*abcdefgh", 45.0), "*abcd...");
        assert_eq!(in_one_line("abcdefgh*", 45.0), "abcdef...");
        assert_eq!(in_one_line("abc**ef", 40.0), "abc*...");
        assert_eq!(in_one_line("*abc", 12.0), "...");
    }

    #[test]
    fn a_wrapped_text_with_icons_ends_with_dots_in_the_last_line_that_has_room() {
        let wrapped = |text, height| shown_in(text, (40.0, height), |_| ());
        let text = "* one two three four";
        assert_eq!(wrapped(text, 116.0), "* one /two /three /four");
        assert_eq!(wrapped(text, 87.0), "* one /two /three...");
        assert_eq!(wrapped(text, 58.0), "* one /two ...");
        assert_eq!(wrapped(text, 5.0), "* on...");
        let limited = |text, max_lines: fn(&mut InlineTextRequest<'_>)| {
            shown_in(text, (40.0, 58.0), max_lines)
        };
        assert_eq!(limited(text, |request| request.max_lines = 1), "* on...");
        // The third line starts outside.
        let three = limited(text, |request| request.max_lines = 3);
        assert_eq!(three, "* one /two ");
    }

    #[test]
    fn a_word_too_long_for_a_line_breaks_between_its_letters() {
        let shown = shown_in("ab* cdefghijklmnop q", (30.0, 200.0), |_| ());
        assert_eq!(shown, "ab* /cdefgh/ijklmn/op q");
    }

    #[test]
    fn the_space_at_a_wrap_takes_no_room() {
        let runs = [InlineTextRun {
            text: "abcd efg",
            color: [1.0; 4],
        }];
        let lines = lines(&request(&runs, 20.0, true));
        let widths: Vec<_> = lines.iter().map(|line| line.width).collect();
        assert_eq!(widths, [20.0, 15.0]);
    }

    #[test]
    fn line_breaks_and_colored_runs_keep_their_order() {
        let runs = [
            InlineTextRun {
                text: "a|A:x:5:5|a",
                color: [1.0, 0.0, 0.0, 1.0],
            },
            InlineTextRun {
                text: "b\nc",
                color: [0.0, 1.0, 0.0, 1.0],
            },
        ];
        let lines = lines(&request(&runs, 500.0, false));
        assert_eq!(
            summary(&lines),
            vec![
                vec![
                    ("a".into(), 0.0, 5.0),
                    ("<icon>".into(), 5.0, 10.0),
                    ("b".into(), 15.0, 5.0)
                ],
                vec![("c".into(), 0.0, 5.0)],
            ]
        );
    }

    #[test]
    fn atlas_icon_uses_its_own_texture_region() {
        let mut batch = QuadBatch::new();
        let icon = split_inline_markup("|A:hud-backpack:14:14|a").remove(0);
        let InlinePiece::Icon(icon) = icon else {
            panic!("icon expected");
        };
        push_inline_icon(
            &mut batch,
            &icon,
            Rectangle::new(Point::ORIGIN, Size::new(14.0, 14.0)),
            1.0,
        );
        let lookup =
            crate::atlas::get_render_atlas_info("hud-backpack").expect("atlas in the table");
        assert_eq!(batch.texture_requests.len(), 1);
        assert!(
            batch.texture_requests[0]
                .path
                .starts_with(&format!("{}@crop:", lookup.info.file)),
            "{}",
            batch.texture_requests[0].path
        );
    }

    #[test]
    fn unknown_atlas_draws_nothing() {
        let mut batch = QuadBatch::new();
        let InlinePiece::Icon(icon) =
            split_inline_markup("|A:no-such-atlas-anywhere:14:14|a").remove(0)
        else {
            panic!("icon expected");
        };
        push_inline_icon(
            &mut batch,
            &icon,
            Rectangle::new(Point::ORIGIN, Size::new(14.0, 14.0)),
            1.0,
        );
        assert!(batch.vertices.is_empty());
    }
}
