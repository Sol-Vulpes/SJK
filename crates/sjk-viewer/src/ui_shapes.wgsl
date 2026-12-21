struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) size: vec2<f32>,
    @location(3) start_color: vec4<f32>,
    @location(4) end_color: vec4<f32>,
    @location(5) parameters: vec2<f32>,
    @location(6) uv: vec2<f32>,
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) start_color: vec4<f32>,
    @location(3) end_color: vec4<f32>,
    @location(4) parameters: vec2<f32>,
    @location(5) uv: vec2<f32>,
}

@group(0) @binding(0) var icon_texture: texture_2d<f32>;
@group(0) @binding(1) var icon_sampler: sampler;

// Half a mip level sharper than the GPU picks for an icon drawn smaller than its
// cell (`icons::MIP_LEVELS`): the levels keep small icons from going jagged, and the
// bias keeps HUD icons drawn at a third of their cell (the movement keys) from going
// soft between two levels. Textures without levels ignore it.
const ICON_MIP_BIAS: f32 = -0.5;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = vec4(input.position, 0.0, 1.0);
    output.local = input.local;
    output.size = input.size;
    output.start_color = input.start_color;
    output.end_color = input.end_color;
    output.parameters = input.parameters;
    output.uv = input.uv;
    return output;
}

// SJK's strafe aura, the same expressions as `sjk_ui::strafe_aura_shade` (aura.rs).
fn strafe_gain(speed: f32, acceleration: f32, wishspeed: f32, angle: f32) -> f32 {
    let along = speed * cos(angle);
    let add = clamp(wishspeed - along, 0.0, acceleration);
    let grow = 2.0 * along * add + add * add;
    let next = sqrt(max(speed * speed + grow, 0.0));
    if next + speed > 0.0 {
        return grow / (next + speed);
    }
    return 0.0;
}

// WGSL's pow is undefined for a negative base.
fn square(x: f32) -> f32 {
    return x * x;
}

fn wrap_angle(angle: f32) -> f32 {
    return angle - 6.2831855 * floor((angle + 3.1415927) / 6.2831855);
}

fn strafe_aura(input: VertexOutput) -> vec4<f32> {
    // start_color = (speed, acceleration, wish speed, base angle), end_color = (radius,
    // width, span, time), parameters.x = opacity, uv = the quad's corner from the centre.
    let speed = input.start_color.x;
    let acceleration = input.start_color.y;
    let wishspeed = input.start_color.z;
    let base = input.start_color.w;
    let radius = input.end_color.x;
    let half = input.end_color.y * 0.5;
    let span = input.end_color.z;
    let t = input.end_color.w;
    let pixel = input.uv + input.local * input.size;
    let across = (length(pixel) - radius) / half;
    if abs(across) > 1.6 || half <= 0.0 || speed <= 0.0 {
        discard;
    }
    let turn = wrap_angle(-1.5707964 - atan2(pixel.y, pixel.x));
    let fade = 1.0 - smoothstep(span - 0.15, span, abs(turn));
    let peak = acos(clamp((wishspeed - acceleration) / speed, -1.0, 1.0));
    let top = strafe_gain(speed, acceleration, wishspeed, peak);
    if fade <= 0.0 || top <= 0.0 {
        discard;
    }
    let angle = base + turn;
    let n = strafe_gain(speed, acceleration, wishspeed, angle) / top;
    let to_best = min(abs(wrap_angle(angle - peak)), abs(wrap_angle(angle + peak)));
    let flow = 0.5 + 0.5 * sin(to_best * 40.0 - t * 5.0 + sin(across * 3.0 + t * 1.7) * 1.2);
    let flicker = 0.5 + 0.5 * (sin(turn * 23.0 + t * 2.3 + across * 4.0) * sin(turn * 11.0 - t * 1.3));
    var pulse = 1.0;
    if strafe_gain(speed, acceleration, wishspeed, base) / top > 0.9 {
        pulse = 1.0 + 0.35 * sin(t * 9.0);
    }
    let seam = exp(-square(to_best / 0.02)) * exp(-square(across / 0.55));
    var rgb = vec3(1.0);
    var a = 0.0;
    if n > 0.0 {
        let hot = n * n;
        let flame = across / (0.35 + 0.65 * n) + (flow - 0.5) * 0.35;
        let body = exp(-flame * flame * 3.0);
        let core = exp(-square(across / 0.18));
        rgb = vec3(0.22 + 0.63 * hot, 0.5 + 0.45 * hot, 1.0);
        a = (body * (0.3 + 0.4 * flow + 0.2 * flicker) * sqrt(n) + core * 0.6 * hot) * pulse;
    } else if n < 0.0 {
        rgb = vec3(1.0, 0.28, 0.2);
        a = min(-n, 1.0) * 0.55 * exp(-square(across / 0.3)) * (0.7 + 0.3 * flow);
    }
    if seam > 0.0 {
        rgb = rgb + (vec3(1.0) - rgb) * seam;
        a = max(a, seam * 0.95 * min(pulse, 1.0));
    }
    a = clamp(a * fade * input.parameters.x, 0.0, 1.0);
    if a <= 0.0 {
        discard;
    }
    return vec4(rgb, a);
}

// A card's finish, the same expressions as `sjk_ui::card_shine_shade` (shine.rs).
// PCG hash of a lattice point, in [0, 1].
fn shine_hash(cell: vec2<i32>) -> f32 {
    var v = bitcast<u32>(cell.x) * 747796405u + 2891336453u;
    v = v ^ (bitcast<u32>(cell.y) * 2654435761u);
    v = v * 747796405u + 2891336453u;
    let word = ((v >> ((v >> 28u) + 4u)) ^ v) * 277803737u;
    return f32((word >> 22u) ^ word) / 4294967295.0;
}

