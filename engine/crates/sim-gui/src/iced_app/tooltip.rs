//! Tooltip visual rendering — sizing, data collection, and quad emission.

use std::collections::HashMap;

use iced::{Point, Rectangle, Size};

use wow_ui_sim::lua_api::SimState;
use wow_ui_sim::render::QuadBatch;
use wow_ui_sim::render::font::{LineRule, WowFontSystem, line_height};
use wow_ui_sim::render::glyph::{
    GlyphAtlas, InlineTextRequest, InlineTextRun, emit_inline_markup_quads, emit_text_quads,
};
use wow_ui_sim::render::shader::GLYPH_ATLAS_TEX_INDEX;
use wow_ui_sim::widget::{TextJustify, TextOutline};

use wow_ui_sim::tooltip_measure::{
    TOOLTIP_LINE_SPACING, legacy_line_height, measure_tooltip, measure_tooltip_text_width,
    scaled_tooltip_text_insets, tooltip_column_gap, tooltip_line_font_size, tooltip_line_rule,
    tooltip_nine_slice,
};

/// Pre-collected tooltip render data for a single tooltip frame.
pub struct TooltipRenderData {
    pub lines: Vec<TooltipLineRender>,
    pub line_spacing: f32,
}

/// A single line ready for rendering.
pub struct TooltipLineRender {
    pub left_text: String,
    pub left_color: [f32; 4],
    pub left_segments: Vec<TooltipTextSegmentRender>,
    pub right_text: Option<String>,
    pub right_color: [f32; 4],
    pub right_segments: Vec<TooltipTextSegmentRender>,
    pub font_size: f32,
    pub wrap: bool,
    /// Measured height for this line (accounts for word-wrap).
    pub measured_height: f32,
}

pub struct TooltipTextSegmentRender {
    pub text: String,
    pub color: [f32; 4],
}

/// Resolve layout geometry, preserving legacy-profile tooltip measurement.
pub fn prepare_tooltip_layout(state: &mut SimState, font_system: &mut WowFontSystem) -> Vec<u64> {
    if !wow_ui_sim::client_profile::ACTIVE.draws_tooltip_rows_as_font_strings() {
        measure_legacy_tooltip_sizes(state, font_system);
    }
    state.load_texture_files();
    let roots = state.widgets.pending_layout_roots();
    state.ensure_layout_rects();
    roots
}

fn measure_legacy_tooltip_sizes(state: &mut SimState, font_system: &mut WowFontSystem) {
    let tooltip_ids: Vec<u64> = state.tooltips.keys().copied().collect();
    for id in tooltip_ids {
        let (has_render_content, visible) = {
            let td = match state.tooltips.get(&id) {
                Some(td) => td,
                None => continue,
            };
            let visible = state.widgets.get(id).map(|f| f.visible).unwrap_or(false);
            (tooltip_has_render_content(td), visible)
        };
        if !has_render_content || !visible {
            continue;
        }
        let (width, height) = measure_tooltip(state, id, font_system);
        let changed = if let Some(frame) = state.widgets.get_mut_visual(id) {
            let changed = frame.width != width || frame.height != height;
            frame.width = width;
            frame.height = height;
            changed
        } else {
            false
        };
        if changed {
            state.widgets.mark_rect_dirty(id);
        }
    }
}

/// Collect render data for all visible tooltips with lines.
pub fn collect_tooltip_data(state: &SimState) -> HashMap<u64, TooltipRenderData> {
    let mut result = HashMap::new();
    for (&id, td) in &state.tooltips {
        let Some(alpha) = tooltip_alpha(state, id, td) else {
            continue;
        };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        // Where the rows are FontStrings, those draw themselves like all others.
        let lines = if wow_ui_sim::client_profile::ACTIVE.draws_tooltip_rows_as_font_strings() {
            Vec::new()
        } else {
            collect_tooltip_lines(td, alpha)
        };
=======
        let rule = tooltip_line_rule(state, id);
        let lines = collect_tooltip_lines(td, &state.widgets, (alpha, rule));
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        let line_spacing = td.line_spacing.unwrap_or(TOOLTIP_LINE_SPACING);
        result.insert(
            id,
            TooltipRenderData {
                lines,
                line_spacing,
            },
        );
    }
    result
}

