//! Glyph atlas and text quad emission.
//!
//! Rasterizes text via cosmic-text, packs glyph bitmaps into a texture atlas,
//! and emits textured quads through the existing QuadBatch pipeline.
//!
//! Glyphs are stored as RGBA (white + alpha) so the shader's `tex * color`
//! multiplication produces correctly tinted text from vertex color.

use std::collections::HashMap;
use std::sync::Arc;

use cosmic_text::{Buffer, CacheKey, SwashContent};
use iced::Rectangle;

use super::font::{GLYPH_ATLAS_SIZE, LineRule, WowFontSystem, spaced_text_height};
use super::indented_wrap::{
    IndentedTail, PlacedRun, drawn_line_count, placed_runs, second_line_start, shape_tail,
};
use super::inline_layout::InlineBlock;
use super::shader::{BlendMode, QuadBatch};
use crate::widget::TextJustify;

mod inline_emit;
mod label_areas;
mod line_cache;
mod raster;
mod shown;
mod span_rects;
mod text_emit;
pub use super::inline_layout::InlineTextRun;
pub use inline_emit::{InlineTextRequest, emit_inline_markup_quads, inline_markup_height};
pub use label_areas::{LabelArea, label_areas};
pub use raster::GlyphStyle;
pub use shown::{Letters, ShownText};
pub use span_rects::{SpanRect, inline_text_span_rects, styled_text_span_rects};
pub use text_emit::{
    StyledTextRequest, TextLayoutCacheRequest, TextStyle, emit_styled_text_quads, emit_text_quads,
};

/// A rasterized glyph in the atlas.
#[derive(Debug, Clone, Copy)]
struct GlyphEntry {
    /// UV rectangle in the atlas.
    uv_x: f32,
    uv_y: f32,
    uv_w: f32,
    uv_h: f32,
    /// Glyph bitmap dimensions in pixels.
    width: u32,
    height: u32,
    /// Swash placement offset from pen position to image left edge.
    left: i32,
    /// Swash placement offset from pen position to image top edge.
    top: i32,
}

/// Compute a u64 hash key for the shape cache from all inputs that affect glyph layout.
fn shape_cache_hash(shape: &TextShapeRequest<'_>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    shape.text.hash(&mut h);
    shape.font_path.unwrap_or("").hash(&mut h);
    shape.font_size.to_bits().hash(&mut h);
    shape_width(shape.word_wrap, shape.bounds_width)
        .map(f32::to_bits)
        .hash(&mut h);
    shape.bounds_height.to_bits().hash(&mut h);
    shape.max_lines.hash(&mut h);
    shape.spacing.to_bits().hash(&mut h);
    shape.rule.hash(&mut h);
    shape.indent.to_bits().hash(&mut h);
    // Shortening depends on the width of the bounds also without word wrap.
    shape.truncate.hash(&mut h);
    shape
        .truncate
        .map(|_| shape.bounds_width.to_bits())
        .hash(&mut h);
    h.finish()
}

/// A single glyph position extracted from a layout run.
#[derive(Clone)]
struct CachedGlyph {
    cache_key: CacheKey,
    x: i32,
    y: i32,
    scalar_position: usize,
    /// Edges of the glyph's advance from the left of its line, in layout units.
    left: f32,
    right: f32,
}

/// Extracted layout run data for cache replay.
#[derive(Clone)]
struct CachedLayoutRun {
    /// The baseline in pixels below the first line's top.
    baseline: f32,
    /// Top of the line's box below the first line's top, in layout units.
    line_top: f32,
    /// The width that centring and right alignment use, in pixels.
    aligned_width: f32,
    /// Indented-wrap offset of this line, in layout units.
    indent: f32,
    glyphs: Vec<CachedGlyph>,
}

/// Cached shape result with LRU tracking.
struct ShapeCacheEntry {
    runs: Vec<CachedLayoutRun>,
    total_height: f32,
    last_used: u64,
}

