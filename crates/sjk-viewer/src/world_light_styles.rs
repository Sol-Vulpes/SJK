//! Light styles on the world's lightmap pages while the map runs.
//!
//! The map loads with every styled surface drawn from a composed block of its own, its
//! styles at full strength (`sjk_bsp::Bsp::compose_light_styles`,
//! [`crate::lightmap_styles`]). The server then says what each style is
//! (`CS_LIGHT_STYLES`): a switchable light that starts off is `"a"`, one switched on
//! again is `"z"` or its pattern, and patterns such as flicker step every 50 ms
//! (`CG_RunLightStyles`, `cg_light.c:52-79`). Each frame the colours are worked out
//! again and, when one a block uses changed, the blocks are composed again on the GPU:
//! each block's own light and its styles' light sit in a source array per page, uploaded
//! once at load, and a small pass at the start of the frame
//! ([`super::Runtime::encode_light_styles`]) draws every block's sum over its page, the
//! bytes `StyledBlock::compose` gives. Until 30/11/2026 the blocks were composed on the
//! processor and uploaded whole at each change: Expedition's torches (1250 surfaces,
//! 685,415 texels) cost 3 ms of the render thread 20 times a second on a fast PC, a
//! stutter every few frames on a slow one. Vertex-lit surfaces keep the light they
//! loaded with.

use sjk_bsp::{Bsp, LightStyleLayers, MAX_LIGHT_STYLES, StyleColors, WHITE_STYLES};
use sjk_game_jka::worldspawn::CS_LIGHT_STYLES;
use sjk_protocol::GameState;
use std::collections::HashMap;

/// A block's further lightmap slots: the source array's layers after its own light.
const SLOTS: usize = 3;
/// The source arrays' format: the bytes as they are, read back exactly.
const SOURCE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// The view the pages are drawn through: their sRGB texels as plain bytes.
const TARGET: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// One block to compose: where it is on its page and the styles of its slots
/// (`u32::MAX` for an empty slot).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    origin: [u32; 2],
    size: [u32; 2],
    styles: [u32; 4],
}

/// One page with styled blocks: the view drawn into, its sources and its blocks.
struct Page {
    target: wgpu::TextureView,
    group: wgpu::BindGroup,
    instances: std::ops::Range<u32>,
}

/// The composed blocks of the loaded world and the colours they show.
pub(crate) struct Live {
    layers: LightStyleLayers,
    applied: StyleColors,
    /// The colours changed since the pages were last drawn.
    pending: bool,
    pipeline: wgpu::RenderPipeline,
    colors: wgpu::Buffer,
    instances: wgpu::Buffer,
    pages: Vec<Page>,
}

