// A medal's 3D model drawn into its own texture for the UI (`medal_model.rs`): metals
// reflecting a small studio (a key softbox, a fill, a rim in the medal's colour, the lamp
// over it and a moving band of light), cloth with its ribs and sheen, glass with a clear
// coat over its glow, and lit parts. `vs_main`/`fs_main` draw it multisampled with the
// display values already made (tone mapped, sRGB) and, beside them, what shines;
// `finish` then takes the resolved picture's coverage out of its colours (the UI blends
// straight alpha) and spreads what shines into a halo. The metal's grain (spun or
// rubbed, scratches, grime in the recesses, worn edges) and the cloth's weave are
// drawn from the model-space place, faded out where finer than a pixel.

struct Medal {
    view_proj: mat4x4<f32>,
    medallion: mat4x4<f32>,
    ribbon: mat4x4<f32>,
    // The eye; w: the exposure.
    eye: vec4<f32>,
    // x: the band's place across (model units), y: its strength, z: the lamp, w: seconds.
    light: vec4<f32>,
    // The medal's own colour (linear), for the rim light; w: the lit parts' strength.
    glow: vec4<f32>,
    // x: 1 for the whole medal, 0 for the medallion alone (no ribbon, no bail).
    shown: vec4<f32>,
};

@group(0) @binding(0) var<uniform> medal: Medal;

struct VertexIn {
    @location(0) position: vec3<f32>,
    // xyz the normal, w the part over 127 (0 the ribbon, 1 the medallion, 2 its bail).
    @location(1) normal: vec4<f32>,
    // rgb the base colour (sRGB), a its occlusion.
    @location(2) base: vec4<f32>,
    // metallic, roughness, emission, kind (0 metal, 1 cloth, 2 glass) / 255.
    @location(3) surface: vec4<f32>,
    @location(4) uv: vec2<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) base: vec4<f32>,
    @location(3) surface: vec4<f32>,
    @location(4) uv: vec2<f32>,
    // The model-space place, for the surface's grain.
    @location(5) local: vec3<f32>,
    @location(6) part: f32,
};

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    let part = u32(round(v.normal.w * 127.0));
    var model = medal.ribbon;
    if part != 0u {
        model = medal.medallion;
    }
    let world = (model * vec4<f32>(v.position, 1.0)).xyz;
    var out: VertexOut;
    out.clip = medal.view_proj * vec4<f32>(world, 1.0);
    if medal.shown.x < 0.5 && part != 1u {
        // Left out: behind the far plane.
        out.clip = vec4<f32>(0.0, 0.0, 2.0, 1.0);
    }
    out.world = world;
    out.normal = (model * vec4<f32>(v.normal.xyz, 0.0)).xyz;
    out.base = v.base;
    out.surface = v.surface;
    out.uv = v.uv;
    out.local = v.position;
    out.part = v.normal.w;
    return out;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(c, vec3<f32>(2.2));
}

// A round light of angular radius `size` in direction `dir`, seen along `r` by a surface
// whose roughness widens it by `w`; dimmer as it widens.
fn lobe(r: vec3<f32>, dir: vec3<f32>, size: f32, w: f32) -> f32 {
    let angle = acos(clamp(dot(r, dir), -1.0, 1.0));
    let edge = smoothstep(size + w, size - w * 0.5, angle);
    let spread = size / (size + w);
    return edge * spread * spread;
}

