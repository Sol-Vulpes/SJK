//! The weather's pipelines, uniform and images. Built the first time a map has weather;
//! a frame writes one uniform and records a few instanced draws without buffers.

use bytemuck::{Pod, Zeroable};
use std::ops::Range;

/// Mass buckets per cloud: particles share the flow of their bucket's mass.
pub(crate) const BUCKETS: usize = 8;
/// Quads in one splash: its ring, eight crown segments and six drops (`weather.wgsl`).
pub(crate) const SPLASH_PARTS: u32 = 15;
/// Edge of each weather image layer, in texels.
const IMAGE_SIZE: u32 = 64;

/// One cloud as `weather.wgsl` reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuCloud {
    pub(crate) color: [f32; 4],
    pub(crate) shape: [f32; 4],
    pub(crate) box_min: [f32; 4],
    pub(crate) box_size: [f32; 4],
    pub(crate) layers: [f32; 4],
    pub(crate) velocity: [[f32; 4]; BUCKETS],
    pub(crate) offset: [[f32; 4]; BUCKETS],
}

/// The weather uniform.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuWeather {
    pub(crate) window: [f32; 4],
    pub(crate) cover: [f32; 4],
    pub(crate) view: [f32; 4],
    pub(crate) light: [f32; 4],
    pub(crate) inverse_view_projection: [[f32; 4]; 4],
    pub(crate) haze: [f32; 4],
    pub(crate) fog_color: [f32; 4],
    pub(crate) fog_flow: [f32; 4],
    pub(crate) far: [f32; 4],
    pub(crate) wet: [f32; 4],
    pub(crate) wet_sky: [f32; 4],
    pub(crate) rain: [f32; 4],
    pub(crate) sun: [f32; 4],
    /// x what wet surfaces mirror (0 the sky's colour, 1 the world in puddles, 2 in every
    /// wet surface), y the puddles' amount (1 as designed), z settled snow (0..1), w the
    /// rain streaks' opacity (1 as designed).
    pub(crate) looks: [f32; 4],
    /// x the spray over the ground a downpour beats on (per unit at the floor), y how
    /// strongly the rain comes in waves, zw the two waves' phases.
    pub(crate) tune: [f32; 4],
    /// rgb the light settled snow gives back, in the scene's light units.
    pub(crate) snow: [f32; 4],
    /// xy the way the wind blows the snow (unit, level), z how hard (0 calm, 1 a gale),
    /// w the day (the sky's strength: 1 day, 0 night).
    pub(crate) drift: [f32; 4],
    pub(crate) clouds: [GpuCloud; super::effects::MAX_CLOUDS],
}

/// The fog's half-size march: its alpha and how far each ray went.
pub(crate) const FOG_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
/// The settled snow at half size: the light it gives back and how much it hides; and
/// beside it how far off the pixel each texel was worked out at lies.
pub(crate) const SNOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub(crate) const SNOW_GUIDE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;

/// Which pipeline a batch uses.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Streak,
    Splash,
    /// Added to the layer (`mBlendMode 1`).
    Sprite,
    /// Alpha-blended (`mBlendMode 0`).
    SpriteAlpha,
    /// The volumetric fog: one full-screen triangle.
    Volume,
}

/// One instanced draw: six vertices per particle (three for the fog).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Batch {
    pub(crate) kind: Kind,
    pub(crate) instances: Range<u32>,
}

