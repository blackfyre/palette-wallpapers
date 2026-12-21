//! sRGB transfer functions and premultiplied linear-light colour (handover §3.3).
//!
//! Every conversion goes through the constant tables in `srgb_tables`, so a
//! render is bit-identical on every CPU: the reference renderer uses only these
//! tables and IEEE `f32` addition and multiplication, never `powf`.

use crate::srgb_tables::{DECODE, THRESHOLDS};

/// Converts an 8-bit sRGB code to linear light.
pub fn srgb_to_linear(code: u8) -> f32 {
    DECODE[usize::from(code)]
}

/// Converts linear light to the nearest 8-bit sRGB code, ties upward.
/// Values below 0 and NaN give 0; values above 1 give 255.
pub fn linear_to_srgb(value: f32) -> u8 {
    // partition_point counts the thresholds that are <= value; NaN compares false.
    let code = THRESHOLDS.partition_point(|&threshold| threshold <= value);
    // At most 255 thresholds, so the count always fits.
    u8::try_from(code).unwrap_or(u8::MAX)
}

/// The constant decode table behind [`srgb_to_linear`]: the linear-light value
/// of each 8-bit sRGB code. A GPU backend uploads it to convert exactly as the
/// reference renderer does.
pub fn srgb_decode_table() -> &'static [f32; 256] {
    &DECODE
}

/// The constant threshold table behind [`linear_to_srgb`]: the code of a value
/// is the number of thresholds that are less than or equal to it. A GPU backend
/// uploads it to quantise exactly as the reference renderer does.
pub fn srgb_thresholds() -> &'static [f32; 255] {
    &THRESHOLDS
}

/// A premultiplied linear-light RGBA colour. Alpha is linear.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Premul {
    /// Red multiplied by alpha.
    pub r: f32,
    /// Green multiplied by alpha.
    pub g: f32,
    /// Blue multiplied by alpha.
    pub b: f32,
    /// Alpha, 0 to 1.
    pub a: f32,
}

impl Premul {
    /// Fully transparent.
    pub const TRANSPARENT: Premul = Premul {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    /// Converts straight (non-premultiplied) 8-bit sRGB RGBA.
    pub fn from_srgba(rgba: [u8; 4]) -> Premul {
        let a = f32::from(rgba[3]) / 255.0;
        Premul {
            r: srgb_to_linear(rgba[0]) * a,
            g: srgb_to_linear(rgba[1]) * a,
            b: srgb_to_linear(rgba[2]) * a,
            a,
        }
    }

    /// Source-over: `self` composited over `below`.
    pub fn over(self, below: Premul) -> Premul {
        let keep = 1.0 - self.a;
        Premul {
            r: self.r + below.r * keep,
            g: self.g + below.g * keep,
            b: self.b + below.b * keep,
            a: self.a + below.a * keep,
        }
    }

    /// Scales every component by `factor`, as layer opacity does.
    pub fn scale(self, factor: f32) -> Premul {
        Premul {
            r: self.r * factor,
            g: self.g * factor,
            b: self.b * factor,
            a: self.a * factor,
        }
    }
}

/// An opaque linear-light RGB colour, the working value of a composed scene.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Linear {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
}

impl Linear {
    /// Converts an opaque 8-bit sRGB colour.
    pub fn from_srgb(rgb: [u8; 3]) -> Linear {
        Linear {
            r: srgb_to_linear(rgb[0]),
            g: srgb_to_linear(rgb[1]),
            b: srgb_to_linear(rgb[2]),
        }
    }

    /// Composites a premultiplied colour over this opaque colour.
    pub fn under(self, top: Premul) -> Linear {
        let keep = 1.0 - top.a;
        Linear {
            r: top.r + self.r * keep,
            g: top.g + self.g * keep,
            b: top.b + self.b * keep,
        }
    }

    /// Quantises once to 8-bit sRGB.
    pub fn to_srgb(self) -> [u8; 3] {
        [
            linear_to_srgb(self.r),
            linear_to_srgb(self.g),
            linear_to_srgb(self.b),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_round_trips() {
        for code in 0..=255u8 {
            assert_eq!(linear_to_srgb(srgb_to_linear(code)), code);
        }
    }

    #[test]
    fn out_of_range_values_clamp() {
        assert_eq!(linear_to_srgb(-1.0), 0);
        assert_eq!(linear_to_srgb(f32::NAN), 0);
        assert_eq!(linear_to_srgb(2.0), 255);
    }

    #[test]
    fn linear_midpoint_is_188() {
        assert_eq!(linear_to_srgb(0.5), 188);
    }
}