/// A styled lightmap page: sampled as sRGB like the others, drawn into as bytes.
pub(crate) fn create_page(
    device: &wgpu::Device,
    queue: &crate::frame_queue::FrameQueue,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("SJK Q3 stage lightmap"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[TARGET],
    });
    queue.write_texture(
        texture.as_image_copy(),
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// The style colours packed for the shader: RGB in the low bytes of a word each.
fn packed(colors: &StyleColors) -> [u32; MAX_LIGHT_STYLES] {
    colors.map(|[r, g, b]| u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
}

/// Each page's sources: the blocks' own light (layer 0) and their slots' style light
/// (layers 1-3), RGBA laid out as the page; with the blocks' instances.
fn sources(
    layers: &LightStyleLayers,
    blocks: &[usize],
    size: [u32; 2],
) -> (Vec<u8>, Vec<Instance>) {
    let plane = (size[0] * size[1] * 4) as usize;
    let mut sources = vec![0_u8; plane * (1 + SLOTS)];
    let mut instances = Vec::with_capacity(blocks.len());
    for &index in blocks {
        let block = &layers.blocks()[index];
        let mut styles = [u32::MAX; 4];
        let lights = std::iter::once(block.base())
            .chain(block.styles().iter().map(|(_, light)| &light[..]))
            .take(1 + SLOTS);
        for (layer, rgb) in lights.enumerate() {
            if layer > 0 {
                styles[layer - 1] = u32::from(block.styles()[layer - 1].0);
            }
            for (row, line) in rgb.chunks_exact(block.size[0] as usize * 3).enumerate() {
                let y = block.origin[1] as usize + row;
                for (column, texel) in line.chunks_exact(3).enumerate() {
                    let x = block.origin[0] as usize + column;
                    let at = plane * layer + (y * size[0] as usize + x) * 4;
                    sources[at..at + 4].copy_from_slice(&[texel[0], texel[1], texel[2], 255]);
                }
            }
        }
        instances.push(Instance {
            origin: block.origin,
            size: block.size,
            styles,
        });
    }
    (sources, instances)
}

impl Live {
    /// The pages the composed blocks are on and their sources; `None` for a map without
    /// styles.
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        bsp: &Bsp,
        lightmaps: &HashMap<i32, wgpu::TextureView>,
    ) -> Option<Self> {
        let layers = bsp.render().light_style_layers()?.clone();
        let colors = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SJK light style colours"),
            size: (MAX_LIGHT_STYLES * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("SJK light style sources"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline = pipeline(device, &layout);
        let mut by_page: Vec<(usize, Vec<usize>)> = Vec::new();
        for (index, block) in layers.blocks().iter().enumerate() {
            match by_page.iter_mut().find(|(page, _)| *page == block.page) {
                Some((_, blocks)) => blocks.push(index),
                None => by_page.push((block.page, vec![index])),
            }
        }
        let mut instances = Vec::new();
        let mut pages = Vec::new();
        for (page, blocks) in by_page {
            let Some(view) = i32::try_from(page)
                .ok()
                .and_then(|page| lightmaps.get(&page))
            else {
                continue;
            };
            let texture = view.texture();
            let (data, page_instances) =
                sources(&layers, &blocks, [texture.width(), texture.height()]);
            let size = wgpu::Extent3d {
                width: texture.width(),
                height: texture.height(),
                depth_or_array_layers: (1 + SLOTS) as u32,
            };
            let source = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("SJK light style sources"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SOURCE,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                source.as_image_copy(),
                &data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.width * 4),
                    rows_per_image: Some(size.height),
                },
                size,
            );
            let source_view = source.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("SJK light style sources"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: colors.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&source_view),
                    },
                ],
            });
            let first = instances.len() as u32;
            instances.extend(page_instances);
            pages.push(Page {
                target: texture.create_view(&wgpu::TextureViewDescriptor {
                    format: Some(TARGET),
                    ..Default::default()
                }),
                group,
                instances: first..instances.len() as u32,
            });
        }
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SJK light style blocks"),
            size: (std::mem::size_of::<Instance>() * instances.len().max(1)) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&instance_buffer, 0, bytemuck::cast_slice(&instances));
        Some(Self {
            layers,
            applied: WHITE_STYLES,
            pending: false,
            pipeline,
            colors,
            instances: instance_buffer,
            pages,
        })
    }

    /// Take `colors` for the next frame's pass when a colour a block uses changed.
    fn show(&mut self, queue: &crate::frame_queue::FrameQueue, colors: &StyleColors) {
        if self.layers.same_light(&self.applied, colors) {
            return;
        }
        self.applied = *colors;
        queue.write_buffer(&self.colors, 0, bytemuck::cast_slice(&packed(colors)));
        self.pending = true;
    }

    /// Draw the pages again with the colours [`Self::show`] took, if they changed.
    fn encode(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if !std::mem::take(&mut self.pending) {
            return;
        }
        for page in &self.pages {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("SJK light styles"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &page.target,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &page.group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, page.instances.clone());
        }
    }
}

fn pipeline(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("SJK light styles"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("SJK light styles"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("SJK light styles"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Uint32x2, 1 => Uint32x2, 2 => Uint32x4
                ],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: TARGET,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: crate::pipeline_cache::of(device).as_ref(),
    })
}

/// `StyledBlock::compose` per texel: the block's own light plus each style's light
/// times its colour, `(texel × colour + 127) / 255`, clamped to a byte.
const SHADER: &str = r"
@group(0) @binding(0) var<uniform> colors: array<vec4<u32>, 16>;
@group(0) @binding(1) var sources: texture_2d_array<f32>;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) styles: vec4<u32>,
};

@vertex
fn vs_main(
    @builtin(vertex_index) corner: u32,
    @location(0) origin: vec2<u32>,
    @location(1) size: vec2<u32>,
    @location(2) styles: vec4<u32>,
) -> Out {
    let at = vec2<f32>(origin) + vec2<f32>(f32(corner & 1u), f32(corner >> 1u)) * vec2<f32>(size);
    let page = vec2<f32>(textureDimensions(sources));
    var out: Out;
    out.position = vec4<f32>(at.x / page.x * 2.0 - 1.0, 1.0 - at.y / page.y * 2.0, 0.0, 1.0);
    out.styles = styles;
    return out;
}

fn bytes(texel: vec4<f32>) -> vec3<u32> {
    return vec3<u32>(round(texel.rgb * 255.0));
}

fn color(style: u32) -> vec3<u32> {
    let word = colors[style / 4u][style % 4u];
    return vec3<u32>(word & 255u, (word >> 8u) & 255u, (word >> 16u) & 255u);
}

