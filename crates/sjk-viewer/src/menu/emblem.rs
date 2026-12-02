//! SJK's emblem on the main menus: the gold starburst with the hidden JK in
//! its sword, modelled in 3D (02/12/2026; the steel monogram before a burning
//! sun from 16/11, the painted starburst before that).
//!
//! The classic main page shows it in the ring, where retail played its
//! `video/ja01` logo, and the SJK UI's main page in its holo ring. It is bundled
//! (`assets/branding`, rendered in Blender by `scripts/logo3d`), so it shows
//! with or without the player's retail artwork.
//!
//! The emblem is a stack of pictures rendered straight on ([`EmblemLayer`]),
//! so its parts move while the metal stands still: the star and dish, alpha
//! blended; the dish's three rings as light (ticks, dots and the neon arcs
//! with their glints), each turning at its own pace and the neon pointable
//! ([`draw_pointing`]); the sword over them, alpha blended; its cyan lights,
//! steady with a pulse running up ([`motion::emblem_pulse`]); and the bloom,
//! breathing ([`motion::emblem_glow`]). The pictures are in display values,
//! like all 2D art (the UI colour model in `docs/rendering.md`).
//!
//! They are decoded once per process on a worker thread ([`request`]), with
//! their mip chains, so the emblem stays smooth at 1080p and sharp at 4K.
//!
//! Two more layers are light without a picture behind them, drawn by the
//! worker instead of decoded: a sunburst for behind the emblem and a fan of
//! uneven god rays, as SJK's site first drew them. [`rays`]
//! turns them about their centre, so a screen animates them from its clock.

use super::art::motion;
use crate::menu_widgets::MenuCanvas;
use image::RgbaImage;
use sjk_ui::{Color, DrawCommand, Rect, TextureId};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// First `TextureId` naming a layer: clear of the atlas cells, the classic
/// art's range (`0x4000_0000` on) and the reserved ids at the top.
const TEXTURE_BASE: u32 = 0x5000_0000;

/// Where the emblem sits on the classic main page's 640x480 canvas
/// (`[x, y, width, height]`). The centre window's opening in retail's
/// `main.menu` art spans x 231.5 to 409 and y 176 to 370 (centre 320.5, 273),
/// round at the top and bottom and cut straight by the side windows; the
/// emblem is centred on it and 176 units across, inside the reticle's outer
/// circle, so its spikes end at the straight sides and its blade short of the
/// rim. The canvas is scaled uniformly into the window, so this holds for
/// every aspect ratio and resolution.
pub(crate) const CLASSIC_RING: [f32; 4] = [232.5, 185.0, 176.0, 176.0];

/// One picture of the emblem.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EmblemLayer {
    /// The modelled star and dish without what turns, alpha blended.
    Base,
    /// Its bloom alone, added as light over it; it breathes.
    Glow,
    /// Sixteen soft rays, long and short in turn, round a glowing core
    /// ([`sunburst`]), added as light.
    Sunburst,
    /// Uneven god rays fanning from the centre ([`godrays`]), added as light.
    Godrays,
    /// The SJK UI's holo ring round the emblem: tick marks and thin circles
    /// ([`ring`]), added as light.
    Ring,
    /// The sword and the dark band's brackets, over the rings, alpha blended.
    Top,
    /// The sword's cyan lights, added as light.
    Cyan,
    /// The dish's tick ring, added as light (framed on the dish, [`DISH_SPAN`]).
    Ticks,
    /// The dish's dot ring, added as light (framed on the dish).
    Dots,
    /// The dish's neon arcs and their four glints, with their bloom, added as
    /// light (framed on the dish).
    Neon,
    /// Not the emblem's: a soft round shade, white with its alpha falling off
    /// smoothly to nothing at its edge ([`shade`]), alpha blended. The SJK menus'
    /// scrims are cut from it (`kit::scrims`).
    Shade,
}

impl EmblemLayer {
    /// Every layer.
    pub(crate) const ALL: [Self; 11] = [
        Self::Base,
        Self::Glow,
        Self::Sunburst,
        Self::Godrays,
        Self::Ring,
        Self::Top,
        Self::Cyan,
        Self::Ticks,
        Self::Dots,
        Self::Neon,
        Self::Shade,
    ];

    /// The `TexturedQuad` texture that draws this layer.
    pub(crate) fn texture(self) -> TextureId {
        TextureId(TEXTURE_BASE + self as u32)
    }

    /// The layer a `TexturedQuad` texture names, if it names one.
    pub(crate) fn from_texture(texture: TextureId) -> Option<Self> {
        let index = texture.0.checked_sub(TEXTURE_BASE)?;
        Self::ALL.get(index as usize).copied()
    }

    /// Position in [`Self::ALL`].
    pub(crate) fn index(self) -> usize {
        self as usize
    }

    /// Whether the layer adds light (its black adds nothing) instead of
    /// covering what is under it.
    pub(crate) fn additive(self) -> bool {
        !matches!(self, Self::Base | Self::Top | Self::Shade)
    }

