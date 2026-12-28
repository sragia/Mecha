use std::borrow::Cow;
use std::collections::hash_map::Entry;

use iced::Rectangle;

use super::{
    CachedLayoutRun, GlyphAtlas, GlyphCacheEmitRequest, GlyphStyle, ShapeCacheEntry,
    TextShapeRequest, emit_glyphs_from_cache, extract_layout_runs, shape_cache_hash,
    shape_text_to_runs, shape_width,
};
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
use crate::render::font::{WowFontSystem, spaced_text_height};
=======
use crate::render::font::{LineRule, WowFontSystem, line_height, line_metrics};
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
use crate::render::shader::QuadBatch;
use crate::widget::TextJustify;

/// Emit text quads into a QuadBatch.
///
/// Shapes the text, rasterizes glyphs into the atlas, and pushes textured quads.
/// The glyph atlas texture must be uploaded separately via `GlyphAtlas::texture_data()`.
pub fn emit_text_quads(
    batch: &mut QuadBatch,
    font_system: &mut WowFontSystem,
    glyph_atlas: &mut GlyphAtlas,
    request: StyledTextRequest<'_>,
    glyph_tex_index: i32,
) {
    emit_colored_text_quads(
        batch,
        font_system,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        TextLayoutCacheRequest {
            text: &stripped,
            ..shape
        },
    );
    let style = &request.style;
    let pass = TextPassContext {
        runs: &layout.runs,
        bounds,
        y_offset: vertical_text_offset(style.justify_v, bounds.height, layout.total_height),
        justify_h: style.justify_h,
        glyph_style: style.glyph_style,
=======
        glyph_atlas,
        request,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        glyph_tex_index,
        &[],
    );
}

/// [`emit_text_quads`] for text whose color escapes the caller has already
/// read into `colors`.
pub(super) fn emit_colored_text_quads(
    batch: &mut QuadBatch,
    font_system: &mut WowFontSystem,
    glyph_atlas: &mut GlyphAtlas,
    request: StyledTextRequest<'_>,
    glyph_tex_index: i32,
    colors: &[sim_render::wow_markup::InlineColorChange],
) {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    emit_shadow_text_pass(
        batch,
        glyph_atlas,
        font_system,
        pass,
        style.shadow,
        style.shadow_offset,
    );
    emit_text_pass(
        batch,
        glyph_atlas,
        font_system,
        pass,
        style.color,
        (0.0, 0.0),
=======
    let Some(stripped) = paintable_text(&request.shape, request.pre_stripped) else {
        return;
    };
    let bounds = request.shape.bounds;
    let shape = TextLayoutCacheRequest {
        text: &stripped,
        ..request.shape
    };
    let layout = cached_text_layout(glyph_atlas, font_system, shape);
    let pass = TextPassContext {
        glyph_tex_index,
        ..styled_text_pass(bounds, &layout, &request.style, glyph_atlas.raster_scale)
    };
    paint_styled_text(
        batch,
        glyph_atlas,
        font_system,
        &pass,
        &request.style,
        colors,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    );
}

pub struct StyledTextRequest<'a> {
    pub shape: TextLayoutCacheRequest<'a>,
    pub style: TextStyle,
    pub pre_stripped: Option<&'a str>,
}

pub struct TextStyle {
    pub color: [f32; 4],
    pub shadow: Option<[f32; 4]>,
    /// Physical pixels, y down.
    pub shadow_offset: (f32, f32),
    pub glyph_style: GlyphStyle,
    pub justify_h: TextJustify,
    pub justify_v: TextJustify,
    pub alpha_gradient: Option<crate::widget::AlphaGradient>,
}

pub fn emit_styled_text_quads(
    batch: &mut QuadBatch,
    font_system: &mut WowFontSystem,
    glyph_atlas: &mut GlyphAtlas,
    request: StyledTextRequest<'_>,
) {
    let bounds = request.shape.bounds;
    let (shape, style) = (request.shape, request.style);
    let Some((layout, colors)) =
        laid_out_styled_text(glyph_atlas, font_system, shape, request.pre_stripped)
    else {
        return;
    };
    let pass = styled_text_pass(bounds, &layout, &style, glyph_atlas.raster_scale);
    paint_styled_text(batch, glyph_atlas, font_system, &pass, &style, &colors);
}

