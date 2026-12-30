//! Mask texture UV computation and application.

use iced::Rectangle;

use super::quad_builders::{
    clip_deformed_texture_to_cells, region_transform, slice_source_size, slice_texel_size,
    transform_vertices, transformed_bounds,
};
use wow_ui_sim::render::shader::{EXTRA_MASKS, QuadVertex, TextureEdge, texture_edge_bits};
use wow_ui_sim::render::texture::UI_SCALE;
use wow_ui_sim::render::{QuadBatch, TextureRequest};
use wow_ui_sim::widget::{Affine2, MASK_TEXTURE_LIMIT, WidgetRegistry, WrapMode};

/// A texture or a line that takes masks.
pub(super) struct MaskedRegion<'a> {
    pub bounds: Rectangle,
    /// It draws other shapes than upright rectangles, or a mask lies turned on it.
    pub deformed: bool,
    /// Where animations take its quads afterwards.
    pub place: Affine2,
    pub masks: &'a [u64],
}

/// Cut recently emitted quads by the masks of their region: the masks' texture
/// index and UVs go into the vertices for sampling on the GPU.
///
/// Uses the mask frame's computed layout bounds to determine the UV mapping. The mask
/// texture is stretched to fill the mask's layout area; the icon UVs are computed based
/// on where the icon falls within that area. A mask with slice margins
/// (`SetTextureSliceMargins`, stretched mode) keeps its margins at their texel size,
/// as the client draws it: each masked quad is split at the slice lines first.
///
/// MEASURED on 12.2.0.71601 (tests/render/reference): all masks of a texture
/// count, and each multiplies the coverage. INFERRED: a mask cuts a line as it
/// cuts a texture.
pub(super) fn apply_mask_textures(
    batch: &mut QuadBatch,
    vert_before: usize,
    region: MaskedRegion<'_>,
    registry: &WidgetRegistry,
) {
    for (slot, mask) in shown_masks(registry, region.masks).enumerate() {
        if batch.vertices.len() == vert_before {
            return;
        }
        // Animations can move a region and its mask apart: take the region into
        // the space of the laid out mask, cut it there and take it back.
        let Some([there, back]) = ways_to_mask(registry, &region.place, mask) else {
            truncate_masked_vertices(batch, vert_before);
            return;
        };
        transform_vertices(&mut batch.vertices[vert_before..], &there);
        let bounds = if region.deformed {
            vertex_bounds(&batch.vertices[vert_before..])
        } else {
            transformed_bounds(&there, region.bounds)
        };
        if let Some(mask) = resolve_mask_info(mask, registry, bounds, batch, vert_before) {
            if region.deformed {
                apply_mask_to_deformed_texture(batch, vert_before, slot, bounds, &mask);
            } else {
                apply_mask_to_quads(batch, vert_before, slot, &mask);
            }
            request_mask(batch, vert_before, slot, mask);
        }
        transform_vertices(&mut batch.vertices[vert_before..], &back);
    }
}

/// The masks that cut a region.
///
/// Clean-room 188: every shown mask of the region cuts it. Only the own shown
/// flag of a mask counts: a hidden parent and alpha do not. A hidden mask takes
/// no slot.
fn shown_masks<'a>(
    registry: &'a WidgetRegistry,
    masks: &'a [u64],
) -> impl Iterator<Item = u64> + 'a {
    let is_shown = move |id: &u64| registry.get(*id).is_some_and(|mask| mask.is_displayed());
    let masks = masks.iter().take(MASK_TEXTURE_LIMIT).copied();
    masks.filter(is_shown)
}

/// From where a region draws its vertices, before they go to `place`, to where
/// a mask is laid out, and back. None when animations leave nothing of the mask.
fn ways_to_mask(registry: &WidgetRegistry, place: &Affine2, mask: u64) -> Option<[Affine2; 2]> {
    let mask_place = mask_transform(registry, mask).unwrap_or(Affine2::IDENTITY);
    if mask_place == *place {
        return Some([Affine2::IDENTITY; 2]);
    }
    let there = place.then(mask_place.inverse()?);
    Some([there, mask_place.then(place.inverse()?)])
}

/// Whether animations turn a mask against its region.
pub(super) fn has_turned_mask(registry: &WidgetRegistry, place: &Affine2, masks: &[u64]) -> bool {
    let is_turned = |mask: u64| {
        ways_to_mask(registry, place, mask).is_some_and(|[there, _]| !there.keeps_upright())
    };
    registry.has_region_animations() && shown_masks(registry, masks).any(is_turned)
}

/// What animations apply to the mask that cuts a region.
fn mask_transform(registry: &WidgetRegistry, mask: u64) -> Option<Affine2> {
    if !registry.has_region_animations() {
        return None;
    }
    let bounds = layout_mask_bounds(registry.get(mask)?)?;
    region_transform(registry, mask, bounds)
}

/// Screen rect of a mask as laid out.
fn layout_mask_bounds(mask: &wow_ui_sim::widget::Frame) -> Option<Rectangle> {
    Some(mask_to_screen_rect(mask.layout_rect?))
}

/// Ask for the mask's file, and say what lies beyond its edges.
fn request_mask(batch: &mut QuadBatch, vert_before: usize, slot: usize, mask: MaskInfo) {
    let edges = texture_edge_bits(mask.edges);
    for vertex in &mut batch.vertices[vert_before..] {
        *vertex.mask_mut(slot).2 = edges;
    }
    let count = batch.vertices.len() - vert_before;
    batch.mask_texture_requests.push(
        TextureRequest::new(mask.path, vert_before as u32, count as u32).with_mask_slot(slot),
    );
}

