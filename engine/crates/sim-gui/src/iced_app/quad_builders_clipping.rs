use iced::Rectangle;

use wow_ui_sim::render::shader::{FLAG_SNAP_X, FLAG_SNAP_Y};
use wow_ui_sim::render::{QuadBatch, QuadVertex, TextureRequest};
use wow_ui_sim::widget::{MASK_TEXTURE_LIMIT, WrapMode};

/// Clip deformed texture triangles without changing their interpolation or diagonal.
pub(in crate::iced_app) fn clip_deformed_texture(
    batch: &mut QuadBatch,
    start: usize,
    clip: Rectangle,
) {
    clip_deformed_texture_to_cells(batch, start, &[clip]);
}

/// Keep the parts of deformed texture triangles that lie in any of the disjoint `cells`.
pub(in crate::iced_app) fn clip_deformed_texture_to_cells(
    batch: &mut QuadBatch,
    start: usize,
    cells: &[Rectangle],
) {
    let cells = cells.iter().map(|cell| {
        vec![
            Edge::at_least(0, cell.x),
            Edge::at_most(0, cell.x + cell.width),
            Edge::at_least(1, cell.y),
            Edge::at_most(1, cell.y + cell.height),
        ]
    });
    clip_to_convex_cells(batch, start, &cells.collect::<Vec<_>>());
}

/// Keep the part of the quads since `start` that lies between two angles around the centre of
/// `region`. An angle is a number of turns, clockwise from the top; in a region that is no
/// square the diagonals still run into the corners.
pub(in crate::iced_app) fn clip_to_sector(
    batch: &mut QuadBatch,
    start: usize,
    region: Rectangle,
    [from, to]: [f32; 2],
) {
    if to - from >= 1.0 {
        return;
    }
    // A sector of more than half a turn is not convex.
    let middle = to.min(from + 0.5);
    let sector = |from: f32, to: f32| {
        let from = Edge::clockwise_of(from, region);
        let to = Edge::clockwise_of(to, region).reversed();
        vec![from, to]
    };
    let mut cells = Vec::new();
    if from < middle {
        cells.push(sector(from, middle));
    }
    if middle < to {
        cells.push(sector(middle, to));
    }
    clip_to_convex_cells(batch, start, &cells);
}

/// `clip_to_sector` for a sector that fades out: `alpha_at` says how much of the picture is left
/// at an angle. The angles are close enough together that a straight line between two of them does
/// not show.
pub(in crate::iced_app) fn clip_to_fading_sector(
    batch: &mut QuadBatch,
    start: usize,
    region: Rectangle,
    [from, to]: [f32; 2],
    alpha_at: impl Fn(f32) -> f32,
) {
    const STEPS_PER_TURN: f32 = 72.0;
    let steps = ((to - from) * STEPS_PER_TURN).ceil().max(0.0);
    let indices = take_indices_since(batch, start);
    for step in 0..steps as usize {
        let [low, middle, high] =
            [0.0, 0.5, 1.0].map(|part| from + (to - from) * (step as f32 + part) / steps);
        let wedge = [
            Edge::clockwise_of(low, region),
            Edge::clockwise_of(high, region).reversed(),
        ];
        let fade = |mut vertex: QuadVertex| {
            let across = (vertex.position[0] - region.center_x()) / region.width;
            let down = (vertex.position[1] - region.center_y()) / region.height;
            // The turns from the middle of the wedge. The centre itself has no angle.
            let turns = across.atan2(-down) / std::f32::consts::TAU - middle;
            let aside = turns - turns.round();
            let is_centre = across.hypot(down) < 1e-4;
            let angle = if is_centre {
                middle
            } else {
                (middle + aside).clamp(low, high)
            };
            vertex.color[3] *= alpha_at(angle);
            vertex
        };
        for triangle in indices.chunks_exact(3) {
            let vertices = triangle.iter().map(|&i| batch.vertices[i as usize]);
            let polygon = wedge
                .iter()
                .fold(vertices.collect(), |points: Vec<_>, edge| {
                    clip_polygon(&points, edge)
                });
            let polygon: Vec<_> = polygon.into_iter().map(fade).collect();
            append_polygon(batch, triangle[0], &polygon);
        }
    }
}

