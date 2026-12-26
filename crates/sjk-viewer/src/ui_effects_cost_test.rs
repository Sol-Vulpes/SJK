//! What each SJK UI effect costs the GPU (`docs/sjk-ui.md`, "Effects"): drawn through the
//! UI's own shape renderer ([`crate::ui_renderer::ShapeRenderer`]) offscreen at 1920x1080,
//! each effect once over the whole picture and once at the size a menu would give it,
//! timed with timestamp queries against a plain translucent rectangle of the same size.
//! Prints microseconds per frame. Ignored: it needs a GPU adapter with timestamp
//! queries (no game data).
//!
//! Run: `cargo test --release -p sjk-viewer ui_effects_gpu_cost -- --ignored --nocapture`.

use crate::ui_renderer::ShapeRenderer;
use sjk_ui::{Color, DrawCommand, DrawList, Effect, EffectKind, Rect};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
/// Draws of the list inside one timed pass.
const REPEATS: u32 = 10;
/// Timed passes per case; the median is kept.
const SAMPLES: u32 = 21;

fn effect(kind: EffectKind, rect: Rect) -> DrawCommand {
    DrawCommand::Effect {
        rect,
        effect: Effect {
            kind,
            // The shimmer only shows mid-sweep.
            time: if kind == EffectKind::Shimmer {
                sjk_ui::SHIMMER_SWEEP * 0.5
            } else {
                1.7
            },
            colour: [1.0, 0.78, 0.24],
            radius: if matches!(
                kind,
                EffectKind::MovingBorder | EffectKind::Shimmer | EffectKind::Ripple
            ) {
                rect.height.min(rect.width) * 0.5
            } else {
                14.0
            },
            focus: match kind {
                EffectKind::Lamp => [rect.height * 0.2, rect.width * 0.3],
                EffectKind::GlowEdge => [rect.width * 0.9, rect.height * 0.5],
                EffectKind::Ripple => [rect.width * 0.3, rect.height * 0.6],
                _ => [rect.width * 0.4, rect.height * 0.45],
            },
            // The ripple halfway out; the others fully held.
            amount: if kind == EffectKind::Ripple { 0.5 } else { 1.0 },
            alpha: 1.0,
        },
    }
}