/// The layout of the text a styled request draws and its `|c` changes, or
/// `None` when it draws nothing.
pub(super) fn laid_out_styled_text(
    glyph_atlas: &mut GlyphAtlas,
    font_system: &mut WowFontSystem,
    shape: TextLayoutCacheRequest<'_>,
    pre_stripped: Option<&str>,
) -> Option<(
    CachedTextLayout,
    Vec<sim_render::wow_markup::InlineColorChange>,
)> {
    if !can_emit_text(shape.text, shape.bounds, shape.font_size) {
        return None;
    }
    let (visible, colors) = styled_visible_text(
        shape.text,
        pre_stripped,
        &glyph_atlas.item_quality_overrides,
    );
    if visible.is_empty() {
        return None;
    }
    let shape = TextLayoutCacheRequest {
        text: &visible,
        ..shape
    };
    let layout = cached_text_layout(glyph_atlas, font_system, shape);
    Some((layout, colors))
}

fn styled_visible_text<'a>(
    text: &'a str,
    pre_stripped: Option<&'a str>,
    overrides: &sim_render::wow_markup::QualityOverrides,
) -> (Cow<'a, str>, Vec<sim_render::wow_markup::InlineColorChange>) {
    if text.contains("|c") {
        let (visible, colors) = sim_render::wow_markup::strip_markup_with_colors(text, overrides);
        (Cow::Owned(visible), colors)
    } else {
        (stripped_text(text, pre_stripped), Vec::new())
    }
}

fn styled_text_pass<'a>(
    bounds: Rectangle,
    layout: &'a CachedTextLayout,
    style: &TextStyle,
    raster_scale: f32,
) -> TextPassContext<'a> {
    TextPassContext {
        runs: &layout.runs,
        bounds,
        y_offset: vertical_text_offset(style.justify_v, bounds.height, layout.total_height)
            + outline_drop(style.outline) / raster_scale,
        justify_h: style.justify_h,
        glyph_style: style.glyph_style,
        glyph_tex_index: crate::render::shader::GLYPH_ATLAS_TEX_INDEX,
        alpha_gradient: style.alpha_gradient,
    }
}

fn paint_styled_text(
    batch: &mut QuadBatch,
    glyph_atlas: &mut GlyphAtlas,
    font_system: &mut WowFontSystem,
    pass: &TextPassContext<'_>,
    style: &TextStyle,
    colors: &[sim_render::wow_markup::InlineColorChange],
) {
    emit_shadow_text_pass(
        batch,
        glyph_atlas,
        font_system,
        pass,
        style.shadow,
        style.shadow_offset,
    );
    let paint = TextPaint::inline(style.color, colors);
    emit_glyph_paint(batch, glyph_atlas, font_system, pass, paint);
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
fn can_emit_text(text: &str, bounds: Rectangle, font_size: f32) -> bool {
    !text.is_empty() && bounds.height > 0.0 && font_size.is_finite() && font_size > 0.0
=======
/// Geometry settings and current paint for an already prepared full-content buffer.
pub struct PreparedBufferTextRequest<'a> {
    pub buffer: &'a cosmic_text::Buffer,
    pub bounds: Rectangle,
    pub spacing: f32,
    /// The line rule `buffer` was shaped with.
    pub rule: LineRule,
    pub justify_h: TextJustify,
    pub justify_v: TextJustify,
    pub color: [f32; 4],
    pub glyph_tex_index: i32,
    pub shadow_color: Option<[f32; 4]>,
    pub shadow_offset: (f32, f32),
    pub outline: crate::widget::TextOutline,
}

fn prepared_total_height(request: &PreparedBufferTextRequest<'_>) -> f32 {
    let line_height = request.buffer.metrics().line_height;
    shaped_text_total_height(request.buffer, None, 0, line_height, request.spacing)
}

/// Emit every prepared run without reshaping or limiting it to the viewport.
/// The caller clips the emitted quads after full-content alignment.
pub fn emit_prepared_buffer_text_quads(
    batch: &mut QuadBatch,
    font_system: &mut WowFontSystem,
    glyph_atlas: &mut GlyphAtlas,
    request: PreparedBufferTextRequest<'_>,
) {
    let runs = extract_layout_runs(
        font_system,
        request.buffer,
        None,
        0,
        request.spacing,
        glyph_atlas.raster_scale,
        request.rule,
    );
    let total_height = prepared_total_height(&request);
    let pass = TextPassContext {
        runs: &runs,
        bounds: request.bounds,
        y_offset: vertical_text_offset(request.justify_v, request.bounds.height, total_height)
            + outline_drop(request.outline) / glyph_atlas.raster_scale,
        justify_h: request.justify_h,
        glyph_tex_index: request.glyph_tex_index,
        alpha_gradient: None,
    };
    paint_prepared_text(batch, glyph_atlas, font_system, &pass, &request);
}

fn paint_prepared_text(
    batch: &mut QuadBatch,
    glyph_atlas: &mut GlyphAtlas,
    font_system: &mut WowFontSystem,
    pass: &TextPassContext<'_>,
    request: &PreparedBufferTextRequest<'_>,
) {
    emit_outline_text_pass(
        batch,
        glyph_atlas,
        font_system,
        pass,
        request.outline,
        request.color[3],
    );
    emit_shadow_text_pass(
        batch,
        glyph_atlas,
        font_system,
        pass,
        request.shadow_color,
        request.shadow_offset,
    );
    emit_text_pass(
        batch,
        glyph_atlas,
        font_system,
        pass,
        request.color,
        (0.0, 0.0),
    );
}

/// The text to shape, or `None` when the request draws nothing.
fn paintable_text<'a>(
    shape: &TextLayoutCacheRequest<'a>,
    pre_stripped: Option<&'a str>,
) -> Option<Cow<'a, str>> {
    if !can_emit_text(shape.text, shape.bounds, shape.font_size) {
        return None;
    }
    Some(stripped_text(shape.text, pre_stripped)).filter(|text| !text.is_empty())
}

