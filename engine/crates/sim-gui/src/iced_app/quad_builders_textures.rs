use iced::{Point, Rectangle, Size};
use std::borrow::Cow;

use wow_ui_sim::atlas::{AtlasSliceMode, get_atlas_slice_info};
use wow_ui_sim::render::shader::{
    FLAG_FILTER_NEAREST, FLAG_FILTER_TRILINEAR, FLAG_SNAP_X, FLAG_SNAP_Y, TextureEdge,
    desaturation_flag, texel_snapping_bias_flag, texture_edge_bits,
};
use wow_ui_sim::render::texture::UI_SCALE;
use wow_ui_sim::render::{BlendMode, QuadBatch};
use wow_ui_sim::widget::{
    Color, FilterMode, Frame, Gradient, WidgetRegistry, WidgetType, WrapMode, texture_alpha_byte,
    texture_alpha_from_byte,
};

use super::super::slice_render::{
    StretchSliceRender, TextureUvs, TexturedSlice, ThreeSliceRender, TileSliceRender,
    emit_stretch_slice_atlas, emit_three_slice_h_atlas, emit_tile_slice_atlas,
};
use super::super::statusbar::StatusBarFill;
use super::super::tiling::{emit_tiled_texture, has_uv_repeat};
use super::clipping::{clip_to_fading_sector, clip_to_sector, uv_outside_unit, wrap_texture_uvs};

const TEXTURE_SLICE_MODE_STRETCHED: i32 = 0;
const TEXTURE_SLICE_MODE_TILED: i32 = 1;

/// Build quads for a Texture widget, which can be the fill of a StatusBar.
pub(crate) fn build_texture_quads(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    f: &wow_ui_sim::widget::Frame,
    bar_fill: Option<&StatusBarFill>,
    alpha: f32,
) {
    let start = batch.vertices.len();
    emit_texture_geometry(batch, bounds, f, bar_fill, alpha);
    let sampling = sampling_flags(f);
    let edges = texture_edge_bits(effective_wrap_modes(f).map(|mode| match mode {
        WrapMode::Repeat if !texture_is_sliced(f) => TextureEdge::Repeat,
        _ => TextureEdge::Clamp,
    }));
    let sector = shown_sector(f, bar_fill);
    let feather = f
        .radial_progress
        .map_or(0.0, |radial| radial.feather as f32);
    let fades = sector.is_some_and(|[from, to]| to - from < 1.0) && feather > 0.0;
    let vertices = &mut batch.vertices[start..];
    let translucent = fades || vertices.iter().any(|vertex| vertex.color[3] < 1.0);
    let blend = match f.blend_mode {
        BlendMode::Opaque if translucent => BlendMode::Alpha,
        mode => mode,
    };
    for vertex in vertices {
        vertex.flags = (vertex.flags & !0xff) | blend as u32 | sampling;
        vertex.tex_extent = edges;
    }
    if let Some(sector @ [from, to]) = sector {
        if fades {
            let reverse = f.radial_progress.is_some_and(|radial| radial.reverse);
            let left = |turns| if reverse { turns - from } else { to - turns };
            clip_to_fading_sector(batch, start, bounds, sector, |turns| {
                feathered(left(turns) / feather)
            });
        } else {
            clip_to_sector(batch, start, bounds, sector);
        }
    }
    if let Some(offsets) = f.vertex_offsets {
        deform_texture(
            &mut batch.vertices[start..],
            bounds,
            offsets,
            f.effective_scale,
        );
    }
    if f.rotation != 0.0 {
        rotate_texture(&mut batch.vertices[start..], bounds, f);
    }
}

