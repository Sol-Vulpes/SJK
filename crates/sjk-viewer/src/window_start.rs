//! The start between the window and the first picture (`docs/client.md`, "The first
//! world"): the graphics device is opened with the window, then the first world is built
//! on the world-install worker, as every later one, while the event loop keeps turning.
//!
//! Until 22/12/2026 the main thread built it. With a driver that had nothing cached (a
//! first start, a new version, a new driver) that took 10 to 60 seconds in which the
//! window answered nothing: Windows and the launcher called it frozen and players ended
//! it, before it had drawn once.

use crate::gpu_context::Context;
use crate::session_transition::{WorldInstallPoll, WorldInstallTask};
use crate::{GpuState, GpuWorldInput};
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::window::{Window, WindowId};

/// How often the loop looks whether the world is ready.
pub(crate) const LOOK: Duration = Duration::from_millis(15);

/// The window's title while its first world is built.
const TITLE: &str = "SJK is starting";

/// The first world being built, with its window.
pub(crate) struct Starting {
    window: Arc<Window>,
    /// The title the window takes once the world is on show.
    title: &'static str,
    /// The scale the world's text atlas is made for.
    scale: f64,
    task: WorldInstallTask,
    /// The last event of each kind the world must hear of once it is there.
    held: Vec<WindowEvent>,
}

/// The first world on show, and the window events that came while it was built.
pub(crate) struct Started {
    pub(crate) world: Box<GpuState>,
    pub(crate) window: WindowId,
    pub(crate) held: Vec<WindowEvent>,
}

impl Starting {
    /// Open the graphics device for `window` and start building the world of `input` (the
    /// map `map`) for it.
    pub(crate) fn begin(
        window: Arc<Window>,
        title: &'static str,
        input: GpuWorldInput,
        map: String,
    ) -> Result<Self, Box<dyn Error>> {
        // The surface belongs to the thread of the window (macOS, and winit's handle on
        // Windows); the device comes with it.
        let context =
            pollster::block_on(Context::new(Some(window.clone()), input.console.as_ref()))?;
        window.set_title(TITLE);
        let size = window.inner_size();
        darken(&context, size);
        let scale = window.scale_factor();
        crate::log::progress(format_args!(
            "first world: building {map} in the background"
        ));
        let task = WorldInstallTask::start(context, [size.width, size.height], input, map);
        Ok(Self {
            window,
            title,
            scale,
            task,
            held: Vec::new(),
        })
    }

    pub(crate) fn window(&self) -> WindowId {
        self.window.id()
    }

    /// Take the window off the screen: the game closes before its world was there.
    pub(crate) fn hide(&self) {
        self.window.set_visible(false);
    }

    /// Keep `event` for the world when it says how the window stands.
    pub(crate) fn hold(&mut self, event: WindowEvent) {
        hold(&mut self.held, event);
    }

    /// The world once it is built, its surface set to the window as it is now; or why there
    /// is none.
    pub(crate) fn poll(&mut self) -> Option<Result<Started, String>> {
        let mut world = match self.task.poll() {
            WorldInstallPoll::Pending => return None,
            WorldInstallPoll::Failed(error) => return Some(Err(error)),
            WorldInstallPoll::Ready(world) => world,
        };
        // The builder leaves the surface alone, so this is its first configuration.
        let size = self.window.inner_size();
        world.resize(PhysicalSize::new(size.width.max(1), size.height.max(1)));
        let scale = self.window.scale_factor();
        if scale != self.scale
            && let Err(error) = world.rebuild_modern_text(scale)
        {
            eprintln!("failed to rebuild DPI text atlas: {error}");
        }
        self.window.set_title(self.title);
        crate::log::progress(format_args!(
            "first world: {} ready after {:.1} s",
            self.task.map_path,
            self.task.started.elapsed().as_secs_f64()
        ));
        Some(Ok(Started {
            world,
            window: self.window.id(),
            held: std::mem::take(&mut self.held),
        }))
    }

    /// When the loop looks again.
    pub(crate) fn next_look(now: Instant) -> Instant {
        now + LOOK
    }
}

/// Paint the window the menus' dark once, so it is not white until its world stands. The
/// worker has not started, so nothing else uses the surface; a window that cannot be drawn
/// to yet stays as it is.
fn darken(context: &Context, size: PhysicalSize<u32>) {
    let Some(surface) = context
        .surface
        .as_ref()
        .filter(|_| size.width > 0 && size.height > 0)
    else {
        return;
    };
    surface.configure(
        &context.device,
        &wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: context.format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width,
            height: size.height,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: context.alpha_mode,
            view_formats: Vec::new(),
        },
    );
    let (wgpu::CurrentSurfaceTexture::Success(frame)
    | wgpu::CurrentSurfaceTexture::Suboptimal(frame)) = surface.get_current_texture()
    else {
        return;
    };
    let view = frame.texture.create_view(&Default::default());
    let mut encoder = context.device.create_command_encoder(&Default::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("SJK start"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: crate::frame_target::world_load(None),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    context.queue.submit([encoder.finish()]);
    context.queue.raw().present(frame);
}

/// Keep the last event of each kind that says how the window stands: its focus, whether
/// it is covered, the pointer and the held modifier keys. Keys and clicks made at a
/// window with nothing in it are dropped, and the size and scale are read at the end.
fn hold(held: &mut Vec<WindowEvent>, event: WindowEvent) {
    if !matches!(
        event,
        WindowEvent::Focused(_)
            | WindowEvent::Occluded(_)
            | WindowEvent::ModifiersChanged(_)
            | WindowEvent::CursorMoved { .. }
    ) {
        return;
    }
    let kind = std::mem::discriminant(&event);
    held.retain(|kept| std::mem::discriminant(kept) != kind);
    held.push(event);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_state_of_the_window_is_held_and_nothing_else() {
        let mut held = Vec::new();
        for event in [
            WindowEvent::Focused(true),
            WindowEvent::Occluded(false),
            WindowEvent::RedrawRequested,
            WindowEvent::Focused(false),
            WindowEvent::Resized(PhysicalSize::new(4, 4)),
        ] {
            hold(&mut held, event);
        }
        assert_eq!(
            held,
            [WindowEvent::Occluded(false), WindowEvent::Focused(false)]
        );
    }
}
