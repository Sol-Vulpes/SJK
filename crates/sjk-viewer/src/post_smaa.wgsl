// SMAA 1x (`r_fxaa 2`, `post_smaa.rs`): Jimenez, Echevarria, Sousa and Gutierrez,
// "SMAA: Enhanced Subpixel Morphological Antialiasing" (2012), ported from the
// reference SMAA.hlsl (github.com/iryoku/smaa, MIT, crates/sjk-viewer/assets/smaa) at its
// Ultra preset with colour edge detection. Its first two passes are here, after
// `post_aa.wgsl` and `post_hdr.wgsl` (for `sample_at`, the scene's display values); the
// third, the neighbourhood blending, is the resolve's own (`smaa_blend` there).

// Ultra: the threshold, the search lengths (pixels, along a line and a diagonal) and how
// much a corner keeps of its blending, in percent.
const SMAA_THRESHOLD: f32 = 0.05;
const SMAA_LOCAL_CONTRAST_ADAPTATION: f32 = 2.0;
const SMAA_MAX_SEARCH_STEPS: f32 = 32.0;
const SMAA_MAX_SEARCH_STEPS_DIAG: f32 = 16.0;
const SMAA_CORNER_ROUNDING_NORM: f32 = 0.25;

// The precomputed tables' layout (fixed by the tables themselves).
const SMAA_AREATEX_MAX_DISTANCE: f32 = 16.0;
const SMAA_AREATEX_MAX_DISTANCE_DIAG: f32 = 20.0;
const SMAA_AREATEX_PIXEL_SIZE: vec2<f32> = vec2<f32>(1.0 / 160.0, 1.0 / 560.0);
const SMAA_AREATEX_SUBTEX_SIZE: f32 = 1.0 / 7.0;
const SMAA_SEARCHTEX_SIZE: vec2<f32> = vec2<f32>(66.0, 33.0);
const SMAA_SEARCHTEX_PACKED_SIZE: vec2<f32> = vec2<f32>(64.0, 16.0);

// The second pass's inputs: the edges of the first, and the area (RG8, 160x560) and
// search (R8, 64x16) tables, all read through `linear_clamp`, as SMAA asks.
@group(0) @binding(12) var smaa_edges_image: texture_2d<f32>;
@group(0) @binding(13) var smaa_area_image: texture_2d<f32>;
@group(0) @binding(14) var smaa_search_image: texture_2d<f32>;

// [1 / width, 1 / height, width, height] of the edges (SMAA_RT_METRICS).
var<private> smaa_metrics: vec4<f32>;

// ---------------------------------------------------------------------------------
// First pass: edges. Red marks an edge on a pixel's left, green on its top; a pixel
// without either is discarded, leaving the cleared zero.

// The scene's display value at texel `p`, clamped to the image as SMAA's samplers are.
fn smaa_scene(p: vec2<i32>) -> vec3<f32> {
    let size = vec2<i32>(textureDimensions(scene));
    let texel = clamp(p, vec2<i32>(0), size - vec2<i32>(1));
    return sample_at((vec2<f32>(texel) + 0.5) / vec2<f32>(size));
}

fn smaa_colour_delta(a: vec3<f32>, b: vec3<f32>) -> f32 {
    let t = abs(a - b);
    return max(max(t.r, t.g), t.b);
}

@fragment fn smaa_edges(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(position.xy);
    let c = smaa_scene(p);
    var delta = vec4<f32>(smaa_colour_delta(c, smaa_scene(p + vec2<i32>(-1, 0))),
        smaa_colour_delta(c, smaa_scene(p + vec2<i32>(0, -1))), 0.0, 0.0);
    var edges = step(vec2<f32>(SMAA_THRESHOLD), delta.xy);
    if dot(edges, vec2<f32>(1.0)) == 0.0 { discard; }
    delta.z = smaa_colour_delta(c, smaa_scene(p + vec2<i32>(1, 0)));
    delta.w = smaa_colour_delta(c, smaa_scene(p + vec2<i32>(0, 1)));
    var max_delta = max(delta.xy, delta.zw);
    delta.z = smaa_colour_delta(c, smaa_scene(p + vec2<i32>(-2, 0)));
    delta.w = smaa_colour_delta(c, smaa_scene(p + vec2<i32>(0, -2)));
    max_delta = max(max_delta, delta.zw);
    let final_delta = max(max_delta.x, max_delta.y);
    // Local contrast adaptation: a weaker edge beside a much stronger one is not an edge.
    edges *= step(vec2<f32>(final_delta), SMAA_LOCAL_CONTRAST_ADAPTATION * delta.xy);
    return vec4<f32>(edges, 0.0, 0.0);
}