/// How much of a circle with a feather is left near its end, by the part of the feather that is
/// still to come.
///
/// MEASURED on 12.2.0.71601 (cells 36 and 37 of /cooldowncard, 7 to 12 of /nextcard): the feather
/// is in turns, lies before the end that moves with the percent, also in reverse, and is a smooth
/// step. A feather longer than the circle leaves its start faded. A whole circle has none.
fn feathered(to_come: f32) -> f32 {
    let part = to_come.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// The part of its picture that a texture with `SetRadialProgressBar*` shows, in turns clockwise
/// from the top.
///
/// The start is "0 to 1, where 0 is at the bottom", and reverse means "counterclockwise"
/// (Blizzard's API documentation). Clockwise otherwise: the ring around a held key in
/// InputIconTexture.xml fills beside a tip that turns clockwise. INFERRED: the start offset
/// always runs clockwise, and the end offset shortens the whole circle.
fn shown_sector(f: &Frame, bar_fill: Option<&StatusBarFill>) -> Option<[f32; 2]> {
    const BOTTOM: f64 = 0.5;
    let driven = f.anim_radial_percent.or_else(|| {
        let fill = bar_fill.filter(|fill| fill.radial)?;
        Some(f64::from(fill.fraction))
    });
    if driven.is_none() && f.radial_progress.is_none() {
        return None;
    }
    let radial = f.radial_progress.unwrap_or_default();
    let percent = driven.unwrap_or(radial.percent).clamp(0.0, 1.0);
    let length = percent * (1.0 - radial.end_offset).clamp(0.0, 1.0);
    let start = BOTTOM + radial.start_offset;
    let sector = if radial.reverse {
        [start - length, start]
    } else {
        [start, start + length]
    };
    Some(sector.map(|turns| turns as f32))
}

/// Filter mode and texel snapping bias of a texture as vertex flags.
fn sampling_flags(f: &Frame) -> u32 {
    let filter = match f.filter_mode {
        FilterMode::Linear => 0,
        FilterMode::Trilinear => FLAG_FILTER_TRILINEAR,
        FilterMode::Nearest => FLAG_FILTER_NEAREST,
    };
    let bias = if texture_is_sliced(f) {
        0.0
    } else {
        f.texel_snapping_bias
    };
    filter | texel_snapping_bias_flag(bias)
}

/// MEASURED on 12.2.0.71601 (tests/render/reference): textures with slice
/// margins are filtered without texel snapping. INFERRED: the same for the
/// margins that an atlas entry brings.
pub(super) fn texture_is_sliced(f: &Frame) -> bool {
    f.texture_slice_margins != (0.0, 0.0, 0.0, 0.0)
        || f.atlas
            .as_deref()
            .is_some_and(|atlas| get_atlas_slice_info(atlas).is_some())
}

/// Have the shader round the edges of the region to physical pixels. Slice,
/// tile and mask seams inside the region keep their place, so the picture is
/// not distorted. "Anything > 0 implies snapToPixelGrid" (a Blizzard developer
/// on warcraft.wiki.gg, `TextureBase:SetTexelSnappingBias`).
pub(crate) fn snap_region_to_pixel_grid(
    batch: &mut QuadBatch,
    start: usize,
    region: Rectangle,
    f: &Frame,
) {
    let snaps = f.snap_to_pixel_grid || f.texel_snapping_bias > 0.0;
    if !snaps {
        return;
    }
    if f.rotation != 0.0 || f.vertex_offsets.is_some() {
        snap_lone_corners(&mut batch.vertices[start..]);
        return;
    }
    snap_edges_to_pixel_grid(&mut batch.vertices[start..], region);
}

/// MEASURED on 12.2.0.71601 (tests/render/reference): the corners of a turned texture and of a
/// line are rounded to whole pixels, one by one. Pieces of a clipped, masked or repeated one keep
/// their place here.
pub(crate) fn snap_lone_corners(vertices: &mut [wow_ui_sim::render::QuadVertex]) {
    if vertices.len() == 4 {
        for vertex in vertices {
            vertex.flags |= FLAG_SNAP_X | FLAG_SNAP_Y;
        }
    }
}

/// Have the shader round the vertices that lie on an edge of `region` to physical pixels.
pub(super) fn snap_edges_to_pixel_grid(
    vertices: &mut [wow_ui_sim::render::QuadVertex],
    region: Rectangle,
) {
    const TOLERANCE: f32 = 0.001;
    let on_edge = |value: f32, start: f32, length: f32| {
        (value - start).abs() < TOLERANCE || (value - start - length).abs() < TOLERANCE
    };
    for vertex in vertices {
        let [x, y] = vertex.position;
        if on_edge(x, region.x, region.width) {
            vertex.flags |= FLAG_SNAP_X;
        }
        if on_edge(y, region.y, region.height) {
            vertex.flags |= FLAG_SNAP_Y;
        }
    }
}

/// The region of a texture that snaps to the pixel grid, with its edges rounded
/// as the shader rounds them. `scale` is physical pixels per canvas unit.
pub(super) fn region_on_pixels(region: Rectangle, f: &Frame, scale: f32) -> Rectangle {
    let snaps = f.snap_to_pixel_grid || f.texel_snapping_bias > 0.0;
    if !snaps || f.rotation != 0.0 || f.vertex_offsets.is_some() {
        return region;
    }
    let edge = |value: f32| (value * scale + 0.5 + 1.0 / 1024.0).floor() / scale;
    let (left, top) = (edge(region.x), edge(region.y));
    Rectangle::new(
        Point::new(left, top),
        Size::new(
            edge(region.x + region.width) - left,
            edge(region.y + region.height) - top,
        ),
    )
}

/// Move vertices with their region from one place and size to another.
pub(super) fn stretch_region(
    vertices: &mut [wow_ui_sim::render::QuadVertex],
    from: Rectangle,
    to: Rectangle,
) {
    if from == to || from.width <= 0.0 || from.height <= 0.0 {
        return;
    }
    let (across, down) = (to.width / from.width, to.height / from.height);
    for vertex in vertices {
        let [x, y] = vertex.position;
        vertex.position = [to.x + (x - from.x) * across, to.y + (y - from.y) * down];
    }
}

/// Whether a texture can draw triangles that are not axis-aligned rects:
/// after rotation, vertex offsets, the split at wrapped UVs or as a sector.
pub(crate) fn texture_is_deformed(frame: &Frame) -> bool {
    let radial = frame.radial_progress.is_some() || frame.anim_radial_percent.is_some();
    let wrapped = || {
        let [across, down] = frame.anim_tex_coord_shift;
        let uvs = region_uv_quad(frame).map(|[u, v]| [u + across, v + down]);
        uvs.into_iter().flatten().any(uv_outside_unit) && !repeats_atlas_entry(frame)
    };
    frame.widget_type == WidgetType::Texture
        && (radial || frame.rotation != 0.0 || frame.vertex_offsets.is_some() || wrapped())
}

/// UV repeats on an atlas entry are laid out as tiles of that entry. On a file
/// the UVs themselves say where each repeat starts.
fn repeats_atlas_entry(frame: &Frame) -> bool {
    frame.atlas_tex_coords.is_some() && has_uv_repeat(frame)
}

/// Wrap mode of each axis. Tiling an axis repeats the texture on it.
fn effective_wrap_modes(frame: &Frame) -> [WrapMode; 2] {
    let tiles = [frame.horiz_tile, frame.vert_tile];
    std::array::from_fn(|axis| {
        if tiles[axis] {
            WrapMode::Repeat
        } else {
            frame.wrap_modes[axis]
        }
    })
}

/// Turn the drawn vertices about the normalized pivot. The native formula is
/// y-up with a positive angle counter-clockwise; screen y points down.
fn rotate_texture(
    vertices: &mut [wow_ui_sim::render::QuadVertex],
    bounds: Rectangle,
    frame: &Frame,
) {
    let (sin, cos) = frame.rotation.sin_cos();
    let (point_x, point_y) = frame.rotation_point;
    let center_x = bounds.x + point_x * bounds.width;
    let center_y = bounds.y + (1.0 - point_y) * bounds.height;
    for vertex in vertices {
        let dx = vertex.position[0] - center_x;
        let dy = vertex.position[1] - center_y;
        vertex.position = [
            center_x + dx * cos + dy * sin,
            center_y - dx * sin + dy * cos,
        ];
    }
}

pub(crate) fn texture_render_alpha(frame: &Frame, registry: &WidgetRegistry, alpha: f32) -> f32 {
    if frame.gradient.is_none() {
        return alpha;
    }
    if frame.ignore_parent_alpha {
        return 1.0;
    }
    frame
        .parent_id
        .and_then(|id| registry.get(id))
        .map_or(1.0, |parent| parent.effective_alpha)
}

fn deform_texture(
    vertices: &mut [wow_ui_sim::render::QuadVertex],
    bounds: Rectangle,
    offsets: [(f32, f32); 4],
    scale: f32,
) {
    if bounds.width <= 0.0 || bounds.height <= 0.0 {
        return;
    }
    for vertex in vertices {
        let u = (vertex.position[0] - bounds.x) / bounds.width;
        let v = (vertex.position[1] - bounds.y) / bounds.height;
        let weights = [(1.0 - u) * (1.0 - v), (1.0 - u) * v, u * (1.0 - v), u * v];
        for ((x, y), weight) in offsets.into_iter().zip(weights) {
            vertex.position[0] += x * weight * scale;
            vertex.position[1] -= y * weight * scale;
        }
    }
}

fn emit_texture_geometry(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    f: &wow_ui_sim::widget::Frame,
    bar_fill: Option<&StatusBarFill>,
    alpha: f32,
) {
    if let Some(ref ns) = f.nine_slice_atlas {
        super::super::nine_slice::emit_nine_slice_atlas(batch, bounds, ns, alpha);
        return;
    }

    let tint = resolve_tint(f, bar_fill, alpha);

    if let Some(color) = f.color_texture {
        emit_color_texture(batch, bounds, f, tint, alpha, color);
        return;
    }

    let Some(tex_path) = resolve_texture_path(f) else {
        emit_bar_fill_fallback(batch, bar_fill, bounds, alpha);
        return;
    };
    let vertex_start = batch.vertices.len();
    let linear_fill = bar_fill.filter(|fill| !fill.radial);
    emit_textured_quad(
        batch,
        bounds,
        f,
        linear_fill,
        tex_path.as_ref(),
        tint,
        alpha,
    );
    shift_and_wrap_uvs(batch, vertex_start, f);
    apply_texture_effects(batch, vertex_start, bounds, f, alpha);
}

/// Shift the texture coordinates as animations want, and repeat the picture where they leave it.
/// INFERRED: the shift is a share of the picture, which is the atlas entry if there is one.
pub(crate) fn shift_and_wrap_uvs(batch: &mut QuadBatch, start: usize, f: &Frame) {
    let [across, down] = f.anim_tex_coord_shift;
    for vertex in &mut batch.vertices[start..] {
        vertex.tex_coords[0] += across;
        vertex.tex_coords[1] += down;
    }
    wrap_texture_uvs(batch, start, effective_wrap_modes(f));
}

fn apply_texture_effects(
    batch: &mut QuadBatch,
    vertex_start: usize,
    bounds: Rectangle,
    f: &wow_ui_sim::widget::Frame,
    alpha: f32,
) {
    if f.desaturation > 0.0 {
        let flag = desaturation_flag(f.desaturation);
        for vertex in &mut batch.vertices[vertex_start..] {
            vertex.flags |= flag;
        }
    }
    if let Some(gradient) = &f.gradient {
        let gradient = scale_gradient_alpha(*gradient, alpha);
        apply_image_gradient(batch, vertex_start, bounds, &gradient);
    }
}

fn emit_color_texture(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    f: &wow_ui_sim::widget::Frame,
    tint: [f32; 4],
    alpha: f32,
    color: wow_ui_sim::widget::Color,
) {
    if let Some(ref grad) = f.gradient {
        let gradient = scale_gradient_alpha(*grad, alpha);
        push_gradient_quad(batch, bounds, color, &gradient, tint);
    } else {
        batch.push_solid(
            bounds,
            [
                color.r * tint[0],
                color.g * tint[1],
                color.b * tint[2],
                color.a * alpha,
            ],
        );
    }
}

fn resolve_texture_path(f: &wow_ui_sim::widget::Frame) -> Option<Cow<'_, str>> {
    if let Some(path) = f.texture.as_deref() {
        return Some(Cow::Borrowed(path));
    }

    let file_data_id = u32::try_from(f.texture_file_data_id?).ok()?;
    let Some(path) = wow_ui_sim::manifest_interface_data::get_texture_path(file_data_id) else {
        return wow_ui_sim::texture::file_data_id_texture_path(file_data_id).map(Cow::Owned);
    };
    Some(Cow::Owned(format!(
        "Interface\\{}",
        path.replace('/', "\\")
    )))
}

/// Compute the vertex color tint from vertex_color and bar fill override.
fn resolve_tint(
    f: &wow_ui_sim::widget::Frame,
    bar_fill: Option<&StatusBarFill>,
    alpha: f32,
) -> [f32; 4] {
    if let Some(fill) = bar_fill
        && let Some(c) = &fill.color
    {
        return [c.r, c.g, c.b, c.a * alpha];
    }
    let vc = f.vertex_color.map(|color| color.tint());
    [
        vc.map_or(1.0, |c| c.r),
        vc.map_or(1.0, |c| c.g),
        vc.map_or(1.0, |c| c.b),
        vc.map_or(1.0, |c| c.a) * alpha,
    ]
}

/// Emit a solid color quad when no texture path exists but a bar fill has a color.
fn emit_bar_fill_fallback(
    batch: &mut QuadBatch,
    bar_fill: Option<&StatusBarFill>,
    bounds: Rectangle,
    alpha: f32,
) {
    if let Some(fill) = bar_fill
        && let Some(c) = &fill.color
    {
        batch.push_solid(bounds, [c.r, c.g, c.b, c.a * alpha]);
    }
}

/// Emit a gradient quad with per-vertex colors (VERTICAL or HORIZONTAL).
fn push_gradient_quad(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    base: wow_ui_sim::widget::Color,
    grad: &wow_ui_sim::widget::Gradient,
    tint: [f32; 4],
) {
    let min = tinted_gradient_color(base, grad.min_color, tint);
    let max = tinted_gradient_color(base, grad.max_color, tint);
    let (top_color, bottom_color) = if grad.vertical {
        (max, min)
    } else {
        (min, min)
    };
    let colors = if grad.vertical {
        [top_color, top_color, bottom_color, bottom_color]
    } else {
        let right = max;
        let left = min;
        [left, right, right, left]
    };
    batch.push_gradient(bounds, colors);
}

fn scale_gradient_alpha(mut gradient: Gradient, parent_alpha: f32) -> Gradient {
    let parent = u16::from(texture_alpha_byte(parent_alpha));
    for endpoint in [&mut gradient.min_color, &mut gradient.max_color] {
        let byte = u16::from(texture_alpha_byte(endpoint.a));
        endpoint.a = texture_alpha_from_byte((byte * parent / 255) as u8);
    }
    gradient
}

fn tinted_gradient_color(base: Color, stop: Color, tint: [f32; 4]) -> [f32; 4] {
    [
        base.r * stop.r * tint[0],
        base.g * stop.g * tint[1],
        base.b * stop.b * tint[2],
        stop.a,
    ]
}