    /// The bundled PNG; none for the drawn layers.
    fn png(self) -> Option<&'static [u8]> {
        match self {
            Self::Base => Some(include_bytes!(
                "../../../../assets/branding/emblem-logo.png"
            )),
            Self::Glow => Some(include_bytes!(
                "../../../../assets/branding/emblem-glow.png"
            )),
            Self::Top => Some(include_bytes!("../../../../assets/branding/emblem-top.png")),
            Self::Cyan => Some(include_bytes!(
                "../../../../assets/branding/emblem-cyan.png"
            )),
            Self::Ticks => Some(include_bytes!(
                "../../../../assets/branding/emblem-ticks.png"
            )),
            Self::Dots => Some(include_bytes!(
                "../../../../assets/branding/emblem-dots.png"
            )),
            Self::Neon => Some(include_bytes!(
                "../../../../assets/branding/emblem-neon.png"
            )),
            Self::Sunburst | Self::Godrays | Self::Ring | Self::Shade => None,
        }
    }
}

/// Share of the emblem's square the ring pictures span: the dish alone
/// (0.68 of the render's 2.2 units), so 512 texels keep them sharp.
pub(crate) const DISH_SPAN: f32 = 0.68 / 2.2;

/// How fast the rings turn when nothing points them, in radians per second
/// (clockwise positive): the ticks in a minute, the dots the other way in 37
/// seconds, the neon in 25.
const TICKS_TURN: f32 = 0.105;
const DOTS_TURN: f32 = -0.17;
const NEON_TURN: f32 = 0.25;
/// How quickly the neon eases to where it points (per second).
const NEON_EASE: f32 = 7.0;

/// Draw the emblem over window square `rect` as it looks at menu time
/// `seconds`, its neon turning freely. Nothing shows until the renderer has
/// the pictures.
pub(crate) fn draw(canvas: &mut MenuCanvas, rect: Rect, seconds: f64) {
    draw_pointing(canvas, rect, seconds, None);
}

/// [`draw`] with the neon ring easing to point one of its glints at `point`
/// (radians, clockwise from the right, as the menus place their entries), or
/// turning freely when `None`. The neon's four glints make it the same every
/// quarter turn, so it takes the nearest quarter and never swings far.
pub(crate) fn draw_pointing(canvas: &mut MenuCanvas, rect: Rect, seconds: f64, point: Option<f32>) {
    let neon = neon::follow(seconds, point);
    draw_at(canvas, rect, seconds, neon);
}

/// The emblem at `seconds` with its neon at `neon` radians: the body, the
/// rings turning, the sword over them, its lights and the bloom.
pub(crate) fn draw_at(canvas: &mut MenuCanvas, rect: Rect, seconds: f64, neon: f32) {
    let centre = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    let half = rect.width.min(rect.height) * 0.5;
    let square = Rect::new(centre[0] - half, centre[1] - half, half * 2.0, half * 2.0);
    let white = |a: f32| Color::new(1.0, 1.0, 1.0, a);
    let quad = |canvas: &mut MenuCanvas, layer: EmblemLayer, a: f32| {
        let _ = canvas.draw_list_mut().push(DrawCommand::TexturedQuad {
            rect: square,
            texture: layer.texture(),
            color: white(a),
        });
    };
    quad(canvas, EmblemLayer::Base, 1.0);
    let turn = |rate: f32| (f64::from(rate) * seconds).rem_euclid(std::f64::consts::TAU) as f32;
    let dish = half * DISH_SPAN;
    rays(
        canvas,
        EmblemLayer::Ticks,
        centre,
        dish,
        turn(TICKS_TURN),
        white(1.0),
    );
    rays(
        canvas,
        EmblemLayer::Dots,
        centre,
        dish,
        turn(DOTS_TURN),
        white(1.0),
    );
    rays(canvas, EmblemLayer::Neon, centre, dish, neon, white(1.0));
    quad(canvas, EmblemLayer::Top, 1.0);
    quad(canvas, EmblemLayer::Cyan, motion::EMBLEM_CYAN_STEADY);
    pulse(canvas, square, seconds);
    quad(canvas, EmblemLayer::Glow, motion::emblem_glow(seconds));
}

/// The ring radius [`dial`]'s proportions are drawn for (the main page's, in frame
/// pixels): the emblem 500 across inside it, the gold arc 6 out, the beam from 12 out.
const DIAL_DESIGN: f32 = 312.0;
const DIAL_EMBLEM: f32 = 500.0;
/// The gold arc's length (radians) and the beam's dot spacing at [`DIAL_DESIGN`].
const DIAL_SWEEP: f32 = 0.42;
const BEAM_STEP: f32 = 98.0 / 12.0;

