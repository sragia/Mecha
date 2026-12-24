// WoW UI Quad Shader
//
// Renders textured/colored quads for UI elements.
// Supports solid colors and tiered 2D texture sampling.
// Textures are stored in 5 tier atlases: 64x64, 128x128, 256x256, 512x512, 2048x2048 cells.
// Each tier is a large 2D texture with textures packed in a grid.
// tex_index packs the atlas (bits 0-3: 0-4 for the 5 tiers, 5 glyphs, 6 BC1, 7 BC3),
// the array layer (bits 4-9) and the grid cell in that layer (bits 10 up).
// UV coordinates are pre-transformed to select the correct sub-region.
//
// Every colour here is a display value, as stored in the texture file. The game
// filters, tints, fades and blends UI on those values, so nothing converts to
// linear light. scene_blit.wgsl hands the finished picture to the output surface.

// Uniforms (group 0)
struct Uniforms {
    projection: mat4x4<f32>,
    // Render target size in physical pixels (xy).
    target_size: vec4<f32>,
}

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

// Tiered 2D texture atlases (group 1)
// Each tier is a large texture with multiple sub-textures packed in a grid
@group(1) @binding(0)
var tier_64: texture_2d_array<f32>;     // Atlas for 64x64 textures

@group(1) @binding(1)
var tier_128: texture_2d_array<f32>;    // Atlas for 128x128 textures

@group(1) @binding(2)
var tier_256: texture_2d_array<f32>;    // Atlas for 256x256 textures

@group(1) @binding(3)
var tier_512: texture_2d_array<f32>;    // Atlas for 512x512 textures

@group(1) @binding(4)
var tier_2048: texture_2d_array<f32>;   // Atlas for 2048x2048 textures

@group(1) @binding(5)
var texture_sampler: sampler;

@group(1) @binding(6)
var glyph_atlas: texture_2d<f32>; // Glyph atlas for text rendering

@group(1) @binding(7)
var bc1_atlas: texture_2d<f32>;   // BC1 (DXT1) compressed textures

@group(1) @binding(8)
var bc3_atlas: texture_2d<f32>;   // BC3 (DXT3/DXT5) compressed textures

@group(1) @binding(9)
var glyph_sampler: sampler;

// Vertex input
struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) tex_coords: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) tex_index: i32,
    @location(4) flags: u32,
    @location(5) local_uv: vec2<f32>,
    @location(6) mask_tex_index: i32,
    @location(7) mask_tex_coords: vec2<f32>,
    @location(8) second_mask_tex_index: i32,
    @location(9) second_mask_tex_coords: vec2<f32>,
    @location(10) extents: vec3<u32>,
}

// Vertex output / Fragment input
struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    // Use linear interpolation for 2D UI (no perspective correction needed)
    @location(0) @interpolate(linear) tex_coords: vec2<f32>,
    @location(1) @interpolate(linear) color: vec4<f32>,
    @location(2) @interpolate(flat) tex_index: i32,
    @location(3) @interpolate(flat) flags: u32,
    @location(4) @interpolate(linear) local_uv: vec2<f32>,
    @location(5) @interpolate(flat) mask_tex_index: i32,
    @location(6) @interpolate(linear) mask_tex_coords: vec2<f32>,
    @location(7) @interpolate(flat) second_mask_tex_index: i32,
    @location(8) @interpolate(linear) second_mask_tex_coords: vec2<f32>,
    // Of the texture and its masks: width (14 bits), height (14 bits), and what
    // lies beyond the edges (2 bits per axis).
    @location(9) @interpolate(flat) extents: vec3<u32>,
}

const FLAG_SNAP_X: u32 = 0x1000u;
const FLAG_FILTER_NEAREST: u32 = 0x2000u;
const FLAG_FILTER_TRILINEAR: u32 = 0x4000u;
const FLAG_SNAP_Y: u32 = 0x8000u;
const DESATURATION_SHIFT: u32 = 16u;
const TEXEL_BIAS_SHIFT: u32 = 24u;
const EDGE_BLACK: u32 = 2u;