fn set_mask(vertex: &mut QuadVertex, slot: usize, uv: [f32; 2]) {
    let (index, coords, _) = vertex.mask_mut(slot);
    (*index, *coords) = (-2, uv);
}

/// Apply a direct mask texture path to recently emitted quads.
///
/// This is used by widget types like `Minimap`, where the mask is stored as
/// frame state rather than as a child mask texture frame.
pub fn apply_mask_path(
    batch: &mut QuadBatch,
    vert_before: usize,
    icon_bounds: Rectangle,
    mask_path: &str,
) {
    if batch.vertices.len() == vert_before {
        return;
    }
    let mask = MaskInfo {
        path: mask_path.to_string(),
        screen_rect: icon_bounds,
        tex_coords: (0.0, 1.0, 0.0, 1.0),
        slice: None,
        edges: [TextureEdge::Clamp; 2],
        bounded: [true; 2],
    };
    apply_mask_to_quads(batch, vert_before, 0, &mask);
    request_mask(batch, vert_before, 0, mask);
}

struct MaskInfo {
    path: String,
    screen_rect: Rectangle,
    tex_coords: (f32, f32, f32, f32),
    slice: Option<MaskSlice>,
    edges: [TextureEdge; 2],
    /// Axes on which nothing shows outside the mask.
    bounded: [bool; 2],
}

/// Slice margins of a mask texture in texels of its source, which are also
/// their size on screen (times `texel`), and the source size in texels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct MaskSlice {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    width: f32,
    height: f32,
    /// Screen size of one texel of the margins.
    texel: f32,
    /// SetTexCoord rect (left, right, top, bottom) that the slice grid maps through.
    uvs: (f32, f32, f32, f32),
}

const TEXTURE_SLICE_MODE_STRETCHED: i32 = 0;

/// The slice layout of a mask frame, when it has margins in the stretched
/// mode, its source size is known and the source has a centre between the
/// margins. Otherwise the mask stretches whole.
fn mask_slice(mask_frame: &wow_ui_sim::widget::Frame, mask_screen: Rectangle) -> Option<MaskSlice> {
    let (left, right, top, bottom) = mask_frame.texture_slice_margins;
    let margins = [left, right, top, bottom];
    if margins.iter().all(|m| *m == 0.0)
        || margins.iter().any(|m| !m.is_finite() || *m < 0.0)
        || mask_frame.texture_slice_mode != TEXTURE_SLICE_MODE_STRETCHED
    {
        return None;
    }
    let (width, height) = slice_source_size(mask_frame)?;
    let source_has_center = width > left + right && height > top + bottom;
    let texel = slice_texel_size(
        mask_frame,
        mask_screen.size(),
        mask_frame.texture_slice_margins,
        (width, height),
    );
    // A mask shrunk evenly on both axes is the whole mask stretched.
    let shrunk_whole = mask_screen.width == width * texel && mask_screen.height == height * texel;
    (source_has_center && texel > 0.0 && !shrunk_whole).then_some(MaskSlice {
        left,
        right,
        top,
        bottom,
        width,
        height,
        texel,
        uvs: mask_frame.tex_coords.unwrap_or((0.0, 1.0, 0.0, 1.0)),
    })
}

fn resolve_mask_info(
    mask: u64,
    registry: &WidgetRegistry,
    icon_bounds: Rectangle,
    batch: &mut QuadBatch,
    vert_before: usize,
) -> Option<MaskInfo> {
    let mask_frame = registry.get(mask)?;
    let path = mask_frame.texture.clone()?;
    // MEASURED on 12.2.0.71601 (tests/render/reference): CLAMP, the default,
    // carries the mask's edge texels on for ever. CLAMPTOBLACKADDITIVE hides what
    // is outside and blends the edge texels with that. SEEN in a screenshot of the
    // client (the rounded borders of EllesmereUI): CLAMPTOWHITE shows what is
    // outside. The shader does all three, so the texture stays whole and the mask
    // moves with it onto the pixel grid. INFERRED: CLAMPTOBLACK is as
    // CLAMPTOBLACKADDITIVE. Not modelled: masks that repeat, and the edge of an
    // atlas entry, whose neighbours in the file would show here.
    let black = |mode| {
        matches!(
            mode,
            WrapMode::ClampToBlack | WrapMode::ClampToBlackAdditive
        )
    };
    let in_atlas = mask_frame.atlas_tex_coords.is_some();
    let edges = mask_frame.wrap_modes.map(|mode| {
        if in_atlas {
            TextureEdge::Clamp
        } else if black(mode) {
            TextureEdge::Black
        } else if mode == WrapMode::ClampToWhite {
            TextureEdge::White
        } else {
            TextureEdge::Clamp
        }
    });
    let shows_outside = |mode| matches!(mode, WrapMode::Clamp | WrapMode::ClampToWhite);
    let hides_outside = mask_frame
        .wrap_modes
        .map(|mode| in_atlas || !shows_outside(mode));
    let bounded = mask_frame
        .wrap_modes
        .map(|mode| in_atlas || !shows_outside(mode) && !black(mode));
    let mask_screen = layout_mask_bounds(mask_frame)?;
    let empty = mask_screen.width <= 0.0 || mask_screen.height <= 0.0;
    if empty
        || !rects_overlap(
            icon_bounds,
            reach_of(mask_screen, icon_bounds, hides_outside),
        )
    {
        truncate_masked_vertices(batch, vert_before);
        return None;
    }
    Some(MaskInfo {
        path,
        screen_rect: mask_screen,
        tex_coords: mask_frame.tex_coords.unwrap_or((0.0, 1.0, 0.0, 1.0)),
        slice: mask_slice(mask_frame, mask_screen),
        edges,
        bounded,
    })
}