// The studio seen along `r` from `world` by a surface of `rough`ness.
fn studio(r: vec3<f32>, world: vec3<f32>, rough: f32) -> vec3<f32> {
    let w = 0.05 + rough * 0.95;
    let lamp = medal.light.z;
    // The room: dark below, a soft grey wall in front and above.
    var c = mix(vec3<f32>(0.03, 0.028, 0.03), vec3<f32>(0.26, 0.25, 0.24), smoothstep(-0.5, 0.8, r.y * 0.6 + r.z * 0.5));
    // The big front softbox, a little up and left: what a face turned to the viewer sees.
    c += vec3<f32>(1.25, 1.2, 1.12) * mix(0.35, 1.0, lamp) * lobe(r, normalize(vec3<f32>(-0.3, 0.38, 0.88)), 0.42, w);
    // The key softbox, upper left.
    c += vec3<f32>(2.6, 2.5, 2.3) * mix(0.45, 1.0, lamp) * lobe(r, normalize(vec3<f32>(-0.62, 0.6, 0.5)), 0.3, w);
    // A cool fill from the right.
    c += vec3<f32>(0.7, 0.8, 0.95) * lobe(r, normalize(vec3<f32>(0.88, 0.12, 0.46)), 0.4, w);
    // The rim from behind and above, in the medal's colour.
    c += (vec3<f32>(0.6) + medal.glow.rgb * 1.2) * lobe(r, normalize(vec3<f32>(0.35, 0.7, -0.62)), 0.4, w);
    // The lamp straight over it, warm gold.
    c += lamp * vec3<f32>(2.6, 2.0, 1.25) * lobe(r, normalize(vec3<f32>(0.0, 0.96, 0.28)), 0.24, w);
    // The band of light: a slanted strip close in front, moving across, so its
    // reflection runs over the metal.
    let strength = medal.light.y;
    if strength > 0.0 {
        let strip_x = medal.light.x + 0.4 * world.y;
        let to_strip = vec2<f32>(strip_x - world.x, 2.6 - world.z);
        let d = atan2(r.x, r.z) - atan2(to_strip.x, to_strip.y);
        let width = 0.05 + rough * 0.35;
        c += strength * vec3<f32>(3.4, 3.15, 2.7) * exp(-(d * d) / (width * width)) * (0.05 / (0.05 + rough));
    }
    return c;
}

// The light falling on a surface facing `n`: the room, the softboxes and the lamp.
fn irradiance(n: vec3<f32>) -> vec3<f32> {
    let lamp = medal.light.z;
    var c = vec3<f32>(0.16, 0.16, 0.17);
    c += vec3<f32>(1.0, 0.96, 0.9) * mix(0.4, 1.0, lamp) * max(dot(n, normalize(vec3<f32>(-0.45, 0.5, 0.75))), 0.0);
    c += vec3<f32>(0.25, 0.3, 0.36) * max(dot(n, normalize(vec3<f32>(0.88, 0.12, 0.46))), 0.0);
    c += lamp * vec3<f32>(0.7, 0.55, 0.35) * max(dot(n, normalize(vec3<f32>(0.0, 0.96, 0.28))), 0.0);
    return c;
}

fn tone(c: vec3<f32>) -> vec3<f32> {
    // Narkowicz's ACES fit, then the display's curve.
    let x = c * medal.eye.w;
    let mapped = clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
    return pow(mapped, vec3<f32>(1.0 / 2.2));
}

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(127.1, 311.7));
    return fract((q.x + q.y + 19.19) * (q.x * 3.7 + q.y * 1.3 + 7.1) * 43.758);
}

fn hash2(p: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(hash(p), hash(p + vec2<f32>(17.3, 5.9)));
}

// Smooth value noise, about -1..1.
fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash(i);
    let b = hash(i + vec2<f32>(1.0, 0.0));
    let c = hash(i + vec2<f32>(0.0, 1.0));
    let d = hash(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y) * 2.0 - 1.0;
}

// Short straight scratches, one at most per cell of `scale`, as a 0..1 coverage; `aa`
// is the size of a pixel in model units.
fn scratches(p: vec2<f32>, scale: f32, aa: f32) -> f32 {
    let q = p * scale;
    let cell = floor(q);
    let h = hash2(cell);
    if h.x < 0.45 {
        return 0.0;
    }
    let angle = h.y * 3.14159;
    let dir = vec2<f32>(cos(angle), sin(angle));
    let middle = cell + vec2<f32>(0.5) + (hash2(cell + vec2<f32>(3.1, 7.7)) - vec2<f32>(0.5)) * 0.4;
    let d = q - middle;
    let along = dot(d, dir);
    let across = abs(dot(d, vec2<f32>(-dir.y, dir.x))) / scale;
    let width = 0.0016 + aa * 0.5;
    let length_fade = smoothstep(0.42, 0.18, abs(along));
    return smoothstep(width, width * 0.3, across) * length_fade * (0.4 + 0.6 * h.x);
}

struct Shaded {
    @location(0) colour: vec4<f32>,
    // What of it shines (the lit parts, glints), which `finish` spreads into a halo.
    @location(1) shine: vec4<f32>,
};

