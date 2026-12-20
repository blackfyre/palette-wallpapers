//! Output scaling geometry (handover FR-03, G5).
//!
//! The composed scene is scaled as a whole in physical output pixels. The
//! output transform and fractional scale are applied once, by
//! [`OutputGeometry`], before any placement is computed, so no rounding
//! accumulates. Scale factors stay exact rationals; only the destination
//! extents are rounded, to the nearest integer with ties upward.

use crate::manifest::Sampling;

/// How a scene is scaled to an output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScalingMode {
    /// Largest uniform scale with all content visible.
    Fit,
    /// Smallest uniform scale covering the output, cropped around the centre.
    Fill,
    /// 1:1 physical pixels, centred, with crop or margins.
    Centre,
    /// Largest whole-number scale that fits, or a centred 1:1 crop when the
    /// scene is larger than the output. Always nearest-neighbour.
    IntegerFit,
}

/// A Wayland output transform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Transform {
    /// No transform.
    Normal,
    /// 90 degrees counter-clockwise.
    Rotate90,
    /// 180 degrees.
    Rotate180,
    /// 270 degrees counter-clockwise.
    Rotate270,
    /// Flipped horizontally.
    Flipped,
    /// Flipped, then 90 degrees.
    Flipped90,
    /// Flipped, then 180 degrees.
    Flipped180,
    /// Flipped, then 270 degrees.
    Flipped270,
}

impl Transform {
    /// Whether the transform swaps width and height.
    pub fn swaps_axes(self) -> bool {
        matches!(
            self,
            Transform::Rotate90
                | Transform::Rotate270
                | Transform::Flipped90
                | Transform::Flipped270
        )
    }
}

/// The presented extent of an output in physical pixels, after its transform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutputGeometry {
    /// Presented width in physical pixels.
    pub width: u32,
    /// Presented height in physical pixels.
    pub height: u32,
}

impl OutputGeometry {
    /// From the output mode (physical pixels, before the transform).
    pub fn from_mode(mode_width: u32, mode_height: u32, transform: Transform) -> OutputGeometry {
        if transform.swaps_axes() {
            OutputGeometry {
                width: mode_height,
                height: mode_width,
            }
        } else {
            OutputGeometry {
                width: mode_width,
                height: mode_height,
            }
        }
    }

    /// From a logical size (already transformed) and a fractional scale in
    /// 1/120 units, as `wp_fractional_scale_v1` reports it: 150 means 1.25.
    /// Each extent is rounded once, to nearest with ties upward.
    pub fn from_logical(logical_width: u32, logical_height: u32, scale_120: u32) -> OutputGeometry {
        let physical = |logical: u32| {
            let scaled = u64::from(logical) * u64::from(scale_120);
            u32::try_from((scaled * 2 + 120) / 240).unwrap_or(u32::MAX)
        };
        OutputGeometry {
            width: physical(logical_width),
            height: physical(logical_height),
        }
    }
}

/// A rectangle in physical output pixels. It may extend past the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect {
    /// Left edge.
    pub x: i64,
    /// Top edge.
    pub y: i64,
    /// Width.
    pub width: u64,
    /// Height.
    pub height: u64,
}

impl Rect {
    fn right(&self) -> i64 {
        self.x
            .saturating_add(i64::try_from(self.width).unwrap_or(i64::MAX))
    }

    fn bottom(&self) -> i64 {
        self.y
            .saturating_add(i64::try_from(self.height).unwrap_or(i64::MAX))
    }
}

/// Where a scene lands on an output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// The output extent.
    pub output: OutputGeometry,
    /// The scaled scene. Parts outside the output are cropped.
    pub dest: Rect,
    /// Exact scale as `(numerator, denominator)`.
    pub scale: (u64, u64),
    /// Sampling used to scale: nearest for integer fit, otherwise the scene's.
    pub sampling: Sampling,
}

