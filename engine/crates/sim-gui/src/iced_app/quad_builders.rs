//! Widget-specific quad emitters for rendering WoW frames.

use iced::{Point, Rectangle, Size};

use wow_ui_sim::render::font::WowFontSystem;
use wow_ui_sim::render::glyph::{
    GlyphAtlas, GlyphStyle, InlineTextRun, StyledTextRequest, TextStyle, emit_inline_markup_quads,
    emit_styled_text_quads,
};
use wow_ui_sim::render::widget_text::{WidgetTextLayout, letter_scale, shadow_offset_in_pixels};
use wow_ui_sim::render::{BlendMode, QuadBatch};
use wow_ui_sim::widget::{Affine2, WidgetType};

use super::masking::{MaskedRegion, apply_mask_textures, has_turned_mask};
use super::message_frame_render::{MessageFrameTextRenderer, emit_message_frame_text};
use super::statusbar::StatusBarFill;
use super::tooltip::TooltipRenderData;
#[path = "quad_builders_backdrop.rs"]
mod backdrop;

#[path = "quad_builders_clipping.rs"]
mod clipping;

#[path = "quad_builders_animation.rs"]
mod animation;

#[path = "quad_builders_textures.rs"]
mod textures;
pub(super) use textures::{slice_source_size, texture_is_deformed, texture_render_alpha};

#[path = "quad_builders_cooldown.rs"]
mod cooldown;

#[path = "quad_builders_button.rs"]
mod button;

use animation::move_region_vertices;
pub(super) use animation::{
    animate_region_quads, region_transform, transform_vertices, transformed_bounds,
};
pub(super) use button::emit_button_highlight;
pub(super) use clipping::{
    clip_deformed_texture, clip_deformed_texture_to_cells, clip_recent_quads, clip_to_sector,
};
use textures::{region_on_pixels, stretch_region, texture_is_sliced};
pub(super) use textures::{
    build_minimap_quads, build_texture_quads, remap_atlas_crop_uv4, shift_and_wrap_uvs,
    slice_texel_size, snap_lone_corners, snap_region_to_pixel_grid,
};

/// Build quads for a Frame widget.
pub fn build_frame_quads(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    f: &wow_ui_sim::widget::Frame,
    alpha: f32,
) {
    emit_fog_of_war_quads(batch, bounds, f, alpha);

    // Nine-slice frames render their pieces through the child Texture pass
    // (see `quad_builders_textures.rs` → `emit_nine_slice_atlas`), so the
    // parent Frame must not add an extra border here. The previous 2 px gold
    // fallback used to paint a visible box behind any frame that had a
    // nine-slice layout registered — it's the "offset border box behind the
    // tooltip" artifact reported in PLAN.md #53.
}

const FOG_OPACITY: f32 = 0.6;
const FOG_EDGE_FRACTION: f32 = 0.05;
const FOG_EDGE_MIN_WIDTH: f32 = 16.0;
const FOG_EDGE_MAX_WIDTH: f32 = 48.0;

struct FogOverlayRects {
    fade: Option<Rectangle>,
    solid: Option<Rectangle>,
}

fn emit_fog_of_war_quads(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    frame: &wow_ui_sim::widget::Frame,
    alpha: f32,
) {
    if !is_fog_of_war_frame(frame) {
        return;
    }
    let Some(fog_alpha) = fog_overlay_alpha(frame, alpha) else {
        return;
    };
    let Some(rects) = fog_overlay_rects(bounds) else {
        return;
    };

    if let Some(fade_bounds) = rects.fade {
        batch.push_gradient(
            fade_bounds,
            [
                [0.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, fog_alpha],
                [0.0, 0.0, 0.0, fog_alpha],
                [0.0, 0.0, 0.0, 0.0],
            ],
        );
    }
    if let Some(solid_bounds) = rects.solid {
        batch.push_solid(solid_bounds, [0.0, 0.0, 0.0, fog_alpha]);
    }
}

fn is_fog_of_war_frame(frame: &wow_ui_sim::widget::Frame) -> bool {
    frame
        .object_type_name
        .as_deref()
        .is_some_and(|name| name.eq_ignore_ascii_case("FogOfWarFrame"))
        && frame.fog_of_war_background_atlas.is_some()
}