@fragment
fn fs_main(f: VertexOut, @builtin(front_facing) front: bool) -> Shaded {
    var n = normalize(f.normal);
    if !front {
        n = -n;
    }
    // Everything screen-space first, while the flow is still the same for every pixel.
    let pixel = length(fwidth(f.local));
    // How sharply the surface bends here: high on bevels and worn edges.
    let bend = length(fwidth(n)) / max(pixel, 1e-5);
    let radius = length(f.local.xy);
    let spun = noise(vec2<f32>(radius * 620.0, 0.5)) * 0.6 + noise(vec2<f32>(radius * 1500.0, 3.5)) * 0.4;
    let spun_fade = clamp(1.0 - fwidth(radius * 620.0) * 0.6, 0.0, 1.0);
    let rubbed = noise(vec2<f32>(f.local.x * 900.0, f.local.y * 6.0));
    let rubbed_fade = clamp(1.0 - fwidth(f.local.x * 900.0) * 0.6, 0.0, 1.0);
    let scratched = max(scratches(f.local.xy, 7.0, pixel), scratches(f.local.xy + vec2<f32>(0.37, 0.11), 13.0, pixel) * 0.7);
    let grime = noise(f.local.xy * 4.0) * 0.5 + noise(f.local.xy * 11.0) * 0.25 + 0.5;
    let thread_fade = clamp(1.0 - fwidth(f.uv.y * 70.0) * 0.8, 0.0, 1.0);

    let part = u32(round(f.part * 127.0));
    let v = normalize(medal.eye.xyz - f.world);
    // The studio's lights are near: across a flat face the reflection drifts, so the
    // face goes from lit at its upper left to shaded at its lower right, as metal
    // under a softbox does.
    let drift = 0.16 * vec3<f32>(f.world.x, f.world.y - 0.4, 0.0);
    var base = to_linear(f.base.rgb);
    let occlusion = f.base.a;
    let metallic = f.surface.x;
    var rough = max(f.surface.y, 0.04);
    let emission = f.surface.z;
    let kind = u32(round(f.surface.w * 255.0));
    var colour: vec3<f32>;
    var shine = vec3<f32>(0.0);
    if kind == 1u {
        // Cloth: a plain weave, warp along the strip and weft across, each thread
        // rounded, with a satin sheen along the threads.
        let warp = f.uv.x * 56.0;
        let weft = f.uv.y * 70.0;
        let over = (i32(floor(warp)) + i32(floor(weft))) & 1;
        let warp_round = sin(3.14159 * fract(warp));
        let weft_round = sin(3.14159 * fract(weft));
        var thread = select(weft_round, warp_round, over == 1);
        thread = mix(0.75, thread, thread_fade);
        let r = normalize(reflect(-v, n) - drift);
        let facing = clamp(dot(n, v), 0.0, 1.0);
        colour = base * irradiance(n) * (0.55 + 0.4 * thread) * 0.85;
        let satin = studio(r, f.world, 0.42) * (0.25 + 0.75 * thread);
        colour += mix(base, vec3<f32>(1.0), 0.35) * satin * 0.11;
        colour += base * pow(1.0 - facing, 2.0) * 0.45 * mix(0.4, 1.0, medal.light.z);
        colour *= occlusion;
    } else if kind == 2u {
        // Glass: a flat pane (metallic 1) is shaded as a low dome; a cut gem is curved
        // already. Its glow is deepest at its edges and brightest within, the light
        // bent towards the lower right, under a clear coat with a hot spot.
        let dome = normalize(n + vec3<f32>(f.local.xy * 0.75 * metallic, 0.0));
        let facing = clamp(dot(dome, v), 0.0, 1.0);
        let grazing = pow(1.0 - facing, 4.0);
        let r = normalize(reflect(-v, dome) - drift * 0.5);
        let core = pow(facing, 2.5);
        let bent = max(dot(dome.xy, vec2<f32>(0.55, -0.55)), 0.0);
        let inner = base * emission * medal.glow.w * breath() * (0.1 + 0.7 * core + 1.1 * bent);
        colour = inner + base * irradiance(dome) * 0.12;
        colour += (0.06 + 0.94 * grazing) * studio(r, f.world, 0.05);
        let key = normalize(vec3<f32>(-0.5, 0.62, 0.6));
        let hot = pow(max(dot(r, key), 0.0), 900.0) * 9.0 + pow(max(dot(r, key), 0.0), 60.0) * 0.5;
        colour += vec3<f32>(hot);
        colour *= mix(1.0, occlusion, 0.6);
        shine = inner * 0.45 + vec3<f32>(hot * 0.5);
    } else {
        // Metal: spun round the middle on the medallion, rubbed along on the bar;
        // scratches catch the light, grime sits in the recesses, edges wear bright.
        let streak = select(rubbed * rubbed_fade, spun * spun_fade, part != 0u);
        rough = clamp(rough + streak * 0.07 + scratched * 0.12, 0.04, 1.0);
        let worn = smoothstep(28.0, 70.0, bend) * occlusion * (0.6 + 0.4 * grime) * metallic;
        let dirty = (1.0 - occlusion) * (0.3 + 0.5 * grime);
        base = base * (1.0 - 0.35 * dirty) * (0.92 + 0.16 * grime);
        base = mix(base, min(base * 1.45 + vec3<f32>(0.06), vec3<f32>(1.0)), worn * 0.8);
        rough = mix(rough, rough * 0.5, worn);
        let r = normalize(reflect(-v, n) - drift);
        let facing = clamp(dot(n, v), 0.0, 1.0);
        let grazing = pow(1.0 - facing, 5.0);
        let f0 = mix(vec3<f32>(0.04), base, metallic);
        let fresnel = f0 + (vec3<f32>(1.0) - f0) * grazing * (1.0 - rough);
        var specular = fresnel * studio(r, f.world, rough);
        // The occlusion is per vertex: on a big flat face it is only its corners', so it
        // dims the reflection by half of it at most.
        specular *= (1.0 + streak * 0.22) * (1.0 + scratched * 0.9) * mix(1.0, occlusion, 0.5);
        let diffuse = base * (1.0 - metallic) * irradiance(n) * occlusion;
        colour = specular + diffuse;
        let lit = base * emission * medal.glow.w * breath();
        colour += lit;
        shine = lit * 0.6;
    }
    return Shaded(vec4<f32>(tone(colour), 1.0), vec4<f32>(tone(shine), 1.0));
}

