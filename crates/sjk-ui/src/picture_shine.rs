//! A painted picture made to shine ([`crate::DrawCommand::PictureShine`]), shaded per pixel
//! by the renderer from the picture's own texels, so the light keeps to what is painted:
//!
//! - relief: the painted shading read as height, lit by a point of light over the picture
//!   (the pointer, or a resting place above it), so engraved edges catch it as it moves;
//! - a diagonal band of light sweeping across, strongest on the bright metal;
//! - glints: small four-pointed stars twinkling on the brightest points, and flaring as
//!   the band passes them;
//! - glow: what is painted lit (bright, saturated texels: a flame, a gem, lit traces)
//!   pulses and blooms past its edges;
//! - a soft rim of the picture's own colour round its shape, reaching [`MARGIN`] past
//!   the picture.
//!
//! Masks come from the texels (luminance, saturation, coverage) and the picture's mip
//! chain (its blurred levels give the bloom and the rim), so any picture works without a
//! hand-made mask. [`shade`] is the reference for `ui_shapes.wgsl`, which evaluates the
//! same expressions per fragment, and for CPU previews.

use std::f32::consts::{PI, TAU};

use crate::shine::hash;

/// One picture's shine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureShine {
    /// Seconds, for the glints' twinkle and the glow's pulse (keep it under an hour or
    /// so for its precision).
    pub time: f32,
    /// Where the band of light lies along the picture's slant ([`diagonal`]): 0 at its
    /// top-left corner, 1 at its bottom-right; well off the picture (below -0.3 or past
    /// 1.3) none shows.
    pub sweep: f32,
    /// How bright the band is, 0 to 1.
    pub sweep_strength: f32,
    /// Where the light stands over the picture, a share of its width and height from its
    /// top left (it may lie off the picture).
    pub light: [f32; 2],
    /// The rim's colour, display values.
    pub colour: [f32; 3],
    /// How much of the finish shows, 0 (the plain picture) to 1.
    pub amount: f32,
    /// Opacity, `0..=1`.
    pub alpha: f32,
}

/// Glint cells across the picture: at most one star in each.
pub const GLINT_CELLS: f32 = 9.0;
/// Seconds between two twinkles of one glint, and how long each lasts.
pub const GLINT_PERIOD: f32 = 4.2;
pub const GLINT_TIME: f32 = 0.7;
/// Seconds of one pulse of the glow.
pub const PULSE_SECONDS: f32 = 2.6;
/// Mip levels above the drawn one sampled for the bloom and for the rim.
pub const BLOOM_LOD: f32 = 3.0;
pub const RIM_LOD: f32 = 3.5;
/// How far apart the rim's four blurred taps lie, a share of the picture.
pub const RIM_SPREAD: f32 = 0.03;
/// How far the drawn quad reaches past the picture each way, a share of its larger
/// side, so the rim and the bloom are not cut at its edge.
pub const MARGIN: f32 = 0.06;
/// How deep the painted shading reads as relief.
const RELIEF: f32 = 5.0;
/// The band's half width along the slant.
const BAND: f32 = 0.055;