/// SJK's dial, as both SJK menus draw it (the main page, the Esc menu): the UI ring
/// turned by `spin`, the emblem inside it with its neon pointing at `point`, the gold
/// arc on the ring at `arc` (eased towards `point` by the caller), and while `beam`
/// is given a fine dotted beam from the arc out to that radius.
pub(crate) struct Dial {
    /// Window point of the centre, and the ring's radius in window pixels.
    pub(crate) centre: [f32; 2],
    pub(crate) radius: f32,
    pub(crate) spin: f32,
    pub(crate) arc: f32,
    pub(crate) point: f32,
    pub(crate) beam: Option<f32>,
}

/// Draw `dial` at menu time `seconds`.
pub(crate) fn dial(canvas: &mut MenuCanvas, dial: &Dial, seconds: f64) {
    let Dial {
        centre,
        radius,
        spin,
        arc,
        point,
        beam,
    } = *dial;
    let k = radius / DIAL_DESIGN;
    rays(
        canvas,
        EmblemLayer::Ring,
        centre,
        radius,
        spin,
        super::sjk::color::alpha(super::sjk::color::holo(), 0.9),
    );
    let half = DIAL_EMBLEM * 0.5 * k;
    draw_pointing(
        canvas,
        Rect::new(centre[0] - half, centre[1] - half, half * 2.0, half * 2.0),
        seconds,
        Some(point),
    );
    let gold = super::sjk::color::gold_bright();
    let _ = canvas.draw_list_mut().push(DrawCommand::Arc {
        center: centre,
        radius: radius + 6.0 * k,
        width: 6.0 * k,
        start: arc - DIAL_SWEEP * 0.5,
        sweep: DIAL_SWEEP,
        color: gold,
        knockout: None,
    });
    let Some(outer) = beam else {
        return;
    };
    let inner = radius + 12.0 * k;
    let steps = ((outer - inner) / (BEAM_STEP * k)).round().max(1.0) as usize;
    let dot = 2.4 * k;
    for step in 0..steps {
        let t = step as f32 / steps as f32;
        let r = inner + (outer - inner) * t;
        let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
            rect: Rect::new(
                centre[0] + r * arc.cos() - dot * 0.5,
                centre[1] + r * arc.sin() - dot * 0.5,
                dot,
                dot,
            ),
            radius: dot * 0.5,
            color: Color::new(gold.r, gold.g, gold.b, gold.a * 0.85 * (1.0 - t)),
        });
    }
}

/// Picture rows (0 top, 1 bottom) the sword's lights span: from its point at
/// the bottom to its tip at the top, a little past each.
const SWORD_ROWS: [f32; 2] = [0.03, 0.98];
/// Picture columns the sword's lights stay within.
const SWORD_COLUMNS: [f32; 2] = [0.45, 0.55];
/// Strips the pulse's soft band is drawn in.
const PULSE_STRIPS: usize = 8;

/// The pulse running up the sword's lights: the cyan picture again, in a few
/// thin strips round the pulse's row, each as bright as the soft band is there.
fn pulse(canvas: &mut MenuCanvas, square: Rect, seconds: f64) {
    let (row, half) = motion::emblem_pulse(seconds, SWORD_ROWS);
    let step = half * 2.0 / PULSE_STRIPS as f32;
    for strip in 0..PULSE_STRIPS {
        let top = row - half + step * strip as f32;
        let middle = top + step * 0.5;
        let strength = (-((middle - row) / (half * 0.5)).powi(2)).exp() * motion::EMBLEM_PULSE_GAIN;
        let [left, right] = SWORD_COLUMNS;
        let rect = Rect::new(
            square.x + square.width * left,
            square.y + square.height * top,
            square.width * (right - left),
            square.height * step,
        );
        let _ = canvas.draw_list_mut().push(DrawCommand::TexturedQuadUv {
            rect,
            texture: EmblemLayer::Cyan.texture(),
            color: Color::new(1.0, 1.0, 1.0, strength),
            uv: [
                [left, top],
                [right, top],
                [right, top + step],
                [left, top + step],
            ],
        });
    }
}

/// Where the neon ring stands, kept from frame to frame so it eases instead
/// of jumping. One emblem shows at a time, so one state is enough.
mod neon {
    use std::sync::atomic::{AtomicU64, Ordering};

    /// The angle (f32 bits) and the menu time it was last drawn (f64 bits);
    /// NaN time: never drawn.
    static ANGLE: AtomicU64 = AtomicU64::new(0);
    static LAST: AtomicU64 = AtomicU64::new(0x7ff8_0000_0000_0000);

    /// The neon's angle at `seconds`, following `point`.
    pub(super) fn follow(seconds: f64, point: Option<f32>) -> f32 {
        let last = f64::from_bits(LAST.swap(seconds.to_bits(), Ordering::Relaxed));
        let angle = f64::from_bits(ANGLE.load(Ordering::Relaxed)) as f32;
        // A gap (the menu closed, the clock reset) does not swing the ring.
        let dt = if last.is_nan() {
            0.0
        } else {
            (seconds - last).clamp(0.0, 0.1) as f32
        };
        let next = super::neon_step(angle, point, dt);
        ANGLE.store(f64::from(next).to_bits(), Ordering::Relaxed);
        next
    }
}