fn fog_overlay_alpha(frame: &wow_ui_sim::widget::Frame, alpha: f32) -> Option<f32> {
    let fog_alpha =
        alpha * FOG_OPACITY * frame.fog_of_war_mask_scalar.unwrap_or(1.0).clamp(0.0, 1.0);
    (fog_alpha > f32::EPSILON).then_some(fog_alpha)
}

fn fog_overlay_rects(bounds: Rectangle) -> Option<FogOverlayRects> {
    const EXPLORED_LEFT_FRACTION: f32 = 0.5;
    let explored_left_fraction = EXPLORED_LEFT_FRACTION.clamp(0.0, 1.0);
    let fog_fraction = 1.0 - explored_left_fraction;
    if fog_fraction <= f32::EPSILON {
        return None;
    }

    let fog_start_x = bounds.x + bounds.width * explored_left_fraction;
    let fog_width = bounds.width * fog_fraction;
    let fade_width = (bounds.width * FOG_EDGE_FRACTION)
        .clamp(FOG_EDGE_MIN_WIDTH, FOG_EDGE_MAX_WIDTH)
        .min(fog_width);
    let fade = (fade_width > f32::EPSILON).then(|| {
        Rectangle::new(
            Point::new(fog_start_x, bounds.y),
            Size::new(fade_width, bounds.height),
        )
    });

    let solid_start_x = fog_start_x + fade_width;
    let solid_width = bounds.x + bounds.width - solid_start_x;
    let solid = (solid_width > f32::EPSILON).then(|| {
        Rectangle::new(
            Point::new(solid_start_x, bounds.y),
            Size::new(solid_width, bounds.height),
        )
    });

    Some(FogOverlayRects { fade, solid })
}

pub(super) fn color_with_alpha(c: &wow_ui_sim::widget::Color, alpha: f32) -> [f32; 4] {
    [c.r, c.g, c.b, c.a * alpha]
}

pub(super) struct WidgetTextRenderer<'a> {
    pub(super) batch: &'a mut QuadBatch,
    pub(super) font_sys: &'a mut WowFontSystem,
    pub(super) glyph_atlas: &'a mut GlyphAtlas,
}

fn fontstring_alpha_gradient(
    f: &wow_ui_sim::widget::Frame,
) -> Option<wow_ui_sim::widget::AlphaGradient> {
    if f.widget_type != WidgetType::FontString {
        return None;
    }
    f.alpha_gradient.as_deref().copied()
}

/// Emit text quads for a widget, extracting color/shadow from the frame.
pub(super) fn emit_widget_text_quads(
    text_renderer: &mut WidgetTextRenderer<'_>,
    f: &wow_ui_sim::widget::Frame,
    layout: WidgetTextLayout<'_>,
) {
    let layout = layout.as_drawn(f);
    let color = color_with_alpha(&f.text_color, layout.alpha);
    let shadow = (f.shadow_color.a > 0.0).then(|| color_with_alpha(&f.shadow_color, layout.alpha));
    let clip_bounds = layout.bounds;
    let vert_before = text_renderer.batch.vertices.len();
    if wow_ui_sim::render::inline_markup::has_inline_icons(&layout.text) {
        emit_widget_inline_text_quads(text_renderer, f, &layout, color, shadow);
        // Text that fits stays whole: its outline and the rounding to pixels
        // reach past the bounds. Pieces with icons are not shortened to fit.
        clip_recent_quads(text_renderer.batch, vert_before, clip_bounds);
    } else {
        emit_plain_widget_text(text_renderer, f, &layout, color, shadow);
    }
}

fn emit_plain_widget_text(
    renderer: &mut WidgetTextRenderer<'_>,
    frame: &wow_ui_sim::widget::Frame,
    layout: &WidgetTextLayout<'_>,
    color: [f32; 4],
    shadow: Option<[f32; 4]>,
) {
    let request = StyledTextRequest {
        shape: layout.shape(frame),
        style: TextStyle {
            color,
            shadow,
            shadow_offset: shadow_offset_in_pixels(frame),
            glyph_style: GlyphStyle::of(frame),
            justify_h: layout.justify_h,
            justify_v: layout.justify_v,
            alpha_gradient: fontstring_alpha_gradient(frame),
        },
        pre_stripped: frame
            .text_stripped
            .as_deref()
            .filter(|_| frame.text_segments.is_empty()),
    };
    emit_styled_text_quads(
        renderer.batch,
        renderer.font_sys,
        renderer.glyph_atlas,
        request,
    );
}

