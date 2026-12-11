//! GPU side of the live medals ([`crate::medals::model`]): each medal a screen asked for
//! this frame is drawn from its 3D model into a texture of its own, which the UI samples
//! where it names [`crate::medals::Medal::live`].
//!
//! A drawing is two passes: the model, four times multisampled with its depth, into a
//! scratch target shared by every medal (display values straight from the shader,
//! `medal_model.wgsl`, and beside them what of it shines: the lit parts and the
//! glints), resolved; then `finish` into the medal's own texture, which takes the
//! resolve's coverage back out of its colours (the UI blends straight alpha) and
//! spreads what shines into a halo round it. A texture is as large as the medal is
//! drawn ([`side_for`]), so it is sampled about one texel per pixel. Everything is made
//! the first time a medal is asked for, inside validation and out-of-memory scopes: a
//! failure turns the live medals off for the session (the pictures stand in) and is
//! logged once. Textures nobody asked for in [`IDLE`] are let go.

use crate::medals::Medal;
use crate::medals::model::{self, Pose, Shown};
use glam::{Mat4, Vec3};
use std::time::{Duration, Instant};

/// How long the targets are kept once no medal is asked for.
const IDLE: Duration = Duration::from_secs(10);
/// The smallest and largest side of a medal's texture, and the step sides round up to.
const MIN_SIDE: u32 = 128;
const MAX_SIDE: u32 = 1_024;
const SIDE_STEP: u32 = 64;
/// Samples per pixel of the model pass.
const SAMPLES: u32 = 4;
/// The camera's vertical field of view, degrees: narrow, so the medal is seen almost
/// flat, as the pictures show it.
const FIELD_OF_VIEW: f32 = 16.0;
/// Where the medallion turns back at its top (its bail), model units above its middle.
const BAIL_Y: f32 = 1.07;
/// The tone mapping's exposure.
const EXPOSURE: f32 = 1.2;
/// How strong the lit parts are against their colour.
const EMISSION: f32 = 3.2;
/// The halo round what shines: its reach in texels, and its strength.
const GLOW_REACH: f32 = 14.0;
const GLOW_STRENGTH: f32 = 2.4;
const COLOR_FORMAT: wgpu::TextureFormat = crate::ui_target::TEXTURE_FORMAT;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The model pass's uniforms (`medal_model.wgsl`'s `Medal`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    medallion: [[f32; 4]; 4],
    ribbon: [[f32; 4]; 4],
    eye: [f32; 4],
    light: [f32; 4],
    glow: [f32; 4],
    shown: [f32; 4],
}

/// What a drawing frames.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Framing {
    /// The whole medal on its ribbon, as `assets/medals/<id>.png`.
    Whole,
    /// The medallion alone, filling the square, as `<id>_small.png` (only the
    /// pictures' world shot draws it).
    #[cfg_attr(not(test), allow(dead_code))]
    Medallion,
}

/// Half the side of the medallion-alone square, model units (the medallion's radius 1
/// and its lugs and bevels).
const MEDALLION_HALF: f32 = 1.08;

/// The texture side for a medal drawn `pixels` across.
pub(crate) fn side_for(pixels: f32) -> u32 {
    let side = pixels.max(1.0).ceil() as u32;
    side.div_ceil(SIDE_STEP)
        .saturating_mul(SIDE_STEP)
        .clamp(MIN_SIDE, MAX_SIDE)
}

/// The model pass's uniforms for `medal` in `pose`.
fn uniforms(medal: Medal, pose: &Pose, framing: Framing) -> Uniforms {
    let span = match framing {
        Framing::Whole => model::frame(),
        Framing::Medallion => model::FrameSpan {
            centre_y: 0.0,
            half: MEDALLION_HALF,
        },
    };
    let half_angle = (FIELD_OF_VIEW * 0.5).to_radians();
    let distance = span.half / half_angle.tan();
    let target = Vec3::new(0.0, span.centre_y, 0.0);
    let eye = target + Vec3::Z * distance;
    let view = glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y);
    let projection = glam::camera::rh::proj::directx::perspective(
        FIELD_OF_VIEW.to_radians(),
        1.0,
        distance - 3.0,
        distance + 3.0,
    );
    let bail = Vec3::new(0.0, BAIL_Y, 0.0);
    let medallion = Mat4::from_translation(bail)
        * Mat4::from_rotation_x(-pose.tilt)
        * Mat4::from_translation(-bail)
        * Mat4::from_rotation_y(pose.turn);
    let ribbon = Mat4::from_rotation_y(pose.sway);
    let glow = medal.glow();
    let linear = |value: f32| value.powf(2.2);
    // The band runs from left of the whole medal to right of it.
    let [across, strength] = pose.sweep;
    Uniforms {
        view_proj: (projection * view).to_cols_array_2d(),
        medallion: medallion.to_cols_array_2d(),
        ribbon: ribbon.to_cols_array_2d(),
        eye: [eye.x, eye.y, eye.z, EXPOSURE],
        light: [
            -2.6 + 5.2 * across,
            strength.max(0.0),
            pose.lamp.clamp(0.0, 1.0),
            pose.seconds,
        ],
        glow: [linear(glow.r), linear(glow.g), linear(glow.b), EMISSION],
        shown: [
            f32::from(u8::from(framing == Framing::Whole)),
            0.0,
            0.0,
            0.0,
        ],
    }
}