fn clip_to_convex_cells(batch: &mut QuadBatch, start: usize, cells: &[Vec<Edge>]) {
    let indices = take_indices_since(batch, start);
    for triangle in indices.chunks_exact(3) {
        for cell in cells {
            clip_triangle(batch, triangle, cell);
        }
    }
}

/// Take the indices of the vertices since `start` out of the batch. They are at the end. Search
/// from there: a map draws thousands of clipped lines, and a forward search per line is quadratic.
fn take_indices_since(batch: &mut QuadBatch, start: usize) -> Vec<u32> {
    let last_before = batch.indices.iter().rposition(|&i| (i as usize) < start);
    batch
        .indices
        .split_off(last_before.map_or(0, |last| last + 1))
}

fn clip_triangle(batch: &mut QuadBatch, triangle: &[u32], edges: &[Edge]) {
    let vertices = triangle
        .iter()
        .map(|&i| batch.vertices[i as usize])
        .collect::<Vec<_>>();
    if vertices
        .iter()
        .all(|v| edges.iter().all(|edge| edge.keeps(v)))
    {
        batch.indices.extend_from_slice(triangle);
        return;
    }
    let polygon = edges
        .iter()
        .fold(vertices, |points, edge| clip_polygon(&points, edge));
    append_polygon(batch, triangle[0], &polygon);
}

fn append_polygon(batch: &mut QuadBatch, source: u32, polygon: &[QuadVertex]) {
    for i in 1..polygon.len().saturating_sub(1) {
        append_clipped_triangle(batch, source, [polygon[0], polygon[i], polygon[i + 1]]);
    }
}

/// Axes 0 and 1 are the screen position, 2 and 3 the texture coordinates.
fn coordinate(v: &QuadVertex, axis: usize) -> f32 {
    if axis < 2 {
        v.position[axis]
    } else {
        v.tex_coords[axis - 2]
    }
}

/// A straight cut through polygons: what has `direction * coordinates >= limit` stays, with the
/// axes of `coordinate`.
#[derive(Clone, Copy)]
struct Edge {
    direction: [f32; 4],
    limit: f32,
}

impl Edge {
    fn at_least(axis: usize, limit: f32) -> Self {
        let direction = std::array::from_fn(|other| if other == axis { 1.0 } else { 0.0 });
        Self { direction, limit }
    }

    fn at_most(axis: usize, limit: f32) -> Self {
        Self::at_least(axis, limit).reversed()
    }

    /// The half plane that follows a ray from the centre of `region`, clockwise.
    fn clockwise_of(turns: f32, region: Rectangle) -> Self {
        let (sin, cos) = (turns * std::f32::consts::TAU).sin_cos();
        let (across, down) = (cos / region.width, sin / region.height);
        Self {
            direction: [across, down, 0.0, 0.0],
            limit: across * region.center_x() + down * region.center_y(),
        }
    }

    fn reversed(self) -> Self {
        Self {
            direction: self.direction.map(|part| -part),
            limit: -self.limit,
        }
    }

    fn position_of(&self, vertex: &QuadVertex) -> f32 {
        let part = |axis| self.direction[axis] * coordinate(vertex, axis);
        (0..4).map(part).sum()
    }

    fn keeps(&self, vertex: &QuadVertex) -> bool {
        self.position_of(vertex) >= self.limit
    }
}

fn clip_polygon(points: &[QuadVertex], edge: &Edge) -> Vec<QuadVertex> {
    let mut result = Vec::new();
    let Some(&last) = points.last() else {
        return result;
    };
    let mut previous = last;
    for &current in points {
        if edge.keeps(&previous) != edge.keeps(&current) {
            let start = edge.position_of(&previous);
            let fraction = (edge.limit - start) / (edge.position_of(&current) - start);
            result.push(interpolate_vertex(previous, current, fraction));
        }
        if edge.keeps(&current) {
            result.push(current);
        }
        previous = current;
    }
    result
}

fn interpolate_vertex(mut from: QuadVertex, to: QuadVertex, fraction: f32) -> QuadVertex {
    fn mix<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
        std::array::from_fn(|i| lerp(a[i], b[i], t))
    }
    from.flags &= !(FLAG_SNAP_X | FLAG_SNAP_Y);
    from.position = mix(from.position, to.position, fraction);
    from.tex_coords = mix(from.tex_coords, to.tex_coords, fraction);
    from.color = mix(from.color, to.color, fraction);
    from.local_uv = mix(from.local_uv, to.local_uv, fraction);
    from.mask_tex_coords = mix(from.mask_tex_coords, to.mask_tex_coords, fraction);
    from.extra_mask_tex_coords = std::array::from_fn(|slot| {
        let (a, b) = (from.extra_mask_tex_coords, to.extra_mask_tex_coords);
        mix(a[slot], b[slot], fraction)
    });
    from
}

