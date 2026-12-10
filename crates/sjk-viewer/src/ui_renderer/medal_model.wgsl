// A medal's 3D model drawn into its own texture for the UI (`medal_model.rs`): metals
// reflecting a small studio (a key softbox, a fill, a rim in the medal's colour, the lamp
// over it and a moving band of light), cloth with its ribs and sheen, glass with a clear
// coat over its glow, and lit parts. `vs_main`/`fs_main` draw it multisampled with the
// display values already made (tone mapped, sRGB); `finish` then takes the resolved
// picture's coverage out of its colours (the UI blends straight alpha) and adds a soft
// glow round its brightest parts.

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

@fragment
fn fs_main(f: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var n = normalize(f.normal);
    if !front {
        n = -n;
    }
    let v = normalize(medal.eye.xyz - f.world);
    // The studio's lights are near: across a flat face the reflection drifts, so the
    // face goes from lit at its upper left to shaded at its lower right, as metal
    // under a softbox does.
    let r = normalize(reflect(-v, n) - 0.16 * vec3<f32>(f.world.x, f.world.y - 0.4, 0.0));
    let base = to_linear(f.base.rgb);
    let occlusion = f.base.a;
    let metallic = f.surface.x;
    let rough = max(f.surface.y, 0.04);
    let emission = f.surface.z;
    let kind = u32(round(f.surface.w * 255.0));
    let facing = clamp(dot(n, v), 0.0, 1.0);
    let grazing = pow(1.0 - facing, 5.0);
    var colour: vec3<f32>;
    if kind == 1u {
        // Cloth: ribs across the strip, a soft sheen at the edges.
        let ribs = 0.86 + 0.14 * sin(f.uv.y * 460.0);
        let weave = 0.96 + 0.04 * sin(f.uv.x * 900.0);
        colour = base * ribs * weave * irradiance(n) * 0.8;
        colour += base * pow(1.0 - facing, 2.5) * 0.5 * mix(0.4, 1.0, medal.light.z);
        colour += 0.03 * studio(r, f.world, 0.55);
    } else if kind == 2u {
        // Glass: the lit ground seen through, deepest straight on, under a clear coat.
        let depth = mix(0.3, 1.0, facing * facing);
        colour = base * (0.08 + emission * 2.0 * depth * depth * breath());
        colour += (0.12 + 0.88 * grazing) * studio(r, f.world, 0.06);
        colour += base * irradiance(n) * 0.15;
    } else {
        let f0 = mix(vec3<f32>(0.04), base, metallic);
        let fresnel = f0 + (vec3<f32>(1.0) - f0) * grazing * (1.0 - rough);
        let specular = fresnel * studio(r, f.world, rough);
        let diffuse = base * (1.0 - metallic) * irradiance(n);
        colour = specular + diffuse;
        colour += base * emission * medal.glow.w * breath();
    }
    colour *= occlusion;
    return vec4<f32>(tone(colour), 1.0);
}

// The lit parts' slow breath.
fn breath() -> f32 {
    return 0.88 + 0.12 * sin(medal.light.w * 6.2831853 / 3.4);
}

// ---------------------------------------------------------------------------------------
// Finish: the resolved picture (colours times coverage) into straight alpha, with a soft
// glow round what is brightest.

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

fn bright(at: vec2<i32>, size: vec2<i32>) -> vec4<f32> {
    let texel = textureLoad(resolved, clamp(at, vec2<i32>(0), size - vec2<i32>(1)), 0);
    let lum = dot(texel.rgb, vec3<f32>(0.3, 0.55, 0.15));
    let over = max(lum - 0.78 * texel.a, 0.0);
    return vec4<f32>(texel.rgb * over, over);
}

@fragment
fn finish_fs(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(resolved));
    let at = vec2<i32>(position.xy);
    let texel = textureLoad(resolved, at, 0);
    // The glow: two rings of taps round the texel.
    var glow = vec4<f32>(0.0);
    let reach = finish_params.glow.x;
    for (var i = 0; i < 12; i += 1) {
        let angle = f32(i) * 0.5235988 + 0.26;
        let dir = vec2<f32>(cos(angle), sin(angle));
        glow += bright(at + vec2<i32>(round(dir * reach * 0.45)), size) * 0.6;
        glow += bright(at + vec2<i32>(round(dir * reach)), size) * 0.3;
    }
    glow *= finish_params.glow.y / 12.0;
    let colour = texel.rgb + glow.rgb;
    let alpha = clamp(texel.a + glow.a * 0.8, 0.0, 1.0);
    if alpha <= 0.002 {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(min(colour / alpha, vec3<f32>(1.0)), alpha);
}