/// Atlas for rasterized glyph bitmaps.
///
/// Packs glyphs left-to-right, top-to-bottom into a single RGBA texture.
/// Uses a simple row packer: each row has the height of the tallest glyph in it.
pub struct GlyphAtlas {
    /// Physical raster pixels per game layout unit, fixed for this atlas.
    raster_scale: f32,
    /// Screen pixels per layout unit that lines are rounded to.
    line_px_per_unit: f32,
    /// RGBA pixel data for the atlas texture.
    pixels: Vec<u8>,
    /// Current packing position.
    cursor_x: u32,
    cursor_y: u32,
    row_height: u32,
    entries: HashMap<(CacheKey, GlyphStyle), GlyphEntry>,
    /// Whether the atlas has new data since the last GPU upload.
    dirty: bool,
    /// Whether a glyph found no room.
    full: bool,
    /// The generation from which on the atlas may start over again.
    may_start_over_from: u64,
    /// Cache of shaped text layout runs keyed by u64 hash of shaping inputs.
    shape_cache: HashMap<u64, ShapeCacheEntry>,
    /// Line breaks of texts with inline icons, with the generation of last use.
    inline_cache: HashMap<u64, (Arc<InlineBlock>, u64)>,
    /// One-line FontString texts, with the generation of last use.
    line_cache: HashMap<u64, (Arc<crate::render::single_line::DrawnLine>, u64)>,
    /// Generation counter for LRU eviction.
    shape_cache_generation: u64,
    /// Unique path used to register this atlas in the GpuTextureAtlas.
    atlas_path: String,
    /// Override words that `|cnIQ<n>:` reads at glyph build.
    pub item_quality_overrides: sim_render::wow_markup::QualityOverrides,
}

impl std::fmt::Debug for GlyphAtlas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlyphAtlas")
            .field("glyphs", &self.entries.len())
            .field("cursor", &(self.cursor_x, self.cursor_y))
            .finish()
    }
}

impl Default for GlyphAtlas {
    fn default() -> Self {
        Self::new()
    }
}

impl GlyphAtlas {
    pub fn new() -> Self {
        Self::with_raster_scale(1.0)
    }

    pub fn with_raster_scale(raster_scale: f32) -> Self {
        assert!(raster_scale.is_finite() && raster_scale > 0.0);
        Self {
            raster_scale,
            line_px_per_unit: raster_scale,
            pixels: vec![0u8; (GLYPH_ATLAS_SIZE * GLYPH_ATLAS_SIZE * 4) as usize],
            cursor_x: 0,
            cursor_y: 0,
            row_height: 0,
            entries: HashMap::new(),
            dirty: false,
            full: false,
            may_start_over_from: 0,
            shape_cache: HashMap::new(),
            inline_cache: HashMap::new(),
            line_cache: HashMap::new(),
            shape_cache_generation: 0,
            atlas_path: "__glyph_atlas__".to_string(),
            item_quality_overrides: Default::default(),
        }
    }

    /// Screen pixels per unit of the layouts this atlas rasterizes.
    pub fn raster_scale(&self) -> f32 {
        self.raster_scale
    }

    /// Screen pixels per layout unit that lines are rounded to.
    pub fn line_px_per_unit(&self) -> f32 {
        self.line_px_per_unit
    }

    /// Set the screen pixels per layout unit when the raster scale of this
    /// atlas is not the scale of the screen, as for a downscaled screenshot.
    pub fn set_line_px_per_unit(&mut self, px_per_unit: f32) {
        self.line_px_per_unit = px_per_unit;
    }

    /// The line rule of text that has no FontString of its own.
    pub fn pixel_rule(&self) -> LineRule {
        LineRule::Pixel {
            px_per_unit: self.line_px_per_unit,
        }
    }

    /// The unique texture path used to identify this atlas in the GPU texture system.
    pub fn atlas_path(&self) -> &str {
        &self.atlas_path
    }

    /// Whether the atlas has new data that needs uploading.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Mark as clean after GPU upload.
    pub fn mark_clean(&mut self) {
        self.dirty = false;
    }

    /// Advance the cache generation counter and sweep stale entries.
    ///
    /// Call once per frame. Sweeps entries unused for 120 generations (~2s)
    /// every 60 generations (~1s at 60fps).
    pub fn advance_generation(&mut self) {
        self.shape_cache_generation += 1;
        if self.shape_cache_generation.is_multiple_of(60) {
            let generation = self.shape_cache_generation;
            self.shape_cache
                .retain(|_, entry| generation - entry.last_used < 120);
            self.inline_cache
                .retain(|_, (_, last_used)| generation - *last_used < 120);
            self.line_cache
                .retain(|_, (_, last_used)| generation - *last_used < 120);
        }
    }