fn append_clipped_triangle(batch: &mut QuadBatch, source: u32, vertices: [QuadVertex; 3]) {
    let start = batch.vertices.len() as u32;
    batch.vertices.extend(vertices);
    batch.vertices.push(vertices[2]);
    batch
        .indices
        .extend([start, start + 1, start + 2, start, start + 2, start + 3]);
    extend_texture_request(&mut batch.texture_requests, source, start);
    extend_texture_request(&mut batch.mask_texture_requests, source, start);
}

/// Cover the four vertices at `start` as `source` is covered, once per mask slot.
fn extend_texture_request(requests: &mut Vec<TextureRequest>, source: u32, start: u32) {
    for slot in 0..MASK_TEXTURE_LIMIT {
        let covering = requests.iter().find(|r| {
            let offset = source.checked_sub(r.vertex_start);
            r.mask_slot == slot && offset.is_some_and(|offset| offset < r.vertex_count)
        });
        let Some(mut copy) = covering.map(|request| request.with_vertex_start(start)) else {
            continue;
        };
        copy.vertex_count = 4;
        requests.push(copy);
    }
}

/// Part of a texture coordinate axis, and the linear map that brings it into 0..1.
struct UvSpan {
    low: f32,
    high: f32,
    scale: f32,
    offset: f32,
}

impl UvSpan {
    fn new(low: f32, high: f32, scale: f32, offset: f32) -> Self {
        Self {
            low,
            high,
            scale,
            offset,
        }
    }

    fn map(&self, value: f32) -> f32 {
        (value * self.scale + self.offset).clamp(0.0, 1.0)
    }
}

/// Repeats beyond this count per axis are smaller than a pixel on any screen.
const MAX_UV_REPEATS: f32 = 4096.0;

fn uv_spans(values: [f32; 3], mode: WrapMode) -> Vec<UvSpan> {
    let low = values.into_iter().fold(f32::INFINITY, f32::min);
    let high = values.into_iter().fold(f32::NEG_INFINITY, f32::max);
    match mode {
        WrapMode::Repeat | WrapMode::Mirror => repeated_uv_spans(low, high, mode),
        _ => clamped_uv_spans(low, high),
    }
}

fn clamped_uv_spans(low: f32, high: f32) -> Vec<UvSpan> {
    let edges = [
        (low < 0.0).then(|| UvSpan::new(low, 0.0, 0.0, 0.0)),
        (low <= 1.0 && high >= 0.0).then(|| UvSpan::new(0.0, 1.0, 1.0, 0.0)),
        (high > 1.0).then(|| UvSpan::new(1.0, high, 0.0, 1.0)),
    ];
    edges.into_iter().flatten().collect()
}

fn repeated_uv_spans(low: f32, high: f32, mode: WrapMode) -> Vec<UvSpan> {
    if high - low > MAX_UV_REPEATS {
        let scale = 1.0 / (high - low);
        return vec![UvSpan::new(low, high, scale, -low * scale)];
    }
    let first = low.floor() as i32;
    let last = (high.ceil() as i32).max(first + 1);
    (first..last)
        .map(|cell| {
            let start = cell as f32;
            if mode == WrapMode::Mirror && cell.rem_euclid(2) == 1 {
                UvSpan::new(start, start + 1.0, -1.0, start + 1.0)
            } else {
                UvSpan::new(start, start + 1.0, 1.0, -start)
            }
        })
        .collect()
}

const UV_TOLERANCE: f32 = 0.0001;

pub(in crate::iced_app) fn uv_outside_unit(value: f32) -> bool {
    !(-UV_TOLERANCE..=1.0 + UV_TOLERANCE).contains(&value)
}

