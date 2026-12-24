// Draws the picture behind the UI over the whole scene.

@group(0) @binding(0)
var picture: texture_2d<f32>;
@group(0) @binding(1)
var picture_sampler: sampler;
// Left, top, width and height of the part that is shown, between 0 and 1.
@group(0) @binding(2)
var<uniform> part: vec4<f32>;

struct BackgroundVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> BackgroundVertex {
    // One triangle that covers the scene.
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return BackgroundVertex(
        vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0),
        part.xy + uv * part.zw,
    );
}

@fragment
fn fs_main(in: BackgroundVertex) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(picture, picture_sampler, in.uv).rgb, 1.0);
}
