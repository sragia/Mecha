// Copies the finished UI picture to the output surface, pixel for pixel.
//
// The scene holds display bytes. A plain surface takes them as they are; an
// sRGB surface encodes what the shader writes, so it gets the inverse first.

@group(0) @binding(0)
var scene: texture_2d<f32>;

override OUTPUT_IS_SRGB: bool = false;

struct BlitVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> BlitVertex {
    // One triangle that covers the viewport.
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return BlitVertex(vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

fn srgb_to_linear(color: vec3<f32>) -> vec3<f32> {
    let low = color / 12.92;
    let high = pow((color + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, color <= vec3<f32>(0.04045));
}

@fragment
fn fs_main(in: BlitVertex) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(scene));
    let pixel = clamp(vec2<i32>(in.uv * vec2<f32>(size)), vec2<i32>(0), size - 1);
    let color = textureLoad(scene, pixel, 0);
    if OUTPUT_IS_SRGB {
        return vec4<f32>(srgb_to_linear(color.rgb), color.a);
    }
    return color;
}