fn shine_noise(p: vec2<f32>) -> f32 {
    let c = floor(p);
    let f = p - c;
    let u = f * f * (3.0 - 2.0 * f);
    let cell = vec2<i32>(c);
    let a = shine_hash(cell);
    let b = shine_hash(cell + vec2(1, 0));
    let d = shine_hash(cell + vec2(0, 1));
    let e = shine_hash(cell + vec2(1, 1));
    let top = a + (b - a) * u.x;
    let bottom = d + (e - d) * u.x;
    return top + (bottom - top) * u.y;
}

// Straight-alpha `top` at `alpha` over straight-alpha `under`.
fn shine_over(under: vec4<f32>, top: vec3<f32>, alpha_in: f32) -> vec4<f32> {
    let alpha = clamp(alpha_in, 0.0, 1.0);
    let out = alpha + under.a * (1.0 - alpha);
    if out <= 0.0 {
        return vec4(0.0);
    }
    return vec4((top * alpha + under.rgb * under.a * (1.0 - alpha)) / out, out);
}

const SUN_CORE: vec3<f32> = vec3(1.0, 0.97, 0.86);
const SUN_INNER: vec3<f32> = vec3(1.0, 0.72, 0.24);
const SUN_RIM_HOT: vec3<f32> = vec3(1.0, 0.42, 0.05);
const SUN_RIM_COOL: vec3<f32> = vec3(1.0, 0.2, 0.02);
const SUN_MOTE: vec3<f32> = vec3(1.0, 0.82, 0.42);

fn shine_holo(p: vec2<f32>, size: vec2<f32>, t: f32, light: vec2<f32>, hold: f32) -> vec4<f32> {
    let w = size.x;
    let h = size.y;
    let u = p.x / w;
    let v = p.y / h;
    let across = (p.x - light.x * w) + 0.84 * (p.y - light.y * h);
    let k = across / (0.68 * w);
    let pearl = mix(vec3(0.75, 0.85, 1.0), vec3(1.0, 0.7, 0.95), u);
    var out = vec4(pearl, 0.05 + 0.03 * u);
    let hue = k * 0.9 + 0.5 + 0.07 * sin(u * 5.0 + v * 2.0 + t * 0.6);
    var rainbow = 0.5 + 0.5 * cos(6.2831855 * (vec3(hue) - vec3(0.0, 1.0 / 3.0, 2.0 / 3.0)));
    rainbow = rainbow + (vec3(1.0) - rainbow) * 0.3;
    let envelope = exp(-k * k * 2.2);
    let strength = 0.26 + 0.04 * clamp(hold, 0.0, 1.0);
    out = shine_over(out, rainbow, 0.035 + strength * envelope);
    let line = across / (0.03 * w);
    let halo = across / (0.12 * w);
    let glint = exp(-line * line) * 0.3 + exp(-halo * halo) * 0.07;
    return shine_over(out, vec3(1.0), glint);
}

fn shine_solar(p: vec2<f32>, inside: f32, size: vec2<f32>, t: f32, light: vec2<f32>) -> vec4<f32> {
    let w = size.x;
    let h = size.y;
    let reach = max(w * 0.06, 5.0);
    let u = p.x / w;
    let v = p.y / h;
    var out = vec4(SUN_INNER, 0.06 * (1.0 - v));
    let across = (p.x - light.x * w) + 0.7 * (p.y - light.y * h);
    let wide = across / (0.16 * w);
    let thin = across / (0.025 * w);
    out = shine_over(out, SUN_INNER, exp(-wide * wide) * 0.07);
    out = shine_over(out, SUN_CORE, exp(-thin * thin) * 0.13);
    if inside > reach * 3.2 {
        return out;
    }
    let angle = atan2(v - 0.5, u - 0.5);
    var flare = 0.0;
    for (var index = 0; index < 3; index++) {
        let i = f32(index);
        let direction = select(1.0, -1.0, index == 1);
        let centre = direction * t * (0.32 + 0.11 * i) + i * 2.1;
        let off = wrap_angle(angle - centre) / 0.3;
        let swell = 0.55 + 0.45 * sin(t * 1.3 + i * 1.7);
        flare += exp(-off * off) * swell;
    }
    let q = p / reach;
    var grain = 0.62 * shine_noise(vec2(q.x * 0.55 + t * 0.35, q.y * 0.55 - t * 0.9))
        + 0.38 * shine_noise(vec2(q.x * 1.3 - t * 0.6, q.y * 1.3 - t * 1.6 + 17.0));
    grain = smoothstep(0.15, 0.85, grain);
    let ridge = 1.0 - abs(2.0 * shine_noise(vec2(q.x * 0.8 + 31.0, q.y * 0.8 - t * 1.2)) - 1.0);
    let tongue = ridge * ridge * ridge;
    let height = reach * (0.6 + 0.7 * grain + 0.9 * tongue + 0.8 * flare);
    let depth = max(inside, 0.0) / height;
    let shimmer = 1.0 + 0.045 * sin(t * 9.0 + u * 4.4) + 0.03 * sin(t * 15.7 - v * 8.2);
    if depth < 1.0 {
        let body = pow(1.0 - depth, 1.6);
        let bright = min(0.45 + 0.4 * grain + 0.25 * tongue + 0.6 * flare, 1.0);
        let rim = mix(SUN_RIM_HOT, SUN_RIM_COOL, clamp(1.0 - grain, 0.0, 1.0));
        var colour = mix(SUN_INNER, rim, smoothstep(0.15, 0.85, depth));
        let c = max(inside, 0.0) / (reach * 0.16);
        let core = exp(-c * c) * (0.6 + 0.4 * min(flare, 1.0));
        colour = mix(colour, SUN_CORE, core);
        out = shine_over(out, colour, min(body * bright * shimmer, 0.95));
    }
    let cell = reach * 0.9;
    let rise = vec2(p.x / cell, (p.y + t * reach * 1.1) / cell);
    let base = floor(rise);
    let at = vec2<i32>(base);
    let seed = shine_hash(at);
    if seed > 0.86 {
        let mx = base.x + 0.2 + 0.6 * shine_hash(at + vec2(7, 0));
        let my = base.y + 0.2 + 0.6 * shine_hash(at + vec2(0, 7));
        let dx = (rise.x - mx) * cell;
        let dy = (rise.y - my) * cell * 0.6;
        let dot_size = max(reach * 0.09, 0.9);
        let spot = (dx * dx + dy * dy) / (dot_size * dot_size);
        let twinkle = 0.5 + 0.5 * sin(t * 3.0 + seed * 40.0);
        let fade = 1.0 - smoothstep(reach * 1.2, reach * 3.0, inside);
        out = shine_over(out, SUN_MOTE, exp(-spot) * twinkle * fade * 0.9);
    }
    return out;
}

