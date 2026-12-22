//! The start between the window and the first picture (`docs/client.md`, "The first
//! world"): the graphics device is opened with the window, then the first world is built
//! on the world-install worker, as every later one, while the event loop keeps turning.
//!
//! Until 22/12/2026 the main thread built it. With a driver that had nothing cached (a
//! first start, a new version, a new driver) that took 10 to 60 seconds in which the
//! window answered nothing: Windows and the launcher called it frozen and players ended
//! it, before it had drawn once.
//!
//! On Windows the window is made hidden, set to the player's display mode and shown dark
//! before the device opens ([`show`]): a small white window stood there for over a second
//! first, then a dark one, then the fullscreen game (Sol, 22/12/2026). As a fullscreen
//! window has no title to read, a start longer than [`WORDS_AFTER`] says so in the
//! picture ([`words`]).

mod words;

use crate::console::ViewerConsole;
use crate::gpu_context::Context;
use crate::session_transition::{WorldInstallPoll, WorldInstallTask};
use crate::settings::DisplayMode;
use crate::{GpuState, GpuWorldInput};
use image::RgbaImage;
use sjk_window_background::Background;
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::dpi::{PhysicalSize, Size};
use winit::event::WindowEvent;
use winit::window::{Fullscreen, Window, WindowId};

/// How often the loop looks whether the world is ready.
pub(crate) const LOOK: Duration = Duration::from_millis(15);

/// The window's title while its first world is built.
const TITLE: &str = "SJK is starting";

/// Whether the window is made hidden for [`show`] to put on screen: on Windows. Elsewhere
/// it is shown as it is made and takes its display mode on the first frame, as before:
/// macOS turns only a window that is on screen fullscreen, and a Wayland window has nothing
/// to show before its first picture.
pub(crate) const HIDDEN_AT_FIRST: bool = cfg!(windows);

/// The dark of a start in sRGB: the clear colour of a world without fog
/// ([`crate::frame_target::world_load`]).
const DARK: [u8; 3] = [33, 39, 53];

/// How long the first world may take before the window says that SJK is starting. A start
/// with a warm driver takes about a second and goes straight to the menu.
const WORDS_AFTER: Duration = Duration::from_secs(2);

/// The size the window is made with: `r_resolution`'s for a windowed game, so it is not
/// resized on the first frame, else the one it had until it was fullscreen.
pub(crate) fn inner_size(console: Option<&ViewerConsole>) -> Size {
    let size = console
        .filter(|console| DisplayMode::requested(console) == DisplayMode::Windowed)
        .and_then(|console| console.text_value("r_resolution"))
        .and_then(crate::runtime_settings::parse_resolution)
        .unwrap_or([1280, 720]);
    let high_dpi = console.map_or(crate::settings::HIGH_DPI_DEFAULT, crate::settings::high_dpi);
    crate::settings::window_size(size, high_dpi)
}

/// Put the new, hidden `window` on screen, dark and in the display mode the player chose;
/// nothing where it is on screen already ([`HIDDEN_AT_FIRST`]). Exclusive fullscreen starts
/// as borderless and changes the monitor's mode on the first frame: until then nothing here
/// would give the desktop back on Alt+Tab.
pub(crate) fn show(window: &Window, console: Option<&mut ViewerConsole>) -> Option<Background> {
    if !HIDDEN_AT_FIRST {
        return None;
    }
    let background = sjk_window_background::fill(window, DARK);
    if let Some(console) = console {
        console.apply_window_options(window);
        if DisplayMode::requested(console) != DisplayMode::Windowed {
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        }
    }
    window.set_visible(true);
    background
}