/// Split triangles whose UVs leave 0..1, so that no piece samples outside its
/// own texture. INFERRED: REPEAT and MIRROR tile, the clamp modes hold the edge.
pub(in crate::iced_app) fn wrap_texture_uvs(
    batch: &mut QuadBatch,
    start: usize,
    modes: [WrapMode; 2],
) {
    let leaves_unit = |vertex: &QuadVertex| vertex.tex_coords.into_iter().any(uv_outside_unit);
    if !batch.vertices[start..].iter().any(leaves_unit) {
        return;
    }
    let indices = take_indices_since(batch, start);
    let indices = wrap_upright_quads(batch, &indices, modes);
    for triangle in indices.as_chunks::<3>().0 {
        let vertices = triangle.map(|index| batch.vertices[index as usize]);
        if vertices.iter().any(leaves_unit) {
            wrap_triangle(batch, triangle[0], vertices, modes);
        } else {
            batch.indices.extend_from_slice(triangle);
        }
    }
}

/// Split the unrotated rectangles into one quad per repeat, and return the
/// indices of all other triangles.
fn wrap_upright_quads(batch: &mut QuadBatch, indices: &[u32], modes: [WrapMode; 2]) -> Vec<u32> {
    let mut rest = Vec::new();
    for quad in indices.chunks(6) {
        let split = <[u32; 6]>::try_from(quad)
            .ok()
            .and_then(|quad| upright_quad(batch, quad))
            .is_some_and(|(source, corners)| wrap_upright_quad(batch, source, corners, modes));
        if !split {
            rest.extend_from_slice(quad);
        }
    }
    rest
}

/// The corners (top left, top right, bottom right, bottom left) of a rectangle
/// on which each texture axis follows one screen axis.
fn upright_quad(batch: &QuadBatch, indices: [u32; 6]) -> Option<(u32, [QuadVertex; 4])> {
    let [a, b, c, a2, c2, d] = indices;
    if a != a2 || c != c2 {
        return None;
    }
    let corners = [a, b, c, d].map(|index| batch.vertices[index as usize]);
    let same =
        |i: usize, j: usize, axis| coordinate(&corners[i], axis) == coordinate(&corners[j], axis);
    let rectangle = same(0, 1, 1) && same(2, 3, 1) && same(0, 3, 0) && same(1, 2, 0);
    let along = |u, v| same(0, 1, v) && same(2, 3, v) && same(0, 3, u) && same(1, 2, u);
    (rectangle && (along(2, 3) || along(3, 2))).then_some((a, corners))
}

fn wrap_upright_quad(
    batch: &mut QuadBatch,
    source: u32,
    corners: [QuadVertex; 4],
    modes: [WrapMode; 2],
) -> bool {
    let [top_left, top_right, _, bottom_left] = corners;
    let leaves_unit = |vertex: &QuadVertex| vertex.tex_coords.into_iter().any(uv_outside_unit);
    if !corners.iter().any(leaves_unit) {
        return false;
    }
    // The texture axis that runs along the screen's x, the other runs along y.
    let across = usize::from(top_left.tex_coords[0] == top_right.tex_coords[0]);
    let pieces = |end: QuadVertex, axis: usize| {
        let (from, to) = (top_left.tex_coords[axis], end.tex_coords[axis]);
        quad_pieces(from, to, modes[axis])
    };
    let columns = pieces(top_right, across);
    let rows = pieces(bottom_left, 1 - across);
    for row in &rows {
        for column in &columns {
            let start = batch.vertices.len() as u32;
            for (x, y) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                let mut vertex = vertex_inside(&corners, [column.at[x], row.at[y]]);
                vertex.tex_coords[across] = column.uv[x];
                vertex.tex_coords[1 - across] = row.uv[y];
                batch.vertices.push(vertex);
            }
            batch
                .indices
                .extend([0, 1, 2, 0, 2, 3].map(|corner| start + corner));
            extend_texture_request(&mut batch.texture_requests, source, start);
            extend_texture_request(&mut batch.mask_texture_requests, source, start);
        }
    }
    true
}

/// One repeat along an edge: its ends as fractions of the edge, and there the
/// texture coordinate inside the texture.
struct QuadPiece {
    at: [f32; 2],
    uv: [f32; 2],
}

