//! The ticks beside the gold one (`PROTOCOL.md` of the hub, "Ticks"), drawn once at start
//! into icon cells ([`super::tick_texture`]): the verified seal's scalloped shape in a
//! group's colours (JoF cyan, Sith crimson, Jawa leather), rusted for JKR's creator, and
//! three suns, one per rank (Sol's picks, 01/12/2026): a pale dawn sun for trusted
//! players, an eclipse for SJK staff, and for SJK's creator a sun in the Sun blade's
//! colours whose rays turn and over which a glint passes, in [`CREATOR_FRAMES`] cells the
//! renderer steps through ([`super::animated`]), so it costs no more to draw than any
//! icon. A tick skin, a look the hub may give a person's tick whatever its role
//! ([`sjk_identity::TickSkin`]), is a picture drawn in its place ([`skin_pixels`]): the
//! moon ([`MOON`]).
//!
//! The ticks are computed like the seal ([`super::verified_badge`]): signed distances blended over
//! one pixel.

use super::verified_badge::{TICK, TICK_HALF, coverage, mix, segment};
use sjk_identity::{Tick, TickSkin};

/// The moon tick skin: a crescent moon with a tick among clouds and stars, from Kushina's
/// picture, one cell large. Its clear pixels carry the colour beside them, so shrinking it draws no
/// dark edge.
const MOON: &[u8] = include_bytes!("../../../../assets/branding/moon-tick.png");

/// The seal's lobes, their depth and mean radius, as the gold seal's.
const LOBES: f32 = 8.0;
const LOBE_DEPTH: f32 = 0.075;
const RADIUS: f32 = 0.43;

/// The trusted player's dawn sun: long rays and as many short ones between them, the
/// disc's radius and how far each ring of rays reaches, as shares of the cell.
const DAWN_RAYS: f32 = 8.0;
const DAWN_RADIUS: f32 = 0.3;
const DAWN_REACH: f32 = 0.5;
const DAWN_SHORT_REACH: f32 = 0.4;

/// The staff's eclipse: its rays, the dark disc's radius, the rays' reach and how far
/// the corona's glow spreads past the disc, as shares of the cell.
const ECLIPSE_RAYS: f32 = 16.0;
const ECLIPSE_RADIUS: f32 = 0.31;
const ECLIPSE_REACH: f32 = 0.49;
const CORONA_GLOW: f32 = 0.13;

/// The creator's sun: cells in its loop, and how many the renderer shows a second.
pub(crate) const CREATOR_FRAMES: u32 = 40;
pub(crate) const CREATOR_FPS: f64 = 10.0;
/// Its rays (as many as the staff's eclipse), the disc's radius, the rays' reach and
/// how far its red glow spreads past the disc, as shares of the cell.
const RAYS: f32 = 16.0;
const SUN_RADIUS: f32 = 0.31;
const RAY_REACH: f32 = 0.5;
const SUN_GLOW: f32 = 0.24;
/// The share of the loop the glint takes to cross; the rest it waits.
const GLINT_SHARE: f32 = 0.35;

/// A seal's colours: top and bottom of its face, its rim and its tick.
struct Palette {
    top: [f32; 3],
    bottom: [f32; 3],
    rim: [f32; 3],
    tick: [f32; 3],
}

