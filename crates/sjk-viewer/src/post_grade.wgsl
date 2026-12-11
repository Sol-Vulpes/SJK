// Colour moods (`r_colorMood`, `post_grade.rs`): the finished scene turned towards a
// mood's colours, on display values, under the HUD. Compiled out without a mood.
override MOOD: bool = false;
struct ColorMood {
    gain: vec3<f32>,
    contrast: f32,
    lift: vec3<f32>,
    saturation: f32,
    shadow: vec3<f32>,
    vibrance: f32,
    light: vec3<f32>,
    vignette: f32,
    strength: f32,
    grey: f32,
    unused: vec2<f32>,
}
@group(0) @binding(11) var<uniform> color_mood: ColorMood;

// How colourful a pixel is: 0 for a grey, 1 for a pure colour.
fn chroma(c: vec3<f32>) -> f32 {
    return max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b));
}
fn mood_grade(display: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let m = color_mood;
    var c = display;
    // Full colours (blades, team outlines) take less of a mood's hue, so they stay apart,
    // and the white balance lets whites be: a saber's core stays white in every mood.
    let own = 0.6 * smoothstep(0.4, 0.8, chroma(display));
    let white = smoothstep(0.6, 1.0, min(c.r, min(c.g, c.b)));
    c = clamp(c * mix(m.gain, vec3<f32>(1.0), max(white, own)), vec3<f32>(0.0), vec3<f32>(1.0));
    c = m.lift + c * (1.0 - m.lift);
    // An S-curve that darkens the dark half by less than it brightens the bright one.
    let curve = c * c * (3.0 - 2.0 * c) - c;
    c += select(curve, curve * 0.4, curve < vec3<f32>(0.0)) * m.contrast;
    // Tints strongest a third and two thirds up, none on black or white (27/4 makes
    // their peaks 1).
    let tone = luma(c);
    c += (1.0 - own) * 6.75 * tone * (1.0 - tone) * ((1.0 - tone) * m.shadow + tone * m.light);
    // Vibrance raises pale colours more than full ones; a grey mood keeps only those that
    // were full to begin with (blades, team outlines).
    let grey = m.grey * (1.0 - smoothstep(0.28, 0.55, chroma(display)));
    let amount = (m.saturation + m.vibrance * (1.0 - clamp(chroma(c), 0.0, 1.0)))
        * (1.0 - grey);
    c = mix(vec3<f32>(luma(c)), c, amount);
    let corner = uv - 0.5;
    c *= 1.0 - m.vignette * smoothstep(0.15, 1.1, 2.0 * dot(corner, corner));
    let graded = mix(display, clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), m.strength);
    // Half a display step of interleaved gradient noise (Jimenez 2014): a tinted sky or
    // dark wall has too few 8-bit steps to fade through without bands.
    let pixel = floor(uv * vec2<f32>(textureDimensions(scene)));
    let noise = fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
    return clamp(graded + (noise - 0.5) / 255.0, vec3<f32>(0.0), vec3<f32>(1.0));
}
// `color` as the output attachment takes it: linear when it encodes sRGB itself.
fn with_mood(color: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let bounded = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    if SRGB_OUTPUT { return srgb_decode(mood_grade(srgb_encode(bounded), uv)); }
    return mood_grade(bounded, uv);
}