fn can_emit_text(text: &str, bounds: Rectangle, font_size: f32) -> bool {
    !text.is_empty() && bounds.height > 0.0 && line_height(font_size, LineRule::Exact).is_some()
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

fn stripped_text<'a>(text: &'a str, pre_stripped: Option<&'a str>) -> Cow<'a, str> {
    match pre_stripped {
        Some(stripped) => Cow::Borrowed(stripped),
        None => Cow::Owned(crate::render::strip_wow_markup(text)),
    }
}

pub(super) struct CachedTextLayout {
    pub(super) runs: Vec<CachedLayoutRun>,
    pub(super) total_height: f32,
}

pub struct TextLayoutCacheRequest<'a> {
    pub text: &'a str,
    pub font_path: Option<&'a str>,
    pub font_size: f32,
    pub bounds: Rectangle,
    pub word_wrap: bool,
    pub max_lines: u32,
    pub spacing: f32,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    pub smooth_scaling: bool,
    /// End text that does not fit the bounds with "..." instead of letting it
    /// overflow. Holds the outline, which takes room.
    pub truncate: Option<crate::widget::TextOutline>,
=======
    pub rule: LineRule,
    /// Indented-wrap offset in the units of `bounds`, or zero.
    pub indent: f32,
}

impl<'a> TextLayoutCacheRequest<'a> {
    pub(super) fn shape(&self) -> TextShapeRequest<'a> {
        let line = line_metrics(self.font_size, self.spacing, self.rule);
        TextShapeRequest {
            text: self.text,
            font_path: self.font_path,
            font_size: self.font_size,
            bounds_width: self.bounds.width,
            bounds_height: self.bounds.height,
            word_wrap: self.word_wrap,
            max_lines: self.max_lines,
            spacing: line.map_or(0.0, |line| line.spacing),
            rule: self.rule,
            indent: self.indent,
        }
    }
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

fn cached_text_layout(
    glyph_atlas: &mut GlyphAtlas,
    font_system: &mut WowFontSystem,
    request: TextLayoutCacheRequest<'_>,
) -> CachedTextLayout {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    let key = shape_cache_hash(
        request.text,
        request.font_path,
        request.font_size,
        shape_width(request.word_wrap, request.bounds.width),
        request.bounds.height,
        request.max_lines,
        request.spacing,
        request.smooth_scaling,
        request.truncate,
    );
    populate_text_layout_cache(glyph_atlas, font_system, key, request);
=======
    let shape = request.shape();
    let key = shape_cache_hash(&shape);
    populate_text_layout_cache(glyph_atlas, font_system, key, shape);
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    let entry = glyph_atlas
        .shape_cache
        .get_mut(&key)
        .expect("text cache entry");
    entry.last_used = glyph_atlas.shape_cache_generation;
    CachedTextLayout {
        runs: entry.runs.clone(),
        total_height: entry.total_height,
    }
}