fn quad_pieces(from: f32, to: f32, mode: WrapMode) -> Vec<QuadPiece> {
    if from == to {
        let spans = uv_spans([from; 3], mode);
        let uv = spans.first().map_or(0.0, |span| span.map(from));
        return vec![QuadPiece {
            at: [0.0, 1.0],
            uv: [uv; 2],
        }];
    }
    uv_spans([from, to, to], mode)
        .iter()
        .filter_map(|span| {
            let ends = if from < to {
                [span.low, span.high]
            } else {
                [span.high, span.low]
            };
            let at = ends.map(|uv| ((uv - from) / (to - from)).clamp(0.0, 1.0));
            (at[0] < at[1]).then(|| QuadPiece {
                at,
                uv: at.map(|at| span.map(lerp(from, to, at))),
            })
        })
        .collect()
}

fn wrap_triangle(
    batch: &mut QuadBatch,
    source: u32,
    vertices: [QuadVertex; 3],
    modes: [WrapMode; 2],
) {
    let [columns, rows] =
        [0, 1].map(|axis| uv_spans(vertices.map(|vertex| vertex.tex_coords[axis]), modes[axis]));
    for column in &columns {
        for row in &rows {
            let edges = [
                Edge::at_least(2, column.low),
                Edge::at_most(2, column.high),
                Edge::at_least(3, row.low),
                Edge::at_most(3, row.high),
            ];
            let mut polygon = (edges.iter()).fold(vertices.to_vec(), |points, edge| {
                clip_polygon(&points, edge)
            });
            for vertex in &mut polygon {
                let [u, v] = vertex.tex_coords;
                vertex.tex_coords = [column.map(u), row.map(v)];
            }
            for i in 1..polygon.len().saturating_sub(1) {
                append_clipped_triangle(batch, source, [polygon[0], polygon[i], polygon[i + 1]]);
            }
        }
    }
}

pub(in crate::iced_app) fn clip_recent_quads(
    batch: &mut QuadBatch,
    vert_before: usize,
    clip: Rectangle,
) {
    for chunk in batch.vertices[vert_before..].chunks_exact_mut(4) {
        clip_axis_aligned_quad(chunk, clip);
    }
}

fn clip_axis_aligned_quad(chunk: &mut [QuadVertex], clip: Rectangle) {
    let original = [chunk[0], chunk[1], chunk[2], chunk[3]];
    let left = chunk[0].position[0].min(chunk[3].position[0]);
    let right = chunk[1].position[0].max(chunk[2].position[0]);
    let top = chunk[0].position[1].min(chunk[1].position[1]);
    let bottom = chunk[2].position[1].max(chunk[3].position[1]);

    let clipped_left = left.max(clip.x);
    let clipped_right = right.min(clip.x + clip.width);
    let clipped_top = top.max(clip.y);
    let clipped_bottom = bottom.min(clip.y + clip.height);

    if clipped_left >= clipped_right || clipped_top >= clipped_bottom {
        hide_clipped_quad(chunk);
        return;
    }

    let x0 = inv_lerp(left, right, clipped_left);
    let x1 = inv_lerp(left, right, clipped_right);
    let y0 = inv_lerp(top, bottom, clipped_top);
    let y1 = inv_lerp(top, bottom, clipped_bottom);

    let places = [
        ([clipped_left, clipped_top], [x0, y0]),
        ([clipped_right, clipped_top], [x1, y0]),
        ([clipped_right, clipped_bottom], [x1, y1]),
        ([clipped_left, clipped_bottom], [x0, y1]),
    ];
    for (vertex, (position, inside)) in chunk.iter_mut().zip(places) {
        // The new edge still snaps to the pixel grid.
        *vertex = QuadVertex {
            position,
            flags: vertex.flags,
            ..vertex_inside(&original, inside)
        };
    }
}

fn hide_clipped_quad(chunk: &mut [QuadVertex]) {
    let start = chunk[0].position;
    for vertex in chunk {
        vertex.color[3] = 0.0;
        let blend = vertex.flags & 0xff;
        if blend == wow_ui_sim::BlendMode::Modulate as u32
            || blend == wow_ui_sim::BlendMode::Opaque as u32
        {
            vertex.position = start;
        }
    }
}

/// The vertex at a place inside a quad, given as shares of its width and height. All that a
/// vertex carries changes evenly across the quad, as it does on the screen.
fn vertex_inside(quad: &[QuadVertex; 4], [across, down]: [f32; 2]) -> QuadVertex {
    let top = interpolate_vertex(quad[0], quad[1], across);
    let bottom = interpolate_vertex(quad[3], quad[2], across);
    interpolate_vertex(top, bottom, down)
}