fn tooltip_alpha(
    state: &SimState,
    id: u64,
    td: &wow_ui_sim::lua_api::tooltip::TooltipData,
) -> Option<f32> {
    if !tooltip_has_render_content(td) {
        return None;
    }

    let frame = state.widgets.get(id)?;
    if !frame.visible {
        return None;
    }

    Some(frame.alpha)
}

fn tooltip_has_render_content(td: &wow_ui_sim::lua_api::tooltip::TooltipData) -> bool {
    !td.lines.is_empty() || td.allow_show_with_no_lines
}

fn collect_tooltip_lines(
    td: &wow_ui_sim::lua_api::tooltip::TooltipData,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    alpha: f32,
=======
    widgets: &wow_ui_sim::widget::WidgetRegistry,
    (alpha, rule): (f32, LineRule),
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
) -> Vec<TooltipLineRender> {
    td.lines
        .iter()
        .enumerate()
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        .map(|(index, line)| tooltip_line_render(index, line, alpha))
=======
        .map(|(i, line)| {
            let native = matches!(
                wow_ui_sim::client_profile::ACTIVE,
                wow_ui_sim::client_profile::ClientProfile::Retail
                    | wow_ui_sim::client_profile::ClientProfile::Ptr
            );
            let mut render = tooltip_line_render(
                (i, rule),
                line,
                alpha,
                native && td.left_line_is_hidden(widgets, i),
                native && td.right_line_is_hidden(widgets, i),
            );
            if native {
                apply_native_row_geometry(td, widgets, i, &mut render);
            }
            render
        })
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        .collect()
}

fn tooltip_line_render(
    (index, rule): (usize, LineRule),
    line: &wow_ui_sim::lua_api::tooltip::TooltipLine,
    alpha: f32,
) -> TooltipLineRender {
    let left_color = [
        line.left_color.0,
        line.left_color.1,
        line.left_color.2,
        alpha,
    ];
    let right_color = [
        line.right_color.0,
        line.right_color.1,
        line.right_color.2,
        alpha,
    ];
    TooltipLineRender {
        left_text: line.left_text.clone(),
        left_color,
        left_segments: tooltip_text_segment_renders(&line.left_segments, alpha),
        right_text: line.right_text.clone(),
        right_color,
        right_segments: tooltip_text_segment_renders(&line.right_segments, alpha),
        font_size: tooltip_line_font_size(index),
        wrap: line.wrap,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        measured_height: tooltip_line_font_size(index),
=======
        measured_height: line_height(tooltip_line_font_size(index), rule).unwrap_or(0.0),
        left_width: None,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    }
}

fn tooltip_text_segment_renders(
    segments: &[wow_ui_sim::lua_api::tooltip::TooltipTextSegment],
    alpha: f32,
) -> Vec<TooltipTextSegmentRender> {
    segments
        .iter()
        .map(|segment| TooltipTextSegmentRender {
            text: segment.text.clone(),
            color: [segment.color.0, segment.color.1, segment.color.2, alpha],
        })
        .collect()
}

/// Emit quads for a GameTooltip frame: background, border, and text lines.
pub fn build_tooltip_quads(
    mut tooltip: TooltipRender<'_>,
    text_ctx: &mut Option<(&mut WowFontSystem, &mut GlyphAtlas)>,
) {
    let data = tooltip.tooltip_data.and_then(|map| map.get(&tooltip.id));
    let Some(data) = data else { return };

    if !tooltip.has_backdrop {
        emit_default_background(&mut tooltip);
    }

    let Some((font_sys, glyph_atlas)) = text_ctx else {
        return;
    };
    let mut text_renderer = TooltipTextRenderer {
        batch: tooltip.batch,
        font_sys,
        glyph_atlas,
    };
    emit_tooltip_lines(&mut text_renderer, data, tooltip.bounds, tooltip.eff_scale);
}

fn emit_default_background(tooltip: &mut TooltipRender<'_>) {
    if tooltip.draw_background {
        emit_tooltip_background(tooltip.batch, tooltip.bounds, tooltip.eff_alpha);
    } else {
        emit_tooltip_center_fill(tooltip.batch, tooltip.bounds, tooltip.eff_alpha);
    }
}

