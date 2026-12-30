//! What a Cooldown draws itself: its swipe and the edge of it. The countdown numbers are a
//! FontString of the frame.
//!
//! Not modelled: the flash at the end (`SetBlingTexture`). How it moves and fades is unknown.

use iced::{Rectangle, Size};
use std::f32::consts::{SQRT_2, TAU};

use wow_ui_sim::render::{BlendMode, QuadBatch};

use super::textures::snap_edges_to_pixel_grid;
use super::{FrameQuadEmit, clip_deformed_texture, clip_to_sector, color_with_alpha};

pub(super) fn emit_cooldown_quads(batch: &mut QuadBatch, frame: &FrameQuadEmit<'_>) {
    let Some(progress) = frame.widget.cooldown_progress(frame.elapsed_secs) else {
        return;
    };
    let start = batch.vertices.len();
    // `SetRotation` turns the start of the sweep, not the picture: "Rotates the "start" clockwise
    // a certain degrees where 0 is straight up" (warcraft.wiki.gg, XML/Cooldown). That is so for
    // the edge. The client turns the start of the swipe the other way, so that the two come apart
    // unless it is half a turn (measured in 12.2.0.71601, cells 3, 4 and 20 of /cooldowncard).
    let turned = frame.widget.rotation / TAU;
    let progress = progress as f32;
    emit_swipe(batch, frame, -turned, progress - turned);
    emit_edge(batch, frame, turned + progress);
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
/// MEASURED on 12.2.0.71601 (cells 1, 11 to 14 and 24 of /cooldowncard): the scale enlarges the
/// picture, but not the rectangle that shows it. That is as large as the frame and turns with the
/// hand, so the edge ends half the height of the frame away from the middle, also towards a side of
/// a wide frame, towards a corner and at a scale of 2. With `SetUseCircularEdge` and the default
/// scale, the square root of 2, the whole picture shows, as at a scale of 1.
///
/// INFERRED: a circular edge is smaller by that factor at every scale, and nothing of an edge
/// shows outside of the frame.
fn emit_edge(batch: &mut QuadBatch, frame: &FrameQuadEmit<'_>, hand: f32) {
    let cooldown = frame.widget;
    let Some(path) = cooldown
        .cooldown_edge_texture
        .as_deref()
        .filter(|_| cooldown.cooldown_draw_edge)
    else {
        return;
    };
    let mut scale = cooldown.cooldown_edge_scale as f32;
    if cooldown.cooldown_use_circular_edge {
        scale /= SQRT_2;
    }
    if scale <= 0.0 {
        return;
    }
    let start = batch.vertices.len();
    let color = color_with_alpha(&cooldown.cooldown_edge_color, frame.eff_alpha);
    let shown = 1.0 / scale.max(1.0);
    let part = Rectangle::new([(1.0 - shown) / 2.0; 2].into(), Size::new(shown, shown));
    batch.push_textured_path_uv(frame.bounds, part, path, color, BlendMode::Alpha);
    let (sin, cos) = (hand * TAU).sin_cos();
    let half = scale.min(1.0) / 2.0;
    let [half_width, half_height] =
        [frame.bounds.width, frame.bounds.height].map(|side| side * half);
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for (vertex, (x, y)) in batch.vertices[start..].iter_mut().zip(corners) {
        let (x, y) = (x * half_width, y * half_height);
        vertex.position = [
            frame.bounds.center_x() + x * cos - y * sin,
            frame.bounds.center_y() + x * sin + y * cos,
        ];
    }
    clip_deformed_texture(batch, start, frame.bounds);
}

#[cfg(test)]
mod tests {
    use super::emit_cooldown_quads;
    use crate::iced_app::quad_builders::FrameQuadEmit;
    use iced::{Rectangle, Size};
    use std::f32::consts::{PI, SQRT_2};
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

    fn drawn(cooldown: &Frame, now: f64) -> QuadBatch {
        let mut batch = QuadBatch::new();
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
    fn rotation_turns_the_swipe_against_the_clock_and_the_edge_with_it() {
        let mut cooldown = cooldown();
        cooldown.rotation = PI / 2.0;
        assert_eq!(
            quarters(&drawn(&cooldown, 102.5)),
            [true, true, true, false]
        );
        cooldown.cooldown_reverse = true;
        assert_eq!(
            quarters(&drawn(&cooldown, 102.5)),
            [false, false, false, true]
        );
        cooldown.cooldown_draw_swipe = false;
        cooldown.cooldown_draw_edge = true;
        cooldown.cooldown_edge_scale = f64::from(SQRT_2);
        cooldown.cooldown_edge_texture = Some("Interface/Edge".to_string());
        let [u, v] = vertex_at(&drawn(&cooldown, 102.5), [20.0, 39.0])
            .unwrap()
            .tex_coords;
        assert!((u - 0.5).abs() < 0.01 && v < 0.5, "{u} {v}");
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
        // Towards a corner it is as long as towards a side.
        let batch = drawn(&cooldown, 101.25);
        let along = |distance: f32| [20.0 + distance / SQRT_2, 20.0 - distance / SQRT_2];
        assert!(pointer(&batch, along(19.5)));
        assert!(vertex_at(&batch, along(20.5)).is_none());
        for index in &batch.indices {
            let [x, y] = batch.vertices[*index as usize].position;
            let inside = -0.01..=SIZE + 0.01;
            assert!(inside.contains(&x) && inside.contains(&y));
        }
    }

    #[test]
    fn the_scale_of_the_edge_enlarges_its_picture_and_not_its_place() {
        let mut cooldown = cooldown();
        cooldown.cooldown_draw_swipe = false;
        cooldown.cooldown_draw_edge = true;
        cooldown.cooldown_edge_texture = Some("Interface/Edge".to_string());
        // The end of the hand, which points to the right, and the row of the file there.
        let mut end_at = |scale: f64, circular: bool| {
            cooldown.cooldown_edge_scale = scale;
            cooldown.cooldown_use_circular_edge = circular;
            let batch = drawn(&cooldown, 102.5);
            let vertices = batch.indices.iter().map(|&i| batch.vertices[i as usize]);
            let end = vertices.max_by(|a, b| a.position[0].total_cmp(&b.position[0]));
            let end = end.unwrap();
            [end.position[0], end.tex_coords[1]]
        };
        let root = f64::from(SQRT_2);
        for (scale, circular, expected) in [
            (1.0, false, [40.0, 0.0]),
            (2.0, false, [40.0, 0.25]),
            (0.5, false, [30.0, 0.0]),
            (root, false, [40.0, 0.5 - 0.5 / SQRT_2]),
            (root, true, [40.0, 0.0]),
        ] {
            let end = end_at(scale, circular);
            assert!(
                (0..2).all(|i| (end[i] - expected[i]).abs() < 0.001),
                "{scale} {circular}: {end:?}"
            );
        }
    }
}