fn populate_text_layout_cache(
    glyph_atlas: &mut GlyphAtlas,
    font_system: &mut WowFontSystem,
    key: u64,
    shape: TextShapeRequest<'_>,
) {
    let Entry::Vacant(entry) = glyph_atlas.shape_cache.entry(key) else {
        return;
    };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    font_system.set_raster_scale(glyph_atlas.raster_scale);
    let drawn = shape_as_drawn(font_system, &request);
    entry.insert(ShapeCacheEntry {
        runs: extract_layout_runs(
            font_system,
            &drawn.buffer,
            drawn.lines,
            request.spacing,
            glyph_atlas.raster_scale,
        ),
        total_height: drawn.height,
=======
    let (max_lines, spacing, rule) = (shape.max_lines, shape.spacing, shape.rule);
    let (shaped, total_height) = shape_text_to_runs(font_system, shape);
    let runs = extract_layout_runs(
        font_system,
        &shaped.head,
        shaped.tail.as_ref(),
        max_lines,
        spacing,
        glyph_atlas.raster_scale,
        rule,
    );
    entry.insert(ShapeCacheEntry {
        runs,
        total_height,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        last_used: glyph_atlas.shape_cache_generation,
    });
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// A visible text as it is drawn.
pub(super) struct DrawnText<'a> {
    /// Another text than the one asked for if it had to be shortened with "...".
    pub(super) text: Cow<'a, str>,
    pub(super) buffer: cosmic_text::Buffer,
    /// How many lines of the buffer are drawn.
    pub(super) lines: usize,
    /// Of these lines.
    pub(super) height: f32,
}

impl DrawnText<'_> {
    pub(super) fn is_truncated(&self) -> bool {
        matches!(self.text, Cow::Owned(_))
    }
}

/// Lay a visible text out, shortened with "..." where the request asks for it.
pub(super) fn shape_as_drawn<'a>(
    font_system: &mut WowFontSystem,
    request: &TextLayoutCacheRequest<'a>,
) -> DrawnText<'a> {
    // Text may end up to a pixel outside after rounding to pixels.
    let tolerance = 1.0 / font_system.raster_scale();
    let width = request.bounds.width
        - request
            .truncate
            .map_or(0.0, |outline| outline.width_in_pixels())
            * tolerance;
    let mut text = Cow::Borrowed(request.text);
    let mut buffer = shape_text(font_system, request, &text);
    if request.truncate.is_some()
        && let Some(end) = first_text_that_does_not_fit(&buffer, request, width, tolerance)
    {
        // The client drops letters from the end until the rest and the three dots have room
        // (3.3.5: whoa, `CSimpleFontString::GetDisplayText`).
        let shorter = request.text[..end].char_indices().rev();
        for end in std::iter::once(end).chain(shorter.map(|(start, _)| start)) {
            text = Cow::Owned(format!("{}...", &request.text[..end]));
            buffer = shape_text(font_system, request, &text);
            if first_text_that_does_not_fit(&buffer, request, width, tolerance).is_none() {
                break;
            }
        }
    }
    let line_height = font_system
        .line_height(request.font_size, request.smooth_scaling)
        .unwrap_or_default();
    let lines = drawn_lines(&buffer, request, line_height);
    DrawnText {
        text,
        buffer,
        lines,
        height: spaced_text_height(lines.max(1) as f32 * line_height, lines, request.spacing),
    }
}

fn shape_text(
    font_system: &mut WowFontSystem,
    request: &TextLayoutCacheRequest<'_>,
    text: &str,
) -> cosmic_text::Buffer {
    let shape = TextShapeRequest {
        text,
        font_path: request.font_path,
        font_size: request.font_size,
        bounds_width: request.bounds.width,
        bounds_height: if request.truncate.is_some() {
            f32::INFINITY
        } else {
            request.bounds.height
        },
        word_wrap: request.word_wrap,
        max_lines: request.max_lines,
        spacing: request.spacing,
        smooth_scaling: request.smooth_scaling,
    };
    shape_text_to_runs(font_system, shape).0
}