// ---------------------------------------------------------------------------------
// Second pass: blending weights, from the shape of the line each edge belongs to.

fn smaa_edge(uv: vec2<f32>) -> vec2<f32> {
    return textureSampleLevel(smaa_edges_image, linear_clamp, uv, 0.0).rg;
}

// `uv` moved by whole pixels, as SMAASampleLevelZeroOffset.
fn smaa_edge_at(uv: vec2<f32>, offset: vec2<f32>) -> vec2<f32> {
    return smaa_edge(uv + offset * smaa_metrics.xy);
}

// Two edges read at once through bilinear filtering, told apart again.
fn smaa_decode_diag2(e: vec2<f32>) -> vec2<f32> {
    return round(vec2<f32>(e.x * abs(5.0 * e.x - 5.0 * 0.75), e.y));
}

fn smaa_decode_diag4(e: vec4<f32>) -> vec4<f32> {
    return round(vec4<f32>(e.x * abs(5.0 * e.x - 5.0 * 0.75), e.y,
        e.z * abs(5.0 * e.z - 5.0 * 0.75), e.w));
}

// The diagonal searches: [distance, whether the end was found, the last edges read].
fn smaa_search_diag1(texcoord: vec2<f32>, dir: vec2<f32>) -> vec4<f32> {
    var coord = vec4<f32>(texcoord, -1.0, 1.0);
    let t = vec3<f32>(smaa_metrics.xy, 1.0);
    var e = vec2<f32>(0.0);
    while coord.z < SMAA_MAX_SEARCH_STEPS_DIAG - 1.0 && coord.w > 0.9 {
        let moved = t * vec3<f32>(dir, 1.0) + coord.xyz;
        e = smaa_edge(moved.xy);
        coord = vec4<f32>(moved, dot(e, vec2<f32>(0.5)));
    }
    return vec4<f32>(coord.zw, e);
}

fn smaa_search_diag2(texcoord: vec2<f32>, dir: vec2<f32>) -> vec4<f32> {
    var coord = vec4<f32>(texcoord, -1.0, 1.0);
    coord.x += 0.25 * smaa_metrics.x;
    let t = vec3<f32>(smaa_metrics.xy, 1.0);
    var e = vec2<f32>(0.0);
    while coord.z < SMAA_MAX_SEARCH_STEPS_DIAG - 1.0 && coord.w > 0.9 {
        let moved = t * vec3<f32>(dir, 1.0) + coord.xyz;
        e = smaa_decode_diag2(smaa_edge(moved.xy));
        coord = vec4<f32>(moved, dot(e, vec2<f32>(0.5)));
    }
    return vec4<f32>(coord.zw, e);
}

fn smaa_area_diag(dist: vec2<f32>, e: vec2<f32>, offset: f32) -> vec2<f32> {
    var texcoord = vec2<f32>(SMAA_AREATEX_MAX_DISTANCE_DIAG) * e + dist;
    texcoord = SMAA_AREATEX_PIXEL_SIZE * texcoord + 0.5 * SMAA_AREATEX_PIXEL_SIZE;
    // Diagonal areas are the table's right half, each subsample offset its own band.
    texcoord.x += 0.5;
    texcoord.y += SMAA_AREATEX_SUBTEX_SIZE * offset;
    return textureSampleLevel(smaa_area_image, linear_clamp, texcoord, 0.0).rg;
}