/// The first world being built, with its window.
pub(crate) struct Starting {
    /// Goes with this: the game's own pictures cover the window from here on.
    _background: Option<Background>,
    window: Arc<Window>,
    context: Arc<Context>,
    /// The size the surface was last set to, and whether the words are on it.
    painted: ([u32; 2], bool),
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
        background: Option<Background>,
        title: &'static str,
        input: GpuWorldInput,
        map: String,
    ) -> Result<Self, Box<dyn Error>> {
        // The surface belongs to the thread of the window (macOS, and winit's handle on
        // Windows); the device comes with it.
        let context =
            pollster::block_on(Context::new(Some(window.clone()), input.console.as_ref()))?;
        window.set_title(TITLE);
        let size: [u32; 2] = window.inner_size().into();
        paint(&context, size, None);
        let scale = window.scale_factor();
        crate::log::progress(format_args!(
            "first world: building {map} in the background"
        ));
        let task = WorldInstallTask::start(context.clone(), size, input, map);
        Ok(Self {
            _background: background,
            window,
            context,
            painted: (size, false),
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
            WorldInstallPoll::Pending => {
                self.repaint();
                return None;
            }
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

    /// Paint the window again when its size changed, or once the start has taken long enough
    /// to say so.
    fn repaint(&mut self) {
        let size: [u32; 2] = self.window.inner_size().into();
        let wanted = (size, self.task.started.elapsed() >= WORDS_AFTER);
        if wanted != self.painted {
            let words = wanted.1.then(|| words::picture(size)).flatten();
            paint(&self.context, size, words.as_ref());
            self.painted = wanted;
        }
    }

    /// When the loop looks again.
    pub(crate) fn next_look(now: Instant) -> Instant {
        now + LOOK
    }
}

/// Paint the window dark, with `words` in its middle. The worker leaves the surface alone,
/// so nothing else uses it; a window that cannot be drawn to now stays as it is.
fn paint(context: &Context, [width, height]: [u32; 2], words: Option<&RgbaImage>) {
    let Some(surface) = context.surface.as_ref().filter(|_| width > 0 && height > 0) else {
        return;
    };
    let copies = context.surface_usages & wgpu::TextureUsages::COPY_DST;
    surface.configure(
        &context.device,
        &wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | copies,
            format: context.format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width,
            height,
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
    draw(context, &frame.texture, words);
    context.queue.raw().present(frame);
}

/// Clear `target` to [`DARK`] and copy `words` to its middle, when it takes copies.
fn draw(context: &Context, target: &wgpu::Texture, words: Option<&RgbaImage>) {
    let view = target.create_view(&Default::default());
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
    let swapped = match target.format() {
        wgpu::TextureFormat::Bgra8UnormSrgb => Some(true),
        wgpu::TextureFormat::Rgba8UnormSrgb => Some(false),
        _ => None,
    };
    if let (Some(words), Some(swapped)) = (words, swapped)
        && target.usage().contains(wgpu::TextureUsages::COPY_DST)
        && words.width() <= target.width()
        && words.height() <= target.height()
    {
        let row = (words.width() * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = context.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SJK start words"),
            size: u64::from(row) * u64::from(words.height()),
            usage: wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        let mut bytes = vec![0; row as usize * words.height() as usize];
        for (line, pixels) in bytes.chunks_exact_mut(row as usize).zip(words.rows()) {
            for (out, pixel) in line.chunks_exact_mut(4).zip(pixels) {
                let [red, green, blue, alpha] = pixel.0;
                out.copy_from_slice(&if swapped {
                    [blue, green, red, alpha]
                } else {
                    [red, green, blue, alpha]
                });
            }
        }
        if let Ok(mut mapped) = buffer.slice(..).get_mapped_range_mut() {
            mapped.copy_from_slice(&bytes);
        }
        buffer.unmap();
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: (target.width() - words.width()) / 2,
                    y: (target.height() - words.height()) / 2,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: words.width(),
                height: words.height(),
                depth_or_array_layers: 1,
            },
        );
    }
    context.queue.submit([encoder.finish()]);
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

    /// The class brush and the words' picture must not show as patches on the clear.
    #[test]
    fn the_dark_is_the_clear_colour() {
        let wgpu::LoadOp::Clear(clear) = crate::frame_target::world_load(None) else {
            panic!("a clear");
        };
        let encoded = [clear.r, clear.g, clear.b]
            .map(|linear| ((1.055 * linear.powf(1.0 / 2.4) - 0.055) * 255.0).round() as u8);
        assert_eq!(encoded, DARK);
    }

    /// `SJK_TEST_PICTURE=<folder>` keeps the pictures.
    #[test]
    #[ignore = "requires an available GPU"]
    fn a_long_start_is_drawn_without_seams() {
        let context = pollster::block_on(Context::new(None, None)).unwrap();
        for format in [
            wgpu::TextureFormat::Bgra8UnormSrgb,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            for size in [[1280, 720], [1920, 1080], [3840, 2160]] {
                let extent = wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                };
                let target = context.device.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: extent,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::COPY_DST
                        | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let words = words::picture(size).unwrap();
                draw(&context, &target, Some(&words));
                let mut shown = read(&context, &target);
                if format == wgpu::TextureFormat::Bgra8UnormSrgb {
                    shown.pixels_mut().for_each(|pixel| pixel.0.swap(0, 2));
                }
                let [red, green, blue] = DARK;
                let dark = image::Rgba([red, green, blue, 255]);
                assert_eq!(*shown.get_pixel(0, 0), dark, "{format:?} {size:?}");
                let (x, y) = (
                    (size[0] - words.width()) / 2,
                    (size[1] - words.height()) / 2,
                );
                let middle = image::imageops::crop_imm(&shown, x, y, words.width(), words.height());
                assert!(middle.to_image() == words, "{format:?} {size:?}");
                if let Some(folder) = std::env::var_os("SJK_TEST_PICTURE") {
                    let name = format!("start-{}.png", size[1]);
                    shown
                        .save(std::path::Path::new(&folder).join(name))
                        .unwrap();
                }
            }
        }
    }

    /// The bytes of `texture`, in its own channel order.
    fn read(context: &Context, texture: &wgpu::Texture) -> RgbaImage {
        let (width, height) = (texture.width(), texture.height());
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let copy = context.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = context.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &copy,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        context.queue.submit([encoder.finish()]);
        copy.slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.expect("map"));
        let _ = context.device.poll(wgpu::PollType::wait_indefinitely());
        let mapped = copy.slice(..).get_mapped_range().expect("mapped");
        let bytes = mapped
            .chunks_exact(row as usize)
            .flat_map(|line| line[..width as usize * 4].iter().copied())
            .collect();
        RgbaImage::from_raw(width, height, bytes).unwrap()
    }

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