/// Text with `|T`/`|A` escapes: drawn piece by piece so the icons take room
/// in the line.
fn emit_widget_inline_text_quads(
    text_renderer: &mut WidgetTextRenderer<'_>,
    f: &wow_ui_sim::widget::Frame,
    layout: &WidgetTextLayout<'_>,
    color: [f32; 4],
    shadow: Option<[f32; 4]>,
) {
    let runs = [InlineTextRun {
        text: &layout.text,
        color,
    }];
    emit_inline_markup_quads(
        text_renderer.batch,
        text_renderer.font_sys,
        text_renderer.glyph_atlas,
        &layout.inline(f, &runs, shadow),
        true,
    );
}

pub struct FrameQuadEmit<'a> {
    pub id: u64,
    pub widget: &'a wow_ui_sim::widget::Frame,
    pub bounds: Rectangle,
    pub clip_bounds: Option<Rectangle>,
    pub bar_fill: Option<&'a StatusBarFill>,
    pub pressed_frame: Option<u64>,
    pub hovered_frame: Option<u64>,
    pub message_frames: Option<
        &'a std::collections::HashMap<u64, wow_ui_sim::lua_api::message_frame::MessageFrameData>,
    >,
    pub tooltip_data: Option<&'a std::collections::HashMap<u64, TooltipRenderData>>,
    pub quest_blobs:
        Option<&'a std::collections::HashMap<u64, wow_ui_sim::lua_api::state::QuestBlobState>>,
    pub registry: &'a wow_ui_sim::widget::WidgetRegistry,
    pub elapsed_secs: f64,
    pub eff_alpha: f32,
}

/// Whether a region can draw outside its rect with triangles that are not
/// axis-aligned: lines and deformed textures. A clip must cut their triangles,
/// and their rect alone cannot show that a clip hides them.
pub(super) fn needs_triangle_clip(frame: &wow_ui_sim::widget::Frame) -> bool {
    frame.widget_type == WidgetType::Line || texture_is_deformed(frame)
}

/// Emit quads for a single visible frame based on its widget type.
///
/// `eff_alpha` is the effective alpha from the ancestor chain (`parent_alpha * f.alpha`),
/// matching WoW's `GetEffectiveAlpha()` behavior where parent alpha dims all descendants.
pub fn emit_frame_quads(
    batch: &mut QuadBatch,
    text_ctx: &mut Option<(&mut WowFontSystem, &mut GlyphAtlas)>,
    mut frame: FrameQuadEmit<'_>,
) {
    let Some(place) = draw_at_animated_place(&mut frame) else {
        return;
    };
    let vert_before = batch.vertices.len();
    // A native backdrop is below everything else the frame draws, for every
    // widget type that has one.
    if frame.widget.backdrop.enabled {
        backdrop::emit_backdrop_quads(batch, frame.bounds, frame.widget, frame.eff_alpha);
        snap_native_art_to_pixel_grid(batch, vert_before);
    }
    dispatch_widget_quads(batch, text_ctx, &frame, &place);
    // These have vertices inside their region, which keep their place.
    let places_itself = matches!(
        frame.widget.widget_type,
        WidgetType::Texture | WidgetType::Line | WidgetType::Cooldown
    );
    if !places_itself {
        snap_native_art_to_pixel_grid(batch, vert_before);
    }
    move_region_vertices(&mut batch.vertices[vert_before..], &place);
    clip_region_quads(batch, &frame, &place, vert_before);
    stretch_texture_onto_pixels(
        &mut batch.vertices[vert_before..],
        &frame,
        &place,
        pixel_scale(text_ctx),
    );

    let blob_start = batch.vertices.len();
    emit_quest_blob_quads(batch, &frame);
    transform_vertices(&mut batch.vertices[blob_start..], &place);
}