fn smaa_diag_weights(texcoord: vec2<f32>, e: vec2<f32>, subsample: vec4<f32>) -> vec2<f32> {
    var weights = vec2<f32>(0.0);
    var d = vec4<f32>(0.0);
    var end = vec2<f32>(0.0);
    if e.r > 0.0 {
        let found = smaa_search_diag1(texcoord, vec2<f32>(-1.0, 1.0));
        end = found.zw;
        d.x = found.x + f32(end.y > 0.9);
        d.z = found.y;
    }
    let other = smaa_search_diag1(texcoord, vec2<f32>(1.0, -1.0));
    d.y = other.x;
    d.w = other.y;
    if d.x + d.y > 2.0 {
        // The crossing edges, two at a time through bilinear filtering.
        let coords = vec4<f32>(-d.x + 0.25, d.x, d.y, -d.y - 0.25) * smaa_metrics.xyxy
            + texcoord.xyxy;
        let read = smaa_decode_diag4(vec4<f32>(smaa_edge_at(coords.xy, vec2<f32>(-1.0, 0.0)),
            smaa_edge_at(coords.zw, vec2<f32>(1.0, 0.0))));
        let c = vec4<f32>(read.y, read.x, read.w, read.z);
        // Merge each side's crossing edges into one value; drop them where no end was found.
        let cc = select(vec2<f32>(2.0) * c.xz + c.yw, vec2<f32>(0.0), d.zw >= vec2<f32>(0.9));
        weights += smaa_area_diag(d.xy, cc, subsample.z);
    }
    let up = smaa_search_diag2(texcoord, vec2<f32>(-1.0, -1.0));
    d.x = up.x;
    d.z = up.y;
    if smaa_edge_at(texcoord, vec2<f32>(1.0, 0.0)).r > 0.0 {
        let down = smaa_search_diag2(texcoord, vec2<f32>(1.0, 1.0));
        end = down.zw;
        d.y = down.x + f32(end.y > 0.9);
        d.w = down.y;
    } else {
        d.y = 0.0;
        d.w = 0.0;
    }
    if d.x + d.y > 2.0 {
        let coords = vec4<f32>(-d.x, -d.x, d.y, d.y) * smaa_metrics.xyxy + texcoord.xyxy;
        let far = smaa_edge_at(coords.zw, vec2<f32>(1.0, 0.0));
        let c = vec4<f32>(smaa_edge_at(coords.xy, vec2<f32>(-1.0, 0.0)).g,
            smaa_edge_at(coords.xy, vec2<f32>(0.0, -1.0)).r, far.g, far.r);
        let cc = select(vec2<f32>(2.0) * c.xz + c.yw, vec2<f32>(0.0), d.zw >= vec2<f32>(0.9));
        weights += smaa_area_diag(d.xy, cc, subsample.w).yx;
    }
    return weights;
}

// How much length the last step of a search adds (0, 1 or 2), from the bilinearly read
// edges: the search table is flipped vertically, left and right sharing it side by side.
fn smaa_search_length(e: vec2<f32>, offset: f32) -> f32 {
    var scale = SMAA_SEARCHTEX_SIZE * vec2<f32>(0.5, -1.0);
    var bias = SMAA_SEARCHTEX_SIZE * vec2<f32>(offset, 1.0);
    scale += vec2<f32>(-1.0, 1.0);
    bias += vec2<f32>(0.5, -0.5);
    scale *= 1.0 / SMAA_SEARCHTEX_PACKED_SIZE;
    bias *= 1.0 / SMAA_SEARCHTEX_PACKED_SIZE;
    return textureSampleLevel(smaa_search_image, linear_clamp, scale * e + bias, 0.0).r;
}

// The line searches, two pixels a step: each read falls between edges (offset by -0.25 and
// -0.125 beforehand), so one bilinear read sees four of them.
fn smaa_search_x_left(start: vec2<f32>, end: f32) -> f32 {
    var texcoord = start;
    var e = vec2<f32>(0.0, 1.0);
    while texcoord.x > end && e.g > 0.8281 && e.r == 0.0 {
        e = smaa_edge(texcoord);
        texcoord = -vec2<f32>(2.0, 0.0) * smaa_metrics.xy + texcoord;
    }
    let offset = -(255.0 / 127.0) * smaa_search_length(e, 0.0) + 3.25;
    return smaa_metrics.x * offset + texcoord.x;
}