/// The neon's angle `dt` seconds after `angle`: turning freely, or easing to
/// the quarter turn of `point` nearest to it.
pub(crate) fn neon_step(angle: f32, point: Option<f32>, dt: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let next = match point {
        None => angle + dt * NEON_TURN,
        Some(point) => {
            let quarter = tau / 4.0;
            let target = point + ((angle - point) / quarter).round() * quarter;
            angle + (target - angle) * (dt * NEON_EASE).min(1.0)
        }
    };
    // Keep it small, so precision holds; a full turn looks the same.
    if next.abs() > tau * 64.0 {
        next.rem_euclid(tau)
    } else {
        next
    }
}

/// Add the light of `layer` (a sunburst or god rays) as a disc of `radius`
/// round window point `center`, turned by `angle` radians, in `color`
/// (its alpha is the strength). The picture is black past its disc, so the
/// corners its turned square leaves are too.
pub(crate) fn rays(
    canvas: &mut MenuCanvas,
    layer: EmblemLayer,
    center: [f32; 2],
    radius: f32,
    angle: f32,
    color: Color,
) {
    let (sin, cos) = (-angle).sin_cos();
    let corner = |x: f32, y: f32| [0.5 + x * cos - y * sin, 0.5 + x * sin + y * cos];
    let _ = canvas.draw_list_mut().push(DrawCommand::TexturedQuadUv {
        rect: Rect::new(
            center[0] - radius,
            center[1] - radius,
            radius * 2.0,
            radius * 2.0,
        ),
        texture: layer.texture(),
        color,
        uv: [
            corner(-0.5, -0.5),
            corner(0.5, -0.5),
            corner(0.5, 0.5),
            corner(-0.5, 0.5),
        ],
    });
}

/// Edge of the drawn ray pictures.
const RAYS_SIZE: u32 = 512;
/// Edge of the ring picture: its tick marks are a texel or two wide, so it is
/// drawn finer than the rays to stay sharp at 4K.
const RING_SIZE: u32 = 1_024;

/// A grey light picture of [`RAYS_SIZE`], opaque so the renderer's additive
/// blend adds its value, from `value(r, turn)`: `r` 0 at the centre and 1 at
/// the edge of the disc, `turn` 0..1 clockwise from the right. Black past r 1.
fn light_picture(value: impl Fn(f32, f32) -> f32) -> RgbaImage {
    light_picture_sized(RAYS_SIZE, value)
}