/// Render tooltip background: nine-slice border with black fill, or solid fallback.
fn emit_tooltip_background(batch: &mut QuadBatch, bounds: Rectangle, alpha: f32) {
    if let Some(ns) = tooltip_nine_slice() {
        let center = [0.0, 0.0, 0.0, alpha];
        super::nine_slice::emit_nine_slice_with_center_color(batch, bounds, ns, alpha, center, 4.0);
    } else {
        batch.push_solid(bounds, [0.0, 0.0, 0.0, alpha]);
        batch.push_border(bounds, 1.0, [0.6, 0.5, 0.15, alpha]);
    }
}

fn emit_tooltip_center_fill(batch: &mut QuadBatch, bounds: Rectangle, alpha: f32) {
    let center_color = [0.0, 0.0, 0.0, alpha];
    let Some(ns) = tooltip_nine_slice() else {
        batch.push_solid(bounds, center_color);
        return;
    };

    let x = bounds.x + ns.corner_tl.width;
    let y = bounds.y + ns.corner_tl.height;
    let width = bounds.width - ns.corner_tl.width - ns.corner_tr.width;
    let height = bounds.height - ns.corner_tl.height - ns.corner_bl.height;
    if width > 0.0 && height > 0.0 {
        batch.push_solid(
            Rectangle::new(Point::new(x, y), Size::new(width, height)),
            center_color,
        );
    }
}

/// Render tooltip text lines with wrapping-aware height measurement.
fn emit_tooltip_lines(
    text_renderer: &mut TooltipTextRenderer<'_>,
    data: &TooltipRenderData,
    bounds: Rectangle,
    eff_scale: f32,
) {
    let insets = scaled_tooltip_text_insets(eff_scale);
    let content_x = bounds.x + insets.left;
    let content_width = bounds.width - insets.left - insets.right;
    let mut y = bounds.y + insets.top;

    for line in &data.lines {
        let font_size = scaled_tooltip_font_size(line.font_size, eff_scale);
        let line_height = if line.wrap && !line.left_text.is_empty() {
            text_renderer.font_sys.measure_text_height(
                &line.left_text,
                None,
                font_size,
                Some(content_width),
                0.0,
                text_renderer.glyph_atlas.pixel_rule(),
            )
        } else {
            let px_per_unit = text_renderer.glyph_atlas.line_px_per_unit() * eff_scale;
            legacy_line_height(
                text_renderer.font_sys,
                (&line.left_text, line.right_text.as_deref()),
                line.font_size,
                LineRule::Pixel { px_per_unit },
            ) * eff_scale
        };

        emit_tooltip_line(
            text_renderer,
            line,
            TooltipLinePlacement {
                x: content_x,
                y,
                width: content_width,
                height: line_height,
            },
            eff_scale,
        );

        y += line_height + data.line_spacing * eff_scale;
    }
}

fn scaled_tooltip_font_size(font_size: f32, eff_scale: f32) -> f32 {
    font_size * eff_scale
}

pub struct TooltipRender<'a> {
    pub batch: &'a mut QuadBatch,
    pub bounds: Rectangle,
    pub tooltip_data: Option<&'a HashMap<u64, TooltipRenderData>>,
    pub id: u64,
    pub eff_alpha: f32,
    pub eff_scale: f32,
    pub draw_background: bool,
    /// The native backdrop is the background; the tooltip adds none.
    pub has_backdrop: bool,
}

struct TooltipTextRenderer<'a> {
    batch: &'a mut QuadBatch,
    font_sys: &'a mut WowFontSystem,
    glyph_atlas: &'a mut GlyphAtlas,
}

impl TooltipTextRenderer<'_> {
    fn emit(
        &mut self,
        text: &str,
        bounds: Rectangle,
        justify: TextJustify,
        font_size: f32,
        color: [f32; 4],
        wrap: bool,
    ) {
        let run = TooltipTextRun {
            text,
            bounds,
            justify,
            font_size,
            color,
            wrap,
        };
        emit_tooltip_text_run(self.batch, self.font_sys, self.glyph_atlas, run);
    }
}

/// Emit quads for a single tooltip line (left text, optional right text).
fn emit_tooltip_line(
    tr: &mut TooltipTextRenderer<'_>,
    line: &TooltipLineRender,
    placement: TooltipLinePlacement,
    eff_scale: f32,
) {
    let font_size = scaled_tooltip_font_size(line.font_size, eff_scale);
    let right_width = line
        .right_text
        .as_ref()
        .map(|t| measure_tooltip_text_width(tr.font_sys, t, font_size));

    let gap = tooltip_column_gap(&line.left_text, line.right_text.as_deref(), eff_scale);
    let left_width = match right_width {
        Some(rw) if rw > 0.0 => (placement.width - rw - gap).max(0.0),
        _ => placement.width,
    };
    emit_left_tooltip_text(tr, line, placement, left_width, font_size);

    if let Some(ref right_text) = line.right_text {
        emit_right_tooltip_text(tr, line, placement, left_width, right_text, font_size);
    }
}