/// Multiply an image texture's tint by a gradient over the original region bounds.
fn apply_image_gradient(
    batch: &mut QuadBatch,
    vertex_start: usize,
    bounds: Rectangle,
    gradient: &wow_ui_sim::widget::Gradient,
) {
    if bounds.width <= 0.0 || bounds.height <= 0.0 {
        return;
    }
    let (start, end) = if gradient.vertical {
        (gradient.max_color, gradient.min_color)
    } else {
        (gradient.min_color, gradient.max_color)
    };
    let start = [start.r, start.g, start.b, start.a];
    let end = [end.r, end.g, end.b, end.a];
    for vertex in &mut batch.vertices[vertex_start..] {
        let horizontal = ((vertex.position[0] - bounds.x) / bounds.width).clamp(0.0, 1.0);
        let vertical = ((vertex.position[1] - bounds.y) / bounds.height).clamp(0.0, 1.0);
        let fraction = if gradient.vertical {
            vertical
        } else {
            horizontal
        };
        for channel in 0..3 {
            vertex.color[channel] *= start[channel] + (end[channel] - start[channel]) * fraction;
        }
        vertex.color[3] = start[3] + (end[3] - start[3]) * fraction;
    }
}

/// Emit a textured quad with atlas cropping, three-slice and tiling.
fn emit_textured_quad(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    f: &wow_ui_sim::widget::Frame,
    bar_fill: Option<&StatusBarFill>,
    tex_path: &str,
    tint: [f32; 4],
    alpha: f32,
) {
    if emit_explicit_texture_slice(batch, bounds, f, bar_fill, tex_path, tint) {
        return;
    }
    if let Some(fill) = bar_fill
        && let Some(uv4) = rotated_quad_uvs(f)
    {
        let cropped_uv4 = clip_bar_quad_uvs(uv4, fill);
        let atlas_uv4 = map_quad_into_atlas(cropped_uv4, f.atlas_tex_coords);
        let (effective_path, effective_uv4) =
            remap_atlas_crop_uv4(tex_path, atlas_uv4, f.atlas_tex_coords);
        batch.push_textured_path_uv4(bounds, effective_uv4, &effective_path, tint, f.blend_mode);
        return;
    }

    if bar_fill.is_none()
        && let Some(uv4) = single_quad_uvs(f)
    {
        let (effective_path, effective_uv4) =
            remap_atlas_crop_uv4(tex_path, uv4, f.atlas_tex_coords);
        batch.push_textured_path_uv4(bounds, effective_uv4, &effective_path, tint, f.blend_mode);
        return;
    }

    let fill_uvs = bar_fill.map_or(f.tex_coords, |fill| Some(bar_fill_uvs(f.tex_coords, fill)));
    let (effective_path, effective_uvs) = remap_atlas_crop(tex_path, fill_uvs, f.atlas_tex_coords);
    emit_texture_fill(
        batch,
        bounds,
        effective_uvs,
        &effective_path,
        f,
        tint,
        alpha,
    );
}

fn emit_explicit_texture_slice(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    frame: &wow_ui_sim::widget::Frame,
    bar_fill: Option<&StatusBarFill>,
    tex_path: &str,
    tint: [f32; 4],
) -> bool {
    if bar_fill.is_some() {
        return false;
    }
    let supported = |slice: &TextureSlice| {
        slice_margins_supported(slice.margins)
            && slice_source_has_center(slice.margins, slice.source_size)
    };
    let Some(slice) = texture_slice(frame).filter(supported) else {
        return false;
    };
    let (path, _) = remap_atlas_crop(tex_path, None, frame.atlas_tex_coords);
    emit_mapped_texture_slice(batch, bounds, frame, slice, &path, tint)
}

/// MEASURED on 12.2.0.71601 (tests/render/reference): the slice grid covers the
/// part of the texture that SetTexCoord selects, with the margins in its texels.
fn emit_mapped_texture_slice(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    frame: &wow_ui_sim::widget::Frame,
    slice: TextureSlice,
    path: &str,
    tint: [f32; 4],
) -> bool {
    let TextureSlice {
        margins,
        mode,
        source_size,
    } = slice;
    let quad = region_uv_quad(frame);
    let crop = upright_crop(quad);
    let [tl, tr, _, bl] = quad;
    let span = |from: [f32; 2], to: [f32; 2]| {
        ((to[0] - from[0]) * source_size.0).hypot((to[1] - from[1]) * source_size.1)
    };
    let source_size = (span(tl, tr), span(tl, bl));
    if !slice_source_has_center(margins, source_size) {
        return false;
    }
    let texture = TexturedSlice {
        path,
        uvs: crop.unwrap_or(FULL_UVS),
        tint,
        blend: frame.blend_mode,
    };
    let start = batch.vertices.len();
    let texel = drawn_texel_size(frame, bounds.size(), margins, source_size);
    let emitted = emit_in_texels(batch, bounds, texel, |batch, bounds| {
        emit_explicit_texture_slice_mode(batch, mode, bounds, texture, margins, source_size)
    });
    if crop.is_none() {
        map_uvs_through_quad(&mut batch.vertices[start..], quad);
    }
    emitted.unwrap_or(true)
}

const FULL_UVS: TextureUvs = (0.0, 1.0, 0.0, 1.0);

struct TextureSlice {
    /// Left, right, top, bottom.
    margins: (f32, f32, f32, f32),
    mode: i32,
    source_size: (f32, f32),
}

/// Slice state of a texture. Atlas slice metadata without an eight-corner
/// SetTexCoord keeps its own path in `emit_texture_fill`.
fn texture_slice(frame: &wow_ui_sim::widget::Frame) -> Option<TextureSlice> {
    let margins = frame.texture_slice_margins;
    let explicit = margins != (0.0, 0.0, 0.0, 0.0);
    if !explicit && frame.tex_coords_quad.is_none() {
        return None;
    }
    let (margins, mode) = if explicit {
        (margins, frame.texture_slice_mode)
    } else {
        atlas_slice_margins(frame.atlas.as_deref()?)?
    };
    Some(TextureSlice {
        margins,
        mode,
        source_size: slice_source_size(frame)?,
    })
}

/// Size in texels that the slice grid covers: the atlas entry or the whole texture.
pub(in crate::iced_app) fn slice_source_size(
    frame: &wow_ui_sim::widget::Frame,
) -> Option<(f32, f32)> {
    match frame.atlas.as_deref() {
        Some(name) => {
            let lookup = wow_ui_sim::atlas::get_render_atlas_info(name)?;
            // A texel count: an atlas size with a fraction is cut.
            Some((lookup.width().trunc(), lookup.height().trunc()))
        }
        None => frame
            .texture_source_dimensions
            .map(|(width, height)| (width as f32, height as f32)),
    }
}

fn atlas_slice_margins(atlas_name: &str) -> Option<((f32, f32, f32, f32), i32)> {
    let slice = get_atlas_slice_info(atlas_name)?;
    let margins = (
        slice.left as f32,
        slice.right as f32,
        slice.top as f32,
        slice.bottom as f32,
    );
    let mode = match slice.mode {
        AtlasSliceMode::Stretch => TEXTURE_SLICE_MODE_STRETCHED,
        AtlasSliceMode::Tile => TEXTURE_SLICE_MODE_TILED,
    };
    Some((margins, mode))
}

/// Corner UVs (TL, TR, BR, BL) relative to the texture or its atlas entry.
fn region_uv_quad(frame: &wow_ui_sim::widget::Frame) -> [[f32; 2]; 4] {
    if let Some(raw) = frame.tex_coords_quad {
        return [
            [raw[0], raw[1]],
            [raw[4], raw[5]],
            [raw[6], raw[7]],
            [raw[2], raw[3]],
        ];
    }
    let (region_left, region_right, region_top, region_bottom) =
        frame.atlas_tex_coords.unwrap_or(FULL_UVS);
    let (width, height) = (region_right - region_left, region_bottom - region_top);
    let (left, right, top, bottom) = match frame.tex_coords {
        Some((left, right, top, bottom)) if width > 0.0 && height > 0.0 => (
            (left - region_left) / width,
            (right - region_left) / width,
            (top - region_top) / height,
            (bottom - region_top) / height,
        ),
        _ => FULL_UVS,
    };
    [[left, top], [right, top], [right, bottom], [left, bottom]]
}

/// The quad as a crop rect when it is upright, not mirrored and inside the texture.
fn upright_crop([tl, tr, br, bl]: [[f32; 2]; 4]) -> Option<TextureUvs> {
    let upright = tl[0] == bl[0] && tr[0] == br[0] && tl[1] == tr[1] && bl[1] == br[1];
    let inside = tl[0] >= 0.0 && tl[1] >= 0.0 && br[0] <= 1.0 && br[1] <= 1.0;
    (upright && inside && br[0] > tl[0] && br[1] > tl[1]).then_some((tl[0], br[0], tl[1], br[1]))
}

/// Treat each vertex UV as a position in the unit square and move it into `quad`.
fn map_uvs_through_quad(
    vertices: &mut [wow_ui_sim::render::QuadVertex],
    [tl, tr, br, bl]: [[f32; 2]; 4],
) {
    for vertex in vertices {
        let [u, v] = vertex.tex_coords;
        let weights = [(1.0 - u) * (1.0 - v), u * (1.0 - v), u * v, (1.0 - u) * v];
        vertex.tex_coords = std::array::from_fn(|axis| {
            [tl, tr, br, bl]
                .iter()
                .zip(weights)
                .map(|(corner, weight)| corner[axis] * weight)
                .sum()
        });
    }
}

fn slice_margins_supported((left, right, top, bottom): (f32, f32, f32, f32)) -> bool {
    [left, right, top, bottom]
        .into_iter()
        .all(|margin| margin.is_finite() && margin >= 0.0)
}

