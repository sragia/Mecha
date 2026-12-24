//! The offscreen picture of the UI and its copy to the output surface.
//!
//! The game blends UI on display values. A surface with an sRGB format blends in
//! linear light instead, and iced picks either kind depending on its features.
//! The UI therefore draws into its own plain texture, and one last pass copies
//! that to the surface.

use iced::{Rectangle, Size};

/// Display bytes, without any conversion on load, store or blend.
pub(super) const SCENE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The UI picture, one texel for each physical pixel.
pub(super) struct SceneTarget {
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    size: Size<u32>,
}

impl SceneTarget {
    pub(super) fn size(&self) -> Size<u32> {
        self.size
    }

    pub(super) fn view(&self) -> &wgpu::TextureView {
        &self.view
    }
}

/// Copies a scene to an output surface.
pub(super) struct SceneBlit {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
}

impl SceneBlit {
    pub(super) fn new(device: &wgpu::Device, output: wgpu::TextureFormat) -> Self {
        let bind_group_layout = create_scene_layout(device);
        let pipeline = create_blit_pipeline(device, &bind_group_layout, output);
        Self {
            pipeline,
            bind_group_layout,
        }
    }

    pub(super) fn create_target(&self, device: &wgpu::Device, size: Size<u32>) -> SceneTarget {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("WoW UI Scene"),
            size: wgpu::Extent3d {
                width: size.width,
                height: size.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SCENE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("WoW UI Scene Bind Group"),
            layout: &self.bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        SceneTarget {
            view,
            bind_group,
            size,
        }
    }

    /// Replace `bounds` of `target` with the scene.
    pub(super) fn copy(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scene: &SceneTarget,
        target: &wgpu::TextureView,
        bounds: &Rectangle<u32>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("WoW UI Output Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(
            bounds.x as f32,
            bounds.y as f32,
            bounds.width as f32,
            bounds.height as f32,
            0.0,
            1.0,
        );
        pass.set_scissor_rect(bounds.x, bounds.y, bounds.width, bounds.height);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &scene.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn create_scene_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("WoW UI Scene Layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    })
}

fn create_blit_pipeline(
    device: &wgpu::Device,
    scene_layout: &wgpu::BindGroupLayout,
    output: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("WoW UI Output Shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("scene_blit.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("WoW UI Output Pipeline Layout"),
        bind_group_layouts: &[scene_layout],
        push_constant_ranges: &[],
    });
    let output_is_srgb = [("OUTPUT_IS_SRGB", f64::from(u8::from(output.is_srgb())))];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("WoW UI Output Pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(output.into())],
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &output_is_srgb,
                ..Default::default()
            },
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}