fn emit_left_tooltip_text(
    tr: &mut TooltipTextRenderer<'_>,
    line: &TooltipLineRender,
    placement: TooltipLinePlacement,
    left_width: f32,
    font_size: f32,
) {
    let left_bounds = tooltip_line_bounds(placement.x, placement.y, left_width, placement.height);
    emit_tooltip_text_segments(
        tr,
        TooltipTextSegments {
            text: &line.left_text,
            segments: &line.left_segments,
            bounds: left_bounds,
            justify: TextJustify::Left,
            font_size,
            color: line.left_color,
            wrap: line.wrap,
            icon_scale: font_size / line.font_size,
        },
    );
}

fn emit_right_tooltip_text(
    tr: &mut TooltipTextRenderer<'_>,
    line: &TooltipLineRender,
    placement: TooltipLinePlacement,
    left_width: f32,
    right_text: &str,
    font_size: f32,
) {
    let effective_scale = font_size / line.font_size;
    let gap = tooltip_column_gap(&line.left_text, line.right_text.as_deref(), effective_scale);
    let right_x = placement.x + left_width + gap;
    let right_w = (placement.width - left_width - gap).max(0.0);
    let right_bounds = tooltip_line_bounds(right_x, placement.y, right_w, placement.height);
    emit_tooltip_text_segments(
        tr,
        TooltipTextSegments {
            text: right_text,
            segments: &line.right_segments,
            bounds: right_bounds,
            justify: TextJustify::Right,
            font_size,
            color: line.right_color,
            wrap: false,
            icon_scale: effective_scale,
        },
    );
}

#[derive(Clone, Copy)]
struct TooltipTextSegments<'a> {
    text: &'a str,
    segments: &'a [TooltipTextSegmentRender],
    bounds: Rectangle,
    justify: TextJustify,
    font_size: f32,
    color: [f32; 4],
    wrap: bool,
    /// Screen pixels per UI unit, for inline icon sizes.
    icon_scale: f32,
}

struct TooltipSegmentFlow {
    x: f32,
    y: f32,
    line_height: f32,
    right: f32,
}

fn emit_tooltip_text_segments(
    tr: &mut TooltipTextRenderer<'_>,
    segment_run: TooltipTextSegments<'_>,
) {
    if tooltip_text_has_inline_icons(segment_run) {
        emit_inline_tooltip_text(tr, segment_run);
        return;
    }
    if segment_run.segments.is_empty() {
        emit_unsegmented_tooltip_text(tr, segment_run);
        return;
    }

    let mut flow = tooltip_segment_flow(tr, segment_run);
    for segment in segment_run.segments {
        emit_tooltip_segment_chunks(tr, segment_run, segment, &mut flow);
    }
}

fn tooltip_text_has_inline_icons(segment_run: TooltipTextSegments<'_>) -> bool {
    use wow_ui_sim::render::inline_markup::has_inline_icons;
    if segment_run.segments.is_empty() {
        has_inline_icons(segment_run.text)
    } else {
        segment_run
            .segments
            .iter()
            .any(|segment| has_inline_icons(&segment.text))
    }
}

/// A line with `|T`/`|A` escapes: icons take room in the line, as in the
/// client, instead of being dropped with the other markup.
fn emit_inline_tooltip_text(
    tr: &mut TooltipTextRenderer<'_>,
    segment_run: TooltipTextSegments<'_>,
) {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    let runs: Vec<InlineTextRun<'_>> = if segment_run.segments.is_empty() {
        vec![InlineTextRun {
            text: segment_run.text,
            color: segment_run.color,
        }]
    } else {
        segment_run
            .segments
            .iter()
            .map(|segment| InlineTextRun {
                text: &segment.text,
                color: segment.color,
            })
            .collect()
    };
    let line_height = tr
        .font_sys
        .line_height(segment_run.font_size, false)
        .unwrap_or(segment_run.font_size);
    let bounds = Rectangle::new(
        segment_run.bounds.position(),
        Size::new(
            segment_run.bounds.width,
            line_height.max(segment_run.bounds.height),
        ),
    );