const JOF: Palette = Palette {
    top: [0.5, 0.95, 1.0],
    bottom: [0.0, 0.6, 0.78],
    rim: [0.0, 0.4, 0.55],
    tick: [1.0; 3],
};
/// Deep crimson with a dark rim, so it never reads as the chat ban's bright red disc.
const SITH: Palette = Palette {
    top: [0.8, 0.1, 0.13],
    bottom: [0.45, 0.02, 0.05],
    rim: [0.2, 0.0, 0.02],
    tick: [1.0; 3],
};
const JAWA: Palette = Palette {
    top: [0.74, 0.55, 0.35],
    bottom: [0.47, 0.3, 0.16],
    rim: [0.28, 0.17, 0.08],
    tick: [1.0, 0.96, 0.88],
};
/// Rust, the JKR CREATOR pill's colour (`hud/player_card.rs`), mottled by [`patina`].
const JKR: Palette = Palette {
    top: [0.9, 0.46, 0.22],
    bottom: [0.6, 0.24, 0.1],
    rim: [0.33, 0.12, 0.04],
    tick: [1.0, 0.93, 0.84],
};
/// The dawn sun's pale gold disc with an amber edge and tick (the tick coloured on a
/// light face, where every seal has a white one).
const DAWN: Palette = Palette {
    top: [1.0, 0.95, 0.75],
    bottom: [0.98, 0.78, 0.38],
    rim: [0.8, 0.45, 0.1],
    tick: [0.8, 0.42, 0.05],
};
/// The dawn sun's rays, amber at the disc going pale at their points.
const DAWN_RAY: [f32; 3] = [1.0, 0.85, 0.5];
const DAWN_RAY_TIP: [f32; 3] = [1.0, 0.95, 0.8];
/// The eclipse's night-blue disc, its rim lit by the corona, and its gold tick.
const ECLIPSE: Palette = Palette {
    top: [0.16, 0.18, 0.32],
    bottom: [0.06, 0.06, 0.14],
    rim: [1.0, 0.85, 0.45],
    tick: [1.0, 0.84, 0.35],
};
/// The corona, white-gold at the disc going gold at the rays' points.
const CORONA: [f32; 3] = [1.0, 0.95, 0.7];
const CORONA_OUTER: [f32; 3] = [1.0, 0.7, 0.2];
/// The creator's tick, deep red: white would vanish on the sun's white-gold core.
const SUN_TICK: [f32; 3] = [0.75, 0.12, 0.02];

/// The colour a word about tick `tick` is written in beside it (the player card's
/// VERIFIED): its face's, the gold seal's for gold; `None` for no tick.
pub(crate) fn accent(tick: Tick) -> Option<[f32; 3]> {
    Some(match tick {
        Tick::None => return None,
        Tick::Gold | Tick::Other => [1.0, 0.82, 0.25],
        Tick::Jof => [0.35, 0.88, 1.0],
        Tick::Sith => [0.95, 0.3, 0.3],
        Tick::Jawa => JAWA.top,
        Tick::Jkr => JKR.top,
        Tick::Trusted => [1.0, 0.8, 0.45],
        Tick::Staff => [1.0, 0.88, 0.55],
        Tick::Creator => [1.0, 0.5, 0.15],
    })
}

/// The tick `tick` as `size` x `size` straight RGBA bytes, `frame` of the creator's
/// loop; empty for a tick without a cell of its own (gold and none).
pub(crate) fn pixels(size: u32, tick: Tick, frame: u32) -> Vec<u8> {
    match tick {
        Tick::Jof => seal(size, &JOF, false),
        Tick::Sith => seal(size, &SITH, false),
        Tick::Jawa => seal(size, &JAWA, false),
        Tick::Jkr => seal(size, &JKR, true),
        Tick::Trusted => dawn(size),
        Tick::Staff => eclipse(size),
        Tick::Creator => sun(size, frame),
        Tick::None | Tick::Gold | Tick::Other => Vec::new(),
    }
}

/// The colour a word about a tick drawn with skin `skin` is written in, in place of the
/// tick's own ([`accent`]); `None` for a skin not drawn.
pub(crate) fn skin_accent(skin: TickSkin) -> Option<[f32; 3]> {
    match skin {
        // The clouds' lilac, light enough to read on the card.
        TickSkin::Moon => Some([0.8, 0.7, 1.0]),
        TickSkin::None | TickSkin::Other => None,
    }
}

/// The tick skin `skin` as `size` x `size` straight RGBA bytes; empty for a skin not
/// drawn (none and a later hub's).
pub(crate) fn skin_pixels(size: u32, skin: TickSkin) -> Vec<u8> {
    match skin {
        TickSkin::Moon => picture(size, MOON),
        TickSkin::None | TickSkin::Other => Vec::new(),
    }
}

/// The picture `png` as a cell `size` pixels on a side; empty if it does not read, which
/// leaves the cell clear.
fn picture(size: u32, png: &[u8]) -> Vec<u8> {
    let image = match image::load_from_memory(png) {
        Ok(image) => image.into_rgba8(),
        Err(error) => {
            eprintln!("tick picture: {error}");
            return Vec::new();
        }
    };
    if image.dimensions() == (size, size) {
        return image.into_raw();
    }
    image::imageops::resize(&image, size, size, image::imageops::FilterType::Lanczos3).into_raw()
}

/// Distance in radii from `unit` to the tick's strokes.
fn tick_distance(unit: [f32; 2]) -> f32 {
    TICK.windows(2)
        .map(|pair| segment(unit, pair[0], pair[1]))
        .fold(f32::INFINITY, f32::min)
}