fn slice_source_has_center(
    (left_px, right_px, top_px, bottom_px): (f32, f32, f32, f32),
    (width, height): (f32, f32),
) -> bool {
    width > left_px + right_px && height > top_px + bottom_px
}

/// Screen size of one texel of a sliced texture. A margin texel is one unit of
/// the region's scale. `Enum.UITextureSliceShrinkMode` says what happens when
/// the region is too small for that: Scale (0) shrinks the whole texture as
/// soon as the region is smaller than it, Slice (1) shrinks only once the
/// corners no longer fit.
pub(in crate::iced_app) fn slice_texel_size(
    frame: &Frame,
    region: Size,
    (left, right, top, bottom): (f32, f32, f32, f32),
    (width, height): (f32, f32),
) -> f32 {
    const SHRINK_MODE_SLICE: i32 = 1;
    let texel = frame.effective_scale;
    let (needed_width, needed_height) = if frame.texture_slice_shrink_mode == SHRINK_MODE_SLICE {
        (left + right, top + bottom)
    } else {
        (width, height)
    };
    let fit = |available: f32, needed: f32| {
        if needed > 0.0 {
            available / needed
        } else {
            f32::INFINITY
        }
    };
    texel
        .min(fit(region.width, needed_width))
        .min(fit(region.height, needed_height))
}

/// Screen size of a texel, across and down, on a region that was snapped to the
/// pixel grid.
///
/// MEASURED on 12.2.0.71601 (tests/render/reference): the size follows from the
/// region before it is snapped. Margins that no longer fit afterwards shrink on
/// that axis only.
fn drawn_texel_size(
    frame: &Frame,
    snapped: Size,
    margins: (f32, f32, f32, f32),
    source_size: (f32, f32),
) -> [f32; 2] {
    // The fill of a status bar is smaller than its texture's layout.
    let own = |snapped: f32, layout: f32| {
        if (snapped - layout).abs() < 1.0 {
            layout
        } else {
            snapped
        }
    };
    let region = frame.layout_rect.map_or(snapped, |rect| {
        Size::new(
            own(snapped.width, rect.width * UI_SCALE),
            own(snapped.height, rect.height * UI_SCALE),
        )
    });
    let texel = slice_texel_size(frame, region, margins, source_size);
    let (left, right, top, bottom) = margins;
    [
        (snapped.width, left + right),
        (snapped.height, top + bottom),
    ]
    .map(|(length, margins)| {
        if margins > 0.0 {
            texel.min(length / margins)
        } else {
            texel
        }
    })
}

/// Lay a slice grid out in texels of its source, then scale it onto `bounds`.
fn emit_in_texels<R>(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    [across, down]: [f32; 2],
    emit: impl FnOnce(&mut QuadBatch, Rectangle) -> R,
) -> Option<R> {
    if ![across, down]
        .iter()
        .all(|texel| *texel > 0.0 && texel.is_finite())
    {
        return None;
    }
    let start = batch.vertices.len();
    let size = Size::new(bounds.width / across, bounds.height / down);
    let result = emit(batch, Rectangle::with_size(size));
    for vertex in &mut batch.vertices[start..] {
        let [x, y] = vertex.position;
        vertex.position = [bounds.x + x * across, bounds.y + y * down];
    }
    Some(result)
}

fn emit_explicit_texture_slice_mode(
    batch: &mut QuadBatch,
    mode: i32,
    bounds: Rectangle,
    texture: TexturedSlice<'_>,
    (left_px, right_px, top_px, bottom_px): (f32, f32, f32, f32),
    (width, height): (f32, f32),
) -> bool {
    match mode {
        TEXTURE_SLICE_MODE_STRETCHED => {
            emit_stretch_slice_atlas(
                batch,
                StretchSliceRender {
                    bounds,
                    texture,
                    left_px,
                    top_px,
                    right_px,
                    bottom_px,
                    atlas_width_px: width,
                    atlas_height_px: height,
                },
            );
            true
        }
        TEXTURE_SLICE_MODE_TILED => {
            emit_tile_slice_atlas(
                batch,
                TileSliceRender {
                    bounds,
                    texture,
                    left_px,
                    top_px,
                    right_px,
                    bottom_px,
                    atlas_width_px: width,
                    atlas_height_px: height,
                },
            );
            true
        }
        _ => false,
    }
}

/// Explicit 8-arg SetTexCoord values describe one quad (TL, TR, BR, BL),
/// including axis-aligned crops and mirrors. Texture wrap flags do not add
/// repeats to a crop inside [0, 1]; BackdropTemplate corners rely on this
/// when their rendered size differs from their stored size due to UI scale.
/// UVs past 1 stay as given: `wrap_texture_uvs` splits the quad where they wrap.
fn explicit_quad_uvs(f: &wow_ui_sim::widget::Frame) -> Option<[[f32; 2]; 4]> {
    let raw = f.tex_coords_quad?;
    if repeats_atlas_entry(f) {
        return None;
    }
    let tl = [raw[0], raw[1]];
    let bl = [raw[2], raw[3]];
    let tr = [raw[4], raw[5]];
    let br = [raw[6], raw[7]];
    Some([tl, tr, br, bl])
}

/// Corner UVs for the single-quad path without a status-bar fill. On a
/// plain file texture every explicit quad qualifies. On an atlas slot only
/// a rotated quad does: an axis-aligned one keeps the rect path, which
/// already maps `tex_coords` into the slot and honours slice modes.
fn single_quad_uvs(f: &wow_ui_sim::widget::Frame) -> Option<[[f32; 2]; 4]> {
    if f.atlas_tex_coords.is_none() {
        explicit_quad_uvs(f)
    } else {
        rotated_quad_uvs(f)
    }
}

/// Returns the 4 corner UVs (TL, TR, BR, BL) when the frame has an 8-arg
/// SetTexCoord that can't be represented as an axis-aligned rect.
fn rotated_quad_uvs(f: &wow_ui_sim::widget::Frame) -> Option<[[f32; 2]; 4]> {
    let [tl, tr, br, bl] = explicit_quad_uvs(f)?;
    let axis_aligned = (tl[0] - bl[0]).abs() < f32::EPSILON
        && (tr[0] - br[0]).abs() < f32::EPSILON
        && (tl[1] - tr[1]).abs() < f32::EPSILON
        && (bl[1] - br[1]).abs() < f32::EPSILON;
    if axis_aligned {
        return None;
    }
    Some([tl, tr, br, bl])
}

fn clip_bar_quad_uvs(uv4: [[f32; 2]; 4], fill: &StatusBarFill) -> [[f32; 2]; 4] {
    let interpolate = |a: [f32; 2], b: [f32; 2], fraction: f32| {
        [
            a[0] + (b[0] - a[0]) * fraction,
            a[1] + (b[1] - a[1]) * fraction,
        ]
    };
    if fill.vertical {
        let top = 1.0 - fill.fraction;
        [
            interpolate(uv4[0], uv4[3], top),
            interpolate(uv4[1], uv4[2], top),
            uv4[2],
            uv4[3],
        ]
    } else {
        [
            uv4[0],
            interpolate(uv4[0], uv4[1], fill.fraction),
            interpolate(uv4[3], uv4[2], fill.fraction),
            uv4[3],
        ]
    }
}

fn map_quad_into_atlas(uv4: [[f32; 2]; 4], atlas: Option<(f32, f32, f32, f32)>) -> [[f32; 2]; 4] {
    let Some((left, right, top, bottom)) = atlas else {
        return uv4;
    };
    uv4.map(|[u, v]| [left + u * (right - left), top + v * (bottom - top)])
}

/// Apply atlas-slot cropping to 4-corner UVs. Returns the rewritten path
/// (with `@crop:` key when the texture is a sub-region) and corner UVs in
/// [0,1] of the slot's local space.
pub(crate) fn remap_atlas_crop_uv4(
    tex_path: &str,
    uv4: [[f32; 2]; 4],
    atlas_tex_coords: Option<TextureUvs>,
) -> (String, [[f32; 2]; 4]) {
    let Some((cl, cr, ct, cb)) = atlas_tex_coords else {
        return (tex_path.to_string(), uv4);
    };
    let is_full = (cl - 0.0).abs() < 0.001
        && (cr - 1.0).abs() < 0.001
        && (ct - 0.0).abs() < 0.001
        && (cb - 1.0).abs() < 0.001;
    if is_full {
        return (tex_path.to_string(), uv4);
    }
    let crop_key = format!("{tex_path}@crop:{cl:.6},{cr:.6},{ct:.6},{cb:.6}");
    let cw = cr - cl;
    let ch = cb - ct;
    if cw <= 0.0 || ch <= 0.0 {
        return (crop_key, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    }
    let remapped = uv4.map(|[u, v]| [(u - cl) / cw, (v - ct) / ch]);
    (crop_key, remapped)
}

fn emit_texture_fill(
    batch: &mut QuadBatch,
    fill_bounds: Rectangle,
    effective_uvs: Option<TextureUvs>,
    effective_path: &str,
    f: &wow_ui_sim::widget::Frame,
    tint: [f32; 4],
    alpha: f32,
) {
    let uvs = effective_uvs.unwrap_or(FULL_UVS);
    let texture = TexturedSlice {
        path: effective_path,
        uvs,
        tint,
        blend: f.blend_mode,
    };

    if emit_specialized_textured_fill(batch, fill_bounds, f, texture) {
        return;
    }

    emit_basic_textured_fill(batch, fill_bounds, texture, f, alpha);
}

fn emit_specialized_textured_fill(
    batch: &mut QuadBatch,
    fill_bounds: Rectangle,
    f: &wow_ui_sim::widget::Frame,
    texture: TexturedSlice<'_>,
) -> bool {
    let Some(texel) = specialized_texel_size(f, fill_bounds.size()) else {
        return false;
    };
    emit_in_texels(batch, fill_bounds, texel, |batch, bounds| {
        if let Some(render) = stretch_slice_render(f, bounds, texture) {
            emit_stretch_slice_atlas(batch, render);
        } else if let Some(render) = tile_slice_render(f, bounds, texture) {
            emit_tile_slice_atlas(batch, render);
        } else if let Some(render) = three_slice_render(f, bounds, texture) {
            emit_three_slice_h_atlas(batch, render);
        } else {
            return false;
        }
        true
    })
    .unwrap_or(true)
}

/// Texel size for the slices that come with an atlas, or none without slices.
fn specialized_texel_size(f: &Frame, region: Size) -> Option<[f32; 2]> {
    if let Some((margins, _)) = f.atlas.as_deref().and_then(atlas_slice_margins) {
        let source_size = slice_source_size(f)?;
        return Some(drawn_texel_size(f, region, margins, source_size));
    }
    f.three_slice_h.map(|_| [f.effective_scale; 2])
}

fn stretch_slice_render<'a>(
    f: &wow_ui_sim::widget::Frame,
    bounds: Rectangle,
    texture: TexturedSlice<'a>,
) -> Option<StretchSliceRender<'a>> {
    let atlas_name = f.atlas.as_deref()?;
    let slice = get_atlas_slice_info(atlas_name)?;
    if slice.mode != AtlasSliceMode::Stretch {
        return None;
    }

    let atlas_info = wow_ui_sim::atlas::get_atlas_info(atlas_name)?;
    Some(StretchSliceRender {
        bounds,
        texture,
        left_px: slice.left as f32,
        top_px: slice.top as f32,
        right_px: slice.right as f32,
        bottom_px: slice.bottom as f32,
        // Texel counts: an atlas size with a fraction is cut.
        atlas_width_px: atlas_info.width().trunc(),
        atlas_height_px: atlas_info.height().trunc(),
    })
}