/// Where a mask can show something of `region`.
fn reach_of(mask: Rectangle, region: Rectangle, bounded: [bool; 2]) -> Rectangle {
    let (x, width) = if bounded[0] {
        (mask.x, mask.width)
    } else {
        (region.x, region.width)
    };
    let (y, height) = if bounded[1] {
        (mask.y, mask.height)
    } else {
        (region.y, region.height)
    };
    Rectangle::new(iced::Point::new(x, y), iced::Size::new(width, height))
}

fn truncate_masked_vertices(batch: &mut QuadBatch, vert_before: usize) {
    truncate_quads(batch, vert_before);
    // Remove texture requests that reference the truncated vertices.
    // Without this, orphaned requests resolve later frames' vertices
    // to the wrong texture (the truncated frame's texture instead of
    // the correct one).
    let vb = vert_before as u32;
    batch.texture_requests.retain(|r| r.vertex_start < vb);
    batch.mask_texture_requests.retain(|r| r.vertex_start < vb);
}

/// Clipped deformed textures leave unindexed vertices, so the index count does
/// not follow from the vertex count.
fn truncate_quads(batch: &mut QuadBatch, vert_before: usize) {
    batch.vertices.truncate(vert_before);
    while batch
        .indices
        .last()
        .is_some_and(|&index| index as usize >= vert_before)
    {
        batch.indices.pop();
    }
}

/// Apply a mask to rotated or offset texture quads. Triangles are cut at the
/// mask cells, and each vertex takes the mask UV of its screen position.
fn apply_mask_to_deformed_texture(
    batch: &mut QuadBatch,
    vert_before: usize,
    slot: usize,
    bounds: Rectangle,
    mask: &MaskInfo,
) {
    let cells = match mask.slice {
        Some(slice) => slice_cells(mask, slice, bounds.expand(1.0)),
        // The edges of the shapes themselves are not to be cut.
        None => vec![reach_of(mask.screen_rect, bounds.expand(1.0), mask.bounded)],
    };
    clip_deformed_texture_to_cells(batch, vert_before, &cells);
    for vertex in &mut batch.vertices[vert_before..] {
        set_mask(vertex, slot, mask_uv_at(mask, vertex.position));
    }
}

fn mask_uv_at(mask: &MaskInfo, [x, y]: [f32; 2]) -> [f32; 2] {
    let point = Rectangle::new(iced::Point::new(x, y), iced::Size::ZERO);
    let uvs = match mask.slice {
        Some(slice) => sliced_mask_uvs(mask.screen_rect, slice, point),
        None => {
            let (left, right, top, bottom) = mask.tex_coords;
            compute_mask_uvs_from_rects(mask.screen_rect, point, left, right, top, bottom)
        }
    };
    uvs[0]
}

fn vertex_bounds(vertices: &[QuadVertex]) -> Rectangle {
    let (mut min, mut max) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for vertex in vertices {
        for axis in 0..2 {
            min[axis] = min[axis].min(vertex.position[axis]);
            max[axis] = max[axis].max(vertex.position[axis]);
        }
    }
    Rectangle::new(
        iced::Point::new(min[0], min[1]),
        iced::Size::new(max[0] - min[0], max[1] - min[1]),
    )
}

fn apply_mask_to_quads(batch: &mut QuadBatch, vert_before: usize, slot: usize, mask: &MaskInfo) {
    if let Some(slice) = mask.slice {
        apply_sliced_mask_to_quads(batch, vert_before, slot, mask, slice);
        return;
    }
    for quad in batch.vertices[vert_before..].as_chunks_mut::<4>().0 {
        apply_mask_to_quad(quad, slot, mask);
    }
}

fn apply_mask_to_quad(vertices: &mut [QuadVertex; 4], slot: usize, mask: &MaskInfo) {
    let quad_bounds = quad_rect(vertices);
    let reach = reach_of(mask.screen_rect, quad_bounds, mask.bounded);
    let Some(clipped) = rect_intersection(quad_bounds, reach) else {
        hide_quad(vertices);
        return;
    };
    clip_quad_to_rect(vertices, quad_bounds, clipped);
    let (left, right, top, bottom) = mask.tex_coords;
    let uvs = compute_mask_uvs_from_rects(mask.screen_rect, clipped, left, right, top, bottom);
    for (vertex, uv) in vertices.iter_mut().zip(uvs) {
        set_mask(vertex, slot, uv);
    }
}