    /// Throw all glyphs away when one found no room. Text that grows in an animation needs its
    /// glyphs in every size and uses the atlas up in time.
    ///
    /// Returns whether it did: then everything that shows text has to be drawn again. A picture
    /// that needs more than one atlas does not get this in every frame.
    pub fn start_over_if_full(&mut self) -> bool {
        const GENERATIONS_BETWEEN: u64 = 60;
        if !self.full || self.shape_cache_generation < self.may_start_over_from {
            return false;
        }
        self.may_start_over_from = self.shape_cache_generation + GENERATIONS_BETWEEN;
        self.full = false;
        self.entries.clear();
        self.pixels.fill(0);
        (self.cursor_x, self.cursor_y, self.row_height) = (0, 0, 0);
        self.dirty = true;
        true
    }

    /// Get the atlas pixel data and dimensions for GPU upload.
    pub fn texture_data(&self) -> (&[u8], u32, u32) {
        (&self.pixels, GLYPH_ATLAS_SIZE, GLYPH_ATLAS_SIZE)
    }

    /// Rasterize a glyph and add it to the atlas if not already present.
    fn ensure_glyph(
        &mut self,
        font_system: &mut WowFontSystem,
        cache_key: CacheKey,
        style: GlyphStyle,
    ) -> Option<GlyphEntry> {
        if let Some(entry) = self.entries.get(&(cache_key, style)) {
            return Some(*entry);
        }

        // Bound the raster em size before Swash allocates a bitmap.
        let raster_size = f32::from_bits(cache_key.font_size_bits);
        if !(raster_size > 0.0 && raster_size <= GLYPH_ATLAS_SIZE as f32) {
            return None;
        }

        let image = font_system.glyph_image(cache_key, style)?;
        let (width, height) = (image.width, image.height);
        if width == 0 || height == 0 {
            return None;
        }

        let (atlas_x, atlas_y) = self.reserve_glyph_slot(width, height)?;
        let entry = self.insert_rasterized_glyph((cache_key, style), &image, atlas_x, atlas_y);
        Some(entry)
    }

    fn insert_rasterized_glyph(
        &mut self,
        cache_key: (CacheKey, GlyphStyle),
        image: &raster::GlyphImage,
        atlas_x: u32,
        atlas_y: u32,
    ) -> GlyphEntry {
        let (width, height) = (image.width, image.height);
        write_glyph_pixels(
            &mut self.pixels,
            atlas_x,
            atlas_y,
            width,
            height,
            &image.data,
            image.content,
        );

        let entry = build_glyph_entry(atlas_x, atlas_y, width, height, image.left, image.top);
        self.entries.insert(cache_key, entry);
        self.dirty = true;
        entry
    }

    fn reserve_glyph_slot(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        if width > GLYPH_ATLAS_SIZE || height > GLYPH_ATLAS_SIZE {
            return None;
        }
        if self.cursor_x + width > GLYPH_ATLAS_SIZE {
            self.start_next_glyph_row();
        }

        if self.cursor_y + height > GLYPH_ATLAS_SIZE {
            tracing::warn!("Glyph atlas full ({} glyphs)", self.entries.len());
            self.full = true;
            return None;
        }

        let slot = (self.cursor_x, self.cursor_y);
        self.cursor_x += width + 1; // 1px padding
        self.row_height = self.row_height.max(height);
        Some(slot)
    }

    fn start_next_glyph_row(&mut self) {
        self.cursor_x = 0;
        self.cursor_y += self.row_height + 1; // 1px padding
        self.row_height = 0;
    }

    fn insert_shape_cache_entry(
        &mut self,
        key: u64,
        runs: Vec<CachedLayoutRun>,
        total_height: f32,
    ) {
        let generation = self.shape_cache_generation;
        self.shape_cache.insert(
            key,
            ShapeCacheEntry {
                runs,
                total_height,
                last_used: generation,
            },
        );
    }
}

fn build_glyph_entry(
    atlas_x: u32,
    atlas_y: u32,
    width: u32,
    height: u32,
    left: i32,
    top: i32,
) -> GlyphEntry {
    GlyphEntry {
        uv_x: atlas_x as f32 / GLYPH_ATLAS_SIZE as f32,
        uv_y: atlas_y as f32 / GLYPH_ATLAS_SIZE as f32,
        uv_w: width as f32 / GLYPH_ATLAS_SIZE as f32,
        uv_h: height as f32 / GLYPH_ATLAS_SIZE as f32,
        width,
        height,
        left,
        top,
    }
}