#[test]
#[ignore = "requires an available GPU with timestamp queries; uses no installed game assets"]
fn ui_effects_gpu_cost() {
    let gpu = pollster::block_on(crate::gpu_context::Context::new(None, None)).unwrap();
    let device = &gpu.device;
    let queue = &gpu.queue;
    assert!(
        device.features().contains(wgpu::Features::TIMESTAMP_QUERY),
        "the adapter has no timestamp queries"
    );
    println!("GPU {} ({})", gpu.adapter_name, gpu.adapter_backend);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut shapes = ShapeRenderer::new(device, queue, format, crate::DepthTarget::FORMAT);
    let extent = wgpu::Extent3d {
        width: WIDTH,
        height: HEIGHT,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: crate::DepthTarget::FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth.create_view(&Default::default());
    let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
        label: None,
        ty: wgpu::QueryType::Timestamp,
        count: 2 * SAMPLES,
    });
    let resolve = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(2 * SAMPLES) * 8,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: resolve.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let tick_us = f64::from(queue.get_timestamp_period()) * 1e-3;
    let viewport = [WIDTH as f32, HEIGHT as f32];

    // Median GPU microseconds of drawing `command` once.
    let mut measure_all = |commands: &[DrawCommand]| -> f64 {
        let mut list = DrawList::new(commands.len().max(1));
        for command in commands {
            let _ = list.push(*command);
        }
        shapes.prepare_layers(queue, [&list], viewport);
        let frame = |encoder: &mut wgpu::CommandEncoder, sample: Option<u32>| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: sample.map(|sample| wgpu::RenderPassTimestampWrites {
                    query_set: &queries,
                    beginning_of_pass_write_index: Some(2 * sample),
                    end_of_pass_write_index: Some(2 * sample + 1),
                }),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for _ in 0..REPEATS {
                shapes.draw(&mut pass);
            }
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        for _ in 0..3 {
            frame(&mut encoder, None);
        }
        queue.submit([encoder.finish()]);
        for sample in 0..SAMPLES {
            let mut encoder = device.create_command_encoder(&Default::default());
            frame(&mut encoder, Some(sample));
            queue.submit([encoder.finish()]);
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&queries, 0..2 * SAMPLES, &resolve, 0);
        encoder.copy_buffer_to_buffer(&resolve, 0, &read, 0, resolve.size());
        queue.submit([encoder.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.unwrap());
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let stamps: Vec<u64> =
            bytemuck::cast_slice(&read.slice(..).get_mapped_range().unwrap()).to_vec();
        read.unmap();
        let mut times: Vec<f64> = stamps
            .chunks(2)
            .map(|pair| pair[1].saturating_sub(pair[0]) as f64 * tick_us / f64::from(REPEATS))
            .collect();
        times.sort_by(f64::total_cmp);
        times[times.len() / 2]
    };

    let mut measure = |command: DrawCommand| measure_all(&[command]);
    let full = Rect::new(0.0, 0.0, viewport[0], viewport[1]);
    let plain = |rect: Rect| DrawCommand::SolidRect {
        rect,
        color: Color::new(1.0, 0.8, 0.3, 0.3),
    };
    // The size each would have in a menu: a title's area, a panel, a tile, a button.
    let sizes = [
        (EffectKind::Lamp, Rect::new(560.0, 80.0, 800.0, 360.0)),
        (EffectKind::Meteors, Rect::new(100.0, 170.0, 800.0, 500.0)),
        (EffectKind::Spotlight, Rect::new(700.0, 300.0, 360.0, 480.0)),
        (
            EffectKind::MovingBorder,
            Rect::new(820.0, 600.0, 280.0, 56.0),
        ),
        (EffectKind::Sparkles, Rect::new(560.0, 80.0, 800.0, 360.0)),
        (EffectKind::GlowEdge, Rect::new(700.0, 300.0, 320.0, 256.0)),
        (EffectKind::Shimmer, Rect::new(820.0, 600.0, 240.0, 56.0)),
        (EffectKind::Ripple, Rect::new(820.0, 600.0, 220.0, 56.0)),
    ];
    let baseline_full = measure(plain(full));
    println!("plain translucent rectangle, full frame: {baseline_full:8.1} us");
    println!(
        "{:<14} {:>12} {:>12} {:>20} {:>12} {:>12}",
        "effect", "full frame", "over plain", "menu size", "at size", "over plain"
    );
    for (kind, rect) in sizes {
        let whole = measure(effect(kind, full));
        let sized = measure(effect(kind, rect));
        let sized_plain = measure(plain(rect));
        println!(
            "{:<14} {:>9.1} us {:>9.1} us {:>20} {:>9.1} us {:>9.1} us",
            format!("{kind:?}"),
            whole,
            whole - baseline_full,
            format!("{}x{}", rect.width, rect.height),
            sized,
            sized - sized_plain,
        );
    }
    // The busiest real screen (`docs/sjk-ui.md`, "Where the menus use them"): the
    // Collection hall's twelve tiles as plain glass, then with the pointer on one (its
    // spotlight and glowing edge) and the main button shimmering and rippling after a
    // click, the most effects a real screen draws at once.
    let tiles: Vec<DrawCommand> = (0..12)
        .map(|index| {
            let (column, row) = ((index % 4) as f32, (index / 4) as f32);
            plain(Rect::new(
                120.0 + column * 300.0,
                200.0 + row * 250.0,
                280.0,
                230.0,
            ))
        })
        .collect();
    let mut busy = tiles.clone();
    let tile = Rect::new(420.0, 450.0, 280.0, 230.0);
    busy.push(effect(EffectKind::Spotlight, tile));
    busy.push(effect(EffectKind::GlowEdge, tile));
    let button = Rect::new(120.0, 960.0, 220.0, 48.0);
    busy.push(effect(EffectKind::Shimmer, button));
    busy.push(effect(EffectKind::Ripple, button));
    busy.push(effect(EffectKind::MovingBorder, button));
    let without = measure_all(&tiles);
    let with = measure_all(&busy);
    println!(
        "busiest screen (hall, 12 tiles): {without:8.1} us without effects, {with:8.1} us with, {:+.1} us",
        with - without
    );
    // The main page's snow around Christmas, over the whole picture, on its own.
    let mut snow = Vec::new();
    crate::menu::sjk::effects::snow::fall(viewport, 1.0, 100_000, |command| snow.push(command));
    println!(
        "seasonal snow ({} shapes): {:8.1} us, an empty pass {:8.1} us",
        snow.len(),
        measure_all(&snow),
        measure_all(&[]),
    );
}
