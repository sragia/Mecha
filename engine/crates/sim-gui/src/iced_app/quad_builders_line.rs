//! Line widget quad rendering — rotated quads between two anchor points.

use wow_ui_sim::render::{BlendMode, QuadBatch};

use super::motion::{Transform, place_along_line};
use super::quad_builders::{remap_atlas_crop_uv4, shift_and_wrap_uvs, snap_lone_corners};

fn is_talent_arrow_line(f: &wow_ui_sim::widget::Frame) -> bool {
    f.atlas
        .as_deref()
        .is_some_and(|atlas| atlas.starts_with("talents-arrow-line"))
}

/// Resolve a line anchor to screen-space pixel coordinates.
pub(super) fn resolve_line_endpoint(
    anchor: &wow_ui_sim::widget::LineAnchor,
    line_scale: f32,
    registry: &wow_ui_sim::widget::WidgetRegistry,
) -> Option<(f32, f32)> {
    use super::layout::anchor_position;

    let target_id = anchor.target_id?;
    let r = registry.get(target_id)?.layout_rect?;
    let (ax, ay) = anchor_position(anchor.point, r.x, r.y, r.width, r.height);
    let ui_scale = wow_ui_sim::render::texture::UI_SCALE;
    Some((
        (ax + anchor.x_offset * line_scale) * ui_scale,
        (ay - anchor.y_offset * line_scale) * ui_scale,
    ))
}

fn adjust_talent_arrow_line_caps(
    f: &wow_ui_sim::widget::Frame,
    start: (f32, f32),
    end: (f32, f32),
    thickness: f32,
) -> ((f32, f32), (f32, f32)) {
    if !is_talent_arrow_line(f) {
        return (start, end);
    }
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.001 {
        return (start, end);
    }
    let ux = dx / len;
    let uy = dy / len;
    let start_overlap = (thickness * 0.5).clamp(1.0, 2.0);
    let end_overlap = (thickness * 1.25).clamp(2.0, 5.0);
    (
        (start.0 - ux * start_overlap, start.1 - uy * start_overlap),
        (end.0 + ux * end_overlap, end.1 + uy * end_overlap),
    )
}

/// Compute the 4 corner positions of a rotated line quad from endpoints and thickness.
/// `place_along_line` gets the length and moves the corners, seen along the line.
fn line_quad_positions(
    start: (f32, f32),
    end: (f32, f32),
    thickness: f32,
    place_along_line: impl FnOnce(f32) -> Transform,
) -> Option<[[f32; 2]; 4]> {
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.001 {
        return None;
    }
    let half_t = thickness / 2.0;
    let place = place_along_line(len);
    let corners = [[0.0, half_t], [0.0, -half_t], [len, -half_t], [len, half_t]];
    Some(corners.map(|corner| {
        let [along, across] = place.point(corner).map(|distance| distance / len);
        [
            start.0 + dx * along - dy * across,
            start.1 + dy * along + dx * across,
        ]
    }))
}

/// Build quads for a Line widget — a rotated quad between two anchor points.
pub(super) fn build_line_quads(
    batch: &mut QuadBatch,
    f: &wow_ui_sim::widget::Frame,
    registry: &wow_ui_sim::widget::WidgetRegistry,
    alpha: f32,
) {
    let Some((positions, uvs, tint)) = resolve_line_quad_inputs(f, registry, alpha) else {
        return;
    };
    let start = batch.vertices.len();
    emit_resolved_line_quad(batch, f, alpha, &positions, &uvs, tint);
    snap_lone_corners(&mut batch.vertices[start..]);
}

fn resolve_line_quad_inputs(
    f: &wow_ui_sim::widget::Frame,
    registry: &wow_ui_sim::widget::WidgetRegistry,
    alpha: f32,
) -> Option<([[f32; 2]; 4], [[f32; 2]; 4], [f32; 4])> {
    let (Some(start_anchor), Some(end_anchor)) = (&f.line_start, &f.line_end) else {
        return None;
    };
    let sp = resolve_line_endpoint(start_anchor, f.effective_scale, registry)?;
    let ep = resolve_line_endpoint(end_anchor, f.effective_scale, registry)?;
    // Endpoints anchor to logical geometry, but the line moves with its own subtree.
    let offset = wow_ui_sim::layout::apply_scroll_offsets(
        registry,
        f.id,
        wow_ui_sim::LayoutRect {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        },
    );
    let scale = wow_ui_sim::render::texture::UI_SCALE;
    let sp = (sp.0 + offset.x * scale, sp.1 + offset.y * scale);
    let ep = (ep.0 + offset.x * scale, ep.1 + offset.y * scale);
    let thickness = f.line_thickness * f.effective_scale * scale;
    let (sp, ep) = adjust_talent_arrow_line_caps(f, sp, ep, thickness);
    let positions = line_quad_positions(sp, ep, thickness, |length| {
        place_along_line(registry, f, length, thickness)
    })?;
    Some((positions, line_uvs(f), line_tint(f, alpha)))
}

