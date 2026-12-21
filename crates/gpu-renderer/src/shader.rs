//! WGSL sources. The output pass is fixed; the composite pass is generated
//! per scene, so that every layer composites in one pass into one linear
//! target without binding arrays.

use std::fmt::Write;

/// The shared prelude: constant tables and the full-screen triangle.
pub(crate) const PRELUDE: &str = include_str!("prelude.wgsl");

/// The output pass.
pub(crate) const OUTPUT: &str = include_str!("output.wgsl");

/// A layer's kind, which decides its bindings and fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// One Rgba8Uint texture of sRGB codes.
    Image,
    /// One R8Uint index texture and one 256 × 1 palette texture.
    Indexed,
    /// One texture of the composed canvas, premultiplied linear.
    Apng,
}

impl Kind {
    /// Sampled textures this layer binds.
    pub(crate) fn textures(self) -> u32 {
        match self {
            Kind::Indexed => 2,
            Kind::Image | Kind::Apng => 1,
        }
    }
}

/// Size of one `Layer` uniform entry in bytes.
pub(crate) const LAYER_STRIDE: usize = 32;

/// Generates the composite pass for `kinds`, back to front. Binding 0 of
/// group 1 is the uniform; the layers' textures follow in order.
pub(crate) fn composite_source(kinds: &[Kind]) -> String {
    let mut out = String::from(PRELUDE);
    let count = kinds.len().max(1);
    let _ = write!(
        out,
        r#"
struct Layer {{
    origin: vec2<i32>,
    size: vec2<i32>,
    opacity: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}};

struct Composite {{
    // The opaque background in linear light.
    background: vec4<f32>,
    layers: array<Layer, {count}>,
}};

@group(1) @binding(0) var<uniform> composite: Composite;

// The layer pixel for canvas pixel `canvas`, or a negative x when outside.
fn layer_pixel(layer: Layer, canvas: vec2<i32>) -> vec2<i32> {{
    let l = canvas - layer.origin;
    if (l.x < 0 || l.y < 0 || l.x >= layer.size.x || l.y >= layer.size.y) {{
        return vec2<i32>(-1, -1);
    }}
    return l;
}}

// Composites premultiplied `p` scaled by `o` over `below`, exactly as
// Linear::under(Premul::scale(o)).
fn under(below: vec3<f32>, p: vec4<f32>, o: f32) -> vec3<f32> {{
    let top = vec4<f32>(p.r * o, p.g * o, p.b * o, p.a * o);
    let keep = 1.0 - top.a;
    return vec3<f32>(top.r + below.r * keep, top.g + below.g * keep, top.b + below.b * keep);
}}

// A premultiplied colour from sRGB codes, exactly as Premul::from_srgba.
fn from_codes(code: vec4<u32>) -> vec4<f32> {{
    let a = tables.alpha[code.a];
    return vec4<f32>(tables.decode[code.r] * a, tables.decode[code.g] * a, tables.decode[code.b] * a, a);
}}
"#
    );
    let mut binding = 1;
    for (index, kind) in kinds.iter().enumerate() {
        match kind {
            Kind::Image => {
                let _ = writeln!(
                    out,
                    "@group(1) @binding({binding}) var layer{index}: texture_2d<u32>;"
                );
            }
            Kind::Indexed => {
                let _ = writeln!(
                    out,
                    "@group(1) @binding({binding}) var layer{index}: texture_2d<u32>;\n\
                     @group(1) @binding({}) var palette{index}: texture_2d<f32>;",
                    binding + 1
                );
            }
            Kind::Apng => {
                let _ = writeln!(
                    out,
                    "@group(1) @binding({binding}) var layer{index}: texture_2d<f32>;"
                );
            }
        }
        binding += kind.textures();
    }
    out.push_str(
        "\n@fragment\nfn fs_composite(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {\n    \
         let canvas = vec2<i32>(floor(pos.xy));\n    \
         var c = composite.background.rgb;\n",
    );
    for (index, kind) in kinds.iter().enumerate() {
        let fetch = match kind {
            Kind::Image => format!("from_codes(textureLoad(layer{index}, l, 0))"),
            // Entries past the palette are zero: transparent, as the reference.
            Kind::Indexed => format!(
                "textureLoad(palette{index}, vec2<i32>(i32(textureLoad(layer{index}, l, 0).r), 0), 0)"
            ),
            Kind::Apng => format!("textureLoad(layer{index}, l, 0)"),
        };
        let _ = write!(
            out,
            "    {{\n        let layer = composite.layers[{index}];\n        \
             let l = layer_pixel(layer, canvas);\n        \
             if (l.x >= 0) {{\n            c = under(c, {fetch}, layer.opacity);\n        }}\n    }}\n"
        );
    }
    out.push_str("    return vec4<f32>(c, 1.0);\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_match_the_layer_kinds() {
        let all = [Kind::Image, Kind::Indexed, Kind::Apng];
        let mut cases: Vec<Vec<Kind>> = vec![vec![], all.to_vec()];
        cases.extend(all.iter().map(|kind| vec![*kind; 16]));
        for kinds in cases {
            let source = composite_source(&kinds);
            assert!(source.contains("fn fs_composite"), "{kinds:?}");
            let bindings = kinds.iter().map(|kind| kind.textures()).sum::<u32>();
            assert_eq!(
                source.matches("@group(1) @binding(").count() as u32,
                bindings + 1
            );
        }
    }
}