/// Write glyph pixels into the atlas at the given cursor position.
///
/// Handles all swash content types: Mask (alpha-only), Color (RGBA), SubpixelMask (RGB).
fn write_glyph_pixels(
    pixels: &mut [u8],
    cursor_x: u32,
    cursor_y: u32,
    width: u32,
    height: u32,
    data: &[u8],
    content: SwashContent,
) {
    match content {
        SwashContent::Mask => {
            write_mask_glyph_pixels(pixels, cursor_x, cursor_y, width, height, data)
        }
        SwashContent::Color => {
            write_color_glyph_pixels(pixels, cursor_x, cursor_y, width, height, data);
        }
        SwashContent::SubpixelMask => {
            write_subpixel_glyph_pixels(pixels, cursor_x, cursor_y, width, height, data);
        }
    }
}

fn write_mask_glyph_pixels(
    pixels: &mut [u8],
    cursor_x: u32,
    cursor_y: u32,
    width: u32,
    height: u32,
    data: &[u8],
) {
    for pixel in glyph_pixel_positions(cursor_x, cursor_y, width, height) {
        let alpha = data.get(pixel.src_idx).copied().unwrap_or(0);
        write_rgba_pixel(pixels, pixel.dst_idx, [255, 255, 255, alpha]);
    }
}

fn write_color_glyph_pixels(
    pixels: &mut [u8],
    cursor_x: u32,
    cursor_y: u32,
    width: u32,
    height: u32,
    data: &[u8],
) {
    for pixel in glyph_pixel_positions(cursor_x, cursor_y, width, height) {
        let src_idx = pixel.src_idx * 4;
        let rgba = [
            data.get(src_idx).copied().unwrap_or(0),
            data.get(src_idx + 1).copied().unwrap_or(0),
            data.get(src_idx + 2).copied().unwrap_or(0),
            data.get(src_idx + 3).copied().unwrap_or(0),
        ];
        write_rgba_pixel(pixels, pixel.dst_idx, rgba);
    }
}

fn write_subpixel_glyph_pixels(
    pixels: &mut [u8],
    cursor_x: u32,
    cursor_y: u32,
    width: u32,
    height: u32,
    data: &[u8],
) {
    for pixel in glyph_pixel_positions(cursor_x, cursor_y, width, height) {
        let src_idx = pixel.src_idx * 3;
        let r = data.get(src_idx).copied().unwrap_or(0);
        let g = data.get(src_idx + 1).copied().unwrap_or(0);
        let b = data.get(src_idx + 2).copied().unwrap_or(0);
        write_rgba_pixel(
            pixels,
            pixel.dst_idx,
            [255, 255, 255, subpixel_mask_alpha(r, g, b)],
        );
    }
}

struct GlyphPixelPosition {
    src_idx: usize,
    dst_idx: usize,
}

fn glyph_pixel_positions(
    cursor_x: u32,
    cursor_y: u32,
    width: u32,
    height: u32,
) -> impl Iterator<Item = GlyphPixelPosition> {
    (0..height).flat_map(move |y| {
        (0..width).map(move |x| GlyphPixelPosition {
            src_idx: (y * width + x) as usize,
            dst_idx: glyph_atlas_pixel_offset(cursor_x + x, cursor_y + y),
        })
    })
}

fn glyph_atlas_pixel_offset(x: u32, y: u32) -> usize {
    ((y * GLYPH_ATLAS_SIZE + x) * 4) as usize
}

fn write_rgba_pixel(pixels: &mut [u8], dst_idx: usize, rgba: [u8; 4]) {
    pixels[dst_idx..dst_idx + 4].copy_from_slice(&rgba);
}

fn subpixel_mask_alpha(r: u8, g: u8, b: u8) -> u8 {
    ((r as u16 + g as u16 + b as u16) / 3) as u8
}

/// A text shaped into cosmic-text buffers.
struct ShapedText {
    head: Buffer,
    /// The lines after the first, when the text wraps indented.
    tail: Option<IndentedTail>,
}