=======
    let runs = inline_tooltip_runs(&segment_run);
    let rule = tr.glyph_atlas.pixel_rule();
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    emit_inline_markup_quads(
        tr.batch,
        tr.font_sys,
        tr.glyph_atlas,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        &InlineTextRequest {
            runs: &runs,
            bounds,
            font_path: None,
            font_size: segment_run.font_size,
            icon_scale: segment_run.icon_scale,
            justify_h: segment_run.justify,
            justify_v: TextJustify::Left,
            word_wrap: segment_run.wrap,
            max_lines: 0,
            truncate: false,
            snap_icon_edge: false,
            spacing: 0.0,
            smooth_scaling: false,
            glyph_tex_index: GLYPH_ATLAS_TEX_INDEX,
            shadow_color: None,
            shadow_offset: (0.0, 0.0),
            glyph_style: TextOutline::None.into(),
            alpha: segment_run.color[3],
        },
=======
        &inline_tooltip_request(&segment_run, &runs, rule),
        false,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    );
}

/// The colored runs of a line: its segments, or its one text.
fn inline_tooltip_runs<'a>(segment_run: &TooltipTextSegments<'a>) -> Vec<InlineTextRun<'a>> {
    if segment_run.segments.is_empty() {
        return vec![InlineTextRun {
            text: segment_run.text,
            color: segment_run.color,
        }];
    }
    segment_run
        .segments
        .iter()
        .map(|segment| InlineTextRun {
            text: &segment.text,
            color: segment.color,
        })
        .collect()
}

fn inline_tooltip_request<'a>(
    segment_run: &TooltipTextSegments<'_>,
    runs: &'a [InlineTextRun<'a>],
    rule: LineRule,
) -> InlineTextRequest<'a> {
    let line_height = line_height(segment_run.font_size, rule).unwrap_or(0.0);
    let size = Size::new(
        segment_run.bounds.width,
        line_height.max(segment_run.bounds.height),
    );
    InlineTextRequest {
        runs,
        bounds: Rectangle::new(segment_run.bounds.position(), size),
        font_path: None,
        font_size: segment_run.font_size,
        icon_scale: segment_run.icon_scale,
        justify_h: segment_run.justify,
        justify_v: TextJustify::Left,
        word_wrap: segment_run.wrap,
        max_lines: 0,
        spacing: 0.0,
        rule,
        glyph_tex_index: GLYPH_ATLAS_TEX_INDEX,
        shadow_color: None,
        shadow_offset: (0.0, 0.0),
        outline: TextOutline::None,
        alpha: segment_run.color[3],
        indent: 0.0,
    }
}

fn emit_unsegmented_tooltip_text(
    tr: &mut TooltipTextRenderer<'_>,
    segment_run: TooltipTextSegments<'_>,
) {
    tr.emit(
        segment_run.text,
        segment_run.bounds,
        segment_run.justify,
        segment_run.font_size,
        segment_run.color,
        segment_run.wrap,
    );
}

fn tooltip_segment_flow(
    tr: &mut TooltipTextRenderer<'_>,
    segment_run: TooltipTextSegments<'_>,
) -> TooltipSegmentFlow {
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    let line_height = tr
        .font_sys
        .line_height(segment_run.font_size, false)
        .unwrap_or(segment_run.font_size);
=======
    let rule = tr.glyph_atlas.pixel_rule();
    let line_height = line_height(segment_run.font_size, rule).unwrap_or(0.0);
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    let total_width =
        measure_tooltip_segments_width(tr, segment_run.segments, segment_run.font_size);
    let x = tooltip_segment_start_x(
        segment_run.bounds,
        segment_run.justify,
        total_width,
        segment_run.wrap,
    );
    let right = segment_run.bounds.x + segment_run.bounds.width;

    TooltipSegmentFlow {
        x,
        y: segment_run.bounds.y,
        line_height,
        right,
    }
}

