//! SMAA 1x (`r_fxaa 2`): Jimenez, Echevarria, Sousa and Gutierrez, "SMAA: Enhanced
//! Subpixel Morphological Antialiasing" (2012), from the reference implementation
//! (github.com/iryoku/smaa, MIT; its tables and licence in `assets/smaa`).
//!
//! Before the resolve, two passes at the resolve's input size: the edges of the scene's
//! display values ([`post_smaa.wgsl`](post_smaa.wgsl) `smaa_edges`, colour edges at the
//! Ultra preset's threshold) and, on the edge pixels only, the blending weights from each
//! edge's line shape (`smaa_weights`: line, diagonal and corner searches up to 32 pixels
//! away, the precomputed area and search tables). The resolve then blends each pixel with
//! its neighbours by those weights (`smaa_blend` in `post_aa.wgsl`), where FXAA would run.
use crate::frame_queue::FrameQueue;

/// The area table: RG8, 160x560, as the reference's `AreaTex.h`.
const AREA: &[u8] = include_bytes!("../assets/smaa/area.bin");
const AREA_SIZE: [u32; 2] = [160, 560];
/// The search table: R8, 64x16, as the reference's `SearchTex.h`.
const SEARCH: &[u8] = include_bytes!("../assets/smaa/search.bin");
const SEARCH_SIZE: [u32; 2] = [64, 16];

/// The edges and blending weights of one resolve, and the passes that draw them.
pub(super) struct Smaa {
    edges: wgpu::TextureView,
    weights: wgpu::TextureView,
    edge_pipeline: wgpu::RenderPipeline,
    weight_pipeline: wgpu::RenderPipeline,
    edge_bind: wgpu::BindGroup,
    weight_bind: wgpu::BindGroup,
}

/// What the edge pass reads, as the resolve binds it (`post_aa.wgsl`'s `sample_at`).
pub(super) struct Scene<'a> {
    pub(super) sample: &'a wgpu::TextureView,
    pub(super) sampler: &'a wgpu::Sampler,
    pub(super) controls: &'a wgpu::Buffer,
    pub(super) bloom: &'a wgpu::TextureView,
    pub(super) exposure: &'a wgpu::Buffer,
    /// The scene holds HDR values (`HDR_INPUT`).
    pub(super) hdr: bool,
    /// The scene is shown under the eye adaptation (`SCENE_EXPOSURE`).
    pub(super) exposed: bool,
}

fn target(
    device: &wgpu::Device,
    label: &str,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size[0].max(1),
            height: size[1].max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

/// A precomputed table of `bytes` a texel as a texture, `data` written ahead of the next
/// submission.
fn table(
    device: &wgpu::Device,
    queue: &FrameQueue,
    label: &str,
    size: [u32; 2],
    (format, bytes): (wgpu::TextureFormat, u32),
    data: &[u8],
) -> wgpu::TextureView {
    let texture = target(
        device,
        label,
        size,
        format,
        wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
    );
    queue.write_texture(
        texture.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size[0] * bytes),
            rows_per_image: Some(size[1]),
        },
        texture.size(),
    );
    texture.create_view(&Default::default())
}