/// Splits each quad from `vert_before` on at the mask's slice lines, so the
/// mask UVs, interpolated linearly per quad, follow the piecewise mapping of
/// the nine slices. Texture requests of those quads move with their vertices.
fn apply_sliced_mask_to_quads(
    batch: &mut QuadBatch,
    vert_before: usize,
    slot: usize,
    mask: &MaskInfo,
    slice: MaskSlice,
) {
    let cells = slice_cells(mask, slice, vertex_bounds(&batch.vertices[vert_before..]));
    let mut out = Vec::with_capacity(batch.vertices.len() - vert_before);
    let mut starts = Vec::new();
    for quad in batch.vertices[vert_before..].as_chunks::<4>().0 {
        starts.push(out.len());
        append_sliced_quad(*quad, slot, &cells, mask.screen_rect, slice, &mut out);
    }
    starts.push(out.len());
    remap_tail_requests(&mut batch.texture_requests, vert_before, &starts);
    remap_tail_requests(&mut batch.mask_texture_requests, vert_before, &starts);
    replace_quad_tail(batch, vert_before, out.as_chunks::<4>().0);
}

fn append_sliced_quad(
    quad: [QuadVertex; 4],
    slot: usize,
    cells: &[Rectangle],
    mask_screen: Rectangle,
    slice: MaskSlice,
    out: &mut Vec<QuadVertex>,
) {
    let bounds = quad_rect(&quad);
    let before = out.len();
    for cell in cells {
        let Some(clipped) = rect_intersection(bounds, *cell) else {
            continue;
        };
        let mut piece = quad;
        clip_quad_to_rect(&mut piece, bounds, clipped);
        for (vertex, uv) in piece
            .iter_mut()
            .zip(sliced_mask_uvs(mask_screen, slice, clipped))
        {
            set_mask(vertex, slot, uv);
        }
        out.extend(piece);
    }
    if out.len() == before {
        let mut hidden = quad;
        hide_quad(&mut hidden);
        out.extend(hidden);
    }
}