/// Put a frame where animations show it. A frame that they only move is laid
/// out there: its text stays sharp, and its slices keep their rounding to
/// pixels. Otherwise the map for its vertices is left. None when animations
/// leave nothing of the frame.
fn draw_at_animated_place(frame: &mut FrameQuadEmit<'_>) -> Option<Affine2> {
    let Some(map) = region_transform(frame.registry, frame.id, frame.bounds) else {
        return Some(Affine2::IDENTITY);
    };
    map.inverse()?;
    // A line is drawn between its ends, wherever its rect is.
    if map.is_translation() && frame.widget.widget_type != WidgetType::Line {
        frame.bounds = transformed_bounds(&map, frame.bounds);
        return Some(Affine2::IDENTITY);
    }
    Some(map)
}

/// Whether the drawn quads of the region are not upright rects.
pub(super) fn draws_deformed(widget: &wow_ui_sim::widget::Frame, map: Option<&Affine2>) -> bool {
    needs_triangle_clip(widget) || map.is_some_and(|map| !map.keeps_upright())
}

fn clip_region_quads(
    batch: &mut QuadBatch,
    frame: &FrameQuadEmit<'_>,
    place: &Affine2,
    vert_before: usize,
) {
    let Some(clip_bounds) = frame.clip_bounds else {
        return;
    };
    if has_inner_vertices(frame, place) {
        clip_deformed_texture(batch, vert_before, clip_bounds);
    } else {
        clip_recent_quads(batch, vert_before, clip_bounds);
    }
}

/// Backdrops and button art of the widget itself are ordinary textures in the
/// client, which snap unless told otherwise. Text (tex_index >= 0) has its own
/// placement.
fn snap_native_art_to_pixel_grid(batch: &mut QuadBatch, vert_before: usize) {
    use wow_ui_sim::render::shader::{FLAG_SNAP_X, FLAG_SNAP_Y};
    for vertex in &mut batch.vertices[vert_before..] {
        if vertex.tex_index < 0 {
            vertex.flags |= FLAG_SNAP_X | FLAG_SNAP_Y;
        }
    }
}

fn dispatch_widget_quads(
    batch: &mut QuadBatch,
    text_ctx: &mut Option<(&mut WowFontSystem, &mut GlyphAtlas)>,
    frame: &FrameQuadEmit<'_>,
    place: &Affine2,
) {
    match frame.widget.widget_type {
        WidgetType::Frame | WidgetType::StatusBar => {
            build_frame_quads(batch, frame.bounds, frame.widget, frame.eff_alpha)
        }
        WidgetType::MessageFrame => emit_message_frame_quads(batch, text_ctx, frame),
        WidgetType::GameTooltip => emit_tooltip_quads(batch, text_ctx, frame),
        WidgetType::Minimap => {
            build_minimap_quads(batch, frame.bounds, frame.widget, frame.eff_alpha)
        }
        WidgetType::Button => button::emit_button_quads_with_text(batch, text_ctx, frame),
        WidgetType::Texture => {
            emit_texture_region_quads(batch, frame, place, pixel_scale(text_ctx))
        }
        WidgetType::FontString => emit_fontstring_quads(batch, text_ctx, frame),
        WidgetType::SimpleHTML => {
            super::simple_html_render::emit_simple_html(batch, text_ctx, frame)
        }
        WidgetType::CheckButton => button::emit_checkbutton_quads(batch, text_ctx, frame),
        WidgetType::EditBox => button::emit_editbox_with_text(
            batch,
            frame.bounds,
            frame.widget,
            text_ctx,
            frame.eff_alpha,
        ),
        WidgetType::Cooldown => cooldown::emit_cooldown_quads(batch, frame),
        WidgetType::Line => {
            let vert_before = batch.vertices.len();
            super::quad_builders_line::build_line_quads(
                batch,
                frame.widget,
                frame.registry,
                frame.eff_alpha,
            );
            apply_region_masks(batch, frame, place, vert_before);
        }
        _ => {}
    }
}