/// World-lifetime weather GPU state.
pub(crate) struct Gpu {
    streak: wgpu::RenderPipeline,
    splash: wgpu::RenderPipeline,
    sprite: wgpu::RenderPipeline,
    sprite_alpha: wgpu::RenderPipeline,
    /// The fog: its march at half size ([`FOG_FORMAT`]), and its blend into the layer.
    volume_half: wgpu::RenderPipeline,
    volume: wgpu::RenderPipeline,
    /// The half-size march's image and the blend's bind group of it, for a scene size.
    fog: Option<(wgpu::TextureView, wgpu::BindGroup, [u32; 2])>,
    /// Rain-wet surfaces, drawn into the scene itself before the players.
    wet: wgpu::RenderPipeline,
    /// Settled snow: worked out at half size ([`SNOW_FORMAT`]), then blended into the
    /// scene like the wet.
    snow_half: wgpu::RenderPipeline,
    snow: wgpu::RenderPipeline,
    /// The settled snow's half-size image and guide, and the blend's bind group of them
    /// (in `snow_layout`), for a scene size.
    snow_image: Option<SnowImage>,
    snow_layout: wgpu::BindGroupLayout,
    /// The puddles' mirror of the scene (ultra).
    pub(crate) mirror: super::mirror::Mirror,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Gpu {
    /// Build the pipelines for the effect layer and the scene, the uniform and the image
    /// array.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        images: Option<(&sjk_vfs::VirtualFileSystem, &sjk_shader::ShaderCatalog)>,
        camera: &wgpu::BindGroupLayout,
        scene_format: wgpu::TextureFormat,
        cover: &wgpu::TextureView,
        far_cover: &wgpu::TextureView,
        noise: &super::noise::Texture,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("SJK weather layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SJK weather uniform"),
            size: std::mem::size_of::<GpuWeather>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let image_view = image_array(device, queue, images);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("SJK weather images"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("SJK weather bind group"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(cover),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&image_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&noise.view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&noise.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(far_cover),
                },
            ],
        });
        let depth = crate::world_materials::flares::depth_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("SJK weather pipeline layout"),
            bind_group_layouts: &[Some(camera), Some(&layout), Some(&depth)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("SJK weather shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("weather.wgsl").into()),
        });
        // GL_ONE GL_ONE on the colour; the layer's alpha is left as it is.
        let added = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let blended = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: added.alpha,
        };
        let mirror = super::mirror::Mirror::new(device, &shader, scene_format);
        let image_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("SJK weather pass-image pipeline layout"),
            bind_group_layouts: &[
                Some(camera),
                Some(&layout),
                Some(&depth),
                Some(mirror.layout()),
            ],
            immediate_size: 0,
        });
        let pipeline_in = |layout: &wgpu::PipelineLayout,
                           vertex,
                           fragment,
                           blend,
                           additive: bool,
                           depth_compare| {
            let constants = [("additive", f64::from(u8::from(additive)))];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::ColorTargetState {
                        format: crate::frame_target::aa::effects::FORMAT,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: crate::DepthTarget::FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(depth_compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = |vertex, fragment, blend, additive: bool, depth_compare| {
            pipeline_in(
                &pipeline_layout,
                vertex,
                fragment,
                blend,
                additive,
                depth_compare,
            )
        };
        // The settled snow's blend reads its half-size image and guide as group 3.
        let unfilterable = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let snow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("SJK settled snow layout"),
            entries: &[unfilterable(0), unfilterable(2)],
        });
        let snow_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("SJK settled snow pipeline layout"),
            bind_group_layouts: &[
                Some(camera),
                Some(&layout),
                Some(&depth),
                Some(&snow_layout),
            ],
            immediate_size: 0,
        });
        // A full-screen triangle into images with no depth target: `fragment` into
        // `formats`, blended by `blend`.
        let full_screen =
            |layout: &wgpu::PipelineLayout, fragment, formats: &[wgpu::TextureFormat], blend| {
                let targets: Vec<_> = formats
                    .iter()
                    .map(|&format| {
                        Some(wgpu::ColorTargetState {
                            format,
                            blend,
                            write_mask: wgpu::ColorWrites::ALL,
                        })
                    })
                    .collect();
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(fragment),
                    layout: Some(layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vertex_volume"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fragment),
                        compilation_options: Default::default(),
                        targets: &targets,
                    }),
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
        // The fog's march at half size: its own two-channel image.
        let volume_half = full_screen(
            &pipeline_layout,
            "fragment_volume_half",
            &[FOG_FORMAT],
            None,
        );
        // The scene times the alpha the shader writes, plus its colour: wet surfaces darken
        // and take a sheen in one blend, reading the scene only through the puddles'
        // mirror's copy (group 3); settled snow hides what it lies on and gives back its
        // light in the same blend, reading its half-size image (group 3).
        let into_scene = Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::SrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: added.alpha,
        });
        let wet = full_screen(&image_layout, "fragment_wet", &[scene_format], into_scene);
        let snow_half = full_screen(
            &pipeline_layout,
            "fragment_snow_half",
            &[SNOW_FORMAT, SNOW_GUIDE_FORMAT],
            None,
        );
        let snow = full_screen(
            &snow_pipeline_layout,
            "fragment_snow",
            &[scene_format],
            into_scene,
        );
        // Rain and its splashes are blended over the scene, a faint tinted streak, rather
        // than added to it: the reference's added grey turns a dense storm into white.
        Self {
            streak: pipeline(
                "vertex_streak",
                "fragment_streak",
                blended,
                false,
                wgpu::CompareFunction::LessEqual,
            ),
            splash: pipeline(
                "vertex_splash",
                "fragment_splash",
                blended,
                false,
                wgpu::CompareFunction::LessEqual,
            ),
            sprite: pipeline(
                "vertex_sprite",
                "fragment_sprite",
                added,
                true,
                wgpu::CompareFunction::LessEqual,
            ),
            sprite_alpha: pipeline(
                "vertex_sprite",
                "fragment_sprite",
                blended,
                false,
                wgpu::CompareFunction::LessEqual,
            ),
            volume_half,
            // The fog reads the depth itself; its triangle covers everything.
            volume: pipeline_in(
                &image_layout,
                "vertex_volume",
                "fragment_volume",
                blended,
                false,
                wgpu::CompareFunction::Always,
            ),
            fog: None,
            wet,
            snow_half,
            snow,
            snow_image: None,
            snow_layout,
            mirror,
            uniform,
            bind_group,
        }
    }

    /// Wet the opaque world in `target` where it `rain`s and lay the settled snow on it
    /// (with its half-size image fitted, [`Gpu::fit_snow`]), reading the depth it left
    /// (`depth`, sampled).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_wet(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        camera: &wgpu::BindGroup,
        depth: &wgpu::BindGroup,
        mirror: bool,
        rain: bool,
    ) {
        if rain {
            let copied = mirror && self.mirror.encode_copy(encoder);
            if copied {
                self.mirror.encode_blur(encoder);
            }
            let mut pass = begin_pass(encoder, "SJK rain-wet surfaces", target, wgpu::LoadOp::Load);
            pass.set_pipeline(&self.wet);
            pass.set_bind_group(0, camera, &[]);
            pass.set_bind_group(1, &self.bind_group, &[]);
            pass.set_bind_group(2, depth, &[]);
            pass.set_bind_group(3, self.mirror.bind_group(copied), &[]);
            pass.draw(0..3, 0..1);
        }
        if let Some(image) = &self.snow_image {
            // Every texel is written; nothing of the last frame needs clearing.
            let load = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            let ops = wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            };
            let attachment = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops,
                })
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("SJK settled snow at half size"),
                color_attachments: &[attachment(&image.snow), attachment(&image.guide)],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.snow_half);
            pass.set_bind_group(0, camera, &[]);
            pass.set_bind_group(1, &self.bind_group, &[]);
            pass.set_bind_group(2, depth, &[]);
            pass.draw(0..3, 0..1);
            drop(pass);
            let mut pass = begin_pass(encoder, "SJK settled snow", target, wgpu::LoadOp::Load);
            pass.set_pipeline(&self.snow);
            pass.set_bind_group(0, camera, &[]);
            pass.set_bind_group(1, &self.bind_group, &[]);
            pass.set_bind_group(2, depth, &[]);
            pass.set_bind_group(3, &image.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Keep the settled snow's half-size image for a scene of `size`, made again only
    /// when it changes.
    pub(crate) fn fit_snow(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        let half = half_size(size);
        if self
            .snow_image
            .as_ref()
            .is_some_and(|image| image.size == half)
        {
            return;
        }
        let snow = half_image(device, "SJK settled snow at half size", SNOW_FORMAT, half);
        let guide = half_image(device, "SJK settled snow's guide", SNOW_GUIDE_FORMAT, half);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("SJK settled snow bind group"),
            layout: &self.snow_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&snow),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&guide),
                },
            ],
        });
        self.snow_image = Some(SnowImage {
            snow,
            guide,
            bind_group,
            size: half,
        });
    }

    /// Drop the settled snow's image (no snow lies).
    pub(crate) fn release_snow(&mut self) {
        self.snow_image = None;
    }

    /// Keep the fog's half-size image for a scene of `size`, made again only when it
    /// changes.
    pub(crate) fn fit_fog(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        let half = half_size(size);
        if self
            .fog
            .as_ref()
            .is_some_and(|(_, _, fitted)| *fitted == half)
        {
            return;
        }
        let view = half_image(device, "SJK fog at half size", FOG_FORMAT, half);
        let bind_group = self.mirror.bind_group_of(device, &view);
        self.fog = Some((view, bind_group, half));
    }

    /// Drop the fog's image (no fog is drawn).
    pub(crate) fn release_fog(&mut self) {
        self.fog = None;
    }

    /// March the fog at half size, before the effect layer's pass blends it in.
    pub(crate) fn encode_fog(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        camera: &wgpu::BindGroup,
        depth: &wgpu::BindGroup,
    ) {
        let Some((view, _, _)) = &self.fog else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("SJK fog at half size"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.volume_half);
        pass.set_bind_group(0, camera, &[]);
        pass.set_bind_group(1, &self.bind_group, &[]);
        pass.set_bind_group(2, depth, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Upload this frame's uniform.
    pub(crate) fn write(&self, queue: &crate::frame_queue::FrameQueue, weather: &GpuWeather) {
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(weather));
    }

    /// Record the batches into a pass on the effect layer, whose depth is read-only.
    pub(crate) fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera: &'pass wgpu::BindGroup,
        depth: &'pass wgpu::BindGroup,
        batches: &[Batch],
    ) {
        if batches.is_empty() {
            return;
        }
        pass.set_bind_group(0, camera, &[]);
        pass.set_bind_group(1, &self.bind_group, &[]);
        pass.set_bind_group(2, depth, &[]);
        for batch in batches {
            if batch.kind == Kind::Volume {
                // The fog blends its half-size march: nothing without it.
                let Some((_, fog, _)) = &self.fog else {
                    continue;
                };
                pass.set_bind_group(3, fog, &[]);
            }
            pass.set_pipeline(match batch.kind {
                Kind::Streak => &self.streak,
                Kind::Splash => &self.splash,
                Kind::Sprite => &self.sprite,
                Kind::SpriteAlpha => &self.sprite_alpha,
                Kind::Volume => &self.volume,
            });
            let vertices = match batch.kind {
                Kind::Volume => 3,
                Kind::Splash => 6 * SPLASH_PARTS,
                _ => 6,
            };
            pass.draw(0..vertices, batch.instances.clone());
        }
    }
}