const WARM: [f32; 3] = [1.0, 0.96, 0.86];
const STAR: [f32; 3] = [1.0, 0.98, 0.92];

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn luminance(c: [f32; 4]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

fn saturation(c: [f32; 4]) -> f32 {
    let high = c[0].max(c[1]).max(c[2]);
    let low = c[0].min(c[1]).min(c[2]);
    (high - low) / high.max(1.0e-4)
}

/// Where `at` (a share of the picture) lies along the sweep's slant, 0 at the top-left
/// corner to 1 at the bottom-right.
pub fn diagonal(at: [f32; 2]) -> f32 {
    (at[0] + 0.55 * at[1]) / 1.55
}

/// How much of texel `c` is bright metal the light runs over: bright, not too
/// saturated, covered.
pub fn metal(c: [f32; 4]) -> f32 {
    smoothstep(0.25, 0.75, luminance(c)) * (1.0 - 0.6 * smoothstep(0.5, 0.9, saturation(c))) * c[3]
}

/// How much of texel `c` is painted as giving light: bright and saturated.
pub fn emissive(c: [f32; 4]) -> f32 {
    let high = c[0].max(c[1]).max(c[2]);
    smoothstep(0.55, 0.9, high) * smoothstep(0.45, 0.8, saturation(c)) * c[3]
}

/// The glow's pulse at `time`, 0 to 1 and back.
pub fn pulse(time: f32) -> f32 {
    0.5 - 0.5 * (time / PULSE_SECONDS * TAU).cos()
}

/// How bright a glint's twinkle is at `time` for the glint seeded `seed`: a short rise
/// and fall once every [`GLINT_PERIOD`] seconds, each glint at its own moment.
pub fn twinkle(time: f32, seed: f32) -> f32 {
    let phase = (time / GLINT_PERIOD + seed * 7.13).rem_euclid(1.0) * GLINT_PERIOD;
    if phase >= GLINT_TIME {
        return 0.0;
    }
    let s = (PI * phase / GLINT_TIME).sin();
    s * s
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1.0e-6);
    [v[0] / length, v[1] / length, v[2] / length]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Straight-alpha `top` laid over `under` at `alpha`.
fn over(under: [f32; 4], top: [f32; 3], alpha: f32) -> [f32; 4] {
    let alpha = alpha.clamp(0.0, 1.0);
    let out = alpha + under[3] * (1.0 - alpha);
    if out <= 0.0 {
        return [0.0; 4];
    }
    let blend = |t: f32, u: f32| (t * alpha + u * under[3] * (1.0 - alpha)) / out;
    [
        blend(top[0], under[0]),
        blend(top[1], under[1]),
        blend(top[2], under[2]),
        out,
    ]
}

/// Straight-alpha `back` at `alpha` laid under `front`.
fn under(front: [f32; 4], back: [f32; 3], alpha: f32) -> [f32; 4] {
    let alpha = alpha.clamp(0.0, 1.0);
    let out = front[3] + alpha * (1.0 - front[3]);
    if out <= 0.0 {
        return [0.0; 4];
    }
    let blend = |f: f32, b: f32| (f * front[3] + b * alpha * (1.0 - front[3])) / out;
    [
        blend(front[0], back[0]),
        blend(front[1], back[1]),
        blend(front[2], back[2]),
        out,
    ]
}

/// Straight-alpha colour of the shining picture at `at` (a share of the picture from
/// its top left; up to [`MARGIN`] outside it), drawn `width` pixels wide from a texture
/// `edge` texels wide whose texels (straight alpha, with mips) `sample` gives at a place
/// and a level of detail.
pub fn shade(
    sample: impl Fn([f32; 2], f32) -> [f32; 4],
    edge: f32,
    at: [f32; 2],
    width: f32,
    shine: &PictureShine,
) -> [f32; 4] {
    let lod = (edge / width.max(1.0)).log2().max(0.0);
    // Nothing of the picture outside it: only its rim and bloom reach there.
    let inside = (0.0..=1.0).contains(&at[0]) && (0.0..=1.0).contains(&at[1]);
    let base = if inside { sample(at, lod) } else { [0.0; 4] };
    let amount = shine.amount.clamp(0.0, 1.0);
    if amount <= 0.0 {
        return [base[0], base[1], base[2], base[3] * shine.alpha];
    }
    // Relief: the painted shading as height, one drawn pixel across.
    let step = 1.5 / edge.min(width).max(1.0);
    let height = |c: [f32; 4]| luminance(c) * c[3];
    let gx = height(sample([at[0] + step, at[1]], lod)) - height(base);
    let gy = height(sample([at[0], at[1] + step], lod)) - height(base);
    let normal = normalize([-gx * RELIEF, -gy * RELIEF, 1.0]);
    let to_light = normalize([shine.light[0] - at[0], shine.light[1] - at[1], 0.55]);
    let half = normalize([to_light[0], to_light[1], to_light[2] + 1.0]);
    let specular = dot(normal, half).max(0.0).powf(32.0);
    let (lx, ly) = (at[0] - shine.light[0], at[1] - shine.light[1]);
    let glare = (-(lx * lx + ly * ly) / 0.08).exp();
    let shiny = metal(base);
    let lit = (specular * 0.8 + glare * 0.12) * shiny * amount;
    // The band of light, riding the bright metal.
    let off = (diagonal(at) - shine.sweep) / BAND;
    let band = (-off * off).exp();
    let wide = (-off * off / 9.0).exp() * 0.15;
    let swept = (band * (0.06 + 0.5 * shiny) + wide * shiny) * shine.sweep_strength * amount;
    // The painted lights pulse.
    let beat = pulse(shine.time);
    let glowing = emissive(base) * (0.12 + 0.3 * beat) * amount;
    let rgb = if base[3] > 0.0 {
        [0, 1, 2].map(|i| {
            (base[i] + lit * WARM[i] + swept * WARM[i] * base[3] + base[i] * glowing).min(1.0)
        })
    } else {
        [0.0; 3]
    };
    let mut out = [rgb[0], rgb[1], rgb[2], base[3]];
    // The rim of the picture's colour round its shape, behind it: four blurred taps.
    let r = RIM_SPREAD;
    let cover = [[r, r], [-r, r], [r, -r], [-r, -r]]
        .iter()
        .map(|[dx, dy]| sample([at[0] + dx, at[1] + dy], lod + RIM_LOD)[3])
        .sum::<f32>()
        * 0.25;
    let rim = smoothstep(0.02, 0.5, cover) * (0.3 + 0.12 * beat) * amount;
    out = under(out, shine.colour, rim);
    // The bloom of the painted lights past their edges, mostly round them.
    let blur = sample(at, lod + BLOOM_LOD);
    let bloom = emissive(blur) * (0.3 + 0.4 * beat) * amount * (1.0 - 0.6 * base[3]);
    let bloom_rgb = [0, 1, 2].map(|i| blur[i] + (1.0 - blur[i]) * 0.2);
    out = over(out, bloom_rgb, bloom * 0.6);
    // A glint in this cell, on a bright point, twinkling and flaring as the band passes.
    let cell = [at[0] * GLINT_CELLS, at[1] * GLINT_CELLS];
    let index = [cell[0].floor() as i32, cell[1].floor() as i32];
    let seed = hash(index);
    let place = [
        0.25 + 0.5 * hash([index[0] + 7, index[1]]),
        0.25 + 0.5 * hash([index[0], index[1] + 7]),
    ];
    let star_at = [
        (index[0] as f32 + place[0]) / GLINT_CELLS,
        (index[1] as f32 + place[1]) / GLINT_CELLS,
    ];
    let point = sample(star_at, lod + 1.0);
    let bright = smoothstep(0.55, 0.85, luminance(point)) * point[3];
    let passing = (diagonal(star_at) - shine.sweep) / (BAND * 1.4);
    let flare = (-passing * passing).exp() * shine.sweep_strength;
    let idle = if seed > 0.4 {
        twinkle(shine.time, seed)
    } else {
        0.0
    };
    let power = bright * (idle * 0.85).max(flare * 1.2) * amount;
    if power > 0.0 {
        // Four points and a core, in half cells from the star's middle.
        let dx = (cell[0] - index[0] as f32 - place[0]) * 2.0;
        let dy = (cell[1] - index[1] as f32 - place[1]) * 2.0;
        let arms = (-dx.abs() * 3.0).exp() * (-(dy * 16.0) * (dy * 16.0)).exp()
            + (-dy.abs() * 3.0).exp() * (-(dx * 16.0) * (dx * 16.0)).exp();
        let core = (-(dx * dx + dy * dy) * 30.0).exp();
        out = over(out, STAR, (power * (arms * 0.9 + core)).min(1.0));
    }
    out[3] = (out[3] * shine.alpha).clamp(0.0, 1.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test picture: a disc of brushed grey metal (radius 0.3 round the middle) on
    /// nothing, with a small saturated orange light at (0.5, 0.35); blurred levels spread
    /// its coverage a little.
    fn picture(at: [f32; 2], lod: f32) -> [f32; 4] {
        let spread = 0.01 * lod.max(0.0).exp2();
        let (dx, dy) = (at[0] - 0.5, at[1] - 0.5);
        let r = (dx * dx + dy * dy).sqrt();
        let cover = smoothstep(0.3 + spread, 0.3 - spread.min(0.29), r);
        let (lx, ly) = (at[0] - 0.5, at[1] - 0.35);
        if (lx * lx + ly * ly).sqrt() < 0.04 + spread * 0.5 {
            return [1.0, 0.55, 0.1, cover.max(0.5)];
        }
        let grey = 0.6 + 0.15 * (r * 60.0).sin();
        [grey, grey, grey * 1.02, cover]
    }

    fn shine() -> PictureShine {
        PictureShine {
            time: 1.0,
            sweep: -1.0,
            sweep_strength: 0.0,
            light: [0.3, 0.2],
            colour: [0.3, 0.8, 1.0],
            amount: 1.0,
            alpha: 1.0,
        }
    }

    #[test]
    fn no_amount_is_the_plain_picture() {
        let plain = PictureShine {
            amount: 0.0,
            ..shine()
        };
        let lod = (512.0_f32 / 340.0).log2();
        for at in [[0.5, 0.5], [0.1, 0.1], [0.5, 0.35]] {
            assert_eq!(shade(picture, 512.0, at, 340.0, &plain), picture(at, lod));
        }
        // Outside the picture, nothing.
        assert_eq!(shade(picture, 512.0, [-0.03, 0.5], 340.0, &plain)[3], 0.0);
    }

    #[test]
    fn the_band_brightens_the_metal_where_it_passes_and_nowhere_else() {
        let at = [0.5, 0.6];
        let still = shade(picture, 512.0, at, 512.0, &shine());
        let swept = shade(
            picture,
            512.0,
            at,
            512.0,
            &PictureShine {
                sweep: diagonal(at),
                sweep_strength: 1.0,
                ..shine()
            },
        );
        assert!(
            luminance(swept) > luminance(still) + 0.15,
            "{still:?} {swept:?}"
        );
        let far = shade(
            picture,
            512.0,
            at,
            512.0,
            &PictureShine {
                sweep: diagonal(at) + 0.5,
                sweep_strength: 1.0,
                ..shine()
            },
        );
        assert!((luminance(far) - luminance(still)).abs() < 0.02);
    }

    #[test]
    fn the_rim_glows_just_outside_the_shape_in_its_colour_and_not_far_off() {
        let near = shade(picture, 512.0, [0.5, 0.815], 512.0, &shine());
        assert!(near[3] > 0.05 && near[2] > near[0], "{near:?}");
        let corner = shade(picture, 512.0, [0.02, 0.02], 512.0, &shine());
        assert!(corner[3] < 0.01, "{corner:?}");
    }

    #[test]
    fn painted_lights_pulse_and_the_metal_does_not_count_as_one() {
        let at = [0.5, 0.35];
        let low = shade(
            picture,
            512.0,
            at,
            512.0,
            &PictureShine {
                time: 0.0,
                ..shine()
            },
        );
        let high = shade(
            picture,
            512.0,
            at,
            512.0,
            &PictureShine {
                time: PULSE_SECONDS * 0.5,
                ..shine()
            },
        );
        assert!(luminance(high) > luminance(low), "{low:?} {high:?}");
        assert!(emissive(picture([0.5, 0.6], 0.0)) < 0.01);
        assert!(emissive(picture(at, 0.0)) > 0.5);
    }

    #[test]
    fn twinkles_are_brief_and_periodic() {
        let on = (0..420)
            .filter(|step| twinkle(*step as f32 * 0.01, 0.3) > 0.0)
            .count();
        let share = on as f32 / 420.0;
        assert!((share - GLINT_TIME / GLINT_PERIOD).abs() < 0.03, "{share}");
        assert!((twinkle(1.0, 0.3) - twinkle(1.0 + GLINT_PERIOD, 0.3)).abs() < 1e-3);
    }

    #[test]
    fn the_light_follows_its_place() {
        let at = [0.35, 0.55];
        let lit = shade(
            picture,
            512.0,
            at,
            512.0,
            &PictureShine {
                light: at,
                ..shine()
            },
        );
        let away = shade(
            picture,
            512.0,
            at,
            512.0,
            &PictureShine {
                light: [0.95, 0.95],
                ..shine()
            },
        );
        assert!(luminance(lit) > luminance(away), "{lit:?} {away:?}");
    }
}