/// Shape text into cosmic-text buffers and return total text height.
fn shape_text_to_runs(
    font_system: &mut WowFontSystem,
    shape: TextShapeRequest<'_>,
) -> (ShapedText, f32) {
    let metrics = font_system
        .text_metrics(shape.font_size, shape.rule)
        .expect("shape_text_to_runs requires a positive font size");
    let line_height = metrics.line_height;
    let width = shape_width(shape.word_wrap, shape.bounds_width);
    let size = (width, Some(shape.bounds_height));
    let buffer = font_system.text_buffer(shape.text, shape.font_path, metrics, shape.rule, size);

    let attrs = font_system.attrs_owned(shape.font_path);
    let fonts = &mut font_system.font_system;
    let tail = shape_tail(fonts, &buffer, shape.text, &attrs.as_attrs(), shape.indent);
    let total_height = shaped_text_total_height(
        &buffer,
        tail.as_ref(),
        shape.max_lines,
        line_height,
        shape.spacing,
    );
    (ShapedText { head: buffer, tail }, total_height)
}

/// The width at which lines break. A text that does not wrap can be of any width.
fn shape_width(word_wrap: bool, bounds_width: f32) -> Option<f32> {
    (word_wrap && bounds_width > 0.0).then_some(bounds_width)
}

fn shaped_text_total_height(
    head: &Buffer,
    tail: Option<&IndentedTail>,
    max_lines: u32,
    line_height: f32,
    spacing: f32,
) -> f32 {
    let lines = drawn_line_count(placed_runs(head, tail).len(), max_lines);
    spaced_text_height(lines.max(1) as f32 * line_height, lines, spacing)
}

struct TextShapeRequest<'a> {
    text: &'a str,
    font_path: Option<&'a str>,
    font_size: f32,
    bounds_width: f32,
    bounds_height: f32,
    word_wrap: bool,
    max_lines: u32,
    spacing: f32,
    rule: LineRule,
    indent: f32,
    truncate: Option<crate::widget::TextOutline>,
}

/// Map cluster byte starts to scalar progress once per hard line, before wrapping.
fn scalar_positions_by_line(buffer: &Buffer) -> Vec<Vec<usize>> {
    buffer
        .lines
        .iter()
        .scan(0, |position, line| {
            let mut positions = vec![0; line.text().len() + 1];
            for (byte, _) in line.text().char_indices() {
                positions[byte] = *position;
                *position += 1;
            }
            positions[line.text().len()] = *position;
            *position += line.ending().as_str().chars().count();
            Some(positions)
        })
        .collect()
}

/// Extract glyph positions from layout runs into cacheable data.
fn extract_layout_runs(
    font_system: &mut WowFontSystem,
    head: &Buffer,
    tail: Option<&IndentedTail>,
    lines: usize,
    spacing: f32,
    raster_scale: f32,
) -> Vec<CachedLayoutRun> {
    let scalar_positions = ScalarPositions::new(head, tail);
    let mut runs = placed_runs(head, tail);
    runs.truncate(lines);
    runs.iter()
        .enumerate()
        .map(|(line_index, placed)| {
            let (run, _, indent) = placed;
            // MEASURED on 12.2.0.71601 (tests/render/reference): lines are whole
            // pixels apart, and so are their tops and baselines.
            let height = run.line_height * raster_scale;
            let pitch = height.round() + (spacing * raster_scale).round();
            let top = line_index as f32 * pitch;
            CachedLayoutRun {
                baseline: top + (font_system.ascent_share(run) * height).round(),
                line_top: top / raster_scale,
                aligned_width: font_system.aligned_line_width(run),
                indent: *indent,
                glyphs: cached_glyphs(&scalar_positions, placed, raster_scale),
            }
        })
        .collect()
}

/// Scalar positions of the head and of the tail, both counted in the whole text.
struct ScalarPositions {
    head: Vec<Vec<usize>>,
    tail: Vec<Vec<usize>>,
    tail_start: usize,
}

impl ScalarPositions {
    fn new(head: &Buffer, tail: Option<&IndentedTail>) -> Self {
        let head_positions = scalar_positions_by_line(head);
        let tail_start = tail
            .and_then(|_| second_line_start(head))
            .map_or(0, |start| scalar_count_before(head, start));
        Self {
            head: head_positions,
            tail: tail.map_or_else(Vec::new, |tail| scalar_positions_by_line(&tail.buffer)),
            tail_start,
        }
    }

    fn get(&self, (run, _, indent): &PlacedRun<'_>, byte: usize) -> usize {
        if *indent > 0.0 {
            self.tail_start + self.tail[run.line_i][byte]
        } else {
            self.head[run.line_i][byte]
        }
    }
}

