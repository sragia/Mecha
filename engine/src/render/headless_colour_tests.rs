//! Readback regression for WoW UI display-byte colours on every output format a
//! window or a screenshot can have.
//!
//! Hardware and CPU/software adapters both exercise the production wgpu shader
//! path and are valid for functional readback. The adapter is logged; absence
//! fails the test instead of silently skipping it.

use super::{create_render_target, read_back_pixels};
use crate::render::shader::{BlendMode, GLYPH_ATLAS_TEX_INDEX, QuadBatch, WowUiPipeline};
use iced::widget::shader::Pipeline;
use iced::{Point, Rectangle, Size};

const WIDTH: u32 = 48;
const HEIGHT: u32 = 8;
const GLYPH_ATLAS_SIZE: u32 = 2048;
const FORMATS: [wgpu::TextureFormat; 4] = [
    wgpu::TextureFormat::Rgba8Unorm,
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Bgra8Unorm,
    wgpu::TextureFormat::Bgra8UnormSrgb,
];

fn request_colour_test_device() -> (wgpu::Device, wgpu::Queue) {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    pollster::block_on(async {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                force_fallback_adapter: false,
                ..Default::default()
            })
            .await
            .expect("color readback requires an available wgpu adapter (hardware or software)");
        let info = adapter.get_info();
        eprintln!("color readback adapter: {info:?}");
        adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .expect("color readback GPU device")
    })
}

fn swatch_bounds(index: u32) -> Rectangle {
    Rectangle::new(Point::new((index * 8) as f32, 0.0), Size::new(8.0, 8.0))
}

fn upload_colour_swatches(pipeline: &mut WowUiPipeline, queue: &wgpu::Queue) -> QuadBatch {
    let texels = [51, 102, 153, 255].repeat(4 * 4);
    let entry = pipeline
        .texture_atlas_mut()
        .upload(queue, "colour-regression", 4, 4, &texels)
        .expect("constant texture upload");
    upload_glyph_colour_pixels(pipeline, queue);
    let mut batch = QuadBatch::new();
    batch.push_solid(swatch_bounds(0), [0.2, 0.4, 0.6, 1.0]);
    batch.push_textured_uv(
        swatch_bounds(1),
        entry.uv_rect(),
        entry.tex_index(),
        [1.0; 4],
        BlendMode::Alpha,
    );
    batch.push_solid(swatch_bounds(2), [0.2, 0.4, 0.6, 0.5]);
    batch.push_textured_uv(
        swatch_bounds(3),
        Rectangle::new(Point::ORIGIN, Size::new(1.0, 1.0)),
        -1,
        [0.2, 0.4, 0.6, 1.0],
        BlendMode::Additive,
    );
    batch.push_textured_uv(
        swatch_bounds(4),
        Rectangle::new(Point::ORIGIN, Size::new(1.0, 0.4)),
        GLYPH_ATLAS_TEX_INDEX,
        [1.0; 4],
        BlendMode::Alpha,
    );
    batch.push_textured_uv(
        swatch_bounds(5),
        Rectangle::new(Point::new(0.0, 0.6), Size::new(1.0, 0.4)),
        GLYPH_ATLAS_TEX_INDEX,
        [0.5, 1.0, 1.0, 1.0],
        BlendMode::Alpha,
    );
    batch
}

fn upload_glyph_colour_pixels(pipeline: &mut WowUiPipeline, queue: &wgpu::Queue) {
    let mut glyph_pixels =
        [51, 102, 153, 255].repeat((GLYPH_ATLAS_SIZE * GLYPH_ATLAS_SIZE) as usize);
    let first_translucent_pixel = (GLYPH_ATLAS_SIZE * GLYPH_ATLAS_SIZE / 2) as usize;
    for pixel in glyph_pixels
        .chunks_exact_mut(4)
        .skip(first_translucent_pixel)
    {
        pixel[3] = 128;
    }
    pipeline
        .texture_atlas_mut()
        .upload_glyph_atlas(queue, &glyph_pixels, GLYPH_ATLAS_SIZE);
}

/// Draw `batch` and read back the bytes the display receives, as RGBA.
fn render_to_format(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    (width, height): (u32, u32),
    fill: impl FnOnce(&mut WowUiPipeline) -> QuadBatch,
) -> image::RgbaImage {
    let mut pipeline = WowUiPipeline::new(device, queue, format);
    let (target, view) = create_render_target(device, width, height, format);
    let batch = fill(&mut pipeline);
    pipeline.set_viewport(
        device,
        queue,
        Size::new(width as f32, height as f32),
        Size::new(width, height),
    );
    pipeline.upload_strata(device, queue, 0, &batch);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let clip = Rectangle {
        x: 0,
        y: 0,
        width,
        height,
    };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    pipeline.render(&mut encoder, &view, &clip, [0.0, 0.0, 0.0, 1.0]);
    let mut image = read_back_pixels(device, queue, encoder, &target, width, height);
    if matches!(
        format,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    ) {
        for pixel in image.pixels_mut() {
            pixel.0.swap(0, 2);
        }
    }
    image
}
=======
    pipeline.render_clear(&mut encoder, &view, &clip, [0.0, 0.0, 0.0, 1.0]);
    let image = read_back_pixels(&device, &queue, encoder, &target, WIDTH, HEIGHT)
        .expect("colour readback");
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151