/// [`light_picture`] `size` texels across.
fn light_picture_sized(size: u32, value: impl Fn(f32, f32) -> f32) -> RgbaImage {
    let half = size as f32 * 0.5;
    RgbaImage::from_fn(size, size, |x, y| {
        let dx = (x as f32 + 0.5 - half) / half;
        let dy = (y as f32 + 0.5 - half) / half;
        let r = dx.hypot(dy);
        let v = if r >= 1.0 {
            0.0
        } else {
            let turn = dy.atan2(dx) / std::f32::consts::TAU;
            value(r, turn.rem_euclid(1.0)).clamp(0.0, 1.0)
        };
        let level = (v * 255.0).round() as u8;
        image::Rgba([level, level, level, 255])
    })
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The site's sunburst: sixteen soft wedges, long and short in turn, fading
/// outwards, round a glowing core.
pub(crate) fn sunburst() -> RgbaImage {
    const RAYS: f32 = 16.0;
    light_picture(|r, turn| {
        let sector = turn * RAYS;
        let nearest = sector.round();
        let long = nearest as i32 % 2 == 0;
        let (width, length) = if long { (0.32, 1.0) } else { (0.22, 0.68) };
        let across = 1.0 - smoothstep(0.0, width, (sector - nearest).abs());
        let along = (1.0 - r / length).max(0.0).powf(1.6);
        let core = (-(r / 0.22).powi(2)).exp() * 0.55;
        across * along * smoothstep(0.0, 0.12, r) + core
    })
}

/// God rays: 56 shafts of uneven width, strength and length fanning from the
/// centre, out of the dark there so the source itself does not glare. The
/// shafts come from a fixed hash, so the picture is the same every run.
pub(crate) fn godrays() -> RgbaImage {
    const SHAFTS: u32 = 56;
    let shafts: Vec<[f32; 4]> = (0..SHAFTS)
        .map(|index| {
            let seed = hash(index.wrapping_mul(0x9e37) ^ 0x51ed);
            let unit = |shift: u32| ((seed >> shift) & 0xff) as f32 / 255.0;
            [
                // Where round the circle, how wide (in turns), how bright, how long.
                (index as f32 + unit(0) * 0.8) / SHAFTS as f32,
                0.0025 + unit(8).powi(2) * 0.011,
                0.3 + unit(16) * 0.7,
                0.55 + unit(24) * 0.45,
            ]
        })
        .collect();
    light_picture(move |r, turn| {
        let mut sum = 0.0;
        for &[at, width, strength, length] in &shafts {
            let mut off = (turn - at).abs();
            off = off.min(1.0 - off);
            if off > width * 3.0 {
                continue;
            }
            let across = (-(off / width).powi(2)).exp();
            let along = (1.0 - r / length).max(0.0).powf(1.3);
            sum += across * along * strength;
        }
        sum * smoothstep(0.02, 0.3, r) * 0.85
    })
}

/// The SJK UI's ring, as light: a band of tick marks every 6 degrees (every 30
/// a longer, brighter one), a finer band every 2 degrees outside it, and thin
/// circles inside and outside, after the turning ring of retail's main menu.
/// Edges are anti-aliased over a texel.
pub(crate) fn ring() -> RgbaImage {
    let texels = RING_SIZE as f32 * 0.5;
    // Coverage of a line `half` texels wide at `distance` texels from its centre.
    let line = |distance: f32, half: f32| (half + 0.5 - distance.abs()).clamp(0.0, 1.0);
    // Coverage of tick marks `degrees` apart, `half` texels wide, at `r` and `turn`.
    let ticks = |r: f32, turn: f32, degrees: f32, half: f32| {
        let step = degrees / 360.0;
        let off = (turn / step - (turn / step).round()) * step;
        line(off * std::f32::consts::TAU * r * texels, half)
    };
    light_picture_sized(RING_SIZE, move |r, turn| {
        let band = |inner: f32, outer: f32| {
            let soft = 1.0 / texels;
            smoothstep(inner - soft, inner + soft, r)
                * (1.0 - smoothstep(outer - soft, outer + soft, r))
        };
        let index = band(0.875, 0.972) * ticks(r, turn, 30.0, 1.1);
        let major = band(0.900, 0.945) * ticks(r, turn, 6.0, 0.8) * 0.75;
        let fine = band(0.955, 0.972) * ticks(r, turn, 2.0, 0.55) * 0.45;
        let inner = line((r - 0.735) * texels, 0.6) * 0.55;
        let outer = line((r - 0.985) * texels, 0.5) * 0.35;
        index.max(major).max(fine).max(inner).max(outer)
    })
}

/// Edge of the shade picture: its falloff is smooth, so it stretches far.
const SHADE_SIZE: u32 = 256;

/// The soft shade the menus' scrims are cut from: white, opaque at the centre and
/// falling off to clear at the disc's edge along a smoothstep, so neither end of
/// the falloff shows a line.
pub(crate) fn shade() -> RgbaImage {
    let half = SHADE_SIZE as f32 * 0.5;
    RgbaImage::from_fn(SHADE_SIZE, SHADE_SIZE, |x, y| {
        let dx = (x as f32 + 0.5 - half) / half;
        let dy = (y as f32 + 0.5 - half) / half;
        let alpha = 1.0 - smoothstep(0.0, 1.0, dx.hypot(dy));
        image::Rgba([255, 255, 255, (alpha * 255.0).round() as u8])
    })
}

/// A well-mixed 32-bit hash, so the god rays spread without a random generator.
pub(crate) fn hash(mut value: u32) -> u32 {
    value = value.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb_352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846c_a68b);
    value ^ (value >> 16)
}

/// One decoded layer: a square picture with its mip chain.
pub(crate) struct MipChain {
    /// Edge of level 0.
    pub(crate) size: u32,
    /// Tightly packed RGBA rows of each level, largest first.
    pub(crate) levels: Vec<Vec<u8>>,
}

impl MipChain {
    /// Build the chain of `image` down to one texel. Each level averages
    /// 2x2 texels weighted by their alpha, so the transparent (black)
    /// surroundings of the emblem do not darken its edges as it shrinks.
    pub(crate) fn new(image: RgbaImage) -> Self {
        let size = image.width();
        let mut levels = vec![image.into_raw()];
        let mut edge = size;
        while edge > 1 {
            let next = (edge / 2).max(1);
            let level = halve(levels.last().map_or(&[][..], Vec::as_slice), edge, next);
            levels.push(level);
            edge = next;
        }
        Self { size, levels }
    }
}

/// The `next`-square level below the `edge`-square RGBA `pixels`.
fn halve(pixels: &[u8], edge: u32, next: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((next * next * 4) as usize);
    let texel = |x: u32, y: u32| {
        let at = ((y.min(edge - 1) * edge + x.min(edge - 1)) * 4) as usize;
        &pixels[at..at + 4]
    };
    for y in 0..next {
        for x in 0..next {
            let mut colour = [0_u32; 3];
            let mut alpha = 0_u32;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let source = texel(x * 2 + dx, y * 2 + dy);
                let weight = u32::from(source[3]);
                for (sum, channel) in colour.iter_mut().zip(source) {
                    *sum += u32::from(*channel) * weight;
                }
                alpha += weight;
            }
            // Fully transparent texels stay black.
            for sum in colour {
                out.push((sum + alpha / 2).checked_div(alpha).unwrap_or(0) as u8);
            }
            out.push(((alpha + 2) / 4) as u8);
        }
    }
    out
}