fn smaa_search_x_right(start: vec2<f32>, end: f32) -> f32 {
    var texcoord = start;
    var e = vec2<f32>(0.0, 1.0);
    while texcoord.x < end && e.g > 0.8281 && e.r == 0.0 {
        e = smaa_edge(texcoord);
        texcoord = vec2<f32>(2.0, 0.0) * smaa_metrics.xy + texcoord;
    }
    let offset = -(255.0 / 127.0) * smaa_search_length(e, 0.5) + 3.25;
    return -smaa_metrics.x * offset + texcoord.x;
}

fn smaa_search_y_up(start: vec2<f32>, end: f32) -> f32 {
    var texcoord = start;
    var e = vec2<f32>(1.0, 0.0);
    while texcoord.y > end && e.r > 0.8281 && e.g == 0.0 {
        e = smaa_edge(texcoord);
        texcoord = -vec2<f32>(0.0, 2.0) * smaa_metrics.xy + texcoord;
    }
    let offset = -(255.0 / 127.0) * smaa_search_length(e.yx, 0.0) + 3.25;
    return smaa_metrics.y * offset + texcoord.y;
}

fn smaa_search_y_down(start: vec2<f32>, end: f32) -> f32 {
    var texcoord = start;
    var e = vec2<f32>(1.0, 0.0);
    while texcoord.y < end && e.r > 0.8281 && e.g == 0.0 {
        e = smaa_edge(texcoord);
        texcoord = vec2<f32>(0.0, 2.0) * smaa_metrics.xy + texcoord;
    }
    let offset = -(255.0 / 127.0) * smaa_search_length(e.yx, 0.5) + 3.25;
    return -smaa_metrics.y * offset + texcoord.y;
}

// The areas on each side of an edge, from its distances to the line's ends (square roots:
// the table is compressed quadratically) and the crossing edges there.
fn smaa_area(dist: vec2<f32>, e1: f32, e2: f32, offset: f32) -> vec2<f32> {
    var texcoord = vec2<f32>(SMAA_AREATEX_MAX_DISTANCE) * round(4.0 * vec2<f32>(e1, e2)) + dist;
    texcoord = SMAA_AREATEX_PIXEL_SIZE * texcoord + 0.5 * SMAA_AREATEX_PIXEL_SIZE;
    texcoord.y = SMAA_AREATEX_SUBTEX_SIZE * offset + texcoord.y;
    return textureSampleLevel(smaa_area_image, linear_clamp, texcoord, 0.0).rg;
}