/// The pipelines and each medal's uniforms, made once.
struct Pipelines {
    model: wgpu::RenderPipeline,
    finish: wgpu::RenderPipeline,
    finish_layout: wgpu::BindGroupLayout,
    uniforms: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    finish_uniforms: wgpu::Buffer,
}

/// A medal's mesh on the GPU.
struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

/// The model pass's targets, shared by every medal.
struct Scratch {
    side: u32,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolve: wgpu::TextureView,
    /// What shines, multisampled, and resolved for `finish`.
    shine: wgpu::TextureView,
    shine_resolve: wgpu::TextureView,
    finish_group: wgpu::BindGroup,
}

/// A medal's own texture and its UI binding.
struct Display {
    side: u32,
    /// Read back by the tests; the view keeps it alive in the game.
    #[cfg_attr(not(test), allow(dead_code))]
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
}

/// The live medals' renderer.
pub(super) struct MedalModels {
    pipelines: Option<Pipelines>,
    failed: bool,
    meshes: Vec<Option<GpuMesh>>,
    scratch: Option<Scratch>,
    displays: Vec<Option<Display>>,
    last_asked: Option<Instant>,
}

impl MedalModels {
    pub(super) fn new() -> Self {
        Self {
            pipelines: None,
            failed: false,
            meshes: (0..Medal::COUNT).map(|_| None).collect(),
            scratch: None,
            displays: (0..Medal::COUNT).map(|_| None).collect(),
            last_asked: None,
        }
    }

    /// The UI binding of `medal`'s live texture, once it has been drawn.
    pub(super) fn group(&self, medal: Medal) -> Option<&wgpu::BindGroup> {
        self.displays[medal.index()]
            .as_ref()
            .map(|display| &display.group)
    }

