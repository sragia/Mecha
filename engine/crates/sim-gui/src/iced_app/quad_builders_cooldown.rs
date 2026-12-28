//! What a Cooldown draws itself: its swipe and the edge of it. The countdown numbers are a
//! FontString of the frame.
//!
//! Not modelled: the flash at the end (`SetBlingTexture`). How it moves and fades is unknown.

use iced::{Rectangle, Size};
use std::f32::consts::TAU;

use wow_ui_sim::render::shader::FLAG_CIRCLE_CLIP;
use wow_ui_sim::render::{BlendMode, QuadBatch};

use super::textures::snap_edges_to_pixel_grid;
use super::{FrameQuadEmit, clip_deformed_texture, clip_to_sector, color_with_alpha};

pub(super) fn emit_cooldown_quads(batch: &mut QuadBatch, frame: &FrameQuadEmit<'_>) {
    let Some(progress) = frame.widget.cooldown_progress(frame.elapsed_secs) else {
        return;
    };
    let start = batch.vertices.len();
    // `SetRotation` turns the start of the sweep, not the picture: "Rotates the "start" clockwise
    // a certain degrees where 0 is straight up" (warcraft.wiki.gg, XML/Cooldown).
    let from = frame.widget.rotation / TAU;
    let hand = from + progress as f32;
    emit_swipe(batch, frame, from, hand);
    emit_edge(batch, frame, hand);
    snap_edges_to_pixel_grid(&mut batch.vertices[start..], frame.bounds);
}

/// The clock hand uncovers the swipe texture, or covers it when reversed: "true will reveal the
/// swipe texture clockwise, false will hide it clockwise" (warcraft.wiki.gg, XML/Cooldown).
fn emit_swipe(batch: &mut QuadBatch, frame: &FrameQuadEmit<'_>, from: f32, hand: f32) {
    let cooldown = frame.widget;
    let Some(color) = cooldown
        .cooldown_swipe_color
        .filter(|_| cooldown.cooldown_draw_swipe)
    else {
        return;
    };
    let color = color_with_alpha(&color, frame.eff_alpha);
    let start = batch.vertices.len();
    if let Some(path) = cooldown.cooldown_swipe_texture.as_deref() {
        let (left, top, right, bottom) = cooldown
            .cooldown_tex_coord_range
            .unwrap_or((0.0, 0.0, 1.0, 1.0));
        let shown = Rectangle::new([left, top].into(), Size::new(right - left, bottom - top));
        batch.push_textured_path_uv(frame.bounds, shown, path, color, BlendMode::Alpha);
    } else {
        batch.push_solid(frame.bounds, color);
    }
    let shown = if cooldown.cooldown_reverse {
        [from, hand]
    } else {
        [hand, from + 1.0]
    };
    clip_to_sector(batch, start, frame.bounds, shown);
}

/// The edge texture points from the middle to the top of its file, and turns with the hand.
///
/// INFERRED: it is cut off at the borders of the frame, or at the circle inside them
/// (`SetUseCircularEdge`). Its default scale is the square root of 2, with which it reaches the
/// corners.
fn emit_edge(batch: &mut QuadBatch, frame: &FrameQuadEmit<'_>, hand: f32) {
    let cooldown = frame.widget;
    let Some(path) = cooldown
        .cooldown_edge_texture
        .as_deref()
        .filter(|_| cooldown.cooldown_draw_edge)
    else {
        return;
    };
    let start = batch.vertices.len();
    let color = color_with_alpha(&cooldown.cooldown_edge_color, frame.eff_alpha);
    batch.push_textured_path(frame.bounds, path, color, BlendMode::Alpha);
    let (sin, cos) = (hand * TAU).sin_cos();
    let scale = cooldown.cooldown_edge_scale as f32 / 2.0;
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for (vertex, (x, y)) in batch.vertices[start..].iter_mut().zip(corners) {
        let across = 0.5 + (x * cos - y * sin) * scale;
        let down = 0.5 + (x * sin + y * cos) * scale;
        vertex.position = [
            frame.bounds.x + across * frame.bounds.width,
            frame.bounds.y + down * frame.bounds.height,
        ];
        vertex.local_uv = [across, down];
        if cooldown.cooldown_use_circular_edge {
            vertex.flags |= FLAG_CIRCLE_CLIP;
        }
    }
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    clip_deformed_texture(batch, start, frame.bounds);
=======
    [0.0, 0.0, 0.0, 0.62] // WoW default: semi-transparent black
}