/// The scalloped seal in `palette`, `rusted` with patches of patina.
fn seal(size: u32, palette: &Palette, rusted: bool) -> Vec<u8> {
    let side = size as f32;
    let radius = RADIUS * side;
    let centre = side * 0.5;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = [x as f32 + 0.5 - centre, y as f32 + 0.5 - centre];
            let length = (p[0] * p[0] + p[1] * p[1]).sqrt();
            let angle = p[1].atan2(p[0]);
            let edge = radius * (1.0 + LOBE_DEPTH * (LOBES * angle).cos());
            let outside = length - edge;
            let unit = [p[0] / radius, p[1] / radius];
            let mut face = mix(
                palette.top,
                palette.bottom,
                ((unit[1] + 1.0) * 0.5).clamp(0.0, 1.0),
            );
            if rusted {
                let stain = patina(x as f32 / side, y as f32 / side);
                face = mix(
                    face,
                    [0.36, 0.13, 0.05],
                    (stain - 0.45).clamp(0.0, 0.4) * 1.6,
                );
                face = mix(face, [1.0, 0.66, 0.38], (0.3 - stain).clamp(0.0, 0.3));
            }
            let rim = (1.0 - (-outside / (side * 0.03)).clamp(0.0, 1.0)) * 0.8;
            let colour = mix(face, palette.rim, rim);
            let tick = coverage((tick_distance(unit) - TICK_HALF) * radius);
            let colour = mix(colour, palette.tick, tick);
            push(&mut out, colour, coverage(outside));
        }
    }
    out
}

/// One ring of rays for [`rays`], its sizes in pixels: `count` rays round a disc of
/// radius `core`, each narrowing from `width` of a spoke at the disc to a point at
/// `reach`.
#[derive(Clone, Copy)]
struct Ring {
    count: f32,
    core: f32,
    reach: f32,
    width: f32,
}

/// How much of the pixel at `p`, `length` from the centre, the rays of `ring` turned by
/// `phase` radians cover, and how far out along them it lies (0 at the disc, 1 at their
/// reach).
fn rays(p: [f32; 2], length: f32, ring: Ring, phase: f32) -> (f32, f32) {
    let spoke = std::f32::consts::TAU / ring.count;
    let angle = p[1].atan2(p[0]) + phase;
    // Off the nearest ray's middle line, in pixels at this distance.
    let off = ((angle / spoke).round() * spoke - angle).abs() * length;
    let along = ((length - ring.core) / (ring.reach - ring.core)).clamp(0.0, 1.0);
    let half = (1.0 - along) * ring.core * spoke * ring.width;
    (
        coverage(off - half).min(coverage(length - ring.reach)),
        along,
    )
}

/// A disc's face in `palette` at `unit` (the pixel in disc radii), `inside` pixels in
/// from its edge: top colour to bottom, going to the rim's within `rim_width`, at most
/// `rim`.
fn disc_face(palette: &Palette, unit: [f32; 2], inside: f32, rim_width: f32, rim: f32) -> [f32; 3] {
    let face = mix(
        palette.top,
        palette.bottom,
        ((unit[1] + 1.0) * 0.5).clamp(0.0, 1.0),
    );
    mix(
        face,
        palette.rim,
        (1.0 - inside / rim_width).clamp(0.0, 1.0) * rim,
    )
}

/// The trusted player's dawn sun: a pale gold disc edged in amber with an amber tick,
/// [`DAWN_RAYS`] long pale rays and as many short ones between them.
fn dawn(size: u32) -> Vec<u8> {
    let side = size as f32;
    let centre = side * 0.5;
    let core = DAWN_RADIUS * side;
    let long = Ring {
        count: DAWN_RAYS,
        core,
        reach: DAWN_REACH * side,
        width: 0.42,
    };
    let short = Ring {
        reach: DAWN_SHORT_REACH * side,
        ..long
    };
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = [x as f32 + 0.5 - centre, y as f32 + 0.5 - centre];
            let length = (p[0] * p[0] + p[1] * p[1]).sqrt();
            let (long_cover, along) = rays(p, length, long, 0.0);
            let (short_cover, _) = rays(p, length, short, std::f32::consts::PI / DAWN_RAYS);
            let disc = coverage(length - core);
            let unit = [p[0] / core, p[1] / core];
            let mut colour = disc_face(&DAWN, unit, core - length, side * 0.035, 0.85);
            let tick = coverage((tick_distance(unit) - TICK_HALF * 1.25) * core);
            colour = mix(colour, DAWN.tick, tick * disc);
            let colour = mix(mix(DAWN_RAY, DAWN_RAY_TIP, along), colour, disc);
            push(&mut out, colour, disc.max(long_cover).max(short_cover));
        }
    }
    out
}