fn emit_tooltip_segment_chunks(
    tr: &mut TooltipTextRenderer<'_>,
    segment_run: TooltipTextSegments<'_>,
    segment: &TooltipTextSegmentRender,
    flow: &mut TooltipSegmentFlow,
) {
    for chunk in tooltip_segment_chunks(&segment.text, segment_run.wrap) {
        let chunk_width = tr
            .font_sys
            .measure_text_advance(chunk, None, segment_run.font_size);
        if starts_wrapped_tooltip_segment_line(
            segment_run.wrap,
            chunk,
            flow.x,
            chunk_width,
            segment_run.bounds.x,
            flow.right,
        ) {
            flow.x = segment_run.bounds.x;
            flow.y += flow.line_height;
        }
        let chunk_bounds = tooltip_line_bounds(
            flow.x,
            flow.y,
            chunk_width.max(1.0),
            flow.line_height.min(segment_run.bounds.height),
        );
        tr.emit(
            chunk,
            chunk_bounds,
            TextJustify::Left,
            segment_run.font_size,
            segment.color,
            false,
        );
        flow.x += chunk_width;
    }
}

fn measure_tooltip_segments_width(
    tr: &mut TooltipTextRenderer<'_>,
    segments: &[TooltipTextSegmentRender],
    font_size: f32,
) -> f32 {
    segments
        .iter()
        .map(|segment| {
            tr.font_sys
                .measure_markup_width(&segment.text, None, font_size)
        })
        .sum()
}

fn tooltip_segment_start_x(
    bounds: Rectangle,
    justify: TextJustify,
    total_width: f32,
    wrap: bool,
) -> f32 {
    if wrap {
        return bounds.x;
    }
    match justify {
        TextJustify::Center => bounds.x + ((bounds.width - total_width) / 2.0).max(0.0),
        TextJustify::Right => bounds.x + (bounds.width - total_width).max(0.0),
        _ => bounds.x,
    }
}

fn tooltip_segment_chunks(text: &str, wrap: bool) -> Box<dyn Iterator<Item = &str> + '_> {
    if wrap {
        Box::new(text.split_inclusive(char::is_whitespace))
    } else {
        Box::new(std::iter::once(text))
    }
}

fn starts_wrapped_tooltip_segment_line(
    wrap: bool,
    chunk: &str,
    x: f32,
    chunk_width: f32,
    left: f32,
    right: f32,
) -> bool {
    wrap && x > left && x + chunk_width > right && !chunk.trim().is_empty()
}

#[derive(Clone, Copy)]
struct TooltipLinePlacement {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

struct TooltipTextRun<'a> {
    text: &'a str,
    bounds: Rectangle,
    justify: TextJustify,
    font_size: f32,
    color: [f32; 4],
    wrap: bool,
}

fn tooltip_line_bounds(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(width, height))
}

fn emit_tooltip_text_run(
    batch: &mut QuadBatch,
    font_sys: &mut WowFontSystem,
    glyph_atlas: &mut GlyphAtlas,
    run: TooltipTextRun<'_>,
) {
    let rule = glyph_atlas.pixel_rule();
    emit_text_quads(
        batch,
        font_sys,
        glyph_atlas,
        wow_ui_sim::render::glyph::StyledTextRequest {
            shape: wow_ui_sim::render::glyph::TextLayoutCacheRequest {
                text: run.text,
                bounds: run.bounds,
                font_path: None,
                font_size: run.font_size,
                word_wrap: run.wrap,
                max_lines: 0,
                spacing: 0.0,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
                smooth_scaling: false,
                truncate: None,
            },
            style: wow_ui_sim::render::glyph::TextStyle {
                color: run.color,
                justify_h: run.justify,
                justify_v: TextJustify::Center,
                shadow: None,
                shadow_offset: (0.0, 0.0),
                glyph_style: TextOutline::None.into(),
                alpha_gradient: None,
=======
                rule,
                indent: 0.0,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
            },
            style: tooltip_run_style(run.color, run.justify),
            pre_stripped: None,
        },
        GLYPH_ATLAS_TEX_INDEX,
    );
}

fn tooltip_run_style(
    color: [f32; 4],
    justify: TextJustify,
) -> wow_ui_sim::render::glyph::TextStyle {
    wow_ui_sim::render::glyph::TextStyle {
        color,
        justify_h: justify,
        justify_v: TextJustify::Center,
        shadow: None,
        shadow_offset: (0.0, 0.0),
        outline: TextOutline::None,
        alpha_gradient: None,
    }
}

#[cfg(test)]
#[path = "tooltip_tests.rs"]
mod tooltip_tests;

#[cfg(all(test, any(feature = "client-retail", feature = "client-ptr")))]
#[path = "tooltip_rows_tests.rs"]
mod tooltip_rows_tests;