pub(super) fn emit_cooldown_edge_overlay(batch: &mut QuadBatch, frame: &FrameQuadEmit<'_>) {
    let f = frame.widget;
    if !f.cooldown_draw_edge {
        return;
    }
    let Some(path) = f.cooldown_edge_texture.as_deref() else {
        return;
    };
    let overlay_bounds = scale_rect_from_center(frame.bounds, f.cooldown_edge_scale as f32);
    batch.push_textured_path(
        overlay_bounds,
        path,
        color_with_alpha(&f.cooldown_edge_color, frame.eff_alpha),
        BlendMode::Alpha,
    );
    if f.cooldown_use_circular_edge {
        batch.set_extra_flags(4, FLAG_CIRCLE_CLIP);
    }
}

pub(super) fn emit_cooldown_bling_overlay(batch: &mut QuadBatch, frame: &FrameQuadEmit<'_>) {
    let f = frame.widget;
    if !f.cooldown_draw_bling || f.cooldown_bling_end.is_none() {
        return;
    }
    let Some(path) = f.cooldown_bling_texture.as_deref() else {
        return;
    };
    batch.push_textured_path(
        frame.bounds,
        path,
        [1.0, 1.0, 1.0, frame.eff_alpha],
        BlendMode::Alpha,
    );
}

pub(super) fn emit_cooldown_countdown_text(
    batch: &mut QuadBatch,
    text_ctx: &mut Option<(
        &mut wow_ui_sim::render::font::WowFontSystem,
        &mut wow_ui_sim::render::glyph::GlyphAtlas,
    )>,
    frame: &FrameQuadEmit<'_>,
) {
    let f = frame.widget;
    let Some(remaining) = cooldown_remaining_seconds(f, frame.elapsed_secs) else {
        return;
    };
    let Some((font_sys, glyph_atlas)) = text_ctx.as_mut() else {
        return;
    };
    let Some(text) = cooldown_countdown_text(f, remaining) else {
        return;
    };
    let Some(countdown_id) = f.cooldown_countdown_font_string_id else {
        return;
    };
    let Some(countdown_frame) = frame.registry.get(countdown_id) else {
        return;
    };
    let mut text_renderer = WidgetTextRenderer {
        batch,
        font_sys,
        glyph_atlas,
    };
    emit_widget_text_quads(
        &mut text_renderer,
        countdown_frame,
        WidgetTextLayout {
            text: &text,
            bounds: frame.bounds,
            justify_h: countdown_frame.justify_h,
            justify_v: countdown_frame.justify_v,
            word_wrap: false,
            max_lines: 1,
            alpha: frame.eff_alpha,
        },
    );
}

fn cooldown_remaining_seconds(f: &wow_ui_sim::widget::Frame, elapsed_secs: f64) -> Option<f64> {
    f.cooldown_remaining_seconds(elapsed_secs)
}

fn cooldown_elapsed_since_start(f: &wow_ui_sim::widget::Frame, elapsed_secs: f64) -> f64 {
    f.cooldown_elapsed_since_start(elapsed_secs)
}

pub(super) fn cooldown_countdown_text(
    f: &wow_ui_sim::widget::Frame,
    remaining: f64,
) -> Option<String> {
    if f.cooldown_has_countdown_formatter {
        return f.cooldown_formatted_countdown_text.clone();
    }
    let threshold = f.cooldown_countdown_abbrev_threshold_seconds;
    if f.cooldown_use_aura_display_time {
        return Some(format!("{}", remaining.ceil() as i64));
    }
    if (60.0..=3600.0).contains(&threshold) && remaining < threshold {
        let seconds = remaining.ceil() as i64;
        return Some(format!("{}:{:02}", seconds / 60, seconds % 60));
    }
    let decimal_threshold = f.cooldown_countdown_milliseconds_threshold_seconds;
    if remaining < decimal_threshold {
        Some(format!("{remaining:.1}"))
    } else {
        Some(format!("{}", remaining.ceil() as i64))
    }
}