    /// Draw the medals asked for since the last frame ([`model::take`]) into their
    /// textures, the UI's `layout` and `sampler` binding each.
    pub(super) fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        encoder: &mut wgpu::CommandEncoder,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
    ) {
        let shown = model::take();
        let now = Instant::now();
        if shown.iter().all(Option::is_none) {
            if self
                .last_asked
                .is_some_and(|asked| now.duration_since(asked) > IDLE)
            {
                self.scratch = None;
                self.displays.iter_mut().for_each(|display| *display = None);
                self.last_asked = None;
            }
            return;
        }
        self.last_asked = Some(now);
        if self.failed {
            return;
        }
        let made = crate::gpu_guard::capture(device, || {
            self.make(device, queue, layout, sampler, &shown);
        });
        if let Err(error) = made {
            self.fail(&error.to_string());
            return;
        }
        for medal in Medal::ALL {
            if let Some(shown) = shown[medal.index()] {
                self.draw(
                    queue,
                    encoder,
                    medal,
                    &uniforms(medal, &shown.pose, Framing::Whole),
                );
            }
        }
    }

    fn fail(&mut self, error: &str) {
        crate::log::progress(format_args!(
            "warning: 3D medals off, the pictures stand in: {error}"
        ));
        self.failed = true;
        self.pipelines = None;
        self.scratch = None;
        self.displays.iter_mut().for_each(|display| *display = None);
    }

    /// Make what drawing `shown` needs and is not made yet.
    fn make(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        shown: &[Option<Shown>; Medal::COUNT],
    ) {
        if self.pipelines.is_none() {
            self.pipelines = Some(Pipelines::new(device));
        }
        let Some(pipelines) = &self.pipelines else {
            return;
        };
        let largest = shown
            .iter()
            .flatten()
            .map(|shown| side_for(shown.side))
            .max()
            .unwrap_or(MIN_SIDE);
        if self
            .scratch
            .as_ref()
            .is_none_or(|scratch| scratch.side < largest)
        {
            self.scratch = Some(Scratch::new(device, pipelines, largest));
        }
        for medal in Medal::ALL {
            let Some(shown) = shown[medal.index()] else {
                continue;
            };
            if self.meshes[medal.index()].is_none() {
                self.meshes[medal.index()] = GpuMesh::new(device, queue, medal);
            }
            let side = side_for(shown.side);
            let display = &mut self.displays[medal.index()];
            if display.as_ref().is_none_or(|display| display.side != side) {
                *display = Some(Display::new(device, layout, sampler, side));
            }
        }
    }

    /// Record `medal`'s two passes.
    fn draw(
        &self,
        queue: &crate::frame_queue::FrameQueue,
        encoder: &mut wgpu::CommandEncoder,
        medal: Medal,
        uniforms: &Uniforms,
    ) {
        let (Some(pipelines), Some(scratch), Some(mesh), Some(display)) = (
            &self.pipelines,
            &self.scratch,
            &self.meshes[medal.index()],
            &self.displays[medal.index()],
        ) else {
            return;
        };
        let (buffer, group) = &pipelines.uniforms[medal.index()];
        queue.write_buffer(buffer, 0, bytemuck::bytes_of(uniforms));
        let side = display.side as f32;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("SJK medal model"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &scratch.color,
                        resolve_target: Some(&scratch.resolve),
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Discard,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &scratch.shine,
                        resolve_target: Some(&scratch.shine_resolve),
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Discard,
                        },
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &scratch.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_viewport(0.0, 0.0, side, side, 0.0, 1.0);
            pass.set_scissor_rect(0, 0, display.side, display.side);
            pass.set_pipeline(&pipelines.model);
            pass.set_bind_group(0, group, &[]);
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..mesh.count, 0, 0..1);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("SJK medal model finish"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &display.view,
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
        pass.set_pipeline(&pipelines.finish);
        pass.set_bind_group(0, &scratch.finish_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl Pipelines {
    fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("SJK medal model"),
            source: wgpu::ShaderSource::Wgsl(include_str!("medal_model.wgsl").into()),
        });
        let uniform_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let model_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("SJK medal model layout"),
            entries: &[uniform_entry(0)],
        });
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                multisampled: false,
                view_dimension: wgpu::TextureViewDimension::D2,
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
            },
            count: None,
        };
        let finish_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("SJK medal finish layout"),
            entries: &[texture_entry(1), uniform_entry(2), texture_entry(3)],
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x3,
            1 => Snorm8x4,
            2 => Unorm8x4,
            3 => Unorm8x4,
            4 => Float16x2,
        ];
        let model = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("SJK medal model"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: None,
                    bind_group_layouts: &[Some(&model_layout)],
                    immediate_size: 0,
                }),
            ),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: model::VERTEX_BYTES as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: COLOR_FORMAT,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: COLOR_FORMAT,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
            }),
            // Both faces: the ribbon's and the star's open shells show from behind as
            // the medal turns.
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        let finish = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("SJK medal model finish"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: None,
                    bind_group_layouts: &[Some(&finish_layout)],
                    immediate_size: 0,
                }),
            ),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("finish_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("finish_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform_buffer = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let uniforms = Medal::ALL
            .iter()
            .map(|_| {
                let buffer = uniform_buffer(
                    "SJK medal model uniforms",
                    std::mem::size_of::<Uniforms>() as u64,
                );
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("SJK medal model uniforms"),
                    layout: &model_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    }],
                });
                (buffer, group)
            })
            .collect();
        Self {
            model,
            finish,
            finish_layout,
            uniforms,
            finish_uniforms: wgpu::util::DeviceExt::create_buffer_init(
                device,
                &wgpu::util::BufferInitDescriptor {
                    label: Some("SJK medal finish uniforms"),
                    contents: bytemuck::cast_slice(&[GLOW_REACH, GLOW_STRENGTH, 0.0, 0.0]),
                    usage: wgpu::BufferUsages::UNIFORM,
                },
            ),
        }
    }
}

impl GpuMesh {
    fn new(
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        medal: Medal,
    ) -> Option<Self> {
        let Some(mesh) = medal.model() else {
            crate::log::progress(format_args!(
                "warning: medal {}: its model does not read, its picture stands in",
                medal.id()
            ));
            return None;
        };
        let buffer = |label, bytes: &[u8], usage| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                // Copies are whole multiples of four bytes.
                size: (bytes.len() as u64).next_multiple_of(4),
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let mut padded = bytes.to_vec();
            padded.resize(bytes.len().next_multiple_of(4), 0);
            queue.write_buffer(&buffer, 0, &padded);
            buffer
        };
        Some(Self {
            vertices: buffer(
                "SJK medal model vertices",
                mesh.vertices,
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                "SJK medal model indices",
                mesh.indices,
                wgpu::BufferUsages::INDEX,
            ),
            count: mesh.index_count,
        })
    }
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    side: u32,
    format: wgpu::TextureFormat,
    samples: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    make_texture(device, label, side, format, samples, usage)
        .create_view(&wgpu::TextureViewDescriptor::default())
}