/// Characters of the buffer's text before byte `end`.
fn scalar_count_before(buffer: &Buffer, end: usize) -> usize {
    buffer
        .lines
        .iter()
        .flat_map(|line| {
            let ending = line.ending().as_str().chars();
            line.text().chars().chain(ending)
        })
        .scan(0, |byte, character| {
            let start = *byte;
            *byte += character.len_utf8();
            Some(start)
        })
        .take_while(|&start| start < end)
        .count()
}

fn cached_glyphs(
    scalar_positions: &ScalarPositions,
    placed: &PlacedRun<'_>,
    raster_scale: f32,
) -> Vec<CachedGlyph> {
    let (run, ..) = placed;
    run.glyphs
        .iter()
        .map(|g| {
            let pg = g.physical((0.0, 0.0), raster_scale);
            CachedGlyph {
                cache_key: pg.cache_key,
                x: pg.x,
                y: pg.y,
                scalar_position: scalar_positions.get(placed, g.start),
                left: g.x,
                right: g.x + g.w,
            }
        })
        .collect()
}

pub(super) struct GlyphCacheEmitRequest<'a> {
    runs: &'a [CachedLayoutRun],
    bounds: Rectangle,
    y_offset: f32,
    justify_h: TextJustify,
    line_stretch: f32,
    style: GlyphStyle,
    glyph_color: [f32; 4],
    inline_colors: &'a [sim_render::wow_markup::InlineColorChange],
    /// Physical pixels.
    offset: (f32, f32),
    glyph_tex_index: i32,
    alpha_gradient: Option<crate::widget::AlphaGradient>,
}

/// Emit glyph quads from cached layout runs with a given color and offset.
fn emit_glyphs_from_cache(
    batch: &mut QuadBatch,
    glyph_atlas: &mut GlyphAtlas,
    font_system: &mut WowFontSystem,
    request: GlyphCacheEmitRequest<'_>,
) {
    for run in request.runs {
        let origin = line_origin(
            request.bounds,
            request.y_offset,
            (
                request.justify_h,
                request.line_stretch,
                request.style.outline,
            ),
            glyph_atlas.raster_scale,
            run,
        );
        for (index, glyph) in run.glyphs.iter().enumerate() {
            let extra = index as f32 * request.style.outline.advance_in_pixels();
            emit_cached_glyph(
                batch,
                glyph_atlas,
                font_system,
                &request,
                run,
                (origin, extra),
                glyph,
            );
        }
    }
}

/// The point the glyphs and the box of one line are placed from: its left edge
/// and the top of the text block, both on a whole pixel. Drawing and hit tests
/// both read it.
///
/// MEASURED on 12.2.0.71601 (tests/render/reference): text starts on the next
/// whole pixel. Centred and right aligned text is placed by the right edge of
/// its last glyph and not by its advances.
fn line_origin(
    bounds: Rectangle,
    y_offset: f32,
    (justify_h, stretch, outline): (TextJustify, f32, crate::widget::TextOutline),
    raster_scale: f32,
    run: &CachedLayoutRun,
) -> iced::Point {
    let line = (run.aligned_width, run.glyphs.len());
    let indent = run.indent * raster_scale;
    let x = line_x_offset(
        bounds,
        (justify_h, stretch),
        outline,
        line,
        indent,
        raster_scale,
    );
    let y = next_pixel((bounds.y + y_offset) * raster_scale);
    iced::Point::new(x / raster_scale, y / raster_scale)
}

/// Where a line starts, in pixels from the left edge of the screen. `indent` is
/// in pixels and zero for the first line. `stretch` is `TextStyle::line_stretch`.
fn line_x_offset(
    bounds: Rectangle,
    (justify_h, stretch): (TextJustify, f32),
    outline: crate::widget::TextOutline,
    (width, glyphs): (f32, usize),
    indent: f32,
    raster_scale: f32,
) -> f32 {
    let width = width + outline.width_in_pixels() + glyphs as f32 * outline.advance_in_pixels();
    let room = bounds.width * raster_scale - width;
    let offset = match justify_h {
        _ if bounds.width <= 0.0 => 0.0,
        TextJustify::Left => indent,
        TextJustify::Center => room / 2.0,
        TextJustify::Right => room - indent,
    };
    next_pixel(bounds.x * raster_scale + offset / stretch)
}

/// The whole pixel at or after a position. In the client, positions that should
/// be whole land on either side of it; here they stay.
fn next_pixel(position: f32) -> f32 {
    const ROUNDING_ERROR: f32 = 0.02;
    (position - ROUNDING_ERROR).ceil()
}