/// The staff's eclipse: a night-blue disc with a gold tick, its rim lit, inside a
/// white-gold corona of [`ECLIPSE_RAYS`] rays and a glow.
fn eclipse(size: u32) -> Vec<u8> {
    let side = size as f32;
    let centre = side * 0.5;
    let core = ECLIPSE_RADIUS * side;
    let ring = Ring {
        count: ECLIPSE_RAYS,
        core,
        reach: ECLIPSE_REACH * side,
        width: 0.5,
    };
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = [x as f32 + 0.5 - centre, y as f32 + 0.5 - centre];
            let length = (p[0] * p[0] + p[1] * p[1]).sqrt();
            let (ray, _) = rays(p, length, ring, 0.0);
            let glow = if length > core {
                (1.0 - (length - core) / (CORONA_GLOW * side)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let disc = coverage(length - core);
            let unit = [p[0] / core, p[1] / core];
            let corona = mix(
                CORONA,
                CORONA_OUTER,
                ((length - core) / (0.18 * side)).clamp(0.0, 1.0),
            );
            let mut face = disc_face(&ECLIPSE, unit, core - length, side * 0.035, 0.9);
            let tick = coverage((tick_distance(unit) - TICK_HALF * 1.1) * core);
            face = mix(face, ECLIPSE.tick, tick);
            let colour = mix(corona, face, disc);
            push(&mut out, colour, disc.max(ray * 0.95).max(glow * 0.9));
        }
    }
    out
}

/// Frame `frame` of the creator's sun, in the Sun blade's colours (`sjk_ui::SUN_*`): a
/// white-gold core going gold then hot red at its edge, [`RAYS`] pointed rays from gold
/// to red turning one ray's width over the loop (so the loop joins), a red glow, a glint
/// crossing the disc in the loop's first [`GLINT_SHARE`], and a deep red tick.
fn sun(size: u32, frame: u32) -> Vec<u8> {
    let side = size as f32;
    let centre = side * 0.5;
    let core = SUN_RADIUS * side;
    let phase = (frame % CREATOR_FRAMES) as f32 / CREATOR_FRAMES as f32;
    let turn = phase * std::f32::consts::TAU / RAYS;
    let glint = phase / GLINT_SHARE;
    let ring = Ring {
        count: RAYS,
        core,
        reach: RAY_REACH * side,
        width: 0.5,
    };
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = [x as f32 + 0.5 - centre, y as f32 + 0.5 - centre];
            let length = (p[0] * p[0] + p[1] * p[1]).sqrt();
            let (ray, along) = rays(p, length, ring, -turn);
            let disc = coverage(length - core);
            let unit = [p[0] / core, p[1] / core];
            // The disc: white-gold in the middle, gold, then hot red at the rim.
            let depth = (length / core).clamp(0.0, 1.0);
            let mut colour = mix(
                sjk_ui::SUN_CORE,
                sjk_ui::SUN_INNER,
                ((depth - 0.18) / 0.82).clamp(0.0, 1.0).powf(1.3),
            );
            colour = mix(
                colour,
                sjk_ui::SUN_RIM_HOT,
                ((depth - 0.82) / 0.18).clamp(0.0, 1.0) * 0.9,
            );
            if glint < 1.0 {
                // A band across the disc at 45 degrees, moving from top left to bottom right.
                let across = (unit[0] + unit[1]) * 0.5;
                let at = glint * 3.0 - 1.5;
                let band = (1.0 - ((across - at).abs() / 0.16)).clamp(0.0, 1.0);
                colour = mix(colour, [1.0, 1.0, 0.92], band * band * 0.75 * disc);
            }
            let tick = coverage((tick_distance(unit) - TICK_HALF * 1.15) * core);
            colour = mix(colour, SUN_TICK, tick * disc);
            // Outside the disc, the rays from gold to hot red over the red glow.
            let glow = (1.0 - (length - core * 0.95) / (SUN_GLOW * side))
                .clamp(0.0, 1.0)
                .powf(1.5)
                * 0.75;
            let ray_colour = mix(sjk_ui::SUN_INNER, sjk_ui::SUN_RIM_HOT, along);
            let outside = mix(sjk_ui::SUN_RIM_COOL, ray_colour, ray);
            let colour = mix(outside, colour, disc);
            push(&mut out, colour, disc.max(ray).max(glow));
        }
    }
    out
}