// The lit parts' slow breath.
fn breath() -> f32 {
    return 0.88 + 0.12 * sin(medal.light.w * 6.2831853 / 3.4);
}

// ---------------------------------------------------------------------------------------
// Finish: the resolved picture (colours times coverage) into straight alpha, with what
// shines spread into a halo round it.

@group(0) @binding(1) var resolved: texture_2d<f32>;

struct Finish {
    // x: the glow's reach in texels, y: its strength.
    glow: vec4<f32>,
};
@group(0) @binding(2) var<uniform> finish_params: Finish;

@vertex
fn finish_vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@group(0) @binding(3) var shining: texture_2d<f32>;

fn shine_at(at: vec2<i32>, size: vec2<i32>) -> vec4<f32> {
    return textureLoad(shining, clamp(at, vec2<i32>(0), size - vec2<i32>(1)), 0);
}

@fragment
fn finish_fs(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(resolved));
    let at = vec2<i32>(position.xy);
    let texel = textureLoad(resolved, at, 0);
    // The halo: three rings of taps round the texel, nearer ones stronger.
    var glow = shine_at(at, size) * 0.5;
    let reach = finish_params.glow.x;
    for (var i = 0; i < 12; i += 1) {
        let angle = f32(i) * 0.5235988 + 0.26;
        let dir = vec2<f32>(cos(angle), sin(angle));
        glow += shine_at(at + vec2<i32>(round(dir * reach * 0.2)), size) * 0.5;
        glow += shine_at(at + vec2<i32>(round(dir.yx * vec2<f32>(1.0, -1.0) * reach * 0.5)), size) * 0.28;
        glow += shine_at(at + vec2<i32>(round(dir * reach)), size) * 0.12;
    }
    glow *= finish_params.glow.y / 12.0;
    let colour = texel.rgb + glow.rgb;
    let halo = max(glow.r, max(glow.g, glow.b));
    let alpha = clamp(texel.a + halo * (1.0 - texel.a), 0.0, 1.0);
    if alpha <= 0.002 {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(min(colour / alpha, vec3<f32>(1.0)), alpha);
}