// Textures that snap to the pixel grid have the vertices of their region rounded
// to the nearest physical pixel; seams inside it stay in place. The epsilon keeps an exact half on one side despite
// float error, so a region at a half pixel keeps its size.
fn snap_to_pixel_grid(clip: vec4<f32>, flags: u32) -> vec4<f32> {
    let size = uniforms.target_size.xy;
    let pixel = vec2<f32>(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5) * size;
    let snapped = floor(pixel + 0.5 + 1.0 / 1024.0) / size;
    return vec4<f32>(
        select(clip.x, snapped.x * 2.0 - 1.0, (flags & FLAG_SNAP_X) != 0u),
        select(clip.y, 1.0 - snapped.y * 2.0, (flags & FLAG_SNAP_Y) != 0u),
        clip.zw,
    );
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;

    // Transform position from screen coords to clip space
    out.clip_position = uniforms.projection * vec4<f32>(in.position, 0.0, 1.0);
    out.clip_position = snap_to_pixel_grid(out.clip_position, in.flags);

    // Pass through to fragment shader
    out.tex_coords = in.tex_coords;
    out.color = in.color;
    out.tex_index = in.tex_index;
    out.flags = in.flags;
    out.local_uv = in.local_uv;
    out.mask_tex_index = in.mask_tex_index;
    out.mask_tex_coords = in.mask_tex_coords;
    out.second_mask_tex_index = in.second_mask_tex_index;
    out.second_mask_tex_coords = in.second_mask_tex_coords;
    out.extents = in.extents;

    return out;
}

// Blend mode constants
const BLEND_ALPHA: u32 = 0u;
const BLEND_ADDITIVE: u32 = 1u;
const BLEND_MODULATE: u32 = 2u;
const BLEND_OPAQUE: u32 = 3u;
const TEX_INDEX_GLYPH: i32 = 5;
const ATLAS_SIZE: f32 = 4096.0;

fn clamp_cell_uv_for_mip(
    uv: vec2<f32>,
    cell_origin: vec2<f32>,
    cell_uv: f32,
    mip_level: f32,
) -> vec2<f32> {
    let half_texel = 0.5 * exp2(mip_level) / ATLAS_SIZE;
    let min_uv = cell_origin + half_texel;
    let max_uv = max(min_uv, cell_origin + cell_uv - half_texel);
    return clamp(uv, min_uv, max_uv);
}