/// A line limit counts even if the region has no room for so many lines. Those that start
/// outside are not drawn then (3.3.5: whoa, `CGxString::CreateGeometry`).
fn drawn_lines(
    buffer: &cosmic_text::Buffer,
    request: &TextLayoutCacheRequest<'_>,
    line_height: f32,
) -> usize {
    let lines = buffer.layout_runs().count();
    if request.max_lines == 0 {
        return lines;
    }
    let lines = lines.min(request.max_lines as usize);
    if request.truncate.is_none() {
        return lines;
    }
    let heights = std::iter::repeat_n(line_height, lines);
    lines_that_start_inside(heights, request.spacing, request.bounds.height)
}

/// Lines from the first on that start inside a region of a height, at least one.
pub(super) fn lines_that_start_inside(
    heights: impl IntoIterator<Item = f32>,
    spacing: f32,
    height: f32,
) -> usize {
    const ROUNDING_ERROR: f32 = 0.01;
    let mut start = 0.0;
    heights
        .into_iter()
        .take_while(|line| {
            let is_inside = start == 0.0 || start < height - ROUNDING_ERROR;
            start += line + spacing;
            is_inside
        })
        .count()
}

/// Where the text leaves the bounds or the line limit, as a byte offset.
fn first_text_that_does_not_fit(
    buffer: &cosmic_text::Buffer,
    request: &TextLayoutCacheRequest<'_>,
    width: f32,
    tolerance: f32,
) -> Option<usize> {
    let mut line_start = 0;
    let mut line = 0;
    for (row, run) in buffer.layout_runs().enumerate() {
        while line < run.line_i {
            line_start +=
                buffer.lines[line].text().len() + buffer.lines[line].ending().as_str().len();
            line += 1;
        }
        // A region lower than one line still shows one.
        let lines = (row + 1) as f32;
        let needed = lines * run.line_height + row as f32 * request.spacing;
        let too_many = if request.max_lines > 0 {
            row >= request.max_lines as usize
        } else {
            row > 0 && needed > request.bounds.height + lines * tolerance
        };
        if too_many {
            let start = run.glyphs.iter().map(|glyph| glyph.start).min();
            return Some(line_start + start.unwrap_or(0));
        }
        let extra = request
            .truncate
            .map_or(0.0, |outline| outline.advance_in_pixels())
            * tolerance;
        let line_width = run.line_w + run.glyphs.len() as f32 * extra;
        if !request.word_wrap && request.bounds.width > 0.0 && line_width > width + tolerance {
            let end = run
                .glyphs
                .iter()
                .enumerate()
                .find(|(index, glyph)| glyph.x + glyph.w + (index + 1) as f32 * extra > width)
                .map_or(run.text.len(), |(_, glyph)| glyph.end);
            return Some(line_start + end);
        }
    }
    None
}

=======
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
pub(super) fn vertical_text_offset(
    justify_v: TextJustify,
    bounds_height: f32,
    total_height: f32,
) -> f32 {
    match justify_v {
        TextJustify::Left => 0.0, // TOP
        TextJustify::Center => (bounds_height - total_height) / 2.0,
        TextJustify::Right => bounds_height - total_height, // BOTTOM
    }
}

struct TextPassContext<'a> {
    runs: &'a [CachedLayoutRun],
    bounds: Rectangle,
    y_offset: f32,
    justify_h: TextJustify,
    glyph_style: GlyphStyle,
    glyph_tex_index: i32,
    alpha_gradient: Option<crate::widget::AlphaGradient>,
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
=======
/// The screen pixels the quads of outlined text move down (answer 213). The
/// shadow and the outline passes are placed from the moved quads.
fn outline_drop(outline: crate::widget::TextOutline) -> f32 {
    match outline {
        crate::widget::TextOutline::None => 0.0,
        crate::widget::TextOutline::Outline => 1.0,
        crate::widget::TextOutline::ThickOutline => 2.0,
    }
}