/// Low patches of 0..1, smooth, for the rust's stains: two octaves of value noise on a
/// fixed lattice, the same at every start.
fn patina(u: f32, v: f32) -> f32 {
    fn hash(x: i32, y: i32) -> f32 {
        let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841);
        h ^= h >> 13;
        h = h.wrapping_mul(0x9e37_79b9);
        (h >> 8) as f32 / (1u32 << 24) as f32
    }
    fn noise(u: f32, v: f32) -> f32 {
        let (x, y) = (u.floor(), v.floor());
        let (fx, fy) = (u - x, v - y);
        let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let (x, y) = (x as i32, y as i32);
        let top = hash(x, y) + (hash(x + 1, y) - hash(x, y)) * sx;
        let bottom = hash(x, y + 1) + (hash(x + 1, y + 1) - hash(x, y + 1)) * sx;
        top + (bottom - top) * sy
    }
    noise(u * 5.0, v * 5.0) * 0.65 + noise(u * 13.0 + 7.0, v * 13.0 + 3.0) * 0.35
}

fn push(out: &mut Vec<u8>, colour: [f32; 3], alpha: f32) {
    out.extend(
        colour
            .iter()
            .map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8)
            .chain([(alpha.clamp(0.0, 1.0) * 255.0).round() as u8]),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(pixels: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let index = ((y * size + x) * 4) as usize;
        std::array::from_fn(|i| pixels[index + i])
    }

    #[test]
    fn each_group_seal_has_its_colour_and_a_clear_corner() {
        let size = 128;
        for (tick, check) in [
            (
                Tick::Jof,
                (|c: [u8; 4]| c[2] > 180 && c[0] < 120) as fn([u8; 4]) -> bool,
            ),
            (Tick::Sith, |c| c[0] > 130 && c[1] < 40 && c[2] < 40),
            (Tick::Jawa, |c| c[0] > c[1] && c[1] > c[2] && c[0] < 230),
            (Tick::Jkr, |c| c[0] > 120 && c[2] < 90),
        ] {
            let badge = pixels(size, tick, 0);
            assert_eq!(badge.len(), (size * size * 4) as usize, "{tick:?}");
            assert_eq!(at(&badge, size, 0, 0)[3], 0, "{tick:?}");
            let face = at(&badge, size, 64, 30);
            assert_eq!(face[3], 255, "{tick:?}");
            assert!(check(face), "{tick:?}: {face:?}");
        }
        assert!(pixels(size, Tick::Gold, 0).is_empty());
    }

    /// The opacity of `cell` at `distance` shares of the cell from its middle, `turn`
    /// radians clockwise from straight right (y down).
    fn alpha_at(cell: &[u8], size: u32, distance: f32, turn: f32) -> u8 {
        let reach = distance * size as f32;
        let x = size as f32 * 0.5 + reach * turn.cos();
        let y = size as f32 * 0.5 + reach * turn.sin();
        at(cell, size, x as u32, y as u32)[3]
    }

    #[test]
    fn the_staff_eclipse_is_a_dark_disc_in_a_corona_of_rays() {
        let size = 128;
        let eclipse = pixels(size, Tick::Staff, 0);
        // The disc is dark, opaque and blue above its tick.
        let face = at(&eclipse, size, 64, 36);
        assert_eq!(face[3], 255);
        assert!(face[2] > face[0] && face[0] < 80, "{face:?}");
        // The corona's rays reach past its glow, the gaps between them do not.
        let spoke = std::f32::consts::TAU / ECLIPSE_RAYS;
        for ray in 0..ECLIPSE_RAYS as u32 {
            let turn = ray as f32 * spoke;
            assert!(alpha_at(&eclipse, size, 0.47, turn) > 120, "ray {ray}");
            assert!(
                alpha_at(&eclipse, size, 0.47, turn + spoke * 0.5) < 40,
                "gap {ray}"
            );
        }
        assert_eq!(at(&eclipse, size, 0, 0)[3], 0);
    }

    #[test]
    fn the_trusted_dawn_sun_has_long_and_short_rays() {
        let size = 128;
        let dawn = pixels(size, Tick::Trusted, 0);
        let face = at(&dawn, size, 64, 36);
        assert_eq!(face[3], 255);
        // Pale gold: red and green high, blue lower.
        assert!(face[0] > 230 && face[1] > 200 && face[2] < 220, "{face:?}");
        let spoke = std::f32::consts::TAU / DAWN_RAYS;
        for ray in 0..DAWN_RAYS as u32 {
            let turn = ray as f32 * spoke;
            let between = turn + spoke * 0.5;
            // The long rays reach past the short ones, which reach past the disc.
            assert!(alpha_at(&dawn, size, 0.45, turn) > 120, "long {ray}");
            assert!(alpha_at(&dawn, size, 0.45, between) < 40, "short {ray}");
            assert!(alpha_at(&dawn, size, 0.34, between) > 120, "short {ray}");
        }
        assert_eq!(at(&dawn, size, 0, 0)[3], 0);
    }

    /// The picture is one cell as it is, its corners clear, with a pale tick.
    #[test]
    fn the_moon_skin_is_a_whole_cell_with_clear_corners() {
        let size = crate::ui_renderer::ICON_SIZE;
        let stored = image::load_from_memory(MOON).expect("the moon tick's picture");
        assert_eq!((stored.width(), stored.height()), (size, size));
        let moon = skin_pixels(size, TickSkin::Moon);
        assert_eq!(moon.len(), (size * size * 4) as usize);
        for (x, y) in [(0, 0), (size - 1, 0), (0, size - 1), (size - 1, size - 1)] {
            assert_eq!(at(&moon, size, x, y)[3], 0, "{x} {y}");
        }
        let tick = at(&moon, size, 74, 58);
        assert_eq!(tick[3], 255);
        assert!(tick[..3].iter().all(|channel| *channel > 200), "{tick:?}");
        assert_eq!(skin_pixels(size / 2, TickSkin::Moon).len(), moon.len() / 4);
        assert!(skin_pixels(size, TickSkin::None).is_empty());
        assert!(skin_pixels(size, TickSkin::Other).is_empty());
        assert_eq!(skin_accent(TickSkin::Moon), Some([0.8, 0.7, 1.0]));
        assert_eq!(skin_accent(TickSkin::Other), None);
    }

    #[test]
    fn the_sun_turns_and_its_loop_joins() {
        let size = 128;
        let first = pixels(size, Tick::Creator, 0);
        assert_ne!(first, pixels(size, Tick::Creator, CREATOR_FRAMES / 2));
        // The frame after the last is the first again.
        assert_eq!(first, pixels(size, Tick::Creator, CREATOR_FRAMES));
        // The disc's middle is opaque white-gold, the cell's corner clear.
        let middle = at(&first, size, 64, 40);
        assert_eq!(middle[3], 255);
        assert!(middle[0] > 240 && middle[1] > 180, "{middle:?}");
        assert_eq!(at(&first, size, 0, 0)[3], 0);
    }

    /// Writes every tick, the gold one first and the sun's frames last, side by side to
    /// `SJK_TICKS_PREVIEW` (a PNG path) to look at them.
    #[test]
    fn a_preview_can_be_written() {
        let Ok(path) = std::env::var("SJK_TICKS_PREVIEW") else {
            return;
        };
        let size = 128;
        let mut cells = vec![super::super::verified_badge::pixels(size)];
        for tick in [
            Tick::Jof,
            Tick::Sith,
            Tick::Jawa,
            Tick::Jkr,
            Tick::Trusted,
            Tick::Staff,
        ] {
            cells.push(pixels(size, tick, 0));
        }
        cells.push(skin_pixels(size, TickSkin::Moon));
        for frame in (0..CREATOR_FRAMES).step_by(5) {
            cells.push(pixels(size, Tick::Creator, frame));
        }
        let mut sheet = image::RgbaImage::new(size * cells.len() as u32, size);
        for (index, cell) in cells.iter().enumerate() {
            let cell = image::RgbaImage::from_raw(size, size, cell.clone()).unwrap();
            image::imageops::overlay(&mut sheet, &cell, i64::from(index as u32 * size), 0);
        }
        sheet.save(path).unwrap();
    }
}