fn tile_slice_render<'a>(
    f: &wow_ui_sim::widget::Frame,
    bounds: Rectangle,
    texture: TexturedSlice<'a>,
) -> Option<TileSliceRender<'a>> {
    let atlas_name = f.atlas.as_deref()?;
    let slice = get_atlas_slice_info(atlas_name)?;
    if slice.mode != AtlasSliceMode::Tile {
        return None;
    }

    let atlas_info = wow_ui_sim::atlas::get_atlas_info(atlas_name)?;
    Some(TileSliceRender {
        bounds,
        texture,
        left_px: slice.left as f32,
        top_px: slice.top as f32,
        right_px: slice.right as f32,
        bottom_px: slice.bottom as f32,
        // Texel counts: an atlas size with a fraction is cut.
        atlas_width_px: atlas_info.width().trunc(),
        atlas_height_px: atlas_info.height().trunc(),
    })
}

fn three_slice_render<'a>(
    f: &wow_ui_sim::widget::Frame,
    bounds: Rectangle,
    texture: TexturedSlice<'a>,
) -> Option<ThreeSliceRender<'a>> {
    let (left_cap_px, right_cap_px, atlas_width_px) = f.three_slice_h?;
    if bounds.width <= left_cap_px + right_cap_px {
        return None;
    }

    Some(ThreeSliceRender {
        bounds,
        texture,
        left_cap_px,
        right_cap_px,
        atlas_width_px,
    })
}

fn emit_basic_textured_fill(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    texture: TexturedSlice<'_>,
    f: &wow_ui_sim::widget::Frame,
    alpha: f32,
) {
    let uvs = uv_rect(texture.uvs);
    if f.horiz_tile || f.vert_tile || has_uv_repeat(f) {
        emit_tiled_texture(batch, bounds, &uvs, texture.path, f, alpha);
        return;
    }

    batch.push_textured_path_uv(bounds, uvs, texture.path, texture.tint, texture.blend);
}

fn uv_rect((left, right, top, bottom): TextureUvs) -> Rectangle {
    Rectangle::new(Point::new(left, top), Size::new(right - left, bottom - top))
}

/// Remap atlas sub-region textures: encode crop coords in path, remap UVs to [0,1].
pub(super) fn remap_atlas_crop(
    tex_path: &str,
    fill_uvs: Option<TextureUvs>,
    atlas_tex_coords: Option<TextureUvs>,
) -> (String, Option<TextureUvs>) {
    let Some((cl, cr, ct, cb)) = atlas_tex_coords else {
        return (tex_path.to_string(), fill_uvs);
    };
    let is_full = (cl - 0.0).abs() < 0.001
        && (cr - 1.0).abs() < 0.001
        && (ct - 0.0).abs() < 0.001
        && (cb - 1.0).abs() < 0.001;
    if is_full {
        return (tex_path.to_string(), fill_uvs);
    }

    let crop_key = format!("{tex_path}@crop:{cl:.6},{cr:.6},{ct:.6},{cb:.6}");
    let remapped_uvs = fill_uvs.map(|(fl, fr, ft, fb)| {
        let cw = cr - cl;
        let ch = cb - ct;
        if cw <= 0.0 || ch <= 0.0 {
            return (0.0, 1.0, 0.0, 1.0);
        }
        (
            (fl - cl) / cw,
            (fr - cl) / cw,
            (ft - ct) / ch,
            (fb - ct) / ch,
        )
    });

    (crop_key, remapped_uvs)
}

/// The texture coordinates of the part of a file that the fill of a bar shows.
fn bar_fill_uvs(tex_coords: Option<TextureUvs>, fill: &StatusBarFill) -> TextureUvs {
    let (left, right, top, bottom) = tex_coords.unwrap_or((0.0, 1.0, 0.0, 1.0));
    if fill.vertical {
        (left, right, bottom - (bottom - top) * fill.fraction, bottom)
    } else {
        (left, left + (right - left) * fill.fraction, top, bottom)
    }
}

/// The part of the placeholder picture around its player arrow, without the ring it also shows.
const MINIMAP_PLACEHOLDER_UV: Rectangle = Rectangle {
    x: 34.0 / 256.0,
    y: 44.0 / 256.0,
    width: 208.0 / 256.0,
    height: 208.0 / 256.0,
};

/// Build quads for a Minimap widget - map texture clipped by the active minimap mask.
/// Without a mask of its own the map is a circle that touches the edges of the widget
/// (seen in 12.2.0.71601).
pub(crate) fn build_minimap_quads(
    batch: &mut QuadBatch,
    bounds: Rectangle,
    f: &wow_ui_sim::widget::Frame,
    alpha: f32,
) {
    let vert_before = batch.vertices.len();
    batch.push_textured_path_uv(
        bounds,
        MINIMAP_PLACEHOLDER_UV,
        r"Interface\AddOns\SimCommands\textures\minimap-placeholder",
        [1.0, 1.0, 1.0, alpha],
        BlendMode::Alpha,
    );
    let own_mask = f.minimap_mask_texture.as_deref();
    let Some(mask_texture) = own_mask.filter(|mask| !is_round_minimap_mask(mask)) else {
        let uv = MINIMAP_PLACEHOLDER_UV;
        for vertex in &mut batch.vertices[vert_before..] {
            vertex.flags |= wow_ui_sim::render::shader::FLAG_CIRCLE_CLIP;
            // The circle is that of the widget, not of the picture.
            vertex.local_uv = [
                (vertex.local_uv[0] - uv.x) / uv.width,
                (vertex.local_uv[1] - uv.y) / uv.height,
            ];
        }
        return;
    };
    let mask_path = minimap_mask_asset(mask_texture);
    crate::iced_app::masking::apply_mask_path(batch, vert_before, bounds, &mask_path);
    // HUD minimap masks can carry grayscale coverage in RGB.
    if is_luminance_minimap_mask(mask_texture) {
        for vertex in &mut batch.vertices[vert_before..] {
            vertex.flags |= wow_ui_sim::render::shader::FLAG_MASK_LUMINANCE;
        }
    }
}

// Camelot Minimap.lua:11,16,33–43 passes an atlas member, not a file path.
fn minimap_mask_asset(mask: &str) -> String {
    let Some(atlas) = wow_ui_sim::atlas::get_render_atlas_info(mask) else {
        return mask.to_owned();
    };
    let info = atlas.info;
    let uv = (
        info.left_tex_coord,
        info.right_tex_coord,
        info.top_tex_coord,
        info.bottom_tex_coord,
    );
    remap_atlas_crop(info.file, Some(uv), Some(uv)).0
}

/// The file addons set to get the default shape back. It is outside `Interface`, where the
/// engine has no file data.
fn is_round_minimap_mask(mask: &str) -> bool {
    mask.replace('/', "\\")
        .eq_ignore_ascii_case(r"Textures\MinimapMask")
}

fn is_luminance_minimap_mask(mask: &str) -> bool {
    mask.replace('/', "\\")
        .eq_ignore_ascii_case(r"Interface\HUD\UIMinimapMask")
        || mask.eq_ignore_ascii_case("ui-hud-minimap-frame-generic-mask")
}

#[cfg(test)]
mod tests {
    use super::{
        BlendMode, FLAG_SNAP_X, FLAG_SNAP_Y, TexturedSlice, build_minimap_quads,
        build_texture_quads, emit_texture_fill, remap_atlas_crop, slice_texel_size,
        snap_region_to_pixel_grid, stretch_slice_render, texture_render_alpha, tile_slice_render,
    };
    use crate::iced_app::slice_render::{tile_slice_center_height, tile_slice_center_width};
    use iced::{Point, Rectangle, Size};
    use wow_ui_sim::atlas::get_render_atlas_info;
    use wow_ui_sim::render::QuadBatch;
    use wow_ui_sim::widget::{
        Color, Frame, Gradient, WidgetRegistry, WidgetType, texture_alpha_from_byte,
    };