/// The client blends stored bytes: 50% alpha over black halves the byte. (The
/// half-alpha expectations here used to be those of blending in linear light.)
#[test]
fn colour_readback_uses_display_byte_rgb_values() {
    let _gpu = crate::render::headless::lock_gpu_device_lifetime();
    let (device, queue) = request_colour_test_device();
    let cases = [
        ("solid-display-bytes", 4, [51, 102, 153, 255]),
        ("texture-display-bytes", 12, [51, 102, 153, 255]),
        ("solid-half-alpha-over-black", 20, [26, 51, 77, 255]),
        ("additive-display-bytes", 28, [51, 102, 153, 255]),
        ("glyph-display-bytes", 36, [51, 102, 153, 255]),
        ("glyph-tint-and-alpha", 44, [13, 51, 77, 255]),
    ];
    for format in FORMATS {
        let image = render_to_format(&device, &queue, format, (WIDTH, HEIGHT), |pipeline| {
            upload_colour_swatches(pipeline, &queue)
        });
        for (name, x, expected) in cases {
            let actual = image.get_pixel(x, 4).0;
            for channel in 0..4 {
                assert!(
                    actual[channel].abs_diff(expected[channel]) <= 1,
                    "{format:?} {name}: actual={actual:?}, expected={expected:?} +/- 1"
                );
            }
        }
    }
}

/// A window gets whatever surface format iced picks, a screenshot always gets
/// the same one. The same batch must give the same bytes on all of them: every
/// byte value, alpha blending, ADD, MOD, a filtered texture and a mask.
#[test]
fn every_output_format_receives_identical_bytes() {
    const SIZE: (u32, u32) = (256, 48);
    let _gpu = crate::render::headless::lock_gpu_device_lifetime();
    let (device, queue) = request_colour_test_device();
    let fill = |pipeline: &mut WowUiPipeline| {
        let ramp: Vec<u8> = (0..=255u8)
            .flat_map(|value| [value, 255 - value, value / 2, value])
            .collect();
        let texture = pipeline
            .texture_atlas_mut()
            .upload(&queue, "ramp", 256, 1, &ramp)
            .expect("ramp upload");
        let row = |y: f32| Rectangle::new(Point::new(0.0, y), Size::new(256.0, 8.0));
        let mut batch = QuadBatch::new();
        for value in 0..=255u8 {
            let bounds = Rectangle::new(Point::new(value.into(), 0.0), Size::new(1.0, 8.0));
            batch.push_solid(bounds, [f32::from(value) / 255.0, 0.0, 1.0, 1.0]);
        }
        batch.push_solid(
            Rectangle::new(Point::new(0.0, 8.0), Size::new(256.0, 40.0)),
            [0.1, 0.4, 0.8, 1.0],
        );
        for (y, mode) in [
            (8.0, BlendMode::Alpha),
            (16.0, BlendMode::Additive),
            (24.0, BlendMode::Modulate),
        ] {
            batch.push_textured_uv(
                row(y),
                texture.uv_rect(),
                texture.tex_index(),
                [1.0, 0.8, 0.6, 0.7],
                mode,
            );
        }
        let masked = batch.vertices.len();
        batch.push_solid(row(32.0), [1.0, 1.0, 0.5, 1.0]);
        for vertex in &mut batch.vertices[masked..] {
            vertex.mask_tex_index = texture.tex_index();
            vertex.mask_tex_coords = [
                texture.uv_x + vertex.local_uv[0] * texture.uv_width,
                texture.uv_y + vertex.local_uv[1] * texture.uv_height,
            ];
        }
        batch
    };
    let [reference, others @ ..] = FORMATS.map(|format| {
        (
            format,
            render_to_format(&device, &queue, format, SIZE, fill),
        )
    });
    for value in 0..=255u8 {
        assert_eq!(
            reference.1.get_pixel(value.into(), 4).0,
            [value, 0, 255, 255]
        );
    }
    let masked: Vec<u8> = (0..256)
        .map(|x| reference.1.get_pixel(x, 36).0[0])
        .collect();
    assert!(
        masked[250] > masked[5] + 100,
        "the mask applies: {masked:?}"
    );
    for (format, image) in others {
        for (x, y, pixel) in image.enumerate_pixels() {
            assert_eq!(pixel, reference.1.get_pixel(x, y), "{format:?} at {x},{y}");
        }
    }
}