fn emit_outline_text_pass(
    batch: &mut QuadBatch,
    glyph_atlas: &mut GlyphAtlas,
    font_system: &mut WowFontSystem,
    pass: &TextPassContext<'_>,
    outline: crate::widget::TextOutline,
    alpha: f32,
) {
    let outline_color = [0.0_f32, 0.0, 0.0, alpha];
    for offset in outline_rings(outline).iter().flat_map(|ring| ring.iter()) {
        emit_text_pass(
            batch,
            glyph_atlas,
            font_system,
            pass,
            outline_color,
            *offset,
        );
    }
}

/// The rings of black copies around the text. The thick outline has the inner
/// ring too: without it a thin stroke shows a gap before its outline.
fn outline_rings(outline: crate::widget::TextOutline) -> &'static [[(f32, f32); 8]] {
    match outline {
        crate::widget::TextOutline::None => &[],
        crate::widget::TextOutline::Outline => &OUTLINE_RINGS[..1],
        crate::widget::TextOutline::ThickOutline => &OUTLINE_RINGS,
    }
}

static OUTLINE_RINGS: [[(f32, f32); 8]; 2] = [OUTLINE_OFFSETS, THICK_OUTLINE_OFFSETS];

const OUTLINE_OFFSETS: [(f32, f32); 8] = [
    (-1.0, 0.0),
    (1.0, 0.0),
    (0.0, -1.0),
    (0.0, 1.0),
    (-1.0, -1.0),
    (1.0, -1.0),
    (-1.0, 1.0),
    (1.0, 1.0),
];

const THICK_OUTLINE_OFFSETS: [(f32, f32); 8] = [
    (-2.0, 0.0),
    (2.0, 0.0),
    (0.0, -2.0),
    (0.0, 2.0),
    (-2.0, -2.0),
    (2.0, -2.0),
    (-2.0, 2.0),
    (2.0, 2.0),
];

>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
fn emit_shadow_text_pass(
    batch: &mut QuadBatch,
    glyph_atlas: &mut GlyphAtlas,
    font_system: &mut WowFontSystem,
    pass: &TextPassContext<'_>,
    shadow_color: Option<[f32; 4]>,
    shadow_offset: (f32, f32),
) {
    if let Some(color) = visible_shadow_color(shadow_color) {
        emit_text_pass(batch, glyph_atlas, font_system, pass, color, shadow_offset);
    }
}

fn visible_shadow_color(shadow_color: Option<[f32; 4]>) -> Option<[f32; 4]> {
    shadow_color.filter(|color| color[3] > 0.0)
}

fn emit_text_pass(
    batch: &mut QuadBatch,
    glyph_atlas: &mut GlyphAtlas,
    font_system: &mut WowFontSystem,
    pass: &TextPassContext<'_>,
    color: [f32; 4],
    offset: (f32, f32),
) {
    let paint = TextPaint {
        color,
        offset,
        inline_colors: &[],
    };
    emit_glyph_paint(batch, glyph_atlas, font_system, pass, paint);
}

struct TextPaint<'a> {
    color: [f32; 4],
    offset: (f32, f32),
    inline_colors: &'a [sim_render::wow_markup::InlineColorChange],
}

impl<'a> TextPaint<'a> {
    fn inline(color: [f32; 4], colors: &'a [sim_render::wow_markup::InlineColorChange]) -> Self {
        Self {
            color,
            offset: (0.0, 0.0),
            inline_colors: colors,
        }
    }
}

fn emit_glyph_paint(
    batch: &mut QuadBatch,
    glyph_atlas: &mut GlyphAtlas,
    font_system: &mut WowFontSystem,
    pass: &TextPassContext<'_>,
    paint: TextPaint<'_>,
) {
    let request = GlyphCacheEmitRequest {
        runs: pass.runs,
        bounds: pass.bounds,
        y_offset: pass.y_offset,
        justify_h: pass.justify_h,
        style: pass.glyph_style,
        glyph_color: paint.color,
        inline_colors: paint.inline_colors,
        offset: paint.offset,
        glyph_tex_index: pass.glyph_tex_index,
        alpha_gradient: pass.alpha_gradient,
    };
    emit_glyphs_from_cache(batch, glyph_atlas, font_system, request);
}