/// The decoded layers, by [`EmblemLayer::index`].
pub(crate) struct Decoded {
    layers: [Option<MipChain>; EmblemLayer::ALL.len()],
}

impl Decoded {
    /// The picture of `layer`, if it decoded.
    pub(crate) fn layer(&self, layer: EmblemLayer) -> Option<&MipChain> {
        self.layers[layer.index()].as_ref()
    }
}

static DECODED: OnceLock<Decoded> = OnceLock::new();
static REQUESTED: AtomicBool = AtomicBool::new(false);

/// Start decoding the emblem on a worker thread, once per process; later
/// calls do nothing.
pub(crate) fn request() {
    if REQUESTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("sjk-menu-emblem".into())
        .spawn(|| {
            let _ = DECODED.set(decode_all());
        });
    if let Err(error) = spawned {
        crate::log::progress(format_args!(
            "warning: menu emblem not loaded, drawing without it: {error}"
        ));
    }
}

/// The decoded layers, once the worker has finished.
pub(crate) fn decoded() -> Option<&'static Decoded> {
    DECODED.get()
}

fn decode_all() -> Decoded {
    Decoded {
        layers: EmblemLayer::ALL.map(|layer| match decode(layer) {
            Ok(chain) => Some(chain),
            Err(error) => {
                crate::log::progress(format_args!("warning: menu emblem {layer:?}: {error}"));
                None
            }
        }),
    }
}

