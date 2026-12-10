//! Small menu flourishes shaded per pixel over a fixed area ([`crate::DrawCommand::Effect`]):
//! a lamp over a title, meteors crossing an area, a spotlight under the pointer, a light
//! running round a button's edge, twinkling sparkles, a tile's edge glowing near the
//! pointer, a light sweeping across a button and a ring spreading from a click. Each is
//! one quad (the moving border and the glowing edge four thin strips along the edge), no
//! texture, no pass of its own, a short fixed loop at most, and nothing computed where it
//! does not show.
//!
//! [`shade`] is the reference for `ui_shapes.wgsl`, which evaluates the same expressions
//! per fragment, and for CPU previews; [`pieces`] says which rectangles a renderer covers.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::Rect;
use crate::shine::hash;

/// Which flourish an [`Effect`] shades.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectKind {
    /// A bright line across the area at `focus[0]` pixels from its top, `focus[1]`
    /// pixels each side of the middle, and a soft cone of light falling from it: a lamp
    /// over a title. It opens out over its first second.
    Lamp,
    /// A few thin streaks crossing the area from its top right, each on its own clock,
    /// over a faint field of still stars.
    Meteors,
    /// A soft round light about `focus` (pixels from the area's top left) and the area's
    /// rounded edge lit near it, as strong as `amount`.
    Spotlight,
    /// A light running round the area's rounded edge with a fading tail, once every
    /// [`BORDER_LAP`] seconds, glowing a little outside it.
    MovingBorder,
    /// Small four-pointed stars twinkling in and out across the area.
    Sparkles,
    /// The area's rounded edge glowing where it is nearest `focus` (pixels from the
    /// area's top left, the pointer, which may be outside it), as strong as `amount`.
    GlowEdge,
    /// A slanted band of light sweeping once across the rounded area from left to right
    /// over [`SHIMMER_SWEEP`] seconds of `time` (seconds since the sweep began); nothing
    /// after it.
    Shimmer,
    /// A ring spreading from `focus` (the click, pixels from the area's top left) to the
    /// rounded area's far corner, a faint wash inside it, as far as `amount` (0 at the
    /// click to 1 gone), cut to the area.
    Ripple,
}

/// One flourish over its area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effect {
    pub kind: EffectKind,
    /// Seconds, for the motion (keep it under an hour or so for its precision).
    pub time: f32,
    /// The light's colour, display values (the theme's gold, say).
    pub colour: [f32; 3],
    /// The area's corner radius, pixels: the spotlight's and the moving border's edge.
    pub radius: f32,
    /// Where the light is, pixels: see each [`EffectKind`].
    pub focus: [f32; 2],
    /// How strong, 0 to 1: the spotlight's hold (eased in and out by the caller).
    pub amount: f32,
    /// Opacity, `0..=1`.
    pub alpha: f32,
}

/// Seconds a lap of the moving border takes.
pub const BORDER_LAP: f32 = 3.2;
/// How far the moving border's glow reaches outside its edge, and inside it, pixels.
pub const BORDER_OUTSIDE: f32 = 10.0;
pub const BORDER_INSIDE: f32 = 8.0;
/// Meteors at once, the shader's loop.
pub const METEORS: usize = 6;
/// A sparkle's cell, pixels: at most one sparkle in each.
pub const SPARKLE_CELL: f32 = 28.0;
/// Seconds the shimmer's band takes to cross its area.
pub const SHIMMER_SWEEP: f32 = 0.9;
/// How far the glowing edge's light reaches along the edge from the pointer, a share of
/// the area's longer side.
pub const GLOW_REACH: f32 = 0.42;

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

const WHITE: [f32; 3] = [1.0, 1.0, 1.0];

/// The rectangles a renderer covers to draw `effect` over `rect` (window pixels): the
/// area itself, or for the moving border four strips along its edge (its middle shows
/// nothing), at most four. The count used comes second.
pub fn pieces(effect: &Effect, rect: Rect) -> ([Rect; 4], usize) {
    let mut out = [rect; 4];
    if !matches!(effect.kind, EffectKind::MovingBorder | EffectKind::GlowEdge) {
        return (out, 1);
    }
    let (o, i) = (BORDER_OUTSIDE, BORDER_INSIDE);
    let outer = Rect::new(
        rect.x - o,
        rect.y - o,
        rect.width + o * 2.0,
        rect.height + o * 2.0,
    );
    // Small enough that the strips would meet: the whole of it.
    if rect.width <= i * 2.0 + 2.0 || rect.height <= i * 2.0 + 2.0 {
        out[0] = outer;
        return (out, 1);
    }
    let band = o + i;
    out[0] = Rect::new(outer.x, outer.y, outer.width, band);
    out[1] = Rect::new(outer.x, outer.bottom() - band, outer.width, band);
    out[2] = Rect::new(outer.x, outer.y + band, band, outer.height - band * 2.0);
    out[3] = Rect::new(
        outer.right() - band,
        outer.y + band,
        band,
        outer.height - band * 2.0,
    );
    (out, 4)
}