fn emit_tooltip_quads(
    batch: &mut QuadBatch,
    text_ctx: &mut Option<(&mut WowFontSystem, &mut GlyphAtlas)>,
    frame: &FrameQuadEmit<'_>,
) {
    if wow_ui_sim::client_profile::ACTIVE.draws_tooltip_rows_as_font_strings() {
        // Its rows are FontStrings, and its art comes with `SharedTooltipArtTemplate`.
        return;
    }
    super::tooltip::build_tooltip_quads(
        super::tooltip::TooltipRender {
            batch,
            bounds: frame.bounds,
            tooltip_data: frame.tooltip_data,
            id: frame.id,
            eff_alpha: frame.eff_alpha,
            eff_scale: frame.widget.effective_scale,
            draw_background: !frame.widget.children_keys.contains_key("NineSlice"),
            has_backdrop: frame.widget.backdrop.enabled,
        },
        text_ctx,
    );
}

fn emit_message_frame_quads(
    batch: &mut QuadBatch,
    text_ctx: &mut Option<(&mut WowFontSystem, &mut GlyphAtlas)>,
    frame: &FrameQuadEmit<'_>,
) {
    build_frame_quads(batch, frame.bounds, frame.widget, frame.eff_alpha);
    if let Some((fs, ga)) = text_ctx
        && let Some(mf_map) = frame.message_frames
    {
        let mut render = MessageFrameTextRenderer {
            batch,
            font_sys: fs,
            glyph_atlas: ga,
        };
        emit_message_frame_text(
            &mut render,
            frame.widget,
            frame.id,
            frame.bounds,
            mf_map,
            frame.eff_alpha,
            frame.elapsed_secs,
        );
    }
}

/// Physical pixels per unit of the canvas, once a screen is known.
fn pixel_scale(text_ctx: &Option<(&mut WowFontSystem, &mut GlyphAtlas)>) -> Option<f32> {
    text_ctx.as_ref().map(|(_, atlas)| atlas.raster_scale())
}

fn emit_texture_region_quads(
    batch: &mut QuadBatch,
    frame: &FrameQuadEmit<'_>,
    place: &Affine2,
    pixel_scale: Option<f32>,
) {
    if frame.widget.is_mask {
        return;
    }
    if is_inactive_button_highlight_texture(frame) {
        return;
    }
    let vert_before = batch.vertices.len();
    let bounds = texture_bounds(frame, place, pixel_scale);
    build_texture_quads(
        batch,
        bounds,
        frame.widget,
        frame.bar_fill,
        texture_render_alpha(frame.widget, frame.registry, frame.eff_alpha),
    );
    apply_region_masks(batch, frame, place, vert_before);
    snap_region_to_pixel_grid(batch, vert_before, bounds, frame.widget);
}

/// Cut a drawn texture or line by its masks.
fn apply_region_masks(
    batch: &mut QuadBatch,
    frame: &FrameQuadEmit<'_>,
    place: &Affine2,
    vert_before: usize,
) {
    if frame.widget.mask_textures.is_empty() {
        return;
    }
    let region = MaskedRegion {
        bounds: frame.bounds,
        deformed: has_inner_vertices(frame, place),
        place: *place,
        masks: &frame.widget.mask_textures,
    };
    apply_mask_textures(batch, vert_before, region, frame.registry);
}

/// Stretch what a texture shows inside its clip rectangle onto whole pixels.
///
/// MEASURED on 12.2.0.71601 (tests/render/reference): a region is clipped
/// first and rounded to pixels afterwards. Texture coordinates and masks follow
/// from the region before that.
fn stretch_texture_onto_pixels(
    vertices: &mut [wow_ui_sim::render::QuadVertex],
    frame: &FrameQuadEmit<'_>,
    place: &Affine2,
    pixel_scale: Option<f32>,
) {
    let is_upright = frame.widget.widget_type == WidgetType::Texture && place.keeps_upright();
    let Some(scale) = pixel_scale.filter(|_| is_upright) else {
        return;
    };
    let region = transformed_bounds(place, texture_bounds(frame, place, pixel_scale));
    let shown = match frame.clip_bounds {
        Some(clip) => region.intersection(&clip),
        None => Some(region),
    };
    if let Some(shown) = shown {
        stretch_region(
            vertices,
            shown,
            region_on_pixels(shown, frame.widget, scale),
        );
    }
}