fn decode(layer: EmblemLayer) -> Result<MipChain, String> {
    let image = match layer.png() {
        Some(png) => image::load_from_memory_with_format(png, image::ImageFormat::Png)
            .map_err(|error| error.to_string())?
            .into_rgba8(),
        None if layer == EmblemLayer::Sunburst => sunburst(),
        None if layer == EmblemLayer::Ring => ring(),
        None if layer == EmblemLayer::Shade => shade(),
        None => godrays(),
    };
    let (width, height) = image.dimensions();
    if width != height || width == 0 {
        return Err(format!("{width}x{height} is not square"));
    }
    Ok(MipChain::new(image))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::art::ArtPiece;
    use crate::menu::classic::layout::{CANVAS, Page, Placement};

    #[test]
    fn textures_round_trip_and_stay_clear_of_other_ids() {
        for layer in EmblemLayer::ALL {
            assert_eq!(EmblemLayer::from_texture(layer.texture()), Some(layer));
            assert_eq!(ArtPiece::from_texture(layer.texture()), None);
            assert_eq!(EmblemLayer::ALL[layer.index()], layer);
        }
        for piece in ArtPiece::ALL {
            assert_eq!(EmblemLayer::from_texture(piece.texture()), None);
        }
        for id in [0, 1, u32::MAX, u32::MAX - 1, TEXTURE_BASE + 11] {
            assert_eq!(EmblemLayer::from_texture(TextureId(id)), None);
        }
        for layer in EmblemLayer::ALL {
            let covers = matches!(
                layer,
                EmblemLayer::Base | EmblemLayer::Top | EmblemLayer::Shade
            );
            assert_eq!(layer.additive(), !covers, "{layer:?}");
        }
    }

    #[test]
    fn bundled_layers_decode_with_full_mip_chains() {
        let decoded = decode_all();
        for (layer, size) in EmblemLayer::ALL.into_iter().zip([
            1_024, 512, RAYS_SIZE, RAYS_SIZE, RING_SIZE, 1_024, 1_024, 512, 512, 512, SHADE_SIZE,
        ]) {
            let chain = decoded.layer(layer).expect("bundled layer decodes");
            assert_eq!(chain.size, size, "{layer:?}");
            assert_eq!(chain.levels.len() as u32, size.ilog2() + 1, "{layer:?}");
            for (level, pixels) in chain.levels.iter().enumerate() {
                let edge = (size >> level).max(1);
                assert_eq!(
                    pixels.len(),
                    (edge * edge * 4) as usize,
                    "{layer:?} {level}"
                );
            }
        }
        // The emblem is cut out: transparent corners, an opaque centre.
        let base = decoded.layer(EmblemLayer::Base).expect("emblem");
        let texel = |x: usize, y: usize| &base.levels[0][(y * 1_024 + x) * 4..][..4];
        assert_eq!(texel(0, 0)[3], 0);
        // The sword fills the centre.
        assert_eq!(texel(512, 512)[3], 255);
        // The bloom adds light: black in its corners, bright somewhere.
        let pixels = &decoded.layer(EmblemLayer::Glow).expect("glow").levels[0];
        assert_eq!(&pixels[..3], &[0, 0, 0]);
        assert!(
            pixels
                .chunks(4)
                .any(|rgba| rgba[..3].iter().any(|c| *c > 100))
        );
    }

    #[test]
    fn ray_pictures_are_light_inside_their_disc_and_black_past_it() {
        for picture in [sunburst(), godrays()] {
            let edge = RAYS_SIZE - 1;
            for (x, y) in [
                (0, 0),
                (edge, 0),
                (0, edge),
                (edge, edge),
                (0, RAYS_SIZE / 2),
            ] {
                assert_eq!(picture.get_pixel(x, y).0, [0, 0, 0, 255], "({x}, {y})");
            }
            let bright = picture.pixels().filter(|pixel| pixel.0[0] > 128).count();
            let lit = picture.pixels().filter(|pixel| pixel.0[0] > 8).count();
            let all = (RAYS_SIZE * RAYS_SIZE) as usize;
            assert!(bright > 0, "no bright ray");
            // Rays, not a flood: much of the disc stays dark.
            assert!(lit < all / 2, "{lit} of {all} lit");
            assert!(picture.pixels().all(|pixel| pixel.0[3] == 255));
        }
        // Grey, so a tint colours it.
        let pixel = sunburst().get_pixel(RAYS_SIZE / 2 + 20, RAYS_SIZE / 2).0;
        assert!(pixel[0] == pixel[1] && pixel[1] == pixel[2] && pixel[0] > 0);
    }

    #[test]
    fn rays_turn_the_picture_about_its_centre() {
        let mut canvas = MenuCanvas::new();
        canvas.begin_transparent([1920.0, 1080.0]);
        let color = Color::new(1.0, 0.8, 0.4, 0.5);
        rays(
            &mut canvas,
            EmblemLayer::Godrays,
            [100.0, -50.0],
            400.0,
            std::f32::consts::FRAC_PI_2,
            color,
        );
        rays(
            &mut canvas,
            EmblemLayer::Sunburst,
            [0.0, 0.0],
            10.0,
            0.0,
            color,
        );
        let commands = canvas.draw_list().commands();
        let DrawCommand::TexturedQuadUv {
            rect, texture, uv, ..
        } = commands[0]
        else {
            panic!("{:?}", commands[0]);
        };
        assert_eq!(texture, EmblemLayer::Godrays.texture());
        assert_eq!(rect, Rect::new(-300.0, -450.0, 800.0, 800.0));
        // A quarter turn moves each corner's picture coordinate one corner on.
        let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-5;
        let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        for index in 0..4 {
            assert!(
                corners.iter().any(|corner| near(uv[index], *corner)),
                "{uv:?}"
            );
            assert!(!near(uv[index], corners[index]), "{uv:?}");
        }
        let DrawCommand::TexturedQuadUv { uv, .. } = commands[1] else {
            panic!("{:?}", commands[1]);
        };
        for index in 0..4 {
            assert!(near(uv[index], corners[index]), "{uv:?}");
        }
    }

    #[test]
    fn mips_keep_edge_colour_next_to_transparency() {
        // One opaque orange texel beside three transparent black ones.
        let mut image = RgbaImage::new(2, 2);
        image.put_pixel(0, 0, image::Rgba([240, 120, 20, 255]));
        let chain = MipChain::new(image);
        assert_eq!(chain.levels.len(), 2);
        assert_eq!(chain.levels[1], vec![240, 120, 20, 64]);
        // All transparent stays transparent black.
        let chain = MipChain::new(RgbaImage::new(4, 4));
        assert!(chain.levels.iter().flatten().all(|byte| *byte == 0));
        assert_eq!(chain.levels.len(), 3);
    }

    type Quad = (TextureId, Rect, f32, Option<[[f32; 2]; 4]>);

    /// The (texture, rect, alpha, uv) of every quad `draw_at` pushes.
    fn quads(seconds: f64, neon: f32) -> Vec<Quad> {
        let mut canvas = MenuCanvas::new();
        canvas.begin_transparent([1920.0, 1080.0]);
        draw_at(
            &mut canvas,
            Rect::new(10.0, 20.0, 300.0, 300.0),
            seconds,
            neon,
        );
        canvas
            .draw_list()
            .commands()
            .iter()
            .map(|command| match command {
                DrawCommand::TexturedQuad {
                    rect,
                    texture,
                    color,
                } => (*texture, *rect, color.a, None),
                DrawCommand::TexturedQuadUv {
                    rect,
                    texture,
                    color,
                    uv,
                } => (*texture, *rect, color.a, Some(*uv)),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_layers_stack_rings_under_the_sword_and_the_glow_on_top() {
        use EmblemLayer::*;
        let early = quads(1.0, 0.0);
        let order: Vec<_> = early
            .iter()
            .map(|quad| EmblemLayer::from_texture(quad.0).expect("an emblem layer"))
            .collect();
        assert_eq!(&order[..6], &[Base, Ticks, Dots, Neon, Top, Cyan]);
        assert_eq!(order.last(), Some(&Glow));
        // The pulse strips are the cyan picture again, between the steady
        // lights and the glow.
        assert!(order[6..order.len() - 1].iter().all(|layer| *layer == Cyan));
        let square = Rect::new(10.0, 20.0, 300.0, 300.0);
        for quad in early.iter().filter(|quad| quad.3.is_none()) {
            assert_eq!(quad.1, square);
        }
        // The rings are framed on the dish, about the emblem's centre.
        let ring = early[1].1;
        assert!((ring.width - 300.0 * DISH_SPAN).abs() < 1e-3);
        assert!((ring.x + ring.width * 0.5 - 160.0).abs() < 1e-3);
        assert!((ring.y + ring.height * 0.5 - 170.0).abs() < 1e-3);
        assert_eq!(early[0].2, 1.0);
        let later = quads(2.5, 0.0);
        let glow = |quads: &[Quad]| quads.last().expect("glow").2;
        assert_ne!(glow(&early), glow(&later));
        // The ticks and dots turn with time, the neon only with its angle.
        assert_ne!(early[1].3, later[1].3);
        assert_ne!(early[2].3, later[2].3);
        assert_eq!(early[3].3, later[3].3);
        assert_ne!(quads(1.0, 0.5)[3].3, early[3].3);
        // The pulse stays on the sword's column.
        for quad in &early[6..early.len() - 1] {
            assert!(quad.1.x >= square.x + square.width * 0.44);
            assert!(quad.1.right() <= square.x + square.width * 0.56);
        }
    }

    #[test]
    fn the_neon_turns_freely_or_eases_to_the_nearest_quarter() {
        let quarter = std::f32::consts::FRAC_PI_2;
        // Free: a full turn in about 25 seconds.
        let mut angle = 0.0;
        for _ in 0..2_500 {
            angle = neon_step(angle, None, 0.01);
        }
        assert!((angle - 6.25).abs() < 0.01, "{angle}");
        // Pointed: it settles on the point, or a quarter turn from it,
        // whichever is nearer, and never swings past half a quarter.
        for (start, point) in [(0.0, 0.2), (1.4, 0.1), (-2.0, 0.3), (10.0, -0.2)] {
            let mut angle: f32 = start;
            for _ in 0..200 {
                let next = neon_step(angle, Some(point), 1.0 / 60.0);
                assert!((next - angle).abs() < quarter * 0.5, "{start} {point}");
                angle = next;
            }
            let off = (angle - point) / quarter;
            assert!((off - off.round()).abs() < 1e-3, "{start} {point}: {angle}");
            assert!(
                (angle - start).abs() <= quarter * 0.5 + 1e-3,
                "{start} {point}: {angle}"
            );
        }
        // No time, no move.
        assert_eq!(neon_step(0.7, Some(0.0), 0.0), 0.7);
    }

    #[test]
    fn classic_emblem_sits_in_the_ring_clear_of_the_entries() {
        let [x, y, width, height] = CLASSIC_RING;
        assert_eq!(width, height, "the emblem is square");
        // Centred on the centre window's opening, inside retail's ring.
        assert!((x + width * 0.5 - 320.5).abs() < 0.01);
        assert!((y + height * 0.5 - 273.0).abs() < 0.01);
        let ring = [193.0, 145.0, 256.0, 256.0];
        assert!(x >= ring[0] && y >= ring[1]);
        assert!(x + width <= ring[0] + ring[2] && y + height <= ring[1] + ring[3]);
        // Within the opening's straight sides and its round top and bottom.
        assert!(x >= 231.5 && x + width <= 409.0);
        assert!(y >= 176.0 && y + height <= 370.0);
        for viewport in [
            [1_920.0, 1_080.0],
            [3_840.0, 2_160.0],
            [2_560.0, 1_080.0],
            [1_440.0, 1_080.0],
            [1_280.0, 1_024.0],
            [800.0, 600.0],
        ] {
            let place = Placement::new(viewport);
            let rect = place.rect(CLASSIC_RING);
            assert!((rect.width - rect.height).abs() < 1e-3, "{viewport:?}");
            assert!(rect.x >= 0.0 && rect.right() <= viewport[0], "{viewport:?}");
            assert!(
                rect.y >= 0.0 && rect.bottom() <= viewport[1],
                "{viewport:?}"
            );
            // Centred horizontally in the window, as the ring is.
            let centre = rect.x + rect.width * 0.5;
            let canvas_centre = place.rect([0.0, 0.0, CANVAS[0], CANVAS[1]]);
            let expected = canvas_centre.x + 320.5 * place.scale;
            assert!((centre - expected).abs() < 1e-2, "{viewport:?}");
            for slot in Page::Main.slots() {
                let target = place.rect(slot.target());
                let overlaps = rect.x < target.right()
                    && target.x < rect.right()
                    && rect.y < target.bottom()
                    && target.y < rect.bottom();
                assert!(!overlaps, "{viewport:?}: {:?}", slot.entry);
            }
        }
        // At 4K the 1024 picture is drawn near its own size, not magnified
        // far past it.
        let at_4k = Placement::new([3_840.0, 2_160.0]).rect(CLASSIC_RING);
        assert!(at_4k.width > 700.0 && at_4k.width < 1_024.0 * 1.1);
    }
}