@fragment
fn fs_main(in: Out) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.position.xy);
    var sum = bytes(textureLoad(sources, at, 0, 0));
    for (var slot = 0u; slot < 3u; slot = slot + 1u) {
        let style = in.styles[slot];
        if (style < 64u) {
            let light = bytes(textureLoad(sources, at, i32(slot + 1u), 0));
            sum = sum + (light * color(style) + vec3<u32>(127u)) / 255u;
        }
    }
    return vec4<f32>(vec3<f32>(min(sum, vec3<u32>(255u))) / 255.0, 1.0);
}
";

/// The style colours `game` gives at `time` (ms).
fn colors(game: &GameState, time: i32) -> StyleColors {
    sjk_bsp::style_colors(
        |style, channel| {
            game.config_string(CS_LIGHT_STYLES + style * 3 + channel)
                .unwrap_or_default()
        },
        time,
    )
}

impl super::Runtime {
    /// Light the composed lightmap blocks as `game` says at `time` (ms): the colours
    /// for the frame's pass ([`Self::encode_light_styles`]).
    pub(crate) fn update_light_styles(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        game: &GameState,
        time: i32,
    ) {
        if let Some(live) = self.light_styles.as_mut() {
            live.show(queue, &colors(game, time));
        }
    }

    /// Compose the styled blocks again at the start of the frame when their colours
    /// changed, before anything samples them.
    pub(crate) fn encode_light_styles(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if let Some(live) = self.light_styles.as_mut() {
            live.encode(encoder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pass gives `StyledBlock::compose`'s bytes for every block of a styled map
    /// (`SJK_STYLE_MAP`, Expedition by default) under colours that differ per style.
    /// Skipped without a GPU adapter or the game data named by `JKA_GAME_DATA`.
    #[test]
    fn the_gpu_sum_matches_the_processors() {
        let Some(game_data) = std::env::var_os("JKA_GAME_DATA") else {
            eprintln!("JKA_GAME_DATA is not set; skipped");
            return;
        };
        let map = std::env::var("SJK_STYLE_MAP").unwrap_or_else(|_| "maps/expedition.bsp".into());
        let Ok((bsp, _vfs)) = crate::assets::load_bsp(std::path::Path::new(&game_data), &map)
        else {
            eprintln!("{map} not found; skipped");
            return;
        };
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
            eprintln!("no GPU adapter; skipped");
            return;
        };
        let (device, raw) =
            pollster::block_on(adapter.request_device(&Default::default())).expect("device");
        let queue = crate::frame_queue::FrameQueue::new(raw);
        let layers = bsp
            .render()
            .light_style_layers()
            .expect("a styled map")
            .clone();
        let mut lightmaps = HashMap::new();
        for index in 0..bsp.render().lightmap_count() {
            let Some(lightmap) = bsp.render().lightmap(index) else {
                continue;
            };
            let rgba: Vec<u8> = lightmap
                .rgb
                .chunks_exact(3)
                .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
                .collect();
            lightmaps.insert(
                index as i32,
                create_page(&device, &queue, lightmap.width, lightmap.height, &rgba),
            );
        }
        let mut live = Live::new(&device, &queue, &bsp, &lightmaps).expect("styled");
        let mut colors = WHITE_STYLES;
        for (style, color) in colors.iter_mut().enumerate() {
            *color = [
                (style * 37 % 256) as u8,
                (style * 91 % 256) as u8,
                (style * 13 % 256) as u8,
            ];
        }
        live.show(&queue, &colors);
        let mut encoder = device.create_command_encoder(&Default::default());
        live.encode(&mut encoder);
        assert!(!live.pending, "drawn once");
        let mut pages: Vec<usize> = layers.blocks().iter().map(|block| block.page).collect();
        pages.sort_unstable();
        pages.dedup();
        let mut reads = HashMap::new();
        for &page in &pages {
            let texture = lightmaps[&(page as i32)].texture().clone();
            let row = (texture.width() * 4).div_ceil(256) * 256;
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(row * texture.height()),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row),
                        rows_per_image: None,
                    },
                },
                texture.size(),
            );
            reads.insert(page, (buffer, row));
        }
        queue.submit([encoder.finish()]);
        for (buffer, _) in reads.values() {
            buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        }
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let mut texels = 0;
        for block in layers.blocks() {
            let (buffer, row) = &reads[&block.page];
            let data = buffer.slice(..).get_mapped_range().expect("mapped");
            let want = block.compose(&colors);
            for y in 0..block.size[1] as usize {
                for x in 0..block.size[0] as usize {
                    let at = (block.origin[1] as usize + y) * *row as usize
                        + (block.origin[0] as usize + x) * 4;
                    let expected = &want[(y * block.size[0] as usize + x) * 3..][..3];
                    assert_eq!(
                        &data[at..at + 3],
                        expected,
                        "page {} texel {x},{y}",
                        block.page
                    );
                    texels += 1;
                }
            }
        }
        eprintln!("{map}: {texels} styled texels match");
    }
}