// The common tint/desaturation path works on straight RGB.
fn unpremultiply_sample(sample: vec4<f32>) -> vec4<f32> {
    if sample.a <= 0.0 {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(min(sample.rgb / sample.a, vec3<f32>(1.0)), sample.a);
}

struct CellSample {
    uv: vec2<f32>,
    ddx: vec2<f32>,
    ddy: vec2<f32>,
    grid: i32,
    layer: i32,
    slot: i32,
    max_lod: f32,
    flags: u32,
    extent: u32,
}

// Where a bilinear sample near the edge of a texture reads. In the outer half
// texel it blends with what lies beyond the edge.
struct EdgeTaps {
    inner: vec2<f32>,
    outer: vec2<f32>,
    // Share of the outer sample, and whether it holds a texel or black.
    weight: vec2<f32>,
    live: vec2<f32>,
}

fn edge_taps(cell: CellSample) -> EdgeTaps {
    let origin = cell_origin(cell) * ATLAS_SIZE;
    let size = vec2<f32>(f32(cell.extent & 0x3fffu), f32((cell.extent >> 14u) & 0x3fffu));
    let edges = vec2<u32>((cell.extent >> 28u) & 3u, cell.extent >> 30u);
    let texel = cell.uv * ATLAS_SIZE - origin;
    let inner = clamp(texel, vec2<f32>(0.5), max(size - 0.5, vec2<f32>(0.5)));
    var over = texel - inner;
    let ends = edges != vec2<u32>(0u);
    var taps: EdgeTaps;
    taps.inner = (origin + select(texel, inner, ends)) / ATLAS_SIZE;
    taps.outer = (origin + select(vec2<f32>(0.5), size - 0.5, over < vec2<f32>(0.0))) / ATLAS_SIZE;
    // MEASURED on 12.2.0.71601 (tests/render/reference): nothing outside a mask shows.
    let black_outside = (edges == vec2<u32>(EDGE_BLACK)) & ((texel < vec2<f32>(0.0)) | (texel > size));
    over = select(over, sign(over), black_outside);
    taps.weight = select(vec2<f32>(0.0), min(abs(over), vec2<f32>(1.0)), ends);
    taps.live = select(vec2<f32>(1.0), vec2<f32>(0.0), edges == vec2<u32>(EDGE_BLACK));
    return taps;
}

fn sample_tier_mip(
    tex: texture_2d_array<f32>,
    cell: CellSample,
    lod: f32,
) -> vec4<f32> {
    let uv = clamp_cell_uv_for_mip(cell.uv, cell_origin(cell), 1.0 / f32(cell.grid), lod);
    return textureSampleLevel(tex, texture_sampler, uv, cell.layer, lod);
}

fn cell_origin(cell: CellSample) -> vec2<f32> {
    return vec2<f32>(f32(cell.slot % cell.grid), f32(cell.slot / cell.grid)) / f32(cell.grid);
}

// NEAREST takes the texel centre. The texel snapping bias moves the sample from
// its place towards that centre, before any mipmap is chosen.
fn base_level_uv(cell: CellSample) -> vec2<f32> {
    var bias = f32(cell.flags >> TEXEL_BIAS_SHIFT) / 255.0;
    if (cell.flags & FLAG_FILTER_NEAREST) != 0u {
        bias = 1.0;
    }
    // A sample between two texels belongs to the second one in most of the client's
    // pixels. The margin hides the rounding of the interpolated position.
    let texel = cell.uv * ATLAS_SIZE;
    return mix(texel, floor(texel + 1.0 / 256.0) + 0.5, bias) / ATLAS_SIZE;
}

fn sample_tier_base(tex: texture_2d_array<f32>, cell: CellSample) -> vec4<f32> {
    let taps = edge_taps(cell);
    var at = cell;
    at.uv = taps.inner;
    let inner = sample_tier_mip(tex, at, 0.0);
    if all(taps.weight == vec2<f32>(0.0)) {
        return inner;
    }
    at.uv = vec2<f32>(taps.outer.x, taps.inner.y);
    let beside = sample_tier_mip(tex, at, 0.0) * taps.live.x;
    at.uv = vec2<f32>(taps.inner.x, taps.outer.y);
    let below = sample_tier_mip(tex, at, 0.0) * taps.live.y;
    at.uv = taps.outer;
    let corner = sample_tier_mip(tex, at, 0.0) * taps.live.x * taps.live.y;
    return mix(mix(inner, beside, taps.weight.x), mix(below, corner, taps.weight.x), taps.weight.y);
}

fn sample_tier(tex: texture_2d_array<f32>, sample: CellSample) -> vec4<f32> {
    var cell = sample;
    let rho = max(length(cell.ddx * ATLAS_SIZE), length(cell.ddy * ATLAS_SIZE));
    let lod = clamp(log2(max(rho, 1.0)), 0.0, cell.max_lod);
    cell.uv = base_level_uv(cell);
    // Only TRILINEAR reads mipmaps. The default LINEAR filter is bilinear on
    // the full-size texture at every scale.
    if (cell.flags & FLAG_FILTER_TRILINEAR) == 0u || lod <= 0.001 {
        return sample_tier_base(tex, cell);
    }
    let mip_floor = floor(lod);
    let frac_lod = fract(lod);
    var sample_floor = sample_tier_mip(tex, cell, mip_floor);
    if mip_floor == 0.0 {
        sample_floor = vec4<f32>(sample_floor.rgb * sample_floor.a, sample_floor.a);
    }
    if frac_lod <= 0.001 {
        return unpremultiply_sample(sample_floor);
    }
    let sample_ceil = sample_tier_mip(tex, cell, min(mip_floor + 1.0, cell.max_lod));
    return unpremultiply_sample(mix(sample_floor, sample_ceil, frac_lod));
}

fn sample_bc_at(tex: texture_2d<f32>, cell: CellSample, at: vec2<f32>) -> vec4<f32> {
    let uv = clamp_cell_uv_for_mip(at, cell_origin(cell), 1.0 / f32(cell.grid), 0.0);
    return textureSampleLevel(tex, texture_sampler, uv, 0.0);
}

fn sample_bc(tex: texture_2d<f32>, sample: CellSample) -> vec4<f32> {
    var cell = sample;
    cell.uv = base_level_uv(cell);
    let taps = edge_taps(cell);
    let inner = sample_bc_at(tex, cell, taps.inner);
    if all(taps.weight == vec2<f32>(0.0)) {
        return inner;
    }
    let beside = sample_bc_at(tex, cell, vec2<f32>(taps.outer.x, taps.inner.y)) * taps.live.x;
    let below = sample_bc_at(tex, cell, vec2<f32>(taps.inner.x, taps.outer.y)) * taps.live.y;
    let corner = sample_bc_at(tex, cell, taps.outer) * taps.live.x * taps.live.y;
    return mix(mix(inner, beside, taps.weight.x), mix(below, corner, taps.weight.x), taps.weight.y);
}

// Sample the atlas cell that tex_index names. UV coordinates already point into
// that cell; whatever falls outside it takes the edge texel.
fn sample_atlas(
    tex_index: i32,
    uv: vec2<f32>,
    ddx: vec2<f32>,
    ddy: vec2<f32>,
    flags: u32,
    extent: u32,
) -> vec4<f32> {
    let kind = tex_index & 15;
    var cell = CellSample(uv, ddx, ddy, 1, (tex_index >> 4u) & 63, tex_index >> 10u, 0.0, flags, extent);
    switch kind {
        case 0: { cell.grid = 64; cell.max_lod = 6.0; return sample_tier(tier_64, cell); }
        case 1: { cell.grid = 32; cell.max_lod = 7.0; return sample_tier(tier_128, cell); }
        case 2: { cell.grid = 16; cell.max_lod = 8.0; return sample_tier(tier_256, cell); }
        case 3: { cell.grid = 8; cell.max_lod = 9.0; return sample_tier(tier_512, cell); }
        case 4: { cell.grid = 2; cell.max_lod = 11.0; return sample_tier(tier_2048, cell); }
        case 6: { cell.grid = 16; return sample_bc(bc1_atlas, cell); }
        case 7: { cell.grid = 16; return sample_bc(bc3_atlas, cell); }
        default: {
            return textureSampleLevel(glyph_atlas, glyph_sampler, uv, 0.0);
        }
    }
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Compute derivatives before any control-flow branch (WGSL uniformity requirement).
    let tex_ddx = dpdx(in.tex_coords);
    let tex_ddy = dpdy(in.tex_coords);
    let mask_ddx = dpdx(in.mask_tex_coords);
    let mask_ddy = dpdy(in.mask_tex_coords);

    var color: vec4<f32>;
    const FLAG_COOLDOWN_SWIPE: u32 = 0x200u;

    if in.tex_index < 0 {
        // Solid color or pending texture (-1 = solid, -2 = pending)
        color = in.color;
    } else if (in.flags & FLAG_COOLDOWN_SWIPE) != 0u {
        // Cooldown swipes use mask_tex_coords as sample UVs because tex_coords.x
        // is reserved for the radial progress value.
        color = in.color
            * sample_atlas(in.tex_index, in.mask_tex_coords, mask_ddx, mask_ddy, in.flags, 0u);
    } else {
        color = sample_atlas(
            in.tex_index, in.tex_coords, tex_ddx, tex_ddy, in.flags, in.extents.x);
        // MEASURED on 12.2.0.71601 (tests/render/reference): the grey of
        // SetDesaturated is 0.299 red, 0.587 green and 0.114 blue, and takes the
        // vertex colour afterwards.
        let amount = f32((in.flags >> DESATURATION_SHIFT) & 0xffu) / 255.0;
        let grey = dot(color.rgb, vec3f(0.299, 0.587, 0.114));
        color = in.color * vec4f(mix(color.rgb, vec3f(grey), amount), color.a);
    }

    let blend_mode = in.flags & 0xFFu;

    // Circle clip (for minimap) — uses local_uv which is preserved across atlas remapping
    const FLAG_CIRCLE_CLIP: u32 = 0x100u;
    if (in.flags & FLAG_CIRCLE_CLIP) != 0u {
        let centered = in.local_uv * 2.0 - 1.0;
        let dist = length(centered);
        color.a *= 1.0 - smoothstep(0.96, 1.0, dist);
    }

    // Cooldown swipe — radial clock wipe from 12 o'clock clockwise.
    // tex_coords.x holds progress (0.0 = fully covered, 1.0 = fully revealed).
    // Pixels where the clock sweep has NOT yet passed are kept; passed pixels discarded.
    if (in.flags & FLAG_COOLDOWN_SWIPE) != 0u {
        let progress = in.tex_coords.x;
        // Convert progress to angle threshold (0 → 0, 1 → 2π)
        let threshold = progress * 6.2831853;
        // Compute pixel angle from center, 0 = top, clockwise
        let centered = in.local_uv * 2.0 - 1.0;
        let angle = atan2(centered.x, -centered.y);
        // Remap from [-π, π] to [0, 2π]
        var pixel_angle = angle;
        if pixel_angle < 0.0 {
            pixel_angle += 6.2831853;
        }
        // Keep pixels where pixel_angle >= threshold (not yet swept away)
        if pixel_angle < threshold {
            color.a = 0.0;
        }
    }

    // Mask coverage comes from alpha; opaque mask pixels may have black RGB.
    var mask_coverage = 1.0;
    if in.mask_tex_index >= 0 {
        let mask_color =
            sample_atlas(
                in.mask_tex_index, in.mask_tex_coords, mask_ddx, mask_ddy, 0u, in.extents.y);
        mask_coverage = mask_color.a;
        // Minimap accepts the native opaque grayscale circle and alpha masks.
        const FLAG_MASK_LUMINANCE: u32 = 0x800u;
        if (in.flags & FLAG_MASK_LUMINANCE) != 0u {
            mask_coverage = min(mask_coverage, dot(mask_color.rgb, vec3f(0.2126, 0.7152, 0.0722)));
        }
    }
    if in.second_mask_tex_index >= 0 {
        mask_coverage *= sample_atlas(
            in.second_mask_tex_index, in.second_mask_tex_coords, vec2f(0.0), vec2f(0.0), 0u,
            in.extents.z).a;
    }
    if blend_mode == BLEND_MODULATE {
        // A fully masked fragment has a neutral multiplicative color.
        return vec4f(mix(vec3f(1.0), color.rgb, mask_coverage), 1.0);
    }
    if blend_mode == BLEND_OPAQUE {
        color.a = 1.0;
    }
    color.a *= mask_coverage;

    // Premultiplied alpha output: pipeline uses src + dst * (1 - src.a).
    // Standard alpha: premultiply color by alpha for correct blending.
    // Additive: premultiply then zero alpha so dst is fully preserved (src + dst).
    color = vec4f(color.rgb * color.a, color.a);
    if blend_mode == BLEND_ADDITIVE {
        color.a = 0.0;
    }

    return color;
}