    fn texture_frame_with_atlas(name: &str) -> Frame {
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        frame.atlas = Some(name.to_string());
        frame
    }

    fn render_texture_slice(name: &str) -> TexturedSlice<'static> {
        let lookup = get_render_atlas_info(name)
            .unwrap_or_else(|| panic!("missing render atlas info for {name}"));
        TexturedSlice {
            path: lookup.info.file,
            uvs: (
                lookup.info.left_tex_coord,
                lookup.info.right_tex_coord,
                lookup.info.top_tex_coord,
                lookup.info.bottom_tex_coord,
            ),
            tint: [1.0, 1.0, 1.0, 1.0],
            blend: BlendMode::Alpha,
        }
    }

    #[test]
    fn gradient_vertex_alpha_floors_the_parent_byte_product() {
        // clean-room 2026-12-20 item 23
        let mut registry = WidgetRegistry::new();
        let mut parent = Frame::new(WidgetType::Frame, None, None);
        parent.effective_alpha = 0.5;
        let parent_id = registry.register(parent);
        let mut texture = Frame::new(WidgetType::Texture, None, Some(parent_id));
        texture.gradient = Some(Gradient {
            vertical: false,
            min_color: Color::new(1.0, 1.0, 1.0, 0.2),
            max_color: Color::new(1.0, 1.0, 1.0, 0.8),
        });
        for (solid, ignored, expected) in [
            (true, false, [25, 102]),
            (false, false, [25, 102]),
            (true, true, [51, 204]),
            (false, true, [51, 204]),
        ] {
            texture.ignore_parent_alpha = ignored;
            texture.color_texture = solid.then_some(Color::new(1.0, 1.0, 1.0, 0.2));
            texture.texture = (!solid).then(|| "Interface/Buttons/WHITE8X8".to_owned());
            assert_gradient_vertex_alphas(&registry, &texture, expected);
        }
    }

    fn assert_gradient_vertex_alphas(
        registry: &WidgetRegistry,
        texture: &Frame,
        expected: [u8; 2],
    ) {
        let mut batch = QuadBatch::new();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(32.0, 32.0));
        let inherited = texture_render_alpha(texture, registry, 0.0);
        build_texture_quads(&mut batch, bounds, texture, None, inherited);
        assert_eq!(batch.vertices.len(), 4);
        for vertex in &batch.vertices {
            let edge = usize::from(vertex.position[0] > 0.0);
            let alpha = texture_alpha_from_byte(expected[edge]);
            assert!((vertex.color[3] - alpha).abs() < f32::EPSILON);
        }
    }

    #[test]
    fn texture_vertex_offsets_move_rendered_corners() {
        let env = wow_ui_sim::lua_api::WowLuaEnv::new().unwrap();
        env.exec(
            r#"
            t = UIParent:CreateTexture('OffsetRenderTexture')
            t:SetColorTexture(1, 0, 0, 1)
        "#,
        )
        .unwrap();
        for (script, expected) in [
            (
                "t:SetVertexOffset(1, 4, 6); t:SetVertexOffset(4, -8, -2)",
                [[14., 14.], [50., 20.], [42., 52.], [10., 50.]],
            ),
            (
                "t:ClearVertexOffsets(); t:SetVertexOffset(2, -3, 5)",
                [[10., 20.], [50., 20.], [50., 50.], [7., 45.]],
            ),
        ] {
            env.exec(script).unwrap();
            assert_eq!(offset_texture_corners(&env), expected);
        }
    }

    fn offset_texture_corners(env: &wow_ui_sim::lua_api::WowLuaEnv) -> Vec<[f32; 2]> {
        let state_handle = env.state();
        let state = state_handle.borrow();
        let id = state.widgets.get_id_by_name("OffsetRenderTexture").unwrap();
        let frame = state.widgets.get(id).unwrap();
        let mut batch = QuadBatch::new();
        let bounds = Rectangle::new(Point::new(10., 20.), Size::new(40., 30.));
        build_texture_quads(&mut batch, bounds, frame, None, 1.0);
        batch.vertices.iter().map(|v| v.position).collect()
    }

    #[test]
    fn clipped_vertex_offsets_preserve_deformed_edge() {
        let env = wow_ui_sim::lua_api::WowLuaEnv::new().unwrap();
        env.exec(
            r#"
            t = UIParent:CreateTexture('OffsetRenderTexture')
            t:SetColorTexture(1, 0, 0, 1)
            t:SetVertexOffset(3, 0, -10)
        "#,
        )
        .unwrap();
        for (left, edge_y) in [(20., 22.5), (30., 25.)] {
            let clip = Rectangle::new(Point::new(left, 0.), Size::new(60. - left, 100.));
            let batch = emit_clipped_offset_texture(&env, clip);
            let points: Vec<_> = batch
                .indices
                .iter()
                .map(|&i| batch.vertices[i as usize].position)
                .collect();
            assert!(points.iter().all(|p| p[0] >= left && p[0] <= 60.));
            assert!(points.contains(&[left, edge_y]));
            assert!(points.contains(&[50., 30.]));
        }
    }

    fn emit_clipped_offset_texture(
        env: &wow_ui_sim::lua_api::WowLuaEnv,
        clip: Rectangle,
    ) -> QuadBatch {
        let state_handle = env.state();
        let state = state_handle.borrow();
        let id = state.widgets.get_id_by_name("OffsetRenderTexture").unwrap();
        let mut batch = QuadBatch::new();
        super::super::emit_frame_quads(
            &mut batch,
            &mut None,
            super::super::FrameQuadEmit {
                id,
                widget: state.widgets.get(id).unwrap(),
                bounds: Rectangle::new(Point::new(10., 20.), Size::new(40., 30.)),
                clip_bounds: Some(clip),
                bar_fill: None,
                pressed_frame: None,
                hovered_frame: None,
                message_frames: None,
                tooltip_data: None,
                quest_blobs: None,
                registry: &state.widgets,
                elapsed_secs: 0.,
                eff_alpha: 1.,
            },
        );
        batch
    }

    #[test]
    fn unlisted_file_id_produces_a_texture_request() {
        let file_data_id = 999_999_999;
        assert!(wow_ui_sim::manifest_interface_data::get_texture_path(file_data_id).is_none());
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        frame.texture_file_data_id = Some(i64::from(file_data_id));
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(32.0, 32.0));
        let mut batch = QuadBatch::new();

        build_texture_quads(&mut batch, bounds, &frame, None, 1.0);

        if cfg!(feature = "casc") {
            assert_eq!(batch.texture_requests.len(), 1);
            assert_eq!(batch.texture_requests[0].path, r"FileDataID\999999999");
            assert_eq!(batch.vertices.len(), 4);
        } else {
            assert!(batch.texture_requests.is_empty());
            assert!(batch.vertices.is_empty());
        }
    }

    #[test]
    fn rotated_statusbar_fill_maps_visible_half_to_vertical_texture_region() {
        let mut batch = QuadBatch::new();
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        frame.texture = Some(r"Interface\Buttons\WHITE8X8".into());
        frame.tex_coords_quad = Some([0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
        let bounds = Rectangle::new(Point::new(10.0, 20.0), Size::new(50.0, 20.0));
        let fill = crate::iced_app::statusbar::StatusBarFill {
            fraction: 0.5,
            radial: false,
            vertical: false,
            color: None,
        };

        build_texture_quads(&mut batch, bounds, &frame, Some(&fill), 1.0);

        assert_eq!(batch.vertices.len(), 4);
        assert_eq!(batch.vertices[0].tex_coords, [0.0, 1.0]);
        assert_eq!(batch.vertices[1].tex_coords, [0.0, 0.5]);
        assert_eq!(batch.vertices[2].tex_coords, [1.0, 0.5]);
        assert_eq!(batch.vertices[3].tex_coords, [1.0, 1.0]);
    }

    #[test]
    fn rotated_statusbar_atlas_uses_cropped_texture_space() {
        let mut batch = QuadBatch::new();
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        frame.texture = Some(r"Interface\Buttons\WHITE8X8".into());
        frame.atlas_tex_coords = Some((0.2, 0.6, 0.3, 0.7));
        frame.tex_coords_quad = Some([0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
        let bounds = Rectangle::new(Point::new(10.0, 20.0), Size::new(50.0, 20.0));
        let fill = crate::iced_app::statusbar::StatusBarFill {
            fraction: 0.5,
            radial: false,
            vertical: false,
            color: None,
        };

        build_texture_quads(&mut batch, bounds, &frame, Some(&fill), 1.0);

        for (vertex, expected) in
            batch
                .vertices
                .iter()
                .zip([[0.0, 1.0], [0.0, 0.5], [1.0, 0.5], [1.0, 1.0]])
        {
            assert!((vertex.tex_coords[0] - expected[0]).abs() < 0.0001);
            assert!((vertex.tex_coords[1] - expected[1]).abs() < 0.0001);
        }
        assert!(batch.texture_requests[0].path.contains("@crop:"));
    }

    #[test]
    fn vertical_statusbar_fill_shows_the_bottom_of_custom_uvs() {
        let mut batch = QuadBatch::new();
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        frame.texture = Some(r"Interface\Buttons\WHITE8X8".into());
        frame.tex_coords = Some((0.2, 0.8, 0.1, 0.9));
        let fill = crate::iced_app::statusbar::StatusBarFill {
            fraction: 0.25,
            radial: false,
            vertical: true,
            color: None,
        };
        build_texture_quads(
            &mut batch,
            Rectangle::new(Point::new(10.0, 80.0), Size::new(30.0, 20.0)),
            &frame,
            Some(&fill),
            1.0,
        );
        assert_eq!(
            batch
                .vertices
                .iter()
                .map(|v| v.position)
                .collect::<Vec<_>>(),
            [[10.0, 80.0], [40.0, 80.0], [40.0, 100.0], [10.0, 100.0]]
        );
        assert_eq!(batch.vertices[0].tex_coords, [0.2, 0.7]);
        assert_eq!(batch.vertices[2].tex_coords, [0.8, 0.9]);
    }

    #[test]
    fn vertical_rotated_statusbar_shows_the_bottom_of_its_quad() {
        let mut batch = QuadBatch::new();
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        frame.texture = Some(r"Interface\Buttons\WHITE8X8".into());
        frame.atlas_tex_coords = Some((0.2, 0.6, 0.3, 0.7));
        frame.tex_coords_quad = Some([0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
        let fill = crate::iced_app::statusbar::StatusBarFill {
            fraction: 0.25,
            radial: false,
            vertical: true,
            color: None,
        };
        build_texture_quads(
            &mut batch,
            Rectangle::new(Point::new(10.0, 80.0), Size::new(30.0, 20.0)),
            &frame,
            Some(&fill),
            1.0,
        );
        assert_eq!(
            batch
                .vertices
                .iter()
                .map(|v| v.position)
                .collect::<Vec<_>>(),
            [[10.0, 80.0], [40.0, 80.0], [40.0, 100.0], [10.0, 100.0]]
        );
        for (vertex, expected) in
            batch
                .vertices
                .iter()
                .zip([[0.75, 1.0], [0.75, 0.0], [1.0, 0.0], [1.0, 1.0]])
        {
            assert!((vertex.tex_coords[0] - expected[0]).abs() < 0.0001);
            assert!((vertex.tex_coords[1] - expected[1]).abs() < 0.0001);
        }
        assert!(batch.texture_requests[0].path.contains("@crop:"));
    }

    #[test]
    fn explicit_uv_backdrop_corners_scale_without_repeating() {
        // Blizzard_SharedXML/Backdrop.lua supplies these UVs for the four
        // corners while SetTexture(edgeFile, true, true) enables wrapping.
        for (left, right) in [
            (0.5078125, 0.6171875),
            (0.6328125, 0.7421875),
            (0.7578125, 0.8671875),
            (0.8828125, 0.9921875),
        ] {
            for scale in [0.75, 1.0, 1.5] {
                let mut frame = Frame::new(WidgetType::Texture, None, None);
                frame.texture = Some(r"Interface\Tooltips\UI-Tooltip-Border".into());
                frame.width = 16.0;
                frame.height = 16.0;
                frame.horiz_tile = true;
                frame.vert_tile = true;
                frame.tex_coords = Some((left, right, 0.0625, 0.9375));
                frame.tex_coords_quad =
                    Some([left, 0.0625, left, 0.9375, right, 0.0625, right, 0.9375]);
                let mut batch = QuadBatch::new();
                let bounds = Rectangle::new(
                    Point::new(10.0, 20.0),
                    Size::new(16.0 * scale, 16.0 * scale),
                );

                build_texture_quads(&mut batch, bounds, &frame, None, 1.0);

                assert_eq!(batch.vertices.len(), 4, "one corner at scale {scale}");
                assert_eq!(batch.texture_requests.len(), 1);
                let actual: Vec<_> = batch.vertices.iter().map(|v| v.tex_coords).collect();
                assert_eq!(
                    actual,
                    [
                        [left, 0.0625],
                        [right, 0.0625],
                        [right, 0.9375],
                        [left, 0.9375]
                    ]
                );
                assert_eq!(
                    batch.vertices[2].position,
                    [bounds.x + bounds.width, bounds.y + bounds.height]
                );
            }
        }
    }

    #[test]
    fn explicit_axis_aligned_uvs_on_atlas_slot_stay_in_slot_space() {
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        frame.texture = Some(r"Interface\Buttons\WHITE8X8".into());
        frame.atlas_tex_coords = Some((0.2, 0.6, 0.3, 0.7));
        frame.tex_coords = Some((0.2, 0.6, 0.3, 0.7));
        frame.tex_coords_quad = Some([0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0]);
        let mut batch = QuadBatch::new();

        build_texture_quads(
            &mut batch,
            Rectangle::new(Point::ORIGIN, Size::new(24.0, 24.0)),
            &frame,
            None,
            1.0,
        );

        assert_eq!(batch.vertices.len(), 4);
        assert!(batch.texture_requests[0].path.contains("@crop:"));
        for vertex in &batch.vertices {
            for value in vertex.tex_coords {
                assert!(
                    (-0.0001..=1.0001).contains(&value),
                    "slot-space UV {value} outside [0, 1]"
                );
            }
        }
    }

    #[test]
    fn explicit_axis_aligned_uvs_preserve_horizontal_and_vertical_mirrors() {
        for raw in [
            [0.8, 0.2, 0.8, 0.9, 0.1, 0.2, 0.1, 0.9],
            [0.1, 0.9, 0.1, 0.2, 0.8, 0.9, 0.8, 0.2],
        ] {
            let mut frame = Frame::new(WidgetType::Texture, None, None);
            frame.texture = Some("Interface/Test".into());
            frame.tex_coords = Some((0.1, 0.8, 0.2, 0.9));
            frame.tex_coords_quad = Some(raw);
            let mut batch = QuadBatch::new();

            build_texture_quads(
                &mut batch,
                Rectangle::new(Point::ORIGIN, Size::new(24.0, 24.0)),
                &frame,
                None,
                1.0,
            );

            assert_eq!(batch.vertices.len(), 4);
            let actual: Vec<_> = batch.vertices.iter().map(|v| v.tex_coords).collect();
            assert_eq!(
                actual,
                [
                    [raw[0], raw[1]],
                    [raw[4], raw[5]],
                    [raw[6], raw[7]],
                    [raw[2], raw[3]]
                ]
            );
        }
    }

    #[test]
    fn explicit_backdrop_edge_repeat_still_tiles_with_rotated_uvs() {
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        frame.texture = Some(r"Interface\Tooltips\UI-Tooltip-Border".into());
        frame.height = 16.0;
        frame.horiz_tile = true;
        frame.vert_tile = true;
        frame.tex_coords = Some((0.2578125, 0.3671875, 0.0625, 4.0));
        frame.tex_coords_quad = Some([
            0.2578125, 4.0, 0.3671875, 4.0, 0.2578125, 0.0625, 0.3671875, 0.0625,
        ]);
        let mut batch = QuadBatch::new();

        build_texture_quads(
            &mut batch,
            Rectangle::new(Point::ORIGIN, Size::new(64.0, 16.0)),
            &frame,
            None,
            1.0,
        );

        // One quad per repeat after the four vertices of the original. The
        // texture wraps where V passes a whole number, so the last piece is the
        // 0.9375 that remain above coordStart. (This used to be four stretched
        // copies of a crop, whatever the coordinates were.)
        let drawn = &batch.vertices[4..];
        assert_eq!(drawn.len(), 4 * 4);
        assert_eq!(batch.indices.len(), 4 * 6);
        let piece_ending_at = |x: f32| {
            drawn
                .chunks(4)
                .find(|piece| (piece[1].position[0] - x).abs() < 0.001)
                .unwrap()
        };
        let first = piece_ending_at(16.253968);
        assert_eq!(first[0].tex_coords, [0.2578125, 1.0]);
        assert_eq!(first[1].tex_coords, [0.2578125, 0.0]);
        assert_eq!(first[2].tex_coords, [0.3671875, 0.0]);
        let last = piece_ending_at(64.0);
        assert_eq!(last[0].tex_coords, [0.2578125, 1.0]);
        assert_eq!(last[1].tex_coords, [0.2578125, 0.0625]);
    }

    #[test]
    fn small_slices_shrink_whole_or_only_when_the_corners_no_longer_fit() {
        let margins = (10.0, 10.0, 10.0, 10.0);
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        let texel = |frame: &Frame, width, height| {
            slice_texel_size(frame, Size::new(width, height), margins, (128.0, 128.0))
        };
        // Enum.UITextureSliceShrinkMode.Scale, the default.
        assert_eq!(texel(&frame, 200.0, 30.0), 30.0 / 128.0);
        assert_eq!(texel(&frame, 200.0, 300.0), 1.0);
        frame.texture_slice_shrink_mode = 1;
        assert_eq!(texel(&frame, 200.0, 30.0), 1.0);
        assert_eq!(texel(&frame, 200.0, 15.0), 0.75);
        frame.effective_scale = 1.5;
        assert_eq!(texel(&frame, 200.0, 60.0), 1.5);
    }

    #[test]
    fn only_the_edges_of_a_region_snap_to_pixels() {
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        let region = Rectangle::new(Point::new(0.3, 0.0), Size::new(20.0, 10.0));
        let snapped = |frame: &Frame| {
            let mut batch = QuadBatch::new();
            let half = Rectangle::new(region.position(), Size::new(10.0, 10.0));
            batch.push_solid(half, [1.0; 4]);
            snap_region_to_pixel_grid(&mut batch, 0, region, frame);
            batch.vertices.iter().map(|v| v.flags).collect::<Vec<_>>()
        };
        let both = FLAG_SNAP_X | FLAG_SNAP_Y;
        assert_eq!(snapped(&frame), [both, FLAG_SNAP_Y, FLAG_SNAP_Y, both]);
        // The default texel snapping bias is above zero, which implies snapping.
        frame.snap_to_pixel_grid = false;
        assert_eq!(snapped(&frame), [both, FLAG_SNAP_Y, FLAG_SNAP_Y, both]);
        frame.texel_snapping_bias = 0.0;
        assert_eq!(snapped(&frame), [0; 4]);
        frame.texel_snapping_bias = 0.5;
        assert_eq!(snapped(&frame), [both, FLAG_SNAP_Y, FLAG_SNAP_Y, both]);
    }

    #[test]
    fn files_tile_at_their_own_size_times_the_region_scale() {
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        frame.texture = Some("Interface/Test".into());
        frame.texture_source_dimensions = Some((16, 16));
        frame.horiz_tile = true;
        frame.vert_tile = true;
        frame.effective_scale = 2.0;
        let mut batch = QuadBatch::new();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(64.0, 32.0));
        build_texture_quads(&mut batch, bounds, &frame, None, 1.0);
        assert_eq!(batch.vertices.len(), 2 * 4);
        assert_eq!(batch.vertices[2].position, [32.0, 32.0]);
    }

    #[test]
    fn natural_atlas_tiling_without_explicit_quad_is_preserved() {
        let mut frame = texture_frame_with_atlas("_128-RedButton-Center");
        frame.horiz_tile = true;
        let mut batch = QuadBatch::new();

        emit_texture_fill(
            &mut batch,
            Rectangle::new(Point::ORIGIN, Size::new(150.0, 128.0)),
            Some((0.0, 1.0, 0.0, 1.0)),
            "Interface/Test",
            &frame,
            [1.0; 4],
            1.0,
        );

        assert_eq!(batch.vertices.len(), 12);
        assert_eq!(batch.texture_requests.len(), 3);
        assert_eq!(batch.vertices[1].position[0], 64.0);
        assert_eq!(batch.vertices[5].position[0], 128.0);
        assert_eq!(batch.vertices[9].position[0], 150.0);
    }

    #[test]
    fn minimap_without_mask_is_a_circle_of_the_widget_size() {
        for mask in [None, Some(r"Textures\MinimapMask")] {
            let mut batch = QuadBatch::new();
            let mut frame = Frame::new(WidgetType::Minimap, Some("Minimap".to_string()), None);
            frame.minimap_mask_texture = mask.map(Into::into);
            let bounds = Rectangle::new(Point::new(0.0, 0.0), Size::new(140.0, 140.0));

            build_minimap_quads(&mut batch, bounds, &frame, 1.0);

            assert!(batch.mask_texture_requests.is_empty());
            assert!(batch.vertices.iter().all(|vertex| {
                vertex.flags & wow_ui_sim::render::shader::FLAG_CIRCLE_CLIP != 0
                    && (vertex.local_uv[0] * 140.0 - vertex.position[0]).abs() < 0.01
                    && (vertex.local_uv[1] * 140.0 - vertex.position[1]).abs() < 0.01
            }));
        }
    }

    #[test]
    fn minimap_respects_set_mask_texture_state() {
        let mut batch = QuadBatch::new();
        let mut frame = Frame::new(WidgetType::Minimap, Some("Minimap".to_string()), None);
        frame.minimap_mask_texture = Some(r"Interface\CharacterFrame\TempPortraitAlphaMask".into());
        let bounds = Rectangle::new(Point::new(0.0, 0.0), Size::new(140.0, 140.0));

        build_minimap_quads(&mut batch, bounds, &frame, 1.0);

        assert_eq!(batch.mask_texture_requests.len(), 1);
        assert_eq!(
            batch.mask_texture_requests[0].path,
            r"Interface\CharacterFrame\TempPortraitAlphaMask"
        );
    }

    #[test]
    fn color_texture_gradient_tints_rgb_without_multiplying_base_alpha() {
        // clean-room 2026-12-20 item 23: only the parent byte scales endpoint alpha.
        let mut batch = QuadBatch::new();
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        frame.color_texture = Some(Color::new(0.306, 0.133, 0.031, 0.5));
        frame.gradient = Some(Gradient {
            vertical: true,
            min_color: Color::new(1.0, 1.0, 1.0, 0.0),
            max_color: Color::new(1.0, 1.0, 1.0, 0.8),
        });

        build_texture_quads(
            &mut batch,
            Rectangle::new(Point::ORIGIN, Size::new(430.0, 200.0)),
            &frame,
            None,
            1.0,
        );

        assert_eq!(batch.vertices.len(), 4);
        let alpha = f32::from_bits(0x3f4c_ccce);
        assert_eq!(batch.vertices[0].color, [0.306, 0.133, 0.031, alpha]);
        assert_eq!(batch.vertices[2].color, [0.306, 0.133, 0.031, 0.0]);
    }

    #[test]
    fn remap_atlas_crop_rewrites_subregion_to_crop_key() {
        let (path, uvs) = remap_atlas_crop(
            r"Interface\Glues\CharacterSelect\Glues-AddOn-Icons",
            Some((0.25, 0.5, 0.125, 0.625)),
            Some((0.25, 0.5, 0.125, 0.625)),
        );

        assert_eq!(
            path,
            r"Interface\Glues\CharacterSelect\Glues-AddOn-Icons@crop:0.250000,0.500000,0.125000,0.625000"
        );
        assert_eq!(uvs, Some((0.0, 1.0, 0.0, 1.0)));
    }

    #[test]
    fn stretch_atlas_slices_emit_nine_quads() {
        let mut batch = QuadBatch::new();
        let frame = texture_frame_with_atlas("ui-hud-cooldownmanager-bar");

        emit_texture_fill(
            &mut batch,
            Rectangle::new(Point::ORIGIN, Size::new(160.0, 32.0)),
            Some((0.0, 1.0, 0.0, 1.0)),
            "stretch-path",
            &frame,
            [1.0, 1.0, 1.0, 1.0],
            1.0,
        );

        assert_eq!(batch.vertices.len(), 36);
        assert_eq!(batch.texture_requests.len(), 9);
    }

    #[test]
    fn tile_atlas_slices_collapse_unit_repeat_regions() {
        let mut batch = QuadBatch::new();
        let frame = texture_frame_with_atlas("questlog-frame");

        emit_texture_fill(
            &mut batch,
            Rectangle::new(Point::ORIGIN, Size::new(120.0, 120.0)),
            Some((0.0, 1.0, 0.0, 1.0)),
            "tile-path@crop:0.001953,0.210938,0.076172,0.285156",
            &frame,
            [1.0, 1.0, 1.0, 1.0],
            1.0,
        );

        assert_eq!(batch.vertices.len(), 36);
        assert_eq!(batch.texture_requests.len(), 9);
        assert!(
            batch
                .texture_requests
                .iter()
                .all(|request| request.path.matches("@crop:").count() == 1),
            "tile atlas slices should flatten crop paths, got: {:?}",
            batch.texture_requests
        );
    }

    #[test]
    fn tile_slice_render_uses_logical_dimensions_for_2x_fallback_atlas() {
        let frame = texture_frame_with_atlas("questlog-frame");
        let texture = render_texture_slice("questlog-frame");
        let render = tile_slice_render(
            &frame,
            Rectangle::new(Point::ORIGIN, Size::new(314.0, 436.0)),
            texture,
        )
        .expect("questlog-frame should use tile slice rendering");

        assert_eq!(render.atlas_width_px, 107.0);
        assert_eq!(render.atlas_height_px, 107.0);
        assert_eq!(tile_slice_center_width(render), Some((208.0, 1.0)));
        assert_eq!(tile_slice_center_height(render), Some((330.0, 1.0)));
    }

    #[test]
    fn uv_repeat_texcoords_emit_tiled_quads_without_tile_flags() {
        let mut batch = QuadBatch::new();
        let mut frame = Frame::new(WidgetType::Texture, None, None);
        // VERIFIED: an omitted wrap argument selects CLAMP, so REPEAT is explicit.
        frame.wrap_modes = [wow_ui_sim::widget::WrapMode::Repeat; 2];
        frame.texture = Some(r"Interface\AddOns\Details\images\background".to_string());
        frame.tex_coords = Some((0.0, 2.109, 0.0, 0.872));
        frame.tex_coords_quad = Some([0.0, 0.0, 0.0, 0.872, 2.109, 0.0, 2.109, 0.872]);

        build_texture_quads(
            &mut batch,
            Rectangle::new(Point::ORIGIN, Size::new(270.0, 112.0)),
            &frame,
            None,
            1.0,
        );

        let drawn = &batch.vertices[4..];
        assert_eq!(drawn.len(), 12);
        assert_eq!(batch.indices.len(), 3 * 6);
        assert!(
            drawn
                .iter()
                .all(|vertex| vertex.tex_coords[0] <= 1.0 && vertex.tex_coords[1] <= 1.0),
            "UV-repeat quads must not sample beyond their atlas slot: {:?}",
            batch.vertices
        );
        assert!((drawn[1].position[0] - 128.02277).abs() < 0.001);
        assert!((drawn[5].position[0] - 256.04553).abs() < 0.001);
        assert_eq!(drawn[9].position[0], 270.0);
    }

    #[test]
    fn stretch_slice_render_uses_logical_dimensions_for_2x_fallback_atlas() {
        let frame = texture_frame_with_atlas("ui-hud-cooldownmanager-bar");
        let texture = render_texture_slice("ui-hud-cooldownmanager-bar");
        let render = stretch_slice_render(
            &frame,
            Rectangle::new(Point::ORIGIN, Size::new(160.0, 32.0)),
            texture,
        )
        .expect("ui-hud-cooldownmanager-bar should use stretch slice rendering");

        assert_eq!(render.atlas_width_px, 124.0);
        assert_eq!(render.atlas_height_px, 10.0);
    }
}