/// Where a texture is laid out. MEASURED on 12.2.0.71601 (tests/render/reference):
/// slices are laid out in the region after it is rounded to pixels.
fn texture_bounds(
    frame: &FrameQuadEmit<'_>,
    place: &Affine2,
    pixel_scale: Option<f32>,
) -> Rectangle {
    match pixel_scale {
        Some(scale) if *place == Affine2::IDENTITY && texture_is_sliced(frame.widget) => {
            region_on_pixels(frame.bounds, frame.widget, scale)
        }
        _ => frame.bounds,
    }
}

/// Whether the widget draws other shapes than upright rectangles, so that a cut has to go through
/// its triangles.
fn has_inner_vertices(frame: &FrameQuadEmit<'_>, place: &Affine2) -> bool {
    frame.widget.widget_type == WidgetType::Cooldown
        || frame.bar_fill.is_some_and(|fill| fill.radial)
        || draws_deformed(frame.widget, Some(place))
        || has_turned_mask(frame.registry, place, &frame.widget.mask_textures)
}

fn is_inactive_button_highlight_texture(frame: &FrameQuadEmit<'_>) -> bool {
    if frame.widget.parent_key.as_deref() != Some("HighlightTexture") {
        return false;
    }
    let Some(parent_id) = frame.widget.parent_id else {
        return false;
    };
    let Some(parent) = frame.registry.get(parent_id) else {
        return false;
    };
    if !matches!(
        parent.widget_type,
        WidgetType::Button | WidgetType::CheckButton
    ) {
        return false;
    }
    // Hover render goes through `append_hover_highlight` (overlay batch); the
    // generic draw loop must treat the slot child as inactive so additive
    // blending is applied once. Locked highlights bypass the suppression and
    // render through the generic loop because no hover state will toggle them.
    !parent.highlight_locked
}

fn emit_fontstring_quads(
    batch: &mut QuadBatch,
    text_ctx: &mut Option<(&mut WowFontSystem, &mut GlyphAtlas)>,
    frame: &FrameQuadEmit<'_>,
) {
    let drawn_by_tooltip = !wow_ui_sim::client_profile::ACTIVE.draws_tooltip_rows_as_font_strings()
        && is_tooltip_line_frame(frame);
    if drawn_by_tooltip {
        return;
    }
    let Some((fs, ga)) = text_ctx else {
        return;
    };
    let bounds = button::button_text_bounds(frame);
    let stretch = frame.registry.font_stretch(frame.widget);
    if let Some(layout) = WidgetTextLayout::of_font_string(fs, frame.widget, bounds, stretch) {
        let layout = WidgetTextLayout {
            alpha: frame.eff_alpha,
            ..layout
        };
        let mut text_renderer = WidgetTextRenderer {
            batch,
            font_sys: fs,
            glyph_atlas: ga,
        };
        emit_widget_text_quads(&mut text_renderer, frame.widget, layout);
    }
}

fn is_tooltip_line_frame(frame: &FrameQuadEmit<'_>) -> bool {
    let Some(parent_id) = frame.widget.parent_id else {
        return false;
    };
    let Some(parent) = frame.registry.get(parent_id) else {
        return false;
    };
    parent.widget_type == WidgetType::GameTooltip
        && frame
            .widget
            .parent_key
            .as_deref()
            .is_some_and(is_tooltip_line_parent_key)
}

fn is_tooltip_line_parent_key(parent_key: &str) -> bool {
    parent_key
        .strip_prefix("TextLeft")
        .or_else(|| parent_key.strip_prefix("TextRight"))
        .is_some_and(|suffix| !suffix.is_empty() && suffix.chars().all(|ch| ch.is_ascii_digit()))
}

