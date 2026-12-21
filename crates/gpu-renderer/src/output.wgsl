// Output scaling and the single sRGB quantisation; follows prelude.wgsl.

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