fn shine_glare(p: vec2<f32>, size: vec2<f32>, light: vec2<f32>, hold: f32) -> vec4<f32> {
    let spread = 0.32 * min(size.x, size.y);
    let d = (p - light * size) / spread;
    return vec4(vec3(1.0), 0.16 * exp(-dot(d, d)) * clamp(hold, 0.0, 1.0));
}

fn card_shine(input: VertexOutput) -> vec4<f32> {
    // start_color = (kind, time, light across, light down): kind 0 Holo, 1 Solar, 2 the
    // glare; end_color = (tile width, height, corner radius, the pointer's hold);
    // parameters.x = opacity; uv = the quad's top-left from the tile's.
    let size = input.end_color.xy;
    let p = input.uv + input.local * input.size;
    let radius = clamp(input.end_color.z, 0.0, min(size.x, size.y) * 0.5);
    let q = abs(p - size * 0.5) - (size * 0.5 - vec2(radius));
    let outside = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - radius;
    let coverage = clamp(0.5 - outside, 0.0, 1.0);
    if coverage <= 0.0 || size.x <= 0.0 || size.y <= 0.0 {
        discard;
    }
    let kind = input.start_color.x;
    let hold = input.end_color.w;
    var out: vec4<f32>;
    if kind > 1.5 {
        out = shine_glare(p, size, input.start_color.zw, hold);
    } else if kind > 0.5 {
        out = shine_solar(p, -outside, size, input.start_color.y, input.start_color.zw);
    } else {
        out = shine_holo(p, size, input.start_color.y, input.start_color.zw, hold);
    }
    let a = clamp(out.a * coverage * input.parameters.x, 0.0, 1.0);
    if a <= 0.0 {
        discard;
    }
    return vec4(out.rgb, a);
}

// Acrylic glass (`sjk_ui::acrylic`, the blur in `ui_renderer/backdrop.rs`): the frame under
// the 2D layer, blurred, its brightness held under a ceiling so text over it reads on any
// map, the tint over it at its alpha, a faint grain and a light top edge. start_color = the
// tint, end_color.x = the corner radius, local = the pixel's place from the backdrop's
// top-left and size = its size (pixels), uv = the pixel's place on the screen (0 to 1),
// parameters.x = opacity. The icon texture is the blurred frame here.
const ACRYLIC_CEILING: f32 = 0.42;
// The grain's strength, display values either side of the colour.
const ACRYLIC_GRAIN: f32 = 0.012;
// The light the top edge catches, and how much: a hairline, and a soft sheen under it.
// The light is white leaning a little towards the tint's hue (`ACRYLIC_LIGHT_HUE`), so it
// follows the SJK UI's theme: a warm light on the warm theme's glass, a cool one on the
// cold theme's.
const ACRYLIC_LIGHT_HUE: f32 = 0.22;
const ACRYLIC_EDGE: f32 = 0.2;
const ACRYLIC_SHEEN: f32 = 0.045;

fn acrylic(input: VertexOutput) -> vec4<f32> {
    let size = input.size;
    let p = input.local;
    let radius = clamp(input.end_color.x, 0.0, min(size.x, size.y) * 0.5);
    let q = abs(p - size * 0.5) - (size * 0.5 - vec2(radius));
    let outside = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - radius;
    let coverage = clamp(0.5 - outside, 0.0, 1.0);
    if coverage <= 0.0 || size.x <= 0.0 || size.y <= 0.0 {
        discard;
    }
    let blurred = textureSampleLevel(icon_texture, icon_sampler, input.uv, 0.0).rgb;
    let luma = dot(blurred, vec3(0.2126, 0.7152, 0.0722));
    let held = blurred * min(1.0, ACRYLIC_CEILING / max(luma, 1.0e-4));
    var rgb = mix(held, input.start_color.rgb, input.start_color.a);
    // The top edge: a hairline round the upper corners, then a sheen fading down.
    let rim = clamp(1.5 + outside, 0.0, 1.0);
    let upper = 1.0 - smoothstep(0.0, max(radius, 2.0) + 2.0, p.y);
    let sheen = 1.0 - smoothstep(0.0, max(size.y * 0.45, 1.0), p.y);
    let tint = input.start_color.rgb;
    let hue = tint / max(max(tint.r, max(tint.g, tint.b)), 1.0e-4);
    let light = mix(vec3(1.0), hue, ACRYLIC_LIGHT_HUE);
    rgb = mix(rgb, light, rim * upper * ACRYLIC_EDGE + sheen * sheen * ACRYLIC_SHEEN);
    rgb = rgb + (shine_hash(vec2<i32>(floor(input.position.xy))) - 0.5) * 2.0 * ACRYLIC_GRAIN;
    let a = clamp(coverage * input.parameters.x, 0.0, 1.0);
    if a <= 0.0 {
        discard;
    }
    return vec4(clamp(rgb, vec3(0.0), vec3(1.0)), a);
}