fn emit_quest_blob_quads(batch: &mut QuadBatch, frame: &FrameQuadEmit<'_>) {
    let Some(quest_blobs) = frame.quest_blobs else {
        return;
    };
    let Some(blob_state) = quest_blobs.get(&frame.id) else {
        return;
    };
    if blob_state.map_id == 0 {
        return;
    }
    for polygon in &blob_state.scenario_polygons {
        emit_styled_quest_blob(batch, frame, blob_state, polygon);
    }
    for &quest_id in &blob_state.active_quests {
        for blob in
            wow_ui_sim::quest_poi_blobs::get_quest_blobs_for_map(quest_id, blob_state.map_id)
        {
            emit_styled_quest_blob(batch, frame, blob_state, blob.vertices);
        }
    }
}

fn emit_styled_quest_blob(
    batch: &mut QuadBatch,
    frame: &FrameQuadEmit<'_>,
    style: &wow_ui_sim::lua_api::state::QuestBlobState,
    vertices: &[(f32, f32)],
) {
    let fill_alpha = style.fill_opacity() * frame.eff_alpha;
    if fill_alpha > 0.0 {
        emit_blob_polygon(
            batch,
            frame.bounds,
            vertices,
            style.fill_texture.as_deref(),
            fill_alpha,
        );
    }
    emit_styled_blob_border(batch, frame, style, vertices);
}

fn emit_styled_blob_border(
    batch: &mut QuadBatch,
    frame: &FrameQuadEmit<'_>,
    style: &wow_ui_sim::lua_api::state::QuestBlobState,
    vertices: &[(f32, f32)],
) {
    let border_alpha = style.border_opacity() * frame.eff_alpha;
    let Some(path) = style.border_texture.as_deref() else {
        return;
    };
    let Some(scalar) = style.border_scalar.filter(|n| *n > 0.0) else {
        return;
    };
    if border_alpha > 0.0 {
        emit_blob_border(
            batch,
            frame.bounds,
            vertices,
            path,
            scalar as f32,
            border_alpha,
        );
    }
}

// INFERRED (R88h109): use the supplied scalar as the logical stroke thickness.
// The native border extrusion and UV mapping remain unknown.
fn emit_blob_border(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    vertices: &[(f32, f32)],
    path: &str,
    thickness: f32,
    alpha: f32,
) {
    if vertices.len() < 3 {
        return;
    }
    let position = |(u, v): (f32, f32)| [bounds.x + u * bounds.width, bounds.y + v * bounds.height];
    for (a, b) in vertices.iter().zip(vertices.iter().cycle().skip(1)) {
        let a = position(*a);
        let b = position(*b);
        emit_blob_border_edge(batch, a, b, path, thickness, alpha);
    }
}

fn emit_blob_border_edge(
    batch: &mut QuadBatch,
    a: [f32; 2],
    b: [f32; 2],
    path: &str,
    thickness: f32,
    alpha: f32,
) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let length = dx.hypot(dy);
    if length == 0.0 {
        return;
    }
    let offset = [-dy / length * thickness, dx / length * thickness];
    let shifted = |p: [f32; 2]| [p[0] + offset[0], p[1] + offset[1]];
    let color = [1.0, 1.0, 1.0, alpha];
    for (positions, uvs) in [
        ([a, b, shifted(b)], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]),
        (
            [a, shifted(b), shifted(a)],
            [[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        ),
    ] {
        batch.push_textured_triangle_path(positions, uvs, path, color, BlendMode::Alpha);
    }
}

fn emit_blob_polygon(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    vertices: &[(f32, f32)],
    fill_texture: Option<&str>,
    alpha: f32,
) {
    if vertices.len() < 3 {
        return;
    }

    let color = [1.0, 1.0, 1.0, alpha];
    for i in 1..vertices.len() - 1 {
        let triangle = [vertices[0], vertices[i], vertices[i + 1]];
        let positions =
            triangle.map(|(u, v)| [bounds.x + u * bounds.width, bounds.y + v * bounds.height]);
        let uvs = triangle.map(|(u, v)| [u, v]);
        if let Some(path) = fill_texture {
            batch.push_textured_triangle_path(positions, uvs, path, color, BlendMode::Alpha);
        } else {
            batch.push_solid_triangle(positions, color);
        }
    }
}

#[cfg(test)]
#[path = "quad_builders_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "quad_builders_alpha_gradient_tests.rs"]
mod alpha_gradient_tests;