/// Signed distance from `point` (pixels from the area's top left) to the rounded area's
/// edge, negative inside.
fn rounded_distance(point: [f32; 2], size: [f32; 2], radius: f32) -> f32 {
    let [w, h] = size;
    let radius = radius.clamp(0.0, w.min(h) * 0.5);
    let qx = (point[0] - w * 0.5).abs() - (w * 0.5 - radius);
    let qy = (point[1] - h * 0.5).abs() - (h * 0.5 - radius);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

/// Where along a rounded rectangle's edge `p` lies (pixels from its middle, y down),
/// measured from the top's middle clockwise, in pixels of the edge's length; `a` and
/// `b` are the straight parts' half lengths and `r` the corners' radius.
pub fn perimeter_position(p: [f32; 2], a: f32, b: f32, r: f32) -> f32 {
    let [x, y] = p;
    let qx = x.abs() - a;
    let qy = y.abs() - b;
    let corner = qx > 0.0 && qy > 0.0;
    let side = qx > qy;
    let quarter = a + b + r * FRAC_PI_2;
    let bend = r * FRAC_PI_2;
    if x >= 0.0 && y < 0.0 {
        // Top right: the top from its middle, the corner, the right side's upper half.
        if corner {
            a + r * qx.atan2(qy)
        } else if side {
            a + bend + (y + b)
        } else {
            x.min(a)
        }
    } else if x >= 0.0 {
        // Bottom right: the right side's lower half, the corner, the bottom to its middle.
        if corner {
            quarter + b + r * qy.atan2(qx)
        } else if side {
            quarter + y.min(b)
        } else {
            quarter + b + bend + (a - x).max(0.0)
        }
    } else if y >= 0.0 {
        // Bottom left: the bottom on from its middle, the corner, the left side up.
        if corner {
            2.0 * quarter + a + r * qx.atan2(qy)
        } else if side {
            2.0 * quarter + a + bend + (b - y).max(0.0)
        } else {
            2.0 * quarter + (-x).min(a)
        }
    } else if corner {
        // Top left: the left side's upper half, the corner, the top to its middle.
        3.0 * quarter + b + r * qy.atan2(qx)
    } else if side {
        3.0 * quarter + (-y).min(b)
    } else {
        3.0 * quarter + b + bend + (x + a).max(0.0)
    }
}

/// Straight-alpha colour of `effect` at `point`, pixels from its area's top left, the
/// area being `size` pixels.
pub fn shade(point: [f32; 2], size: [f32; 2], effect: &Effect) -> [f32; 4] {
    if size[0] <= 0.0 || size[1] <= 0.0 || effect.alpha <= 0.0 {
        return [0.0; 4];
    }
    let [r, g, b, a] = match effect.kind {
        EffectKind::Lamp => lamp(point, size, effect),
        EffectKind::Meteors => meteors(point, size, effect),
        EffectKind::Spotlight => spotlight(point, size, effect),
        EffectKind::MovingBorder => moving_border(point, size, effect),
        EffectKind::Sparkles => sparkles(point, effect),
        EffectKind::GlowEdge => glow_edge(point, size, effect),
        EffectKind::Shimmer => shimmer(point, size, effect),
        EffectKind::Ripple => ripple(point, size, effect),
    };
    [r, g, b, (a * effect.alpha).clamp(0.0, 1.0)]
}

fn with(rgb: [f32; 3], alpha: f32) -> [f32; 4] {
    [rgb[0], rgb[1], rgb[2], alpha]
}

/// The lamp: a white-hot line with a soft halo, and a cone of the colour widening as it
/// falls, brightest under the line's middle; above the line only its halo.
fn lamp([x, y]: [f32; 2], [w, h]: [f32; 2], effect: &Effect) -> [f32; 4] {
    let t = effect.time;
    let [line_y, half_width] = effect.focus;
    let dx = x - w * 0.5;
    let dy = y - line_y;
    if dy < -24.0 {
        return [0.0; 4];
    }
    // It opens out from a third of its width over its first second, then breathes.
    let half = half_width * (0.35 + 0.65 * smoothstep(0.0, 0.9, t));
    let breath = 1.0 + 0.06 * (t * 1.7).sin();
    let beyond = (dx.abs() - half).max(0.0) / (half * 0.15 + 4.0);
    let ends = (-beyond * beyond).exp();
    let line = (-(dy / 1.2) * (dy / 1.2)).exp() * ends;
    let halo = (-(dy / 10.0) * (dy / 10.0)).exp() * ends * 0.35;
    let mut cone = 0.0;
    if dy > 0.0 {
        let spread = half + dy * 0.9;
        let across = dx.abs() / spread;
        let middle = dx / (half * 0.7);
        // Faded out before the area's sides and foot, so it never shows the area's edge.
        let edges = smoothstep(0.0, w * 0.12, x.min(w - x)) * smoothstep(0.0, h * 0.25, h - y);
        cone = ((1.0 - smoothstep(0.55, 1.0, across)) * (-dy / (h * 0.45)).exp() * 0.3 * breath
            + (-middle * middle).exp() * (-dy / (h * 0.25)).exp() * 0.14)
            * edges;
    }
    with(
        mix3(effect.colour, WHITE, (line * 0.75).min(1.0)),
        (line + halo + cone).min(1.0),
    )
}

/// The meteors: [`METEORS`] streaks falling to the lower left, each crossing in its own
/// time from its own place, its head white and its tail the colour; a few still stars.
fn meteors([x, y]: [f32; 2], [w, h]: [f32; 2], effect: &Effect) -> [f32; 4] {
    let t = effect.time;
    let direction = [-0.5_f32, 0.866];
    let travel = (w + h) * 1.3;
    let mut streak = 0.0_f32;
    let mut head = 0.0_f32;
    for index in 0..METEORS as i32 {
        let h1 = hash([index, 1]);
        let h2 = hash([index, 2]);
        let h3 = hash([index, 3]);
        let period = 2.2 + 2.4 * h1;
        let phase = (t / period + h2).fract();
        let start = [w * (0.15 + 1.1 * h3), -0.1 * h];
        let at = [
            start[0] + direction[0] * phase * travel,
            start[1] + direction[1] * phase * travel,
        ];
        let rel = [x - at[0], y - at[1]];
        let behind = -(rel[0] * direction[0] + rel[1] * direction[1]);
        let tail = 60.0 + 80.0 * h2;
        if !(-3.0..=tail).contains(&behind) {
            continue;
        }
        let across = (rel[0] * direction[1] - rel[1] * direction[0]) / 0.9;
        let life = (phase * PI).sin();
        let fade = (1.0 - behind.max(0.0) / tail).clamp(0.0, 1.0);
        streak = streak.max(fade * fade * (-across * across).exp() * life);
        let near = (rel[0] * rel[0] + rel[1] * rel[1]) / (2.2 * 2.2);
        head = head.max((-near).exp() * life);
    }
    // Still stars: one at most in each cell, faint, breathing slowly.
    let cell = 24.0;
    let at = [(x / cell).floor() as i32, (y / cell).floor() as i32];
    let seed = hash([at[0] + 1000, at[1]]);
    let mut star = 0.0;
    if seed > 0.9 {
        let sx = (at[0] as f32 + 0.2 + 0.6 * hash([at[0] + 2000, at[1]])) * cell;
        let sy = (at[1] as f32 + 0.2 + 0.6 * hash([at[0], at[1] + 2000])) * cell;
        let d = ((x - sx) * (x - sx) + (y - sy) * (y - sy)) / 0.8;
        star = (-d).exp() * (0.2 + 0.15 * (t * 1.3 + seed * 30.0).sin());
    }
    let alpha = (streak * 0.85 + head + star).min(1.0);
    with(
        mix3(effect.colour, WHITE, head.max(star * 2.0).min(1.0)),
        alpha,
    )
}

/// The spotlight: a soft round light about the focus and the inside of the edge lit near
/// it, both as strong as the hold; nothing outside the rounded area.
fn spotlight(point: [f32; 2], size: [f32; 2], effect: &Effect) -> [f32; 4] {
    let outside = rounded_distance(point, size, effect.radius);
    let coverage = (0.5 - outside).clamp(0.0, 1.0);
    let amount = effect.amount.clamp(0.0, 1.0);
    if coverage <= 0.0 || amount <= 0.0 {
        return [0.0; 4];
    }
    let reach = size[0].max(size[1]) * 0.45;
    let dx = (point[0] - effect.focus[0]) / reach;
    let dy = (point[1] - effect.focus[1]) / reach;
    let d = dx * dx + dy * dy;
    let fill = (-d * 2.2).exp() * 0.22;
    let rim = (outside + 0.75) / 0.9;
    let edge = (-rim * rim).exp() * (-d * 1.2).exp() * 0.8;
    let core = (-d * 9.0).exp();
    with(
        mix3(effect.colour, WHITE, core * 0.35),
        (fill + edge) * amount * coverage,
    )
}

/// The moving border: a line on the edge and a soft glow either side of it, lit only
/// near the running light, which fades behind it along the edge.
fn moving_border(point: [f32; 2], size: [f32; 2], effect: &Effect) -> [f32; 4] {
    let [w, h] = size;
    let edge = rounded_distance(point, size, effect.radius);
    if !(-BORDER_INSIDE..=BORDER_OUTSIDE).contains(&edge) {
        return [0.0; 4];
    }
    let radius = effect.radius.clamp(0.0, w.min(h) * 0.5);
    let (a, b) = (w * 0.5 - radius, h * 0.5 - radius);
    let length = 4.0 * (a + b) + 2.0 * PI * radius;
    let at = perimeter_position([point[0] - w * 0.5, point[1] - h * 0.5], a, b, radius);
    let head = (effect.time / BORDER_LAP).fract() * length;
    let behind = (head - at).rem_euclid(length);
    let tail = length * 0.28;
    let trail = (-behind / (tail * 0.35)).exp();
    let ahead = (length - behind) / 3.0;
    let light = trail.max((-ahead * ahead).exp());
    let line = (-edge * edge).exp();
    let glow = (-(edge / 6.0) * (edge / 6.0)).exp() * 0.45;
    let white = (-behind / (tail * 0.08)).exp().max((-ahead * ahead).exp());
    with(
        mix3(effect.colour, WHITE, white * 0.8),
        (light * (line + glow) * 0.95).min(1.0),
    )
}

/// The sparkles: about a quarter of the cells hold one, at its own place, twinkling in
/// and out on its own clock, four thin arms and a round core.
fn sparkles([x, y]: [f32; 2], effect: &Effect) -> [f32; 4] {
    let cell = SPARKLE_CELL;
    let at = [(x / cell).floor() as i32, (y / cell).floor() as i32];
    let seed = hash([at[0] + 3000, at[1] - 3000]);
    if seed < 0.72 {
        return [0.0; 4];
    }
    let cx = (at[0] as f32 + 0.3 + 0.4 * hash([at[0] + 4000, at[1]])) * cell;
    let cy = (at[1] as f32 + 0.3 + 0.4 * hash([at[0], at[1] + 4000])) * cell;
    let period = 1.6 + 1.8 * hash([at[0] + 5000, at[1] + 5000]);
    let phase = (effect.time / period + seed * 7.0).fract();
    let life = (phase * PI).sin();
    let life = life * life;
    let arm = 1.8 + 1.6 * hash([at[0] - 6000, at[1]]);
    let (rx, ry) = ((x - cx).abs(), (y - cy).abs());
    // Room to the cell's edge: the arms are gone before it.
    let room = cell * 0.3;
    let window = (1.0 - (rx * rx + ry * ry) / (room * room)).max(0.0);
    let arms =
        ((-rx / 0.9).exp() * (-ry / arm).exp() + (-ry / 0.9).exp() * (-rx / arm).exp()) * window;
    let core = (-(rx * rx + ry * ry) / 1.6).exp();
    with(
        mix3(effect.colour, WHITE, core),
        ((arms * 0.6 + core) * life).min(1.0),
    )
}

/// The glowing edge: the line on the rounded edge and a soft glow either side of it,
/// lit by how near the pointer is, white where nearest; nothing off the edge's band.
fn glow_edge(point: [f32; 2], size: [f32; 2], effect: &Effect) -> [f32; 4] {
    let amount = effect.amount.clamp(0.0, 1.0);
    let edge = rounded_distance(point, size, effect.radius);
    if amount <= 0.0 || !(-BORDER_INSIDE..=BORDER_OUTSIDE).contains(&edge) {
        return [0.0; 4];
    }
    let reach = size[0].max(size[1]) * GLOW_REACH;
    let dx = (point[0] - effect.focus[0]) / reach;
    let dy = (point[1] - effect.focus[1]) / reach;
    let near = (-(dx * dx + dy * dy) * 2.0).exp();
    let line = (-edge * edge).exp();
    let glow = (-(edge / 5.0) * (edge / 5.0)).exp() * 0.5;
    with(
        mix3(effect.colour, WHITE, near * near * 0.7),
        (near * (line + glow) * amount).min(1.0),
    )
}

/// The shimmer: a slanted band of light, a bright core in a soft glow, crossing the
/// rounded area once; nothing before or after its sweep or away from the band.
fn shimmer(point: [f32; 2], size: [f32; 2], effect: &Effect) -> [f32; 4] {
    let [w, h] = size;
    let progress = effect.time / SHIMMER_SWEEP;
    if !(0.0..1.0).contains(&progress) {
        return [0.0; 4];
    }
    let band = (w * 0.09).max(10.0);
    let eased = smoothstep(0.0, 1.0, progress);
    let centre = -band * 3.0 + (w + band * 6.0) * eased;
    // Slanted: the band leans right towards its top.
    let d = point[0] - (h * 0.5 - point[1]) * 0.45 - centre;
    if d.abs() > band * 3.0 {
        return [0.0; 4];
    }
    let outside = rounded_distance(point, size, effect.radius);
    let coverage = (0.5 - outside).clamp(0.0, 1.0);
    let soft = (-(d / band) * (d / band)).exp() * 0.32;
    let core = (-(d / (band * 0.25)) * (d / (band * 0.25))).exp() * 0.45;
    // It comes in and goes out at the button's ends.
    let life = (progress * PI).sin().sqrt();
    with(
        mix3(effect.colour, WHITE, 0.7 + core * 0.3),
        (soft + core) * life * coverage,
    )
}

/// The ripple: a ring spreading from the click to the far corner and thinning as it
/// goes, a faint wash inside it, both fading out; cut to the rounded area.
fn ripple(point: [f32; 2], size: [f32; 2], effect: &Effect) -> [f32; 4] {
    let amount = effect.amount;
    if !(0.0..1.0).contains(&amount) {
        return [0.0; 4];
    }
    let outside = rounded_distance(point, size, effect.radius);
    let coverage = (0.5 - outside).clamp(0.0, 1.0);
    if coverage <= 0.0 {
        return [0.0; 4];
    }
    let [fx, fy] = effect.focus;
    let far = fx.max(size[0] - fx).hypot(fy.max(size[1] - fy));
    // Fast at first, slowing as it reaches the corners.
    let grown = 1.0 - (1.0 - amount) * (1.0 - amount);
    let radius = far * grown;
    let distance = (point[0] - fx).hypot(point[1] - fy);
    let fade = 1.0 - amount;
    let width = 3.0 + 6.0 * amount;
    let ring = (-((distance - radius) / width) * ((distance - radius) / width)).exp();
    let wash = (1.0 - smoothstep(radius - 1.0, radius + 1.0, distance)) * 0.16;
    with(
        mix3(effect.colour, WHITE, ring * 0.6),
        ((ring * 0.75 + wash) * fade * coverage).min(1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn effect(kind: EffectKind) -> Effect {
        Effect {
            kind,
            time: 1.5,
            colour: [1.0, 0.78, 0.24],
            radius: 12.0,
            focus: [200.0, 100.0],
            amount: 1.0,
            alpha: 1.0,
        }
    }

    /// The edge's position runs from 0 at the top's middle round to its whole length,
    /// without a jump anywhere but where it starts again.
    #[test]
    fn the_perimeter_position_runs_round_without_jumps() {
        let (a, b, r) = (100.0, 20.0, 12.0);
        let length = 4.0 * (a + b) + 2.0 * PI * r;
        // Walk the edge itself, 2000 steps.
        let mut last = perimeter_position([0.0, -b - r], a, b, r);
        assert!(last.abs() < 1e-3, "{last}");
        let steps = 2000;
        let mut walked = 0.0;
        for step in 1..=steps {
            let s = length * step as f32 / steps as f32;
            // The point at edge position s, built by hand, side by side.
            let point = edge_point(s, a, b, r);
            let now = perimeter_position(point, a, b, r);
            let delta = (now - last).rem_euclid(length);
            assert!(delta < 1.0, "step {step}: {last} -> {now}");
            walked += delta;
            last = now;
        }
        assert!((walked - length).abs() < 1.0, "{walked} vs {length}");
    }

    /// The point at `s` along the edge, the same walk written forwards.
    fn edge_point(s: f32, a: f32, b: f32, r: f32) -> [f32; 2] {
        let parts = [
            (a, 0),
            (r * FRAC_PI_2, 1),
            (2.0 * b, 2),
            (r * FRAC_PI_2, 3),
            (2.0 * a, 4),
            (r * FRAC_PI_2, 5),
            (2.0 * b, 6),
            (r * FRAC_PI_2, 7),
            (a, 8),
        ];
        let mut left = s;
        for (length, part) in parts {
            if left <= length {
                let f = left;
                let turn = f / r.max(1e-6);
                return match part {
                    0 => [f, -b - r],
                    1 => [a + r * turn.sin(), -b - r * turn.cos()],
                    2 => [a + r, -b + f],
                    3 => [a + r * turn.cos(), b + r * turn.sin()],
                    4 => [a - f, b + r],
                    5 => [-a - r * turn.sin(), b + r * turn.cos()],
                    6 => [-a - r, b - f],
                    7 => [-a - r * turn.cos(), -b - r * turn.sin()],
                    _ => [-a + f, -b - r],
                };
            }
            left -= length;
        }
        [0.0, -b - r]
    }

    #[test]
    fn the_lamp_is_brightest_on_its_line_and_falls_below_it() {
        let lamp = effect(EffectKind::Lamp);
        let size = [400.0, 300.0];
        let line = shade([200.0, 200.0], size, &lamp);
        let below = shade([200.0, 240.0], size, &lamp);
        let above = shade([200.0, 150.0], size, &lamp);
        let aside = shade([20.0, 290.0], size, &lamp);
        assert!(line[3] > 0.9, "{line:?}");
        assert!(below[3] > 0.1 && below[3] < line[3], "{below:?}");
        assert_eq!(above[3], 0.0, "{above:?}");
        assert!(aside[3] < 0.02, "{aside:?}");
        // It fades out before the area's foot and sides: no hard edge.
        assert!(shade([200.0, 299.5], size, &lamp)[3] < 0.01);
        assert!(shade([0.5, 260.0], size, &lamp)[3] < 0.01);
    }

    #[test]
    fn meteors_cross_and_leave_most_of_the_area_clear() {
        let size = [400.0, 300.0];
        let mut lit = 0;
        let mut meteors = effect(EffectKind::Meteors);
        for frame in 0..4 {
            meteors.time = 0.3 + frame as f32 * 0.7;
            let mut now = 0;
            for y in (0..300).step_by(3) {
                for x in (0..400).step_by(3) {
                    if shade([x as f32, y as f32], size, &meteors)[3] > 0.3 {
                        now += 1;
                    }
                }
            }
            lit += now;
            assert!(now < 400, "frame {frame}: {now}");
        }
        assert!(lit > 0, "no meteor showed");
    }

    #[test]
    fn the_spotlight_follows_its_focus_and_hold() {
        let mut spot = effect(EffectKind::Spotlight);
        let size = [400.0, 300.0];
        let at = shade([200.0, 100.0], size, &spot)[3];
        let far = shade([380.0, 280.0], size, &spot)[3];
        assert!(at > far * 2.0, "{at} {far}");
        assert_eq!(shade([-2.0, 100.0], size, &spot)[3], 0.0);
        spot.amount = 0.0;
        assert_eq!(shade([200.0, 100.0], size, &spot)[3], 0.0);
    }

    /// The moving border lights its edge near the head only, and nothing in the middle.
    #[test]
    fn the_moving_border_lights_only_near_its_head() {
        let mut border = effect(EffectKind::MovingBorder);
        let size = [300.0, 60.0];
        border.time = 0.0;
        // The head starts at the top's middle.
        let head = shade([150.0, 0.0], size, &border)[3];
        let opposite = shade([150.0, 60.0], size, &border)[3];
        let middle = shade([150.0, 30.0], size, &border)[3];
        assert!(head > 0.8, "{head}");
        assert!(opposite < 0.01, "{opposite}");
        assert_eq!(middle, 0.0);
        // Its pieces cover the edge, not the middle.
        let (pieces, count) = pieces(&border, Rect::new(0.0, 0.0, 300.0, 60.0));
        assert_eq!(count, 4);
        assert!(
            !pieces[..count]
                .iter()
                .any(|piece| piece.contains(crate::Vec2::new(150.0, 30.0)))
        );
    }

    /// The glowing edge lights the edge near the pointer, not the far side, nor the middle,
    /// and only its edge strips are drawn.
    #[test]
    fn the_glowing_edge_lights_the_edge_nearest_the_pointer() {
        let mut glow = effect(EffectKind::GlowEdge);
        let size = [300.0, 200.0];
        glow.focus = [300.0, 100.0];
        let near = shade([300.0, 100.0], size, &glow)[3];
        let far = shade([0.0, 100.0], size, &glow)[3];
        assert!(near > 0.8, "{near}");
        assert!(far < 0.02, "{far}");
        assert_eq!(shade([150.0, 100.0], size, &glow)[3], 0.0);
        // The pointer just outside still lights the edge by it.
        glow.focus = [340.0, 100.0];
        assert!(shade([300.0, 100.0], size, &glow)[3] > 0.4);
        glow.amount = 0.0;
        assert_eq!(shade([300.0, 100.0], size, &glow)[3], 0.0);
        let (_, count) = pieces(&glow, Rect::new(0.0, 0.0, 300.0, 200.0));
        assert_eq!(count, 4);
    }

    /// The shimmer's band crosses once, left to right, and nothing shows after it.
    #[test]
    fn the_shimmer_crosses_once() {
        let mut sweep = effect(EffectKind::Shimmer);
        let size = [240.0, 56.0];
        sweep.radius = 28.0;
        let brightest = |sweep: &Effect| {
            (0..240)
                .map(|x| (x, shade([x as f32, 28.0], size, sweep)[3]))
                .fold(
                    (0, 0.0),
                    |best, (x, a)| if a > best.1 { (x, a) } else { best },
                )
        };
        sweep.time = SHIMMER_SWEEP * 0.3;
        let early = brightest(&sweep);
        sweep.time = SHIMMER_SWEEP * 0.7;
        let late = brightest(&sweep);
        assert!(early.1 > 0.3 && late.1 > 0.3, "{early:?} {late:?}");
        assert!(late.0 > early.0, "{early:?} {late:?}");
        sweep.time = SHIMMER_SWEEP + 0.1;
        assert_eq!(brightest(&sweep).1, 0.0);
        // Cut to the pill: nothing in its corner.
        sweep.time = 0.0;
        assert_eq!(shade([1.0, 1.0], size, &sweep)[3], 0.0);
    }

    /// The ripple's ring spreads from the click and is gone at its end.
    #[test]
    fn the_ripple_spreads_from_the_click_and_fades() {
        let mut ring = effect(EffectKind::Ripple);
        let size = [240.0, 56.0];
        ring.focus = [60.0, 28.0];
        ring.amount = 0.0;
        assert!(shade([60.0, 28.0], size, &ring)[3] > 0.5);
        assert!(shade([200.0, 28.0], size, &ring)[3] < 0.01);
        ring.amount = 0.6;
        let radius = 60.0_f32.max(180.0).hypot(28.0) * (1.0 - 0.4 * 0.4);
        let on_ring = shade([60.0 + radius, 28.0], size, &ring)[3];
        let inside = shade([60.0 + radius * 0.5, 28.0], size, &ring)[3];
        assert!(on_ring > inside, "{on_ring} {inside}");
        ring.amount = 1.0;
        assert_eq!(shade([60.0, 28.0], size, &ring)[3], 0.0);
    }

    #[test]
    fn sparkles_twinkle_in_some_cells_only() {
        let mut sparkle = effect(EffectKind::Sparkles);
        let size = [560.0, 280.0];
        let lit = |sparkle: &Effect| {
            let mut count = 0;
            for y in 0..280 {
                for x in 0..560 {
                    if shade([x as f32, y as f32], size, sparkle)[3] > 0.5 {
                        count += 1;
                    }
                }
            }
            count
        };
        let first = lit(&sparkle);
        assert!(first > 0 && first < 560 * 280 / 50, "{first}");
        sparkle.time += 0.6;
        assert_ne!(lit(&sparkle), first, "they twinkle");
    }
}