fn emit_cached_glyph(
    batch: &mut QuadBatch,
    glyph_atlas: &mut GlyphAtlas,
    font_system: &mut WowFontSystem,
    request: &GlyphCacheEmitRequest<'_>,
    run: &CachedLayoutRun,
    place: (iced::Point, f32),
    glyph: &CachedGlyph,
) {
    let Some(entry) = glyph_atlas.ensure_glyph(font_system, glyph.cache_key, request.style) else {
        return;
    };

    let color = cached_glyph_color(request, glyph.scalar_position);
    batch.push_quad(
        cached_glyph_bounds(request, run, place, glyph, entry, glyph_atlas.raster_scale),
        cached_glyph_uv(entry),
        color,
        request.glyph_tex_index,
        BlendMode::Alpha,
    );
}

fn cached_glyph_color(request: &GlyphCacheEmitRequest<'_>, position: usize) -> [f32; 4] {
    let mut color = request.glyph_color;
    let end = request
        .inline_colors
        .partition_point(|change| change.scalar_position <= position);
    if let Some([r, g, b, a]) = request.inline_colors[..end]
        .last()
        .and_then(|change| change.rgba)
    {
        let scale = 1.0 / f32::from(u8::MAX);
        color = [
            f32::from(r) * scale,
            f32::from(g) * scale,
            f32::from(b) * scale,
            color[3] * f32::from(a) * scale,
        ];
    }
    if let Some(gradient) = request.alpha_gradient {
        color[3] *= gradient.alpha_at(position);
    }
    color
}

/// Glyph bitmaps are drawn one texel to a physical pixel, so the line's origin
/// has to sit on the pixel grid. In between, filtering would blur the text.
fn cached_glyph_bounds(
    request: &GlyphCacheEmitRequest<'_>,
    run: &CachedLayoutRun,
    (origin, extra): (iced::Point, f32),
    glyph: &CachedGlyph,
    entry: GlyphEntry,
    raster_scale: f32,
) -> Rectangle {
    let baseline = (origin.y * raster_scale).round() + run.baseline + request.offset.1.round();
    let left = (origin.x * raster_scale).round() + extra + request.offset.0.round();
    let x = left + glyph.x as f32 + entry.left as f32;
    let glyph_x = x / raster_scale;
    let glyph_y = (baseline + glyph.y as f32 - entry.top as f32) / raster_scale;

    Rectangle::new(
        iced::Point::new(glyph_x, glyph_y),
        iced::Size::new(
            entry.width as f32 / raster_scale,
            entry.height as f32 / raster_scale,
        ),
    )
}

fn cached_glyph_uv(entry: GlyphEntry) -> Rectangle {
    Rectangle::new(
        iced::Point::new(entry.uv_x, entry.uv_y),
        iced::Size::new(entry.uv_w, entry.uv_h),
    )
}

/// Measure the height of text after word-wrapping within the request's width;
/// its height and line limit are not applied.
///
/// Returns the total pixel height the text would occupy when rendered with
/// the specified font, size, and wrapping constraints. Uses the shape cache
/// to avoid re-shaping text that has already been measured.
pub fn measure_text_height(
    font_system: &mut WowFontSystem,
    glyph_atlas: &mut GlyphAtlas,
    request: TextLayoutCacheRequest<'_>,
) -> f32 {
    let stripped = crate::render::strip_wow_markup(request.text);
    if stripped.is_empty() {
        return 0.0;
    }
    let shape = TextShapeRequest {
        text: &stripped,
        bounds_height: f32::INFINITY,
        max_lines: 0,
        truncate: None,
        ..request.shape()
    };
    let key = shape_cache_hash(&shape);
    if let Some(entry) = glyph_atlas.shape_cache.get_mut(&key) {
        entry.last_used = glyph_atlas.shape_cache_generation;
        return entry.total_height;
    }
    font_system.set_raster_scale(glyph_atlas.raster_scale);
    let spacing = shape.spacing;
    let (shaped, total_height) = shape_text_to_runs(font_system, shape);
    let scale = glyph_atlas.raster_scale;
    let tail = shaped.tail.as_ref();
    let lines = placed_runs(&shaped.head, tail).len();
    let runs = extract_layout_runs(font_system, &shaped.head, tail, lines, spacing, scale);
    glyph_atlas.insert_shape_cache_entry(key, runs, total_height);
    total_height
}

#[cfg(test)]
mod tests;
