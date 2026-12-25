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

use super::GlyphAtlas;
use super::text_emit::emit_text_quads;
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
    pub(crate) width: f32,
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
    snap_icon_edge: bool,
) {
    font_system.set_raster_scale(glyph_atlas.raster_scale);
    for drawn in drawn_items(font_system, request, snap_icon_edge) {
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

/// Lay the runs out and place their items on the screen.
pub(super) fn drawn_items(
    font_system: &mut WowFontSystem,
    request: &InlineTextRequest<'_>,
    snap_icon_edge: bool,
) -> Vec<DrawnItem> {
    let Some(line_height) = font_system.line_height(request.font_size, request.smooth_scaling)
    else {
        return Vec::new();
    };
    let mut lines = layout_inline_runs(request, line_height, |text| {
        font_system.measure_text_advance(text, request.font_path, request.font_size)
    });
    if request.max_lines > 0 {
        lines.truncate(request.max_lines as usize);
    }
    let heights = line_box_heights(&lines, line_height);
    let total_height =
        heights.iter().sum::<f32>() + lines.len().saturating_sub(1) as f32 * request.spacing;
    let mut y = request.bounds.y
        + match request.justify_v {
            TextJustify::Left => 0.0,
            TextJustify::Center => (request.bounds.height - total_height) / 2.0,
            TextJustify::Right => request.bounds.height - total_height,
        };
    let mut drawn = Vec::new();
    for (index, (line, &height)) in lines.into_iter().zip(&heights).enumerate() {
        let x = line_start_x(request.bounds, request.justify_h, line.width);
        let mut cursor = x;
        for placed in line.items {
            let item_x = if snap_icon_edge { cursor } else { x + placed.x };
            let bounds = match &placed.item {
                InlineItem::Text { .. } => {
                    cursor += placed.width;
                    Rectangle::new(
                        Point::new(item_x, y + (height - line_height) / 2.0),
                        Size::new(placed.width.max(1.0), line_height),
                    )
                }
                InlineItem::Icon(icon) => {
                    cursor =
                        crate::render::inline_markup::snap_icon_right_edge(item_x, placed.width);
                    // INFERRED simulator placement: mode 1 centers on the caller metric,
                    // but the native default mode and the 0/1/2 mapping are UNKNOWN.
                    Rectangle::new(
                        Point::new(
                            item_x + icon.offset_x * request.icon_scale,
                            y + (height - placed.height) / 2.0 - icon.offset_y * request.icon_scale,
                        ),
                        Size::new(placed.width, placed.height),
                    )
                }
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

/// Break the runs into lines. A line ends at a line break and, with word
/// wrap, before a word or icon that would cross the right edge of the
/// bounds. R88e.6 verifies that accepted icon width enters the wrap check.
/// `measure` gives the pixel width of escape-free text.
pub(crate) fn layout_inline_runs(
    request: &InlineTextRequest<'_>,
    line_height: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> Vec<InlineLine> {
    let line_height = line_height / request.icon_scale;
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
                                for chunk in text_chunks(paragraph, request.word_wrap) {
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
                                    let breakable = !chunk.trim().is_empty();
                                    place(&mut lines, request, breakable, item);
                                }
                            }
                        }
                    }
                    InlinePiece::Icon(icon) => {
                        let (width, height) = icon.size(line_height);
                        let item = PlacedItem {
                            item: InlineItem::Icon(icon),
                            link: part.link,
                            x: 0.0,
                            width: width * request.icon_scale,
                            height: height * request.icon_scale,
                        };
                        place(&mut lines, request, true, item);
                    }
                }
            }
        }
    }
    lines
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

fn text_chunks(text: &str, word_wrap: bool) -> Vec<&str> {
    if text.is_empty() {
        Vec::new()
    } else if word_wrap {
        text.split_inclusive(char::is_whitespace).collect()
    } else {
        vec![text]
    }
}

fn place(
    lines: &mut Vec<InlineLine>,
    request: &InlineTextRequest<'_>,
    breakable: bool,
    mut item: PlacedItem,
) {
    let line = lines.last_mut().expect("layout keeps one line");
    let too_wide = line.width + item.width > request.bounds.width;
    if request.word_wrap && breakable && line.width > 0.0 && too_wide {
        lines.push(InlineLine::default());
    }
    let line = lines.last_mut().expect("layout keeps one line");
    item.x = line.width;
    line.width += item.width;
    line.items.push(item);
}

fn line_start_x(bounds: Rectangle, justify_h: TextJustify, line_width: f32) -> f32 {
    match justify_h {
        TextJustify::Left => bounds.x,
        TextJustify::Center => bounds.x + ((bounds.width - line_width) / 2.0).max(0.0),
        TextJustify::Right => bounds.x + (bounds.width - line_width).max(0.0),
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
        let lines = layout_inline_runs(&request(&runs, 500.0, false), 29.0, measure);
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
        let lines = layout_inline_runs(&request(&runs, 500.0, false), 29.0, measure);
        assert_eq!(line_box_heights(&lines, 29.0), vec![64.0, 29.0]);
    }

    // R88e.6 verifies accepted icon width enters the wrap check; exact size is INFERRED.
    #[test]
    fn word_wrap_moves_an_icon_to_the_next_line() {
        let runs = [InlineTextRun {
            text: "abcd |T133784:10|t",
            color: [1.0; 4],
        }];
        let lines = layout_inline_runs(&request(&runs, 30.0, true), 29.0, measure);
        assert_eq!(
            summary(&lines),
            vec![
                vec![("abcd ".into(), 0.0, 25.0)],
                vec![("<icon>".into(), 0.0, 20.0)]
            ]
        );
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
        let lines = layout_inline_runs(&request(&runs, 500.0, false), 29.0, measure);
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