// The menu effects, the same expressions as `sjk_ui::effect_shade` (effects.rs).
// start_color = (r, g, b, time), end_color = (kind, corner radius, focus x, focus y):
// kind 0 the lamp, 1 meteors, 2 the spotlight, 3 the moving border, 4 sparkles, 5 the
// glowing edge, 6 the shimmer, 7 the ripple;
// uv.x = amount; parameters.x = opacity; local = the pixel's place from the area's top
// left and size = the area's size, pixels.
const EFFECT_BORDER_LAP: f32 = 3.2;
const EFFECT_BORDER_OUTSIDE: f32 = 10.0;
const EFFECT_BORDER_INSIDE: f32 = 8.0;
const EFFECT_SPARKLE_CELL: f32 = 28.0;
const EFFECT_SHIMMER_SWEEP: f32 = 0.9;
const EFFECT_GLOW_REACH: f32 = 0.42;

fn effect_rounded(p: vec2<f32>, size: vec2<f32>, radius_in: f32) -> f32 {
    let radius = clamp(radius_in, 0.0, min(size.x, size.y) * 0.5);
    let q = abs(p - size * 0.5) - (size * 0.5 - vec2(radius));
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn effect_lamp(p: vec2<f32>, size: vec2<f32>, colour: vec3<f32>, t: f32, focus: vec2<f32>) -> vec4<f32> {
    let dx = p.x - size.x * 0.5;
    let dy = p.y - focus.x;
    if dy < -24.0 {
        return vec4(0.0);
    }
    let half = focus.y * (0.35 + 0.65 * smoothstep(0.0, 0.9, t));
    let breath = 1.0 + 0.06 * sin(t * 1.7);
    let beyond = max(abs(dx) - half, 0.0) / (half * 0.15 + 4.0);
    let ends = exp(-beyond * beyond);
    let line = exp(-square(dy / 1.2)) * ends;
    let halo = exp(-square(dy / 10.0)) * ends * 0.35;
    var cone = 0.0;
    if dy > 0.0 {
        let spread = half + dy * 0.9;
        let across = abs(dx) / spread;
        let middle = dx / (half * 0.7);
        let edges = smoothstep(0.0, size.x * 0.12, min(p.x, size.x - p.x))
            * smoothstep(0.0, size.y * 0.25, size.y - p.y);
        cone = ((1.0 - smoothstep(0.55, 1.0, across)) * exp(-dy / (size.y * 0.45)) * 0.3 * breath
            + exp(-middle * middle) * exp(-dy / (size.y * 0.25)) * 0.14)
            * edges;
    }
    return vec4(mix(colour, vec3(1.0), min(line * 0.75, 1.0)), min(line + halo + cone, 1.0));
}

fn effect_meteors(p: vec2<f32>, size: vec2<f32>, colour: vec3<f32>, t: f32) -> vec4<f32> {
    let direction = vec2(-0.5, 0.866);
    let travel = (size.x + size.y) * 1.3;
    var streak = 0.0;
    var head = 0.0;
    for (var index = 0; index < 6; index++) {
        let h1 = shine_hash(vec2(index, 1));
        let h2 = shine_hash(vec2(index, 2));
        let h3 = shine_hash(vec2(index, 3));
        let period = 2.2 + 2.4 * h1;
        let phase = fract(t / period + h2);
        let start = vec2(size.x * (0.15 + 1.1 * h3), -0.1 * size.y);
        let at = start + direction * phase * travel;
        let rel = p - at;
        let behind = -dot(rel, direction);
        let tail = 60.0 + 80.0 * h2;
        if behind < -3.0 || behind > tail {
            continue;
        }
        let across = (rel.x * direction.y - rel.y * direction.x) / 0.9;
        let life = sin(phase * 3.1415927);
        let fade = clamp(1.0 - max(behind, 0.0) / tail, 0.0, 1.0);
        streak = max(streak, fade * fade * exp(-across * across) * life);
        head = max(head, exp(-dot(rel, rel) / (2.2 * 2.2)) * life);
    }
    let cell = 24.0;
    let at = vec2<i32>(floor(p / cell));
    let seed = shine_hash(at + vec2(1000, 0));
    var star = 0.0;
    if seed > 0.9 {
        let s = (vec2<f32>(at) + vec2(
            0.2 + 0.6 * shine_hash(at + vec2(2000, 0)),
            0.2 + 0.6 * shine_hash(at + vec2(0, 2000)),
        )) * cell;
        let d = dot(p - s, p - s) / 0.8;
        star = exp(-d) * (0.2 + 0.15 * sin(t * 1.3 + seed * 30.0));
    }
    let alpha = min(streak * 0.85 + head + star, 1.0);
    return vec4(mix(colour, vec3(1.0), min(max(head, star * 2.0), 1.0)), alpha);
}

fn effect_spotlight(p: vec2<f32>, size: vec2<f32>, colour: vec3<f32>, radius: f32, focus: vec2<f32>, amount_in: f32) -> vec4<f32> {
    let outside = effect_rounded(p, size, radius);
    let coverage = clamp(0.5 - outside, 0.0, 1.0);
    let amount = clamp(amount_in, 0.0, 1.0);
    if coverage <= 0.0 || amount <= 0.0 {
        return vec4(0.0);
    }
    let reach = max(size.x, size.y) * 0.45;
    let delta = (p - focus) / reach;
    let d = dot(delta, delta);
    let fill = exp(-d * 2.2) * 0.22;
    let rim = (outside + 0.75) / 0.9;
    let edge = exp(-rim * rim) * exp(-d * 1.2) * 0.8;
    let core = exp(-d * 9.0);
    return vec4(mix(colour, vec3(1.0), core * 0.35), (fill + edge) * amount * coverage);
}

// `sjk_ui::perimeter_position`: where along the rounded edge `p` (from the middle) lies.
fn effect_perimeter(p: vec2<f32>, a: f32, b: f32, r: f32) -> f32 {
    let qx = abs(p.x) - a;
    let qy = abs(p.y) - b;
    let corner = qx > 0.0 && qy > 0.0;
    let side = qx > qy;
    let quarter = a + b + r * 1.5707964;
    let bend = r * 1.5707964;
    if p.x >= 0.0 && p.y < 0.0 {
        if corner {
            return a + r * atan2(qx, qy);
        } else if side {
            return a + bend + (p.y + b);
        }
        return min(p.x, a);
    } else if p.x >= 0.0 {
        if corner {
            return quarter + b + r * atan2(qy, qx);
        } else if side {
            return quarter + min(p.y, b);
        }
        return quarter + b + bend + max(a - p.x, 0.0);
    } else if p.y >= 0.0 {
        if corner {
            return 2.0 * quarter + a + r * atan2(qx, qy);
        } else if side {
            return 2.0 * quarter + a + bend + max(b - p.y, 0.0);
        }
        return 2.0 * quarter + min(-p.x, a);
    } else if corner {
        return 3.0 * quarter + b + r * atan2(qy, qx);
    } else if side {
        return 3.0 * quarter + min(-p.y, b);
    }
    return 3.0 * quarter + b + bend + max(p.x + a, 0.0);
}

fn effect_border(p: vec2<f32>, size: vec2<f32>, colour: vec3<f32>, t: f32, radius_in: f32) -> vec4<f32> {
    let edge = effect_rounded(p, size, radius_in);
    if edge > EFFECT_BORDER_OUTSIDE || edge < -EFFECT_BORDER_INSIDE {
        return vec4(0.0);
    }
    let radius = clamp(radius_in, 0.0, min(size.x, size.y) * 0.5);
    let a = size.x * 0.5 - radius;
    let b = size.y * 0.5 - radius;
    let total = 4.0 * (a + b) + 6.2831855 * radius;
    let at = effect_perimeter(p - size * 0.5, a, b, radius);
    let head = fract(t / EFFECT_BORDER_LAP) * total;
    let behind_raw = head - at;
    let behind = behind_raw - total * floor(behind_raw / total);
    let tail = total * 0.28;
    let trail = exp(-behind / (tail * 0.35));
    let ahead = (total - behind) / 3.0;
    let lead = exp(-ahead * ahead);
    let light = max(trail, lead);
    let line = exp(-edge * edge);
    let glow = exp(-square(edge / 6.0)) * 0.45;
    let white = max(exp(-behind / (tail * 0.08)), lead);
    return vec4(mix(colour, vec3(1.0), white * 0.8), min(light * (line + glow) * 0.95, 1.0));
}

fn effect_sparkles(p: vec2<f32>, colour: vec3<f32>, t: f32) -> vec4<f32> {
    let cell = EFFECT_SPARKLE_CELL;
    let at = vec2<i32>(floor(p / cell));
    let seed = shine_hash(at + vec2(3000, -3000));
    if seed < 0.72 {
        return vec4(0.0);
    }
    let c = (vec2<f32>(at) + vec2(
        0.3 + 0.4 * shine_hash(at + vec2(4000, 0)),
        0.3 + 0.4 * shine_hash(at + vec2(0, 4000)),
    )) * cell;
    let period = 1.6 + 1.8 * shine_hash(at + vec2(5000, 5000));
    let phase = fract(t / period + seed * 7.0);
    let life = square(sin(phase * 3.1415927));
    let arm = 1.8 + 1.6 * shine_hash(at + vec2(-6000, 0));
    let r = abs(p - c);
    let room = cell * 0.3;
    let window = max(1.0 - dot(r, r) / (room * room), 0.0);
    let arms = (exp(-r.x / 0.9) * exp(-r.y / arm) + exp(-r.y / 0.9) * exp(-r.x / arm)) * window;
    let core = exp(-dot(r, r) / 1.6);
    return vec4(mix(colour, vec3(1.0), core), min((arms * 0.6 + core) * life, 1.0));
}

fn effect_glow_edge(p: vec2<f32>, size: vec2<f32>, colour: vec3<f32>, radius: f32, focus: vec2<f32>, amount_in: f32) -> vec4<f32> {
    let amount = clamp(amount_in, 0.0, 1.0);
    let edge = effect_rounded(p, size, radius);
    if amount <= 0.0 || edge > EFFECT_BORDER_OUTSIDE || edge < -EFFECT_BORDER_INSIDE {
        return vec4(0.0);
    }
    let delta = (p - focus) / (max(size.x, size.y) * EFFECT_GLOW_REACH);
    let near = exp(-dot(delta, delta) * 2.0);
    let line = exp(-edge * edge);
    let glow = exp(-square(edge / 5.0)) * 0.5;
    return vec4(mix(colour, vec3(1.0), near * near * 0.7), min(near * (line + glow) * amount, 1.0));
}

fn effect_shimmer(p: vec2<f32>, size: vec2<f32>, colour: vec3<f32>, t: f32, radius: f32) -> vec4<f32> {
    let progress = t / EFFECT_SHIMMER_SWEEP;
    if progress < 0.0 || progress >= 1.0 {
        return vec4(0.0);
    }
    let band = max(size.x * 0.09, 10.0);
    let eased = smoothstep(0.0, 1.0, progress);
    let centre = -band * 3.0 + (size.x + band * 6.0) * eased;
    let d = p.x - (size.y * 0.5 - p.y) * 0.45 - centre;
    if abs(d) > band * 3.0 {
        return vec4(0.0);
    }
    let coverage = clamp(0.5 - effect_rounded(p, size, radius), 0.0, 1.0);
    let soft = exp(-square(d / band)) * 0.32;
    let core = exp(-square(d / (band * 0.25))) * 0.45;
    let life = sqrt(sin(progress * 3.1415927));
    return vec4(mix(colour, vec3(1.0), 0.7 + core * 0.3), (soft + core) * life * coverage);
}

fn effect_ripple(p: vec2<f32>, size: vec2<f32>, colour: vec3<f32>, radius_in: f32, focus: vec2<f32>, amount: f32) -> vec4<f32> {
    if amount < 0.0 || amount >= 1.0 {
        return vec4(0.0);
    }
    let coverage = clamp(0.5 - effect_rounded(p, size, radius_in), 0.0, 1.0);
    if coverage <= 0.0 {
        return vec4(0.0);
    }
    let far = length(max(focus, size - focus));
    let grown = 1.0 - square(1.0 - amount);
    let radius = far * grown;
    let distance = length(p - focus);
    let fade = 1.0 - amount;
    let width = 3.0 + 6.0 * amount;
    let ring = exp(-square((distance - radius) / width));
    let wash = (1.0 - smoothstep(radius - 1.0, radius + 1.0, distance)) * 0.16;
    return vec4(mix(colour, vec3(1.0), ring * 0.6), min((ring * 0.75 + wash) * fade * coverage, 1.0));
}

fn menu_effect(input: VertexOutput) -> vec4<f32> {
    let size = input.size;
    let p = input.local;
    let colour = input.start_color.rgb;
    let t = input.start_color.w;
    let kind = input.end_color.x;
    var out: vec4<f32>;
    if kind > 6.5 {
        out = effect_ripple(p, size, colour, input.end_color.y, input.end_color.zw, input.uv.x);
    } else if kind > 5.5 {
        out = effect_shimmer(p, size, colour, t, input.end_color.y);
    } else if kind > 4.5 {
        out = effect_glow_edge(p, size, colour, input.end_color.y, input.end_color.zw, input.uv.x);
    } else if kind > 3.5 {
        out = effect_sparkles(p, colour, t);
    } else if kind > 2.5 {
        out = effect_border(p, size, colour, t, input.end_color.y);
    } else if kind > 1.5 {
        out = effect_spotlight(p, size, colour, input.end_color.y, input.end_color.zw, input.uv.x);
    } else if kind > 0.5 {
        out = effect_meteors(p, size, colour, t);
    } else {
        out = effect_lamp(p, size, colour, t, input.end_color.zw);
    }
    let a = clamp(out.a * input.parameters.x, 0.0, 1.0);
    if a <= 0.0 || size.x <= 0.0 || size.y <= 0.0 {
        discard;
    }
    return vec4(out.rgb, a);
}

// A painted picture made to shine, the same expressions as `sjk_ui::picture_shine_shade`
// (picture_shine.rs). local is the place on the picture (0..1, a little past it in the
// margin), size the picture's size in pixels, start_color the rim colour and the time,
// end_color the sweep, its strength and the light; parameters.y is 10 + 0.4 * amount.
fn ps_luminance(c: vec4<f32>) -> f32 {
    return dot(c.rgb, vec3(0.299, 0.587, 0.114));
}

fn ps_saturation(c: vec4<f32>) -> f32 {
    let high = max(c.r, max(c.g, c.b));
    let low = min(c.r, min(c.g, c.b));
    return (high - low) / max(high, 1.0e-4);
}

fn ps_diagonal(at: vec2<f32>) -> f32 {
    return (at.x + 0.55 * at.y) / 1.55;
}

fn ps_metal(c: vec4<f32>) -> f32 {
    return smoothstep(0.25, 0.75, ps_luminance(c)) * (1.0 - 0.6 * smoothstep(0.5, 0.9, ps_saturation(c))) * c.a;
}

fn ps_emissive(c: vec4<f32>) -> f32 {
    let high = max(c.r, max(c.g, c.b));
    return smoothstep(0.55, 0.9, high) * smoothstep(0.45, 0.8, ps_saturation(c)) * c.a;
}

// Straight-alpha `back` at `alpha_in` laid under straight-alpha `front`.
fn ps_under(front: vec4<f32>, back: vec3<f32>, alpha_in: f32) -> vec4<f32> {
    let alpha = clamp(alpha_in, 0.0, 1.0);
    let out = front.a + alpha * (1.0 - front.a);
    if out <= 0.0 {
        return vec4(0.0);
    }
    return vec4((front.rgb * front.a + back * alpha * (1.0 - front.a)) / out, out);
}

fn ps_sample(at: vec2<f32>, lod: f32) -> vec4<f32> {
    return textureSampleLevel(icon_texture, icon_sampler, at, lod);
}

const PS_GLINT_CELLS: f32 = 9.0;
const PS_GLINT_PERIOD: f32 = 4.2;
const PS_GLINT_TIME: f32 = 0.7;
const PS_PULSE_SECONDS: f32 = 2.6;
const PS_BLOOM_LOD: f32 = 3.0;
const PS_RIM_LOD: f32 = 3.5;
const PS_RIM_SPREAD: f32 = 0.03;
const PS_RELIEF: f32 = 5.0;
const PS_BAND: f32 = 0.055;
const PS_WARM: vec3<f32> = vec3(1.0, 0.96, 0.86);
const PS_STAR: vec3<f32> = vec3(1.0, 0.98, 0.92);

fn picture_shine(input: VertexOutput) -> vec4<f32> {
    let at = input.local;
    let edge = f32(textureDimensions(icon_texture).x);
    let width = max(input.size.x, 1.0);
    let lod = max(log2(edge / width), 0.0);
    let time = input.start_color.a;
    let sweep = input.end_color.x;
    let strength = input.end_color.y;
    let light = input.end_color.zw;
    let amount = clamp((input.parameters.y - 10.0) / 0.4, 0.0, 1.0);
    let inside = all(at >= vec2(0.0)) && all(at <= vec2(1.0));
    var base = vec4(0.0);
    if inside {
        base = ps_sample(at, lod);
    }
    // Relief: the painted shading as height, one drawn pixel across.
    let step = 1.5 / max(min(edge, width), 1.0);
    let h0 = ps_luminance(base) * base.a;
    let sx = ps_sample(at + vec2(step, 0.0), lod);
    let sy = ps_sample(at + vec2(0.0, step), lod);
    let gx = ps_luminance(sx) * sx.a - h0;
    let gy = ps_luminance(sy) * sy.a - h0;
    let normal = normalize(vec3(-gx * PS_RELIEF, -gy * PS_RELIEF, 1.0));
    let to_light = normalize(vec3(light - at, 0.55));
    let half_vector = normalize(to_light + vec3(0.0, 0.0, 1.0));
    let specular = pow(max(dot(normal, half_vector), 0.0), 32.0);
    let l = at - light;
    let glare = exp(-dot(l, l) / 0.08);
    let shiny = ps_metal(base);
    let lit = (specular * 0.8 + glare * 0.12) * shiny * amount;
    // The band of light, riding the bright metal.
    let off = (ps_diagonal(at) - sweep) / PS_BAND;
    let band = exp(-off * off);
    let wide = exp(-off * off / 9.0) * 0.15;
    let swept = (band * (0.06 + 0.5 * shiny) + wide * shiny) * strength * amount;
    // The painted lights pulse.
    let beat = 0.5 - 0.5 * cos(time / PS_PULSE_SECONDS * 6.2831853);
    let glowing = ps_emissive(base) * (0.12 + 0.3 * beat) * amount;
    var rgb = vec3(0.0);
    if base.a > 0.0 {
        rgb = min(base.rgb + lit * PS_WARM + swept * PS_WARM * base.a + base.rgb * glowing, vec3(1.0));
    }
    var out = vec4(rgb, base.a);
    // The rim of the picture's colour round its shape, behind it: four blurred taps.
    let r = PS_RIM_SPREAD;
    let cover = (ps_sample(at + vec2(r, r), lod + PS_RIM_LOD).a
        + ps_sample(at + vec2(-r, r), lod + PS_RIM_LOD).a
        + ps_sample(at + vec2(r, -r), lod + PS_RIM_LOD).a
        + ps_sample(at + vec2(-r, -r), lod + PS_RIM_LOD).a) * 0.25;
    let rim = smoothstep(0.02, 0.5, cover) * (0.3 + 0.12 * beat) * amount;
    out = ps_under(out, input.start_color.rgb, rim);
    // The bloom of the painted lights past their edges, mostly round them.
    let blur = ps_sample(at, lod + PS_BLOOM_LOD);
    let bloom = ps_emissive(blur) * (0.3 + 0.4 * beat) * amount * (1.0 - 0.6 * base.a);
    out = shine_over(out, blur.rgb + (vec3(1.0) - blur.rgb) * 0.2, bloom * 0.6);
    // A glint in this cell, on a bright point, twinkling and flaring as the band passes.
    let cell = at * PS_GLINT_CELLS;
    let index = vec2<i32>(floor(cell));
    let seed = shine_hash(index);
    let place = vec2(
        0.25 + 0.5 * shine_hash(index + vec2(7, 0)),
        0.25 + 0.5 * shine_hash(index + vec2(0, 7)),
    );
    let star_at = (vec2<f32>(index) + place) / PS_GLINT_CELLS;
    let point = ps_sample(star_at, lod + 1.0);
    let bright = smoothstep(0.55, 0.85, ps_luminance(point)) * point.a;
    let passing = (ps_diagonal(star_at) - sweep) / (PS_BAND * 1.4);
    let flare = exp(-passing * passing) * strength;
    var idle = 0.0;
    if seed > 0.4 {
        let phase = fract(time / PS_GLINT_PERIOD + seed * 7.13) * PS_GLINT_PERIOD;
        if phase < PS_GLINT_TIME {
            let s = sin(3.14159265 * phase / PS_GLINT_TIME);
            idle = s * s;
        }
    }
    let power = bright * max(idle * 0.85, flare * 1.2) * amount;
    if power > 0.0 {
        let d = (cell - vec2<f32>(index) - place) * 2.0;
        let arms = exp(-abs(d.x) * 3.0) * exp(-(d.y * 16.0) * (d.y * 16.0))
            + exp(-abs(d.y) * 3.0) * exp(-(d.x * 16.0) * (d.x * 16.0));
        let core = exp(-dot(d, d) * 30.0);
        out = shine_over(out, PS_STAR, min(power * (arms * 0.9 + core), 1.0));
    }
    let a = clamp(out.a * input.parameters.x, 0.0, 1.0);
    if a <= 0.0 {
        discard;
    }
    return vec4(out.rgb, a);
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    if input.parameters.y > 9.5 {
        return picture_shine(input);
    }
    if input.parameters.y > 8.5 {
        return menu_effect(input);
    }
    if input.parameters.y > 7.5 {
        return acrylic(input);
    }
    if input.parameters.y > 6.5 {
        // Convex polygon, a fan of triangles from its middle: local.x is the distance in
        // pixels to the triangle's outer edge, so coverage fades across the last pixel
        // inside the polygon. parameters.x is 1 for a textured one.
        let sampled = textureSampleBias(icon_texture, icon_sampler, input.uv, ICON_MIP_BIAS);
        let coverage = clamp(input.local.x, 0.0, 1.0);
        if coverage <= 0.0 {
            discard;
        }
        let color = select(input.start_color, sampled * input.start_color, input.parameters.x > 0.5);
        return vec4(color.rgb, color.a * coverage);
    }
    if input.parameters.y > 5.5 {
        return card_shine(input);
    }
    if input.parameters.y > 4.5 {
        return strafe_aura(input);
    }
    if input.parameters.y > 3.5 {
        // Straight stroke: the quad runs along the line with one pixel of margin on
        // each side; coverage fades across one pixel at the stroke's edges.
        // end_color.x = stroke width in pixels.
        let across = abs(input.local.y - 0.5) * input.size.y - input.end_color.x * 0.5;
        let coverage = clamp(0.5 - across, 0.0, 1.0);
        if coverage <= 0.0 {
            discard;
        }
        return vec4(input.start_color.rgb, input.start_color.a * coverage);
    }
    if input.parameters.y > 2.5 {
        // Arc stroke with round caps: distance to the nearest point of the centre
        // line, which is the circle's arc clamped to its angular range.
        // end_color = (radius, width, start angle, sweep) in pixels and radians. The
        // knockout stripe, where the stroke is left out, is parameters.x (left edge), uv.x
        // (right edge) and uv.y (half height), in pixels from the centre; a zero height
        // is no stripe.
        let radius = input.end_color.x;
        let half_width = input.end_color.y * 0.5;
        let sweep = input.end_color.w;
        let pixel = input.local * input.size - input.size * 0.5;
        let middle = input.end_color.z + sweep * 0.5;
        var delta = atan2(pixel.y, pixel.x) - middle;
        // Wrap to (-pi, pi] so the arc may cross the +/-pi seam.
        delta = delta - 6.2831855 * floor((delta + 3.1415927) / 6.2831855);
        let limit = abs(sweep) * 0.5;
        let angle = middle + clamp(delta, -limit, limit);
        let nearest = radius * vec2(cos(angle), sin(angle));
        let distance = length(pixel - nearest) - half_width;
        var coverage = clamp(0.5 - distance, 0.0, 1.0);
        if input.uv.y > 0.0 {
            // The same rounded-box distance as the panels, of an unrounded stripe
            // (`sjk_ui::knockout_coverage`). The panel there has this stroke's colour and
            // alpha, so only what it leaves is added (`sjk_ui::knockout_remainder`).
            let q = abs(vec2(pixel.x - (input.parameters.x + input.uv.x) * 0.5, pixel.y))
                - vec2((input.uv.x - input.parameters.x) * 0.5, input.uv.y);
            let outside = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0);
            let knock = clamp(0.5 - outside, 0.0, 1.0);
            coverage = clamp(
                (coverage - knock) / max(1.0 - input.start_color.a * knock, 1.0e-4),
                0.0,
                1.0,
            );
        }
        if coverage <= 0.0 {
            discard;
        }
        return vec4(input.start_color.rgb, input.start_color.a * coverage);
    }
    if input.parameters.y > 1.5 {
        // parameters.x greys the picture (a blade still's dimmed look, `blade_stills.rs`).
        let sampled = textureSampleBias(icon_texture, icon_sampler, input.uv, ICON_MIP_BIAS);
        let grey = dot(sampled.rgb, vec3(0.299, 0.587, 0.114));
        let rgb = mix(sampled.rgb, vec3(grey), input.parameters.x);
        return vec4(rgb, sampled.a) * input.start_color;
    }
    let radius = input.parameters.x;
    // A negative parameters.y is a rounded border: its magnitude is the ring width.
    let ring = -input.parameters.y;
    var coverage = 1.0;
    if radius > 0.0 || ring > 0.0 {
        // Signed distance to the rounded outline in pixels; the edge is
        // anti-aliased by fading alpha across one pixel of it (and across
        // the inner edge of a ring) instead of a hard discard.
        let pixel = input.local * input.size;
        let half_size = input.size * 0.5;
        let q = abs(pixel - half_size) - (half_size - vec2(radius));
        let distance = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - radius;
        coverage = clamp(0.5 - distance, 0.0, 1.0);
        if ring > 0.0 {
            coverage *= clamp(distance + ring + 0.5, 0.0, 1.0);
        }
        if coverage <= 0.0 {
            discard;
        }
    }
    let amount = select(input.local.x, input.local.y, input.parameters.y > 0.5);
    let color = mix(input.start_color, input.end_color, amount);
    return vec4(color.rgb, color.a * coverage);
}