fn make_texture(
    device: &wgpu::Device,
    label: &str,
    side: u32,
    format: wgpu::TextureFormat,
    samples: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

impl Scratch {
    fn new(device: &wgpu::Device, pipelines: &Pipelines, side: u32) -> Self {
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let color = texture(
            device,
            "SJK medal model colour",
            side,
            COLOR_FORMAT,
            SAMPLES,
            attachment,
        );
        let depth = texture(
            device,
            "SJK medal model depth",
            side,
            DEPTH_FORMAT,
            SAMPLES,
            attachment,
        );
        let resolve = texture(
            device,
            "SJK medal model resolve",
            side,
            COLOR_FORMAT,
            1,
            attachment | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let shine = texture(
            device,
            "SJK medal model shine",
            side,
            COLOR_FORMAT,
            SAMPLES,
            attachment,
        );
        let shine_resolve = texture(
            device,
            "SJK medal model shine resolve",
            side,
            COLOR_FORMAT,
            1,
            attachment | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let finish_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("SJK medal finish"),
            layout: &pipelines.finish_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&resolve),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: pipelines.finish_uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&shine_resolve),
                },
            ],
        });
        Self {
            side,
            color,
            depth,
            resolve,
            shine,
            shine_resolve,
            finish_group,
        }
    }
}

impl Display {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        side: u32,
    ) -> Self {
        let texture = make_texture(
            device,
            "SJK medal live",
            side,
            COLOR_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("SJK medal live UI"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        Self {
            side,
            texture,
            view,
            group,
        }
    }
}

impl MedalModels {
    /// `medal` drawn in `pose` with `framing` into a `side` square, read back (the
    /// pictures in `assets/medals` are made this way: `world_shot_medal_models.rs`).
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn picture(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        medal: Medal,
        pose: Pose,
        framing: Framing,
        side: u32,
    ) -> image::RgbaImage {
        let mut shown = [None; Medal::COUNT];
        shown[medal.index()] = Some(Shown {
            pose,
            side: side as f32,
        });
        self.make(device, queue, layout, sampler, &shown);
        let display = self.displays[medal.index()].as_ref().expect("its texture");
        assert_eq!(display.side, side, "a side on the texture steps");
        let mut encoder = device.create_command_encoder(&Default::default());
        self.draw(queue, &mut encoder, medal, &uniforms(medal, &pose, framing));
        let row = (side * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SJK medal picture read back"),
            size: u64::from(row * side),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            display.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(side),
                },
            },
            wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let data = slice.get_mapped_range().expect("the read back");
        let mut image = image::RgbaImage::new(side, side);
        for y in 0..side {
            let from = (y * row) as usize;
            image.as_mut()[(y * side * 4) as usize..((y + 1) * side * 4) as usize]
                .copy_from_slice(&data[from..from + (side * 4) as usize]);
        }
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_texture_is_about_as_large_as_the_medal_is_drawn() {
        assert_eq!(side_for(340.0), 384);
        assert_eq!(side_for(400.0), 448);
        assert_eq!(side_for(20.0), MIN_SIDE);
        assert_eq!(side_for(5_000.0), MAX_SIDE);
        assert_eq!(side_for(f32::NAN), MIN_SIDE);
    }

    /// The camera frames the pictures' square: the medallion's middle and edge land
    /// where `award::MEDALLION` says, facing.
    #[test]
    fn the_camera_frames_the_medal_as_its_picture() {
        let u = uniforms(Medal::Tester, &Pose::STILL, Framing::Whole);
        let view_proj = Mat4::from_cols_array_2d(&u.view_proj);
        let to_picture = |point: Vec3| {
            let clip = view_proj * point.extend(1.0);
            let ndc = clip / clip.w;
            [ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5]
        };
        let [x, y] = to_picture(Vec3::ZERO);
        let [mx, my] = crate::medal_popup::award::MEDALLION;
        assert!((x - mx).abs() < 1e-4 && (y - my).abs() < 1e-4, "{x} {y}");
        let [edge, _] = to_picture(Vec3::X);
        let radius = crate::medal_popup::award::MEDALLION_RADIUS;
        assert!((edge - mx - radius).abs() < 1e-3, "{edge}");
    }
}