/// The settled snow's half-size images for one scene size.
struct SnowImage {
    snow: wgpu::TextureView,
    guide: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    size: [u32; 2],
}

/// Half a scene's `size`, rounded up: one texel for each 2x2 block.
fn half_size(size: [u32; 2]) -> [u32; 2] {
    size.map(|edge| edge.div_ceil(2).max(1))
}

/// An image drawn into and then read, of `size` in `format`.
fn half_image(
    device: &wgpu::Device,
    label: &str,
    format: wgpu::TextureFormat,
    size: [u32; 2],
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// A pass drawing into `target` alone, loading or clearing it by `load`.
fn begin_pass<'encoder>(
    encoder: &'encoder mut wgpu::CommandEncoder,
    label: &str,
    target: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'encoder> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// The weather images as one array, each resized to [`IMAGE_SIZE`] with mips. Their
/// texels stay display values, as every effect image's do. A missing image becomes a
/// soft round puff.
fn image_array(
    device: &wgpu::Device,
    queue: &crate::frame_queue::FrameQueue,
    source: Option<(&sjk_vfs::VirtualFileSystem, &sjk_shader::ShaderCatalog)>,
) -> wgpu::TextureView {
    let layers = super::effects::Image::ALL.len() as u32;
    let levels = IMAGE_SIZE.ilog2() + 1;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("SJK weather images"),
        size: wgpu::Extent3d {
            width: IMAGE_SIZE,
            height: IMAGE_SIZE,
            depth_or_array_layers: layers,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, (_, path)) in super::effects::Image::ALL.iter().enumerate() {
        let loaded = source.and_then(|(vfs, shaders)| {
            crate::shader_image::load_shader_image(vfs, shaders, path)
                .map_err(|error| {
                    crate::log::progress(format_args!("weather: {path}: {error}"));
                })
                .ok()
        });
        let image = match loaded {
            Some(image) => image::imageops::resize(
                &image,
                IMAGE_SIZE,
                IMAGE_SIZE,
                image::imageops::FilterType::Triangle,
            ),
            None => puff(),
        };
        for (level, pixels) in crate::gpu_texture::box_mip_chain(&image).iter().enumerate() {
            let (width, height) = pixels.dimensions();
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                pixels.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

/// A white puff fading to its edge, in place of a missing image.
fn puff() -> image::RgbaImage {
    image::RgbaImage::from_fn(IMAGE_SIZE, IMAGE_SIZE, |x, y| {
        let centre = (IMAGE_SIZE as f32 - 1.0) * 0.5;
        let distance = ((x as f32 - centre).powi(2) + (y as f32 - centre).powi(2)).sqrt() / centre;
        let value = ((1.0 - distance).max(0.0).powi(2) * 255.0) as u8;
        image::Rgba([value, value, value, value])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_uniform_matches_the_shader_layout() {
        // Every member is a vec4 or an array of them: no padding rules can differ.
        assert_eq!(std::mem::size_of::<GpuCloud>(), (5 + 2 * BUCKETS) * 16);
        assert_eq!(
            std::mem::size_of::<GpuWeather>(),
            20 * 16 + super::super::effects::MAX_CLOUDS * std::mem::size_of::<GpuCloud>()
        );
        let shader = include_str!("weather.wgsl");
        assert!(shader.contains("array<vec4<f32>, 8>"));
        assert!(shader.contains("clouds: array<Cloud, 5>"));
        assert!(shader.contains(&format!("const SPLASH_PARTS: u32 = {SPLASH_PARTS}u;")));
        // The cover's column flags.
        use super::super::cover::Column;
        for (name, flag) in [
            ("SPLASH", Column::SPLASH),
            ("LIQUID", Column::LIQUID),
            ("VOID", Column::VOID),
            ("FLAG_BITS", super::super::cover::FLAG_BITS),
        ] {
            assert!(
                shader.contains(&format!("const {name}: u32 = {flag}u;")),
                "{name}"
            );
        }
        assert!(shader.contains(&format!(
            "const SKY_FLOOR_STEP: f32 = {:?};",
            super::super::cover::SKY_FLOOR_STEP
        )));
        assert!(shader.contains(&format!(
            "const SKY_FLOOR_BASE: f32 = {:?};",
            super::super::cover::SKY_FLOOR_BASE
        )));
    }

    /// Validate the shader, then specialise every entry point both ways and translate it
    /// for Vulkan (SPIR-V) and DX12 (HLSL), as wgpu does at pipeline creation.
    #[test]
    fn every_entry_point_translates_for_vulkan_and_dx12() {
        use wgpu::naga;
        use wgpu::naga::ShaderStage::{Fragment, Vertex};
        let source = include_str!("weather.wgsl");
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .unwrap_or_else(|error| panic!("{error:?}"));
        let entries = [
            (Vertex, "vertex_streak"),
            (Fragment, "fragment_streak"),
            (Vertex, "vertex_sprite"),
            (Fragment, "fragment_sprite"),
            (Vertex, "vertex_splash"),
            (Fragment, "fragment_splash"),
            (Vertex, "vertex_volume"),
            (Fragment, "fragment_volume"),
            (Fragment, "fragment_volume_half"),
            (Fragment, "fragment_wet"),
            (Fragment, "fragment_mirror_copy"),
        ];
        for (stage, entry) in entries {
            for additive in [0.0, 1.0] {
                let mut values = naga::back::PipelineConstants::default();
                values.insert("additive".to_owned(), additive);
                let (module, info) = naga::back::pipeline_constants::process_overrides(
                    &module,
                    &info,
                    Some((stage, entry)),
                    &values,
                )
                .unwrap_or_else(|error| panic!("{entry}: {error:?}"));
                naga::back::spv::write_vec(
                    &module,
                    &info,
                    &naga::back::spv::Options::default(),
                    Some(&naga::back::spv::PipelineOptions {
                        shader_stage: stage,
                        entry_point: entry.to_owned(),
                    }),
                )
                .unwrap_or_else(|error| panic!("{entry} SPIR-V: {error:?}"));
                let pipeline = naga::back::hlsl::PipelineOptions {
                    entry_point: Some((stage, entry.to_owned())),
                };
                naga::back::hlsl::Writer::new(
                    String::new(),
                    &naga::back::hlsl::Options::default(),
                    &pipeline,
                )
                .write(&module, &info, None)
                .unwrap_or_else(|error| panic!("{entry} HLSL: {error:?}"));
            }
        }
    }
}