impl Smaa {
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &FrameQueue,
        size: [u32; 2],
        scene: &Scene,
    ) -> Self {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let edges = target(
            device,
            "SJK SMAA edges",
            size,
            wgpu::TextureFormat::Rg8Unorm,
            usage,
        )
        .create_view(&Default::default());
        let weights = target(
            device,
            "SJK SMAA weights",
            size,
            wgpu::TextureFormat::Rgba8Unorm,
            usage,
        )
        .create_view(&Default::default());
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("SJK SMAA"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("post_aa.wgsl"),
                    include_str!("post_hdr.wgsl"),
                    include_str!("post_grade.wgsl"),
                    include_str!("post_smaa.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = |label, entry, format, constants: &[(&str, f64)]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants,
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let edge_pipeline = pipeline(
            "SJK SMAA edges",
            "smaa_edges",
            wgpu::TextureFormat::Rg8Unorm,
            &[
                ("HDR_INPUT", f64::from(u8::from(scene.hdr))),
                ("SCENE_EXPOSURE", f64::from(u8::from(scene.exposed))),
            ],
        );
        let weight_pipeline = pipeline(
            "SJK SMAA weights",
            "smaa_weights",
            wgpu::TextureFormat::Rgba8Unorm,
            &[],
        );
        let view = |binding, view| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        };
        let sampler = wgpu::BindGroupEntry {
            binding: 1,
            resource: wgpu::BindingResource::Sampler(scene.sampler),
        };
        let edge_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("SJK SMAA edges input"),
            layout: &edge_pipeline.get_bind_group_layout(0),
            entries: &[
                view(0, scene.sample),
                sampler.clone(),
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: scene.controls.as_entire_binding(),
                },
                view(3, scene.bloom),
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: scene.exposure.as_entire_binding(),
                },
            ],
        });
        let area = table(
            device,
            queue,
            "SJK SMAA area table",
            AREA_SIZE,
            (wgpu::TextureFormat::Rg8Unorm, 2),
            AREA,
        );
        let search = table(
            device,
            queue,
            "SJK SMAA search table",
            SEARCH_SIZE,
            (wgpu::TextureFormat::R8Unorm, 1),
            SEARCH,
        );
        let weight_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("SJK SMAA weights input"),
            layout: &weight_pipeline.get_bind_group_layout(0),
            entries: &[
                sampler,
                view(12, &edges),
                view(13, &area),
                view(14, &search),
            ],
        });
        Self {
            edges,
            weights,
            edge_pipeline,
            weight_pipeline,
            edge_bind,
            weight_bind,
        }
    }

    /// The blending weights the resolve reads at binding 15.
    pub(super) const fn weights(&self) -> &wgpu::TextureView {
        &self.weights
    }

    /// The edges, then the weights; both cleared first, as SMAA asks (a pixel without
    /// an edge writes nothing).
    pub(super) fn draw(&self, encoder: &mut wgpu::CommandEncoder) {
        for (label, view, pipeline, bind) in [
            (
                "SJK SMAA edges",
                &self.edges,
                &self.edge_pipeline,
                &self.edge_bind,
            ),
            (
                "SJK SMAA weights",
                &self.weights,
                &self.weight_pipeline,
                &self.weight_bind,
            ),
        ] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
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
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AREA, AREA_SIZE, SEARCH, SEARCH_SIZE};
    use wgpu::naga;

    #[test]
    fn the_program_validates_with_both_passes_and_the_resolve() {
        let source = concat!(
            include_str!("post_aa.wgsl"),
            include_str!("post_hdr.wgsl"),
            include_str!("post_grade.wgsl"),
            include_str!("post_smaa.wgsl")
        );
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
        let entries: Vec<&str> = module
            .entry_points
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        for entry in ["vs_main", "fs_main", "smaa_edges", "smaa_weights"] {
            assert!(entries.contains(&entry), "{entry}");
        }
        // The passes' bindings stay clear of the resolve's (0 to 11, the colour mood's last,
        // and 15).
        for binding in [
            "@binding(11) var<uniform> color_mood",
            "@binding(15) var smaa_weights_image",
            "@binding(12) var smaa_edges_image",
            "@binding(13) var smaa_area_image",
            "@binding(14) var smaa_search_image",
        ] {
            assert!(source.contains(binding), "{binding}");
        }
    }

    #[test]
    fn the_tables_are_the_reference_sizes() {
        assert_eq!(AREA.len(), (AREA_SIZE[0] * AREA_SIZE[1] * 2) as usize);
        assert_eq!(SEARCH.len(), (SEARCH_SIZE[0] * SEARCH_SIZE[1]) as usize);
    }
}