pub(super) fn scale_rect_from_center(bounds: Rectangle, scale: f32) -> Rectangle {
    use iced::{Point, Size};
    if (scale - 1.0).abs() < f32::EPSILON {
        return bounds;
    }
    let scaled_width = bounds.width * scale;
    let scaled_height = bounds.height * scale;
    Rectangle::new(
        Point::new(
            bounds.x + (bounds.width - scaled_width) * 0.5,
            bounds.y + (bounds.height - scaled_height) * 0.5,
        ),
        Size::new(scaled_width, scaled_height),
    )
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

#[cfg(test)]
mod tests {
    use super::emit_cooldown_quads;
    use crate::iced_app::quad_builders::FrameQuadEmit;
    use iced::{Rectangle, Size};
    use std::f32::consts::{PI, SQRT_2};
    use wow_ui_sim::render::shader::FLAG_CIRCLE_CLIP;
    use wow_ui_sim::render::{QuadBatch, QuadVertex};
    use wow_ui_sim::widget::{Color, Frame, WidgetRegistry, WidgetType};

    const SIZE: f32 = 40.0;

    /// A quarter of its time has passed.
    fn cooldown() -> Frame {
        let mut cooldown = Frame::new(WidgetType::Cooldown, None, None);
        cooldown.cooldown_active = true;
        cooldown.cooldown_start = 100.0;
        cooldown.cooldown_duration = 10.0;
        cooldown.cooldown_swipe_color = Some(Color::new(0.0, 0.0, 0.0, 0.8));
        cooldown.cooldown_draw_edge = false;
        cooldown
    }

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    fn drawn(cooldown: &Frame, now: f64) -> QuadBatch {
        let mut batch = QuadBatch::new();
=======
    #[test]
    fn cooldown_swipe_progress_does_not_depend_on_the_mod_rate() {
        let bounds = Rectangle::new(Point::new(10.0, 20.0), Size::new(40.0, 50.0));
        let mut cooldown = Frame::new(WidgetType::Cooldown, None, None);
        // A cooldown of 10 s; the widget stores the duration divided by the rate.
        for (mod_rate, stored) in [(1.0, 10.0), (2.0, 5.0), (0.5, 20.0)] {
            cooldown.cooldown_mod_rate = mod_rate;
            cooldown.cooldown_duration = stored;
            for (reverse, progress) in [(false, 0.25), (true, 0.75)] {
                cooldown.cooldown_reverse = reverse;
                let mut batch = QuadBatch::new();
                build_cooldown_quads(&mut batch, bounds, &cooldown, 2.5, 1.0);
                assert_eq!(
                    batch.vertices[0].tex_coords[0], progress,
                    "rate {mod_rate}, reverse {reverse}: 2.5 s of 10 s"
                );
            }
        }
    }

    #[test]
    fn cooldown_bling_draws_after_the_cooldown_ended() {
        let mut batch = QuadBatch::new();
        let mut cooldown = Frame::new(WidgetType::Cooldown, None, None);
        cooldown.cooldown_bling_end = Some(6.0);
        cooldown.cooldown_draw_bling = true;
        cooldown.cooldown_bling_texture = Some("Interface/CooldownBling".to_string());

        let registry = WidgetRegistry::default();
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        let frame = FrameQuadEmit {
            id: cooldown.id,
            widget: cooldown,
            bounds: Rectangle::new([0.0, 0.0].into(), Size::new(SIZE, SIZE)),
            clip_bounds: None,
            bar_fill: None,
            pressed_frame: None,
            hovered_frame: None,
            message_frames: None,
            tooltip_data: None,
            quest_blobs: None,
            registry: &WidgetRegistry::default(),
            elapsed_secs: now,
            eff_alpha: 1.0,
        };
        emit_cooldown_quads(&mut batch, &frame);
        batch
    }

    /// The vertex that a triangle of the batch gives a point, if one covers it.
    fn vertex_at(batch: &QuadBatch, [x, y]: [f32; 2]) -> Option<QuadVertex> {
        batch
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .find_map(|triangle| {
                let [a, b, c] = triangle.map(|index| batch.vertices[index as usize]);
                let [[ax, ay], [bx, by], [cx, cy]] = [a, b, c].map(|vertex| vertex.position);
                let area = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay);
                let along_b = ((x - ax) * (cy - ay) - (cx - ax) * (y - ay)) / area;
                let along_c = ((bx - ax) * (y - ay) - (x - ax) * (by - ay)) / area;
                let inside = along_b >= 0.0 && along_c >= 0.0 && along_b + along_c <= 1.0;
                let mix = |a: f32, b: f32, c: f32| a + (b - a) * along_b + (c - a) * along_c;
                (area != 0.0 && inside).then(|| QuadVertex {
                    position: [x, y],
                    tex_coords: [0, 1].map(|axis| {
                        mix(a.tex_coords[axis], b.tex_coords[axis], c.tex_coords[axis])
                    }),
                    ..a
                })
            })
    }

    /// Whether the quarters of the frame are covered, clockwise from the top.
    fn quarters(batch: &QuadBatch) -> [bool; 4] {
        [[30.0, 11.0], [30.0, 31.0], [11.0, 30.0], [11.0, 10.0]]
            .map(|point| vertex_at(batch, point).is_some())
    }

    #[test]
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    fn the_hand_uncovers_the_swipe_clockwise_from_the_top() {
        let cooldown = cooldown();
        assert_eq!(quarters(&drawn(&cooldown, 100.0)), [true; 4]);
        assert_eq!(
            quarters(&drawn(&cooldown, 102.5)),
            [false, true, true, true]
        );
        assert_eq!(
            quarters(&drawn(&cooldown, 107.5)),
            [false, false, false, true]
        );
        assert_eq!(quarters(&drawn(&cooldown, 110.0)), [false; 4]);
    }

    #[test]
    fn a_reversed_hand_covers_the_frame_clockwise() {
        let mut cooldown = cooldown();
        cooldown.cooldown_reverse = true;
        assert_eq!(quarters(&drawn(&cooldown, 100.0)), [false; 4]);
        assert_eq!(
            quarters(&drawn(&cooldown, 102.5)),
            [true, false, false, false]
        );
        assert_eq!(
            quarters(&drawn(&cooldown, 107.5)),
            [true, true, true, false]
        );
        // The frame is empty at the end, although the hand has covered it before.
        assert_eq!(quarters(&drawn(&cooldown, 110.0)), [false; 4]);
    }
=======
    fn cooldown_countdown_remaining_is_divided_by_the_mod_rate() {
        let mut cooldown = Frame::new(WidgetType::Cooldown, None, None);
        // 10 s at rate 2.
        cooldown.cooldown_duration = 5.0;
        cooldown.cooldown_mod_rate = 2.0;

        assert_eq!(cooldown_remaining_seconds(&cooldown, 2.0), Some(4.0));
        assert_eq!(cooldown_remaining_seconds(&cooldown, 10.0), None);
    }

    #[test]
    fn cooldown_edge_and_bling_overlays_emit_textured_quads() {
        let mut batch = QuadBatch::new();
        let mut cooldown = Frame::new(WidgetType::Cooldown, None, None);
        cooldown.cooldown_duration = 10.0;
        cooldown.cooldown_start = 0.0;
        cooldown.cooldown_draw_edge = true;
        cooldown.cooldown_edge_texture = Some("Interface/CooldownEdge".to_string());
        cooldown.cooldown_use_circular_edge = true;
        cooldown.cooldown_edge_scale = 1.25;
        cooldown.cooldown_draw_bling = true;
        cooldown.cooldown_bling_texture = Some("Interface/CooldownBling".to_string());
        cooldown.cooldown_bling_end = Some(11.0);
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151

    #[test]
    fn rotation_turns_the_start_and_not_the_picture() {
        let mut cooldown = cooldown();
        cooldown.rotation = PI;
        cooldown.cooldown_swipe_texture = Some("Interface/Ring".to_string());
        let batch = drawn(&cooldown, 102.5);
        assert_eq!(quarters(&batch), [true, true, false, true]);
        let [u, v] = vertex_at(&batch, [30.0, 11.0]).unwrap().tex_coords;
        assert!(
            (u - 0.75).abs() < 1e-5 && (v - 0.275).abs() < 1e-5,
            "{u} {v}"
        );
    }

    #[test]
    fn the_swipe_shows_the_chosen_part_of_its_file() {
        let mut cooldown = cooldown();
        cooldown.cooldown_tex_coord_range = Some((0.2, 0.3, 0.8, 0.9));
        cooldown.cooldown_swipe_texture = Some("Interface/Swipe".to_string());
        let batch = drawn(&cooldown, 102.5);
        let [u, v] = vertex_at(&batch, [30.0, 30.0]).unwrap().tex_coords;
        assert!(
            (u - 0.65).abs() < 1e-5 && (v - 0.75).abs() < 1e-5,
            "{u} {v}"
        );
        assert!(
            batch
                .texture_requests
                .iter()
                .all(|request| request.path == "Interface/Swipe")
        );
    }

    #[test]
    fn a_cooldown_without_a_swipe_colour_or_with_the_swipe_off_draws_nothing() {
        let mut cooldown = cooldown();
        cooldown.cooldown_draw_swipe = false;
        assert!(drawn(&cooldown, 102.5).indices.is_empty());
        cooldown.cooldown_draw_swipe = true;
        cooldown.cooldown_swipe_color = None;
        assert!(drawn(&cooldown, 102.5).indices.is_empty());
    }

    #[test]
    fn a_paused_cooldown_stands_still() {
        let mut cooldown = cooldown();
        cooldown.set_cooldown_paused(true, 102.5);
        assert_eq!(
            quarters(&drawn(&cooldown, 107.5)),
            [false, true, true, true]
        );
    }

    #[test]
    fn the_edge_points_where_the_hand_is_and_stays_inside_the_frame() {
        let mut cooldown = cooldown();
        cooldown.cooldown_draw_swipe = false;
        cooldown.cooldown_draw_edge = true;
        cooldown.cooldown_edge_scale = f64::from(SQRT_2);
        cooldown.cooldown_edge_texture = Some("Interface/Edge".to_string());
        // The upper half of the file is the pointer.
        let pointer = |batch: &QuadBatch, point| {
            vertex_at(batch, point).is_some_and(|vertex| {
                let [u, v] = vertex.tex_coords;
                (u - 0.5).abs() < 0.01 && v < 0.5
            })
        };
        let batch = drawn(&cooldown, 102.5);
        assert!(pointer(&batch, [39.0, 20.0]) && !pointer(&batch, [20.0, 1.0]));
        let batch = drawn(&cooldown, 101.25);
        assert!(pointer(&batch, [39.0, 1.0]));
        let drawn_vertices = || {
            batch
                .indices
                .iter()
                .map(|&index| batch.vertices[index as usize])
        };
        for vertex in drawn_vertices() {
            assert!(
                vertex
                    .position
                    .iter()
                    .all(|&at| (-0.01..=SIZE + 0.01).contains(&at))
            );
            assert_eq!(vertex.flags & FLAG_CIRCLE_CLIP, 0);
        }
        cooldown.cooldown_use_circular_edge = true;
        let batch = drawn(&cooldown, 101.25);
        for vertex in &batch.vertices {
            assert_ne!(vertex.flags & FLAG_CIRCLE_CLIP, 0);
            for (local, at) in vertex.local_uv.into_iter().zip(vertex.position) {
                assert!((local - at / SIZE).abs() < 1e-5);
            }
        }
    }
}
