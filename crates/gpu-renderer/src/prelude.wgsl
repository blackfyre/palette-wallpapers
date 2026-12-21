// Scene compositing and output scaling (handover §3.3, §4.3; G4).
//
// Every operation mirrors scene_core::render step by step: the same constant
// sRGB tables, the same f32 multiplications and additions in the same order,
// and exact integer pixel mapping computed on the CPU. WGSL does not forbid a
// driver from contracting a multiply and an add into a fused multiply-add, so
// bit-identical output is verified per driver (G4), not guaranteed. There is
// no filtering sampler: every read is textureLoad, so indices are never
// interpolated.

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

