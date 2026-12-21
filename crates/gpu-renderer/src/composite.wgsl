// Scene compositing and output scaling (handover §3.3, §4.3; G4).
//
// Every operation mirrors scene_core::render step by step: the same constant
// sRGB tables, the same f32 multiplications and additions in the same order,
// and exact integer pixel mapping computed on the CPU. There is no filtering
// sampler: every read is textureLoad, so indices are never interpolated.

struct Tables {
    // Linear-light value of each 8-bit sRGB code (scene_core::colour::srgb_decode_table).
    decode: array<f32, 256>,
    // code / 255 for each alpha code, computed on the CPU in f32.
    alpha: array<f32, 256>,
    // Quantisation thresholds (scene_core::colour::srgb_thresholds); 255 used.
    thresholds: array<f32, 256>,
};

@group(0) @binding(0) var<storage, read> tables: Tables;

@vertex
fn vs_fullscreen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    return vec4<f32>(x, y, 0.0, 1.0);
}

// ---- Layer compositing: one pass per layer, reading the previous result. ----

struct Layer {
    origin: vec2<i32>,
    size: vec2<i32>,
    opacity: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};

@group(1) @binding(0) var previous: texture_2d<f32>;
@group(1) @binding(1) var<uniform> layer: Layer;

// Composites premultiplied `p` scaled by the layer opacity over `below`
// exactly as Linear::under(Premul::scale(opacity)).
fn under(below: vec3<f32>, p: vec4<f32>) -> vec3<f32> {
    let o = layer.opacity;
    let top = vec4<f32>(p.r * o, p.g * o, p.b * o, p.a * o);
    let keep = 1.0 - top.a;
    return vec3<f32>(top.r + below.r * keep, top.g + below.g * keep, top.b + below.b * keep);
}

// The layer pixel for canvas pixel `canvas`, or a negative x when outside.
fn layer_pixel(canvas: vec2<i32>) -> vec2<i32> {
    let l = canvas - layer.origin;
    if (l.x < 0 || l.y < 0 || l.x >= layer.size.x || l.y >= layer.size.y) {
        return vec2<i32>(-1, -1);
    }
    return l;
}

@group(2) @binding(0) var image: texture_2d<u32>;

@fragment
fn fs_image(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let canvas = vec2<i32>(floor(pos.xy));
    let below = textureLoad(previous, canvas, 0).rgb;
    let l = layer_pixel(canvas);
    if (l.x < 0) {
        return vec4<f32>(below, 1.0);
    }
    let code = textureLoad(image, l, 0);
    let a = tables.alpha[code.a];
    let p = vec4<f32>(tables.decode[code.r] * a, tables.decode[code.g] * a, tables.decode[code.b] * a, a);
    return vec4<f32>(under(below, p), 1.0);
}

@group(2) @binding(0) var indices: texture_2d<u32>;
// 256 × 1 premultiplied linear entries; entries past the palette are zero (transparent).
@group(2) @binding(1) var palette: texture_2d<f32>;

@fragment
fn fs_indexed(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let canvas = vec2<i32>(floor(pos.xy));
    let below = textureLoad(previous, canvas, 0).rgb;
    let l = layer_pixel(canvas);
    if (l.x < 0) {
        return vec4<f32>(below, 1.0);
    }
    let index = textureLoad(indices, l, 0).r;
    let p = textureLoad(palette, vec2<i32>(i32(index), 0), 0);
    return vec4<f32>(under(below, p), 1.0);
}

// The composed APNG canvas, premultiplied linear light.
@group(2) @binding(0) var apng_canvas: texture_2d<f32>;

@fragment
fn fs_apng(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let canvas = vec2<i32>(floor(pos.xy));
    let below = textureLoad(previous, canvas, 0).rgb;
    let l = layer_pixel(canvas);
    if (l.x < 0) {
        return vec4<f32>(below, 1.0);
    }
    return vec4<f32>(under(below, textureLoad(apng_canvas, l, 0)), 1.0);
}

// ---- Output scaling and the single sRGB quantisation. ----

// One output column or row, computed on the CPU exactly as the reference does.
struct Axis {
    // Nearest scene pixel.
    nearest: i32,
    // floor of the continuous scene coordinate (bilinear).
    base: i32,
    // Fraction of the continuous coordinate above `base` (bilinear).
    frac: f32,
    // 1 inside the destination rectangle, 0 in a margin.
    inside: u32,
};

struct Output {
    canvas: vec2<i32>,
    // 0 nearest, 1 linear.
    linear: u32,
    _pad0: u32,
    // Background sRGB codes for margins.
    background: vec4<u32>,
};

@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var<uniform> output: Output;
@group(1) @binding(2) var<storage, read> columns: array<Axis>;
@group(1) @binding(3) var<storage, read> rows: array<Axis>;

fn scene_pixel(x: i32, y: i32) -> vec3<f32> {
    let c = vec2<i32>(clamp(x, 0, output.canvas.x - 1), clamp(y, 0, output.canvas.y - 1));
    return textureLoad(scene, c, 0).rgb;
}

fn lerp(a: vec3<f32>, b: vec3<f32>, f: f32) -> vec3<f32> {
    return vec3<f32>(a.r + (b.r - a.r) * f, a.g + (b.g - a.g) * f, a.b + (b.b - a.b) * f);
}

// The number of thresholds less than or equal to v, as partition_point does.
// NaN compares false everywhere and gives 0.
fn to_code(v: f32) -> u32 {
    var lo = 0u;
    var hi = 255u;
    while (lo < hi) {
        let mid = (lo + hi) / 2u;
        if (tables.thresholds[mid] <= v) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return lo;
}

fn encode(code: vec3<u32>) -> vec4<f32> {
    return vec4<f32>(vec3<f32>(code) / 255.0, 1.0);
}

@fragment
fn fs_output(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<u32>(floor(pos.xy));
    let column = columns[p.x];
    let row = rows[p.y];
    if (column.inside == 0u || row.inside == 0u) {
        return encode(output.background.rgb);
    }
    var c: vec3<f32>;
    if (output.linear == 0u) {
        c = scene_pixel(column.nearest, row.nearest);
    } else {
        let c00 = scene_pixel(column.base, row.base);
        let c10 = scene_pixel(column.base + 1, row.base);
        let c01 = scene_pixel(column.base, row.base + 1);
        let c11 = scene_pixel(column.base + 1, row.base + 1);
        c = lerp(lerp(c00, c10, column.frac), lerp(c01, c11, column.frac), row.frac);
    }
    return encode(vec3<u32>(to_code(c.r), to_code(c.g), to_code(c.b)));
}