fn line_uvs(f: &wow_ui_sim::widget::Frame) -> [[f32; 2]; 4] {
    if let Some((left, right, top, bottom)) = f.tex_coords {
        [[left, top], [left, bottom], [right, bottom], [right, top]]
    } else {
        [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]
    }
}

fn line_tint(f: &wow_ui_sim::widget::Frame, alpha: f32) -> [f32; 4] {
    let vc = f.vertex_color.map(|color| color.tint());
    [
        vc.map_or(1.0, |c| c.r),
        vc.map_or(1.0, |c| c.g),
        vc.map_or(1.0, |c| c.b),
        vc.map_or(1.0, |c| c.a) * alpha,
    ]
}

fn emit_resolved_line_quad(
    batch: &mut QuadBatch,
    f: &wow_ui_sim::widget::Frame,
    alpha: f32,
    positions: &[[f32; 2]; 4],
    uvs: &[[f32; 2]; 4],
    tint: [f32; 4],
) {
    if let Some(color) = f.color_texture {
        let color_tint = [
            color.r * tint[0],
            color.g * tint[1],
            color.b * tint[2],
            color.a * alpha,
        ];
        emit_line_vertices(batch, positions, uvs, color_tint, -1, f.blend_mode);
        return;
    }
    if let Some(ref tex_path) = f.texture {
        let vertex_start = batch.vertices.len();
        // A pattern that wanders through the line must not leave its atlas entry.
        let entry = f
            .atlas_tex_coords
            .filter(|_| f.anim_tex_coord_shift != [0.0; 2]);
        let (path, uvs) = remap_atlas_crop_uv4(tex_path, *uvs, entry);
        emit_line_vertices(batch, positions, &uvs, tint, -2, f.blend_mode);
        batch
            .texture_requests
            .push(wow_ui_sim::render::shader::TextureRequest::new(
                path,
                vertex_start as u32,
                4,
            ));
        shift_and_wrap_uvs(batch, vertex_start, f);
        return;
    }
    emit_line_vertices(batch, positions, uvs, tint, -1, f.blend_mode);
}

/// Push 4 vertices and 6 indices for a line quad with arbitrary positions.
fn emit_line_vertices(
    batch: &mut QuadBatch,
    positions: &[[f32; 2]; 4],
    uvs: &[[f32; 2]; 4],
    color: [f32; 4],
    tex_index: i32,
    blend_mode: BlendMode,
) {
    use wow_ui_sim::render::shader::QuadVertex;

    let base = batch.vertices.len() as u32;
    for i in 0..4 {
        batch.vertices.push(QuadVertex {
            position: positions[i],
            tex_coords: uvs[i],
            color,
            tex_index,
            flags: blend_mode as u32,
            local_uv: uvs[i],
            ..QuadVertex::PLAIN
        });
    }
    // TL(0)-BL(1)-BR(2) and TL(0)-BR(2)-TR(3)
    batch
        .indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use wow_ui_sim::widget::{Color, Frame};

    #[test]
    fn line_uvs_uses_tex_coords_when_present() {
        let mut frame = Frame::default();
        frame.tex_coords = Some((0.1, 0.9, 0.2, 0.8));

        assert_eq!(
            line_uvs(&frame),
            [[0.1, 0.2], [0.1, 0.8], [0.9, 0.8], [0.9, 0.2]]
        );
    }

    #[test]
    fn line_tint_uses_vertex_color_and_alpha() {
        let mut frame = Frame::default();
        frame.vertex_color = Some(wow_ui_sim::widget::VertexColor::Raw(Color::new(
            0.2, 0.4, 0.6, 0.5,
        )));

        assert_eq!(line_tint(&frame, 0.8), [0.2, 0.4, 0.6, 0.4]);
    }

    #[test]
    fn talent_arrow_line_caps_extend_beyond_anchors() {
        let mut frame = Frame::default();
        frame.atlas = Some("talents-arrow-line-gray".to_string());
        let start = (10.0, 20.0);
        let end = (110.0, 20.0);

        let (extended_start, extended_end) = adjust_talent_arrow_line_caps(&frame, start, end, 4.0);

        assert!(
            extended_start.0 < start.0,
            "start cap should extend backward"
        );
        assert!(extended_end.0 > end.0, "end cap should extend forward");
        assert_eq!(extended_start.1, start.1);
        assert_eq!(extended_end.1, end.1);
    }
}