impl Placement {
    /// The uncovered output areas, filled with `canvas.background`: up to four
    /// rectangles (top, bottom, left, right), clipped to the output, nonempty.
    pub fn margins(&self) -> Vec<Rect> {
        let width = i64::from(self.output.width);
        let height = i64::from(self.output.height);
        let left = self.dest.x.clamp(0, width);
        let right = self.dest.right().clamp(0, width);
        let top = self.dest.y.clamp(0, height);
        let bottom = self.dest.bottom().clamp(0, height);
        let rect = |x: i64, y: i64, x2: i64, y2: i64| Rect {
            x,
            y,
            width: u64::try_from(x2 - x).unwrap_or(0),
            height: u64::try_from(y2 - y).unwrap_or(0),
        };
        [
            rect(0, 0, width, top),
            rect(0, bottom, width, height),
            rect(0, top, left, bottom),
            rect(right, top, width, bottom),
        ]
        .into_iter()
        .filter(|margin| margin.width > 0 && margin.height > 0)
        .collect()
    }
}

/// `value × numerator / denominator`, rounded to nearest with ties upward.
fn scale_round(value: u32, (numerator, denominator): (u64, u64)) -> u64 {
    let scaled = u128::from(value) * u128::from(numerator);
    let denominator = u128::from(denominator.max(1));
    u64::try_from((scaled * 2 + denominator) / (denominator * 2)).unwrap_or(u64::MAX)
}

/// Centring offset: `floor((output − extent) / 2)`, so an odd margin puts the
/// extra pixel on the right or bottom (FR-03), and an odd crop removes the
/// extra pixel at the left or top. The handover does not settle the crop case;
/// this choice is recorded in GitHub issue #35.
fn centre(output: u32, extent: u64) -> i64 {
    let difference = i128::from(output) - i128::from(extent);
    i64::try_from(difference.div_euclid(2)).unwrap_or(i64::MIN)
}

/// Places a `scene_width × scene_height` scene on `output`.
pub fn place(
    scene_width: u32,
    scene_height: u32,
    output: OutputGeometry,
    mode: ScalingMode,
    scene_sampling: Sampling,
) -> Placement {
    let (sw, sh) = (
        u64::from(scene_width.max(1)),
        u64::from(scene_height.max(1)),
    );
    let (ow, oh) = (u64::from(output.width), u64::from(output.height));
    // Compare ow/sw with oh/sh exactly: ow × sh against oh × sw.
    let width_limits = u128::from(ow) * u128::from(sh) <= u128::from(oh) * u128::from(sw);
    let scale = match mode {
        ScalingMode::Fit if width_limits => (ow, sw),
        ScalingMode::Fit => (oh, sh),
        ScalingMode::Fill if width_limits => (oh, sh),
        ScalingMode::Fill => (ow, sw),
        ScalingMode::Centre => (1, 1),
        ScalingMode::IntegerFit => ((ow / sw).min(oh / sh).max(1), 1),
    };
    let sampling = if mode == ScalingMode::IntegerFit {
        Sampling::Nearest
    } else {
        scene_sampling
    };
    let width = scale_round(scene_width, scale);
    let height = scale_round(scene_height, scale);
    Placement {
        output,
        dest: Rect {
            x: centre(output.width, width),
            y: centre(output.height, height),
            width,
            height,
        },
        scale,
        sampling,
    }
}

/// The frame size for a scene fitted without distortion into a
/// `box_width × box_height` box, each dimension at least 1.
pub fn fit_size(
    scene_width: u32,
    scene_height: u32,
    box_width: u32,
    box_height: u32,
) -> (u32, u32) {
    let output = OutputGeometry {
        width: box_width.max(1),
        height: box_height.max(1),
    };
    let placement = place(
        scene_width,
        scene_height,
        output,
        ScalingMode::Fit,
        Sampling::Nearest,
    );
    let clamp = |extent: u64, limit: u32| u32::try_from(extent).unwrap_or(limit).clamp(1, limit);
    (
        clamp(placement.dest.width, output.width),
        clamp(placement.dest.height, output.height),
    )
}