fn inv_lerp(a: f32, b: f32, v: f32) -> f32 {
    let denom = b - a;
    if denom.abs() < f32::EPSILON {
        0.0
    } else {
        ((v - a) / denom).clamp(0.0, 1.0)
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::{clip_recent_quads, clip_to_fading_sector, clip_to_sector};
    use iced::{Point, Rectangle, Size};
    use wow_ui_sim::render::{BlendMode, QuadBatch};

    /// A quad of 40 x 20 with a file that lies on its side, and that gets darker to the right.
    fn turned_gradient() -> QuadBatch {
        let mut batch = QuadBatch::new();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(40.0, 20.0));
        batch.push_textured_path(bounds, "Interface/File", [1.0; 4], BlendMode::Alpha);
        let turned = [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        for (vertex, uv) in batch.vertices.iter_mut().zip(turned) {
            vertex.tex_coords = uv;
            let light = 1.0 - vertex.position[0] / 40.0;
            vertex.color = [light, light, light, 1.0];
        }
        batch
    }

    fn assert_nothing_moved(batch: &QuadBatch) {
        for vertex in batch.indices.iter().map(|&i| batch.vertices[i as usize]) {
            let [across, down] = [vertex.position[0] / 40.0, vertex.position[1] / 20.0];
            let [u, v] = vertex.tex_coords;
            assert!(
                (u - down).abs() < 1e-5 && (v - (1.0 - across)).abs() < 1e-5,
                "{u} {v}"
            );
            assert!((vertex.color[0] - (1.0 - across)).abs() < 1e-5);
        }
    }

    #[test]
    fn a_cut_leaves_the_rest_of_a_turned_picture_and_its_gradient_in_place() {
        let mut batch = turned_gradient();
        let clip = Rectangle::new(Point::new(10.0, 5.0), Size::new(15.0, 100.0));
        clip_recent_quads(&mut batch, 0, clip);
        let corners: Vec<_> = batch
            .vertices
            .iter()
            .map(|vertex| vertex.position)
            .collect();
        assert_eq!(
            corners,
            [[10.0, 5.0], [25.0, 5.0], [25.0, 20.0], [10.0, 20.0]]
        );
        assert_nothing_moved(&batch);
    }

    #[test]
    fn a_sector_leaves_the_rest_of_the_picture_in_place() {
        let mut batch = turned_gradient();
        let region = Rectangle::new(Point::ORIGIN, Size::new(40.0, 20.0));
        clip_to_sector(&mut batch, 0, region, [0.125, 0.875]);
        // The quarter around the top is gone, and nothing else.
        let area: f32 = (batch.indices.as_chunks::<3>().0.iter())
            .map(|triangle| {
                let [[ax, ay], [bx, by], [cx, cy]] =
                    triangle.map(|index| batch.vertices[index as usize].position);
                ((bx - ax) * (cy - ay) - (cx - ax) * (by - ay)) / 2.0
            })
            .sum();
        assert!((area - 600.0).abs() < 0.01, "{area}");
        assert_nothing_moved(&batch);
    }

    #[test]
    fn a_fading_sector_covers_the_same_place_and_fades_by_the_angle() {
        let mut batch = turned_gradient();
        let region = Rectangle::new(Point::ORIGIN, Size::new(40.0, 20.0));
        clip_to_fading_sector(&mut batch, 0, region, [0.5, 1.0], |turns| 2.0 - 2.0 * turns);
        assert_nothing_moved(&batch);
        let mut area = 0.0;
        for triangle in batch.indices.as_chunks::<3>().0 {
            let vertices = triangle.map(|index| batch.vertices[index as usize]);
            let [[ax, ay], [bx, by], [cx, cy]] = vertices.map(|vertex| vertex.position);
            area += ((bx - ax) * (cy - ay) - (cx - ax) * (by - ay)) / 2.0;
            for vertex in vertices {
                let [x, y] = vertex.position;
                assert!(x < 20.01, "{x}");
                let expected = match [x, y] {
                    [0.0, 20.0] => 0.75,
                    [0.0, 10.0] => 0.5,
                    [0.0, 0.0] => 0.25,
                    _ => continue,
                };
                assert!((vertex.color[3] - expected).abs() < 0.01, "{x} {y}");
            }
        }
        assert!((area - 400.0).abs() < 0.01, "{area}");
    }
}