// Corners keep some of their shape: less blending where a line meets another at its end.
fn smaa_horizontal_corners(weights: vec2<f32>, texcoord: vec4<f32>, d: vec2<f32>) -> vec2<f32> {
    let left_right = step(d.xy, d.yx);
    // Less for pixels in the middle of a line.
    let rounding = (1.0 - SMAA_CORNER_ROUNDING_NORM) * left_right / (left_right.x + left_right.y);
    var factor = vec2<f32>(1.0);
    factor.x -= rounding.x * smaa_edge_at(texcoord.xy, vec2<f32>(0.0, 1.0)).r;
    factor.x -= rounding.y * smaa_edge_at(texcoord.zw, vec2<f32>(1.0, 1.0)).r;
    factor.y -= rounding.x * smaa_edge_at(texcoord.xy, vec2<f32>(0.0, -2.0)).r;
    factor.y -= rounding.y * smaa_edge_at(texcoord.zw, vec2<f32>(1.0, -2.0)).r;
    return weights * clamp(factor, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn smaa_vertical_corners(weights: vec2<f32>, texcoord: vec4<f32>, d: vec2<f32>) -> vec2<f32> {
    let left_right = step(d.xy, d.yx);
    let rounding = (1.0 - SMAA_CORNER_ROUNDING_NORM) * left_right / (left_right.x + left_right.y);
    var factor = vec2<f32>(1.0);
    factor.x -= rounding.x * smaa_edge_at(texcoord.xy, vec2<f32>(1.0, 0.0)).g;
    factor.x -= rounding.y * smaa_edge_at(texcoord.zw, vec2<f32>(1.0, 1.0)).g;
    factor.y -= rounding.x * smaa_edge_at(texcoord.xy, vec2<f32>(-2.0, 0.0)).g;
    factor.y -= rounding.y * smaa_edge_at(texcoord.zw, vec2<f32>(-2.0, 1.0)).g;
    return weights * clamp(factor, vec2<f32>(0.0), vec2<f32>(1.0));
}

// [the top edge's two areas, the left edge's two areas]: how much of the pixel on each
// side of them the third pass blends in.
@fragment fn smaa_weights(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(smaa_edges_image));
    smaa_metrics = vec4<f32>(1.0 / size, size);
    let pixcoord = position.xy;
    let texcoord = position.xy * smaa_metrics.xy;
    var e = smaa_edge(texcoord);
    // Most pixels: no edge, no work.
    if e.r == 0.0 && e.g == 0.0 { return vec4<f32>(0.0); }
    let offset0 = smaa_metrics.xyxy * vec4<f32>(-0.25, -0.125, 1.25, -0.125) + texcoord.xyxy;
    let offset1 = smaa_metrics.xyxy * vec4<f32>(-0.125, -0.25, -0.125, 1.25) + texcoord.xyxy;
    // Where the searches end.
    let offset2 = smaa_metrics.xxyy * vec4<f32>(-2.0, 2.0, -2.0, 2.0) * SMAA_MAX_SEARCH_STEPS
        + vec4<f32>(offset0.xz, offset1.yw);
    // SMAA 1x: no subsample offsets.
    let subsample = vec4<f32>(0.0);
    var weights = vec4<f32>(0.0);

    if e.g > 0.0 {
        // An edge at the top. Diagonals have a top and a left edge, so looking from one is
        // enough; a diagonal found wins over the horizontal and vertical lines.
        let diagonal = smaa_diag_weights(texcoord, e, subsample);
        weights = vec4<f32>(diagonal, 0.0, 0.0);
        if diagonal.x == -diagonal.y {
            let left = smaa_search_x_left(offset0.xy, offset2.x);
            // Read at -0.25 vertically, the crossing edges' two values tell apart.
            let e1 = smaa_edge(vec2<f32>(left, offset1.y)).r;
            let right = smaa_search_x_right(offset0.zw, offset2.y);
            let d = abs(round(smaa_metrics.zz * vec2<f32>(left, right) - pixcoord.xx));
            let e2 = smaa_edge_at(vec2<f32>(right, offset1.y), vec2<f32>(1.0, 0.0)).r;
            let area = smaa_area(sqrt(d), e1, e2, subsample.y);
            let corners = smaa_horizontal_corners(area,
                vec4<f32>(left, texcoord.y, right, texcoord.y), d);
            weights = vec4<f32>(corners, 0.0, 0.0);
        } else {
            // Skip the vertical lines.
            e.r = 0.0;
        }
    }

    if e.r > 0.0 {
        // An edge at the left.
        let top = smaa_search_y_up(offset1.xy, offset2.z);
        let e1 = smaa_edge(vec2<f32>(offset0.x, top)).g;
        let bottom = smaa_search_y_down(offset1.zw, offset2.w);
        let d = abs(round(smaa_metrics.ww * vec2<f32>(top, bottom) - pixcoord.yy));
        let e2 = smaa_edge_at(vec2<f32>(offset0.x, bottom), vec2<f32>(0.0, 1.0)).g;
        let area = smaa_area(sqrt(d), e1, e2, subsample.x);
        let corners = smaa_vertical_corners(area,
            vec4<f32>(texcoord.x, top, texcoord.x, bottom), d);
        weights = vec4<f32>(weights.xy, corners);
    }
    return weights;
}