fn replace_quad_tail(batch: &mut QuadBatch, vert_before: usize, replacement: &[[QuadVertex; 4]]) {
    truncate_quads(batch, vert_before);
    for (index, piece) in replacement.iter().enumerate() {
        let base = (vert_before + index * 4) as u32;
        batch.vertices.extend_from_slice(piece);
        batch
            .indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// The nine slice rects of the mask on screen, empty ones left out. The outer
/// ones go on to the ends of `region` where the mask's wrap mode counts there.
fn slice_cells(mask: &MaskInfo, slice: MaskSlice, region: Rectangle) -> Vec<Rectangle> {
    let reach = reach_of(mask.screen_rect, region, mask.bounded);
    let mask = mask.screen_rect;
    let mut xs = [
        mask.x,
        mask.x + slice.left * slice.texel,
        mask.x + mask.width - slice.right * slice.texel,
        mask.x + mask.width,
    ];
    let mut ys = [
        mask.y,
        mask.y + slice.top * slice.texel,
        mask.y + mask.height - slice.bottom * slice.texel,
        mask.y + mask.height,
    ];
    (xs[0], xs[3]) = (xs[0].min(reach.x), xs[3].max(reach.x + reach.width));
    (ys[0], ys[3]) = (ys[0].min(reach.y), ys[3].max(reach.y + reach.height));
    let mut cells = Vec::with_capacity(9);
    for row in ys.windows(2) {
        for col in xs.windows(2) {
            if col[1] > col[0] && row[1] > row[0] {
                cells.push(Rectangle::new(
                    iced::Point::new(col[0], row[0]),
                    iced::Size::new(col[1] - col[0], row[1] - row[0]),
                ));
            }
        }
    }
    cells
}

/// Mask UVs of a rect that lies within one slice cell.
fn sliced_mask_uvs(mask: Rectangle, slice: MaskSlice, rect: Rectangle) -> [[f32; 2]; 4] {
    let (uv_left, uv_right, uv_top, uv_bottom) = slice.uvs;
    let u = |x: f32| {
        let texel = sliced_texel(
            x - mask.x,
            mask.width,
            slice.left,
            slice.right,
            slice.width,
            slice.texel,
        );
        uv_left + texel / slice.width * (uv_right - uv_left)
    };
    let v = |y: f32| {
        let texel = sliced_texel(
            y - mask.y,
            mask.height,
            slice.top,
            slice.bottom,
            slice.height,
            slice.texel,
        );
        uv_top + texel / slice.height * (uv_bottom - uv_top)
    };
    let (u0, u1) = (u(rect.x), u(rect.x + rect.width));
    let (v0, v1) = (v(rect.y), v(rect.y + rect.height));
    [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]
}

/// The source texel at `offset` screen pixels into a span of `span` pixels:
/// the margins map one texel to `size` pixels, the centre stretches. A place outside
/// the span is outside the source too, as far as its texel size takes it.
fn sliced_texel(offset: f32, span: f32, near: f32, far: f32, source: f32, size: f32) -> f32 {
    let (near_px, far_px) = (near * size, far * size);
    if offset <= near_px {
        offset / size
    } else if offset >= span - far_px {
        source - (span - offset) / size
    } else {
        near + (offset - near_px) * (source - near - far) / (span - near_px - far_px)
    }
}

/// Moves the texture requests at or after `vert_before` onto the quads that
/// replaced theirs: `starts[i]` is where old quad i begins in the new tail,
/// the last entry its end.
fn remap_tail_requests(requests: &mut [TextureRequest], vert_before: usize, starts: &[usize]) {
    let quads = starts.len() - 1;
    for request in requests
        .iter_mut()
        .filter(|r| r.vertex_start as usize >= vert_before)
    {
        let first = ((request.vertex_start as usize - vert_before) / 4).min(quads);
        let last = (first + request.vertex_count as usize / 4).min(quads);
        request.vertex_start = (vert_before + starts[first]) as u32;
        request.vertex_count = (starts[last] - starts[first]) as u32;
    }
}

fn mask_to_screen_rect(r: wow_ui_sim::LayoutRect) -> Rectangle {
    Rectangle::new(
        iced::Point::new(r.x * UI_SCALE, r.y * UI_SCALE),
        iced::Size::new(r.width * UI_SCALE, r.height * UI_SCALE),
    )
}

fn rects_overlap(a: Rectangle, b: Rectangle) -> bool {
    a.x < b.x + b.width && a.x + a.width > b.x && a.y < b.y + b.height && a.y + a.height > b.y
}

fn rect_intersection(a: Rectangle, b: Rectangle) -> Option<Rectangle> {
    let left = a.x.max(b.x);
    let top = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    (right > left && bottom > top).then(|| {
        Rectangle::new(
            iced::Point::new(left, top),
            iced::Size::new(right - left, bottom - top),
        )
    })
}

fn quad_rect(vertices: &[QuadVertex]) -> Rectangle {
    debug_assert!(vertices.len() >= 4);
    let left = vertices[0].position[0];
    let top = vertices[0].position[1];
    let right = vertices[2].position[0];
    let bottom = vertices[2].position[1];
    Rectangle::new(
        iced::Point::new(left, top),
        iced::Size::new(right - left, bottom - top),
    )
}

fn hide_quad(vertices: &mut [QuadVertex]) {
    let x = vertices[0].position[0];
    let y = vertices[0].position[1];
    for vertex in vertices.iter_mut() {
        vertex.position = [x, y];
        vertex.color[3] = 0.0;
        for slot in 0..MASK_TEXTURE_LIMIT {
            let (index, coords, _) = vertex.mask_mut(slot);
            (*index, *coords) = (-1, [0.0; 2]);
        }
    }
}

fn clip_quad_to_rect(vertices: &mut [QuadVertex], original: Rectangle, clipped: Rectangle) {
    let x0 = fraction_within(original.x, original.width, clipped.x);
    let x1 = fraction_within(original.x, original.width, clipped.x + clipped.width);
    let y0 = fraction_within(original.y, original.height, clipped.y);
    let y1 = fraction_within(original.y, original.height, clipped.y + clipped.height);

    let orig = [vertices[0], vertices[1], vertices[2], vertices[3]];
    let positions = [
        [clipped.x, clipped.y],
        [clipped.x + clipped.width, clipped.y],
        [clipped.x + clipped.width, clipped.y + clipped.height],
        [clipped.x, clipped.y + clipped.height],
    ];
    let x_fracs = [x0, x1, x1, x0];
    let y_fracs = [y0, y0, y1, y1];

    for (idx, vertex) in vertices.iter_mut().enumerate().take(4) {
        vertex.position = positions[idx];
        vertex.tex_coords = remap_uv(&orig, x_fracs[idx], y_fracs[idx], |v| v.tex_coords);
        vertex.local_uv = remap_uv(&orig, x_fracs[idx], y_fracs[idx], |v| v.local_uv);
        vertex.mask_tex_coords = remap_uv(&orig, x_fracs[idx], y_fracs[idx], |v| v.mask_tex_coords);
        for extra in 0..EXTRA_MASKS {
            vertex.extra_mask_tex_coords[extra] =
                remap_uv(&orig, x_fracs[idx], y_fracs[idx], |v| {
                    v.extra_mask_tex_coords[extra]
                });
        }
    }
}

fn fraction_within(start: f32, span: f32, value: f32) -> f32 {
    if span.abs() <= f32::EPSILON {
        0.0
    } else {
        ((value - start) / span).clamp(0.0, 1.0)
    }
}

fn remap_uv(
    original: &[QuadVertex; 4],
    x_frac: f32,
    y_frac: f32,
    getter: impl Fn(&QuadVertex) -> [f32; 2],
) -> [f32; 2] {
    let tl = getter(&original[0]);
    let tr = getter(&original[1]);
    let bl = getter(&original[3]);
    [
        tl[0] + (tr[0] - tl[0]) * x_frac,
        tl[1] + (bl[1] - tl[1]) * y_frac,
    ]
}

/// Where the corners of a region lie on the mask, in the mask's texture coordinates.
fn compute_mask_uvs_from_rects(
    mask_screen: Rectangle,
    region: Rectangle,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
) -> [[f32; 2]; 4] {
    let (width, height) = (mask_screen.width, mask_screen.height);
    if width <= 0.0 || height <= 0.0 {
        return [[left, top], [right, top], [right, bottom], [left, bottom]];
    }
    let u = |x: f32| left + (x - mask_screen.x) / width * (right - left);
    let v = |y: f32| top + (y - mask_screen.y) / height * (bottom - top);
    let (u0, u1) = (u(region.x), u(region.x + region.width));
    let (v0, v1) = (v(region.y), v(region.y + region.height));
    [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use wow_ui_sim::widget::Frame;

    fn quad(bounds: Rectangle) -> [QuadVertex; 4] {
        let positions = [
            [bounds.x, bounds.y],
            [bounds.x + bounds.width, bounds.y],
            [bounds.x + bounds.width, bounds.y + bounds.height],
            [bounds.x, bounds.y + bounds.height],
        ];
        let tex = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        positions.map(|position| QuadVertex {
            position,
            tex_coords: tex[0],
            color: [1.0; 4],
            tex_index: -2,
            flags: 0,
            local_uv: tex[0],
            ..QuadVertex::PLAIN
        })
    }

    #[test]
    fn clip_quad_to_mask_intersection_remaps_positions_and_uvs() {
        let original = Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(100.0, 20.0));
        let clipped = Rectangle::new(iced::Point::new(25.0, 0.0), iced::Size::new(50.0, 20.0));
        let mut vertices = quad(original);
        vertices[0].tex_coords = [0.0, 0.0];
        vertices[1].tex_coords = [1.0, 0.0];
        vertices[2].tex_coords = [1.0, 1.0];
        vertices[3].tex_coords = [0.0, 1.0];
        vertices[0].local_uv = [0.0, 0.0];
        vertices[1].local_uv = [1.0, 0.0];
        vertices[2].local_uv = [1.0, 1.0];
        vertices[3].local_uv = [0.0, 1.0];

        clip_quad_to_rect(&mut vertices, original, clipped);

        assert_eq!(vertices[0].position, [25.0, 0.0]);
        assert_eq!(vertices[1].position, [75.0, 0.0]);
        assert_eq!(vertices[2].position, [75.0, 20.0]);
        assert_eq!(vertices[3].position, [25.0, 20.0]);
        assert_eq!(vertices[0].tex_coords, [0.25, 0.0]);
        assert_eq!(vertices[1].tex_coords, [0.75, 0.0]);
        assert_eq!(vertices[2].tex_coords, [0.75, 1.0]);
        assert_eq!(vertices[3].tex_coords, [0.25, 1.0]);
    }

    #[test]
    fn compute_mask_uvs_for_partial_overlap_tracks_clipped_rect() {
        let mask = Rectangle::new(iced::Point::new(50.0, 50.0), iced::Size::new(20.0, 20.0));
        let clipped = Rectangle::new(iced::Point::new(55.0, 50.0), iced::Size::new(10.0, 20.0));
        let uvs = compute_mask_uvs_from_rects(mask, clipped, 0.0, 1.0, 0.0, 1.0);
        assert_eq!(uvs, [[0.25, 0.0], [0.75, 0.0], [0.75, 1.0], [0.25, 1.0]]);
    }

    #[test]
    fn clipped_quad_preserves_flipped_mask_uvs() {
        let mask = Rectangle::new(iced::Point::new(50.0, 50.0), iced::Size::new(20.0, 20.0));
        let bounds = Rectangle::new(iced::Point::new(45.0, 55.0), iced::Size::new(15.0, 20.0));
        let mut vertices = quad(bounds);

        let mut mask = MaskInfo {
            path: String::new(),
            screen_rect: mask,
            tex_coords: (1.0, 0.0, 1.0, 0.0),
            slice: None,
            edges: [TextureEdge::Clamp; 2],
            bounded: [true; 2],
        };
        apply_mask_to_quad(&mut vertices, 0, &mask);

        assert_eq!(
            vertices.map(|vertex| vertex.mask_tex_coords),
            [[1.0, 0.75], [0.5, 0.75], [0.5, 0.0], [1.0, 0.0]]
        );

        // A mask whose edge the shader handles leaves the quad whole.
        mask.bounded = [false; 2];
        let mut vertices = quad(bounds);
        apply_mask_to_quad(&mut vertices, 1, &mask);
        assert_eq!(vertices[0].position, [45.0, 55.0]);
        assert_eq!(vertices[0].extra_mask_tex_coords[0], [1.25, 0.75]);
    }

    /// The mask has the id 1.
    fn apply_mask(batch: &mut QuadBatch, bounds: Rectangle, registry: &WidgetRegistry) {
        apply_masks(batch, bounds, &[1], registry);
    }

    fn apply_masks(
        batch: &mut QuadBatch,
        bounds: Rectangle,
        masks: &[u64],
        registry: &WidgetRegistry,
    ) {
        let region = MaskedRegion {
            bounds,
            deformed: false,
            place: Affine2::IDENTITY,
            masks,
        };
        apply_mask_textures(batch, 0, region, registry);
    }

    #[test]
    fn apply_mask_texture_marks_vertices_and_adds_mask_request() {
        let mut batch = QuadBatch::new();
        let bounds = Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(20.0, 20.0));
        batch.vertices.extend(quad(bounds));
        batch.indices.extend([0, 1, 2, 0, 2, 3]);

        let mut registry = WidgetRegistry::new();
        let mut mask = Frame::default();
        mask.id = 1;
        mask.texture = Some("Interface/Mask".to_string());
        mask.layout_rect = Some(wow_ui_sim::LayoutRect {
            x: 0.0,
            y: 0.0,
            width: 20.0 / UI_SCALE,
            height: 20.0 / UI_SCALE,
        });
        registry.register(mask);

        apply_mask(&mut batch, bounds, &registry);

        assert_eq!(batch.mask_texture_requests.len(), 1);
        assert_eq!(batch.mask_texture_requests[0].path, "Interface/Mask");
        assert!(
            batch
                .vertices
                .iter()
                .all(|vertex| vertex.mask_tex_index == -2)
        );
    }

    /// A mask that shows nothing outside its rect.
    fn bounded_mask(id: u64, rect: Rectangle) -> Frame {
        let mut mask = Frame {
            id,
            layout_rect: Some(wow_ui_sim::LayoutRect {
                x: rect.x / UI_SCALE,
                y: rect.y / UI_SCALE,
                width: rect.width / UI_SCALE,
                height: rect.height / UI_SCALE,
            }),
            ..Default::default()
        };
        mask.texture = Some("Interface/Mask".to_string());
        mask.wrap_modes = [WrapMode::Repeat; 2];
        mask
    }

    /// A later mask cuts what the earlier one left, in its own slot.
    #[test]
    fn second_mask_cuts_further_and_fills_its_own_slot() {
        let bounds = Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(20.0, 20.0));
        let right_half = Rectangle::new(iced::Point::new(10.0, 0.0), iced::Size::new(20.0, 20.0));
        let mut batch = QuadBatch::new();
        batch.vertices.extend(quad(bounds));
        batch.indices.extend([0, 1, 2, 0, 2, 3]);
        let mut registry = WidgetRegistry::new();
        registry.register(bounded_mask(1, bounds));
        registry.register(bounded_mask(2, right_half));

        apply_masks(&mut batch, bounds, &[1, 2], &registry);

        let drawn = batch.indices.iter().map(|&i| batch.vertices[i as usize]);
        for vertex in drawn {
            assert!(vertex.position[0] > 9.999);
            assert_eq!(vertex.mask_tex_index, -2);
            assert_eq!(vertex.extra_mask_tex_index, [-2, -1]);
            let [u, _] = vertex.mask_tex_coords;
            assert!((u - vertex.position[0] / 20.0).abs() < 1e-5);
            let [u, _] = vertex.extra_mask_tex_coords[0];
            assert!((u - (vertex.position[0] - 10.0) / 20.0).abs() < 1e-5);
        }
        let covers = |slot: usize, index: u32| {
            batch.mask_texture_requests.iter().any(|request| {
                let range = request.vertex_start..request.vertex_start + request.vertex_count;
                request.mask_slot == slot && range.contains(&index)
            })
        };
        assert!(batch.indices.iter().all(|&i| covers(0, i) && covers(1, i)));
    }

    #[test]
    fn a_hidden_mask_takes_no_slot_and_a_third_one_has_its_own() {
        let bounds = Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(20.0, 20.0));
        let mut registry = WidgetRegistry::new();
        for id in 1..=3 {
            registry.register(bounded_mask(id, bounds));
        }
        let slots = |registry: &WidgetRegistry| {
            let mut batch = QuadBatch::new();
            batch.vertices.extend(quad(bounds));
            batch.indices.extend([0, 1, 2, 0, 2, 3]);
            apply_masks(&mut batch, bounds, &[1, 2, 3], registry);
            let first = batch.vertices[0];
            (first.mask_tex_index, first.extra_mask_tex_index)
        };
        assert_eq!(slots(&registry), (-2, [-2, -2]));
        registry.get_mut(2).unwrap().visible = false;
        assert_eq!(slots(&registry), (-2, [-2, -1]));
    }

    fn sliced_mask(id: u64, rect: Rectangle) -> Frame {
        let mut frame = Frame {
            id,
            layout_rect: Some(wow_ui_sim::LayoutRect {
                x: rect.x / UI_SCALE,
                y: rect.y / UI_SCALE,
                width: rect.width / UI_SCALE,
                height: rect.height / UI_SCALE,
            }),
            ..Default::default()
        };
        frame.texture = Some("Interface/Rounded".to_string());
        frame.texture_slice_margins = (4.0, 4.0, 4.0, 4.0);
        frame.texture_source_dimensions = Some((9, 9));
        frame
    }

    #[test]
    fn sliced_texel_keeps_margins_and_stretches_the_centre() {
        assert_eq!(sliced_texel(2.0, 100.0, 4.0, 4.0, 9.0, 1.0), 2.0);
        assert_eq!(sliced_texel(50.0, 100.0, 4.0, 4.0, 9.0, 1.0), 4.5);
        assert_eq!(sliced_texel(98.0, 100.0, 4.0, 4.0, 9.0, 1.0), 7.0);
        assert_eq!(sliced_texel(1.0, 100.0, 4.0, 4.0, 9.0, 0.5), 2.0);
    }

    #[test]
    fn sliced_mask_splits_quads_at_the_slice_lines() {
        let bounds = Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(100.0, 40.0));
        let mut batch = QuadBatch::new();
        batch.vertices.extend(quad(bounds));
        batch.indices.extend([0, 1, 2, 0, 2, 3]);
        batch
            .texture_requests
            .push(TextureRequest::new("Interface/Body", 0, 4));
        let mut registry = WidgetRegistry::new();
        registry.register(sliced_mask(1, bounds));

        apply_mask(&mut batch, bounds, &registry);

        assert_eq!(batch.vertices.len(), 9 * 4);
        assert_eq!(batch.indices.len(), 9 * 6);
        assert_eq!(batch.texture_requests[0].vertex_start, 0);
        assert_eq!(batch.texture_requests[0].vertex_count, 36);
        assert_eq!(batch.mask_texture_requests[0].vertex_count, 36);
        // The top-left corner piece maps its 4 pixels onto the mask's first 4 texels.
        let corner = &batch.vertices[0..4];
        assert_eq!(corner[0].position, [0.0, 0.0]);
        assert_eq!(corner[2].position, [4.0, 4.0]);
        assert_eq!(corner[0].mask_tex_coords, [0.0, 0.0]);
        assert_eq!(corner[2].mask_tex_coords, [4.0 / 9.0, 4.0 / 9.0]);
        // The centre piece samples only the middle texel column and row.
        let centre = &batch.vertices[16..20];
        assert_eq!(centre[0].mask_tex_coords, [4.0 / 9.0, 4.0 / 9.0]);
        assert_eq!(centre[2].mask_tex_coords, [5.0 / 9.0, 5.0 / 9.0]);
    }

    /// The one pixel border of EllesmereUI: a mask that cuts out all but the edge.
    #[test]
    fn a_sliced_white_mask_shows_what_lies_outside_it() {
        let bounds = Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(100.0, 40.0));
        let hole = Rectangle::new(iced::Point::new(1.0, 1.0), iced::Size::new(98.0, 38.0));
        let mut batch = QuadBatch::new();
        batch.vertices.extend(quad(bounds));
        batch.indices.extend([0, 1, 2, 0, 2, 3]);
        let mut registry = WidgetRegistry::new();
        let mut mask = sliced_mask(1, hole);
        mask.wrap_modes = [WrapMode::ClampToWhite; 2];
        registry.register(mask);

        apply_mask(&mut batch, bounds, &registry);

        assert_eq!(batch.vertices.len(), 9 * 4);
        let corner = &batch.vertices[0..4];
        assert_eq!(corner[0].position, [0.0, 0.0]);
        assert_eq!(corner[2].position, [5.0, 5.0]);
        // One texel outside, not squeezed onto the edge texel.
        assert_eq!(corner[0].mask_tex_coords, [-1.0 / 9.0, -1.0 / 9.0]);
        assert_eq!(corner[2].mask_tex_coords, [4.0 / 9.0, 4.0 / 9.0]);
        assert_eq!(batch.vertices[34].position, [100.0, 40.0]);
        let white = texture_edge_bits([TextureEdge::White; 2]);
        assert!(batch.vertices.iter().all(|v| v.mask_extents[0] == white));
    }

    #[cfg(any(feature = "client-retail", feature = "client-wowforever"))]
    #[test]
    fn sliced_atlas_mask_measures_its_margins_in_the_atlas_entry() {
        let bounds = Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(100.0, 40.0));
        let mut batch = QuadBatch::new();
        batch.vertices.extend(quad(bounds));
        batch.indices.extend([0, 1, 2, 0, 2, 3]);
        let name = "raidframe-shield-overlay";
        let entry = wow_ui_sim::atlas::get_render_atlas_info(name).unwrap();
        let mut mask = sliced_mask(1, bounds);
        mask.atlas = Some(name.to_string());
        // The sheet is four times wider than the entry.
        mask.texture_source_dimensions =
            Some(((entry.width() * 4.0) as u32, entry.height() as u32));
        mask.tex_coords = Some((0.25, 0.5, 0.0, 1.0));
        let mut registry = WidgetRegistry::new();
        registry.register(mask);

        apply_mask(&mut batch, bounds, &registry);

        let margin = [0.25 + 0.25 * 4.0 / entry.width(), 4.0 / entry.height()];
        let corner = batch.vertices[2].mask_tex_coords;
        assert!(
            (corner[0] - margin[0]).abs() < 1e-6,
            "{corner:?} {margin:?}"
        );
        assert!(
            (corner[1] - margin[1]).abs() < 1e-6,
            "{corner:?} {margin:?}"
        );
    }

    #[test]
    fn sliced_mask_on_a_quad_inside_one_slice_keeps_one_quad() {
        let mask = Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(100.0, 40.0));
        let bounds = Rectangle::new(iced::Point::new(10.0, 10.0), iced::Size::new(20.0, 20.0));
        let mut batch = QuadBatch::new();
        batch.vertices.extend(quad(bounds));
        batch.indices.extend([0, 1, 2, 0, 2, 3]);
        let mut registry = WidgetRegistry::new();
        registry.register(sliced_mask(1, mask));

        apply_mask(&mut batch, bounds, &registry);

        // Inside the centre slice, which maps 92 x 32 pixels onto one texel.
        assert_eq!(batch.vertices.len(), 4);
        let u = |x: f32| (4.0 + (x - 4.0) / 92.0) / 9.0;
        let v = |y: f32| (4.0 + (y - 4.0) / 32.0) / 9.0;
        assert_eq!(batch.vertices[0].mask_tex_coords, [u(10.0), v(10.0)]);
        assert_eq!(batch.vertices[2].mask_tex_coords, [u(30.0), v(30.0)]);
    }

    #[test]
    fn mask_without_room_for_its_margins_stretches_whole() {
        let bounds = Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(6.0, 6.0));
        let mut batch = QuadBatch::new();
        batch.vertices.extend(quad(bounds));
        batch.indices.extend([0, 1, 2, 0, 2, 3]);
        let mut registry = WidgetRegistry::new();
        registry.register(sliced_mask(1, bounds));

        apply_mask(&mut batch, bounds, &registry);

        assert_eq!(batch.vertices.len(), 4);
        assert_eq!(batch.vertices[0].mask_tex_coords, [0.0, 0.0]);
        assert_eq!(batch.vertices[2].mask_tex_coords, [1.0, 1.0]);
    }
}
