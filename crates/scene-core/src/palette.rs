//! Colour cycle evaluation from the immutable source palette (handover §3.2, G3).
//!
//! The palette is always evaluated from the original entries at effective time
//! `t`; no previous result is ever rotated again. For a cycle `[first, last]`
//! with `n = last − first + 1`, `k = floor(t / step)` and `f = t / step − k`,
//! destination entry `i` takes source entry
//! `first + ((i − first − k) mod n)` moving forward, or
//! `first + ((i − first + k) mod n)` moving in reverse, with Euclidean modulo
//! and `k` reduced modulo `n` before indexing. Time is integer nanoseconds, so
//! `k` and `f` are exact and long runtimes cannot overflow.

use crate::colour::{Premul, srgb_to_linear};
use crate::manifest::{Cycle, Direction, Interpolation};
use crate::time::SceneTime;

/// The phase of one cycle at a scene time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CyclePhase {
    /// Whole steps elapsed, reduced modulo the cycle length.
    pub k_mod_n: u32,
    /// Whole steps elapsed, not reduced.
    pub k: u64,
    /// Fraction of the current step, 0 ≤ f < 1.
    pub f: f32,
}

/// Computes `k` and `f` for `cycle` at `t`.
pub fn cycle_phase(cycle: &Cycle, t: SceneTime) -> CyclePhase {
    let n = u64::from(cycle_len(cycle));
    let step_ns = u64::from(cycle.step_ms) * 1_000_000;
    let k = t.as_nanos() / step_ns;
    let remainder = t.as_nanos() % step_ns;
    // Both values are below 2^36, so the f64 division is exact to well below f32 precision.
    let f = (remainder as f64 / step_ns as f64) as f32;
    CyclePhase {
        // k mod n < n ≤ 256.
        k_mod_n: (k % n) as u32,
        k,
        f,
    }
}

fn cycle_len(cycle: &Cycle) -> u32 {
    u32::from(cycle.last) - u32::from(cycle.first) + 1
}

/// The source index that destination entry `i` shows after `k_mod_n` steps.
/// `i` must lie in the cycle.
pub fn source_index(cycle: &Cycle, i: u8, k_mod_n: u32) -> u8 {
    let n = cycle_len(cycle);
    let offset = u32::from(i - cycle.first);
    let shifted = match cycle.direction {
        // (offset − k) mod n, kept non-negative by adding n.
        Direction::Forward => (offset + n - k_mod_n % n) % n,
        Direction::Reverse => (offset + k_mod_n % n) % n,
    };
    // shifted < n ≤ 256 and first + shifted ≤ last ≤ 255.
    cycle.first + shifted as u8
}

/// Evaluates the palette at `t` as premultiplied linear-light colours.
///
/// Entries outside every cycle keep their source colour. Smooth cycles blend
/// the colour at step `k` toward the colour at step `k + 1` by `f` in linear
/// light; alpha is never changed. Cycles that do not fit the palette are
/// ignored here; validation rejects them before rendering.
pub fn evaluate_linear(source: &[[u8; 4]], cycles: &[Cycle], t: SceneTime) -> Vec<Premul> {
    let mut out: Vec<Premul> = source
        .iter()
        .map(|&entry| Premul::from_srgba(entry))
        .collect();
    for cycle in cycles {
        if cycle.first >= cycle.last || usize::from(cycle.last) >= source.len() {
            continue;
        }
        let n = cycle_len(cycle);
        let phase = cycle_phase(cycle, t);
        for i in cycle.first..=cycle.last {
            let from = source[usize::from(source_index(cycle, i, phase.k_mod_n))];
            let alpha = source[usize::from(i)][3];
            let colour = match cycle.interpolation {
                Interpolation::Step => [from[0], from[1], from[2]].map(srgb_to_linear),
                Interpolation::Smooth => {
                    let to = source[usize::from(source_index(cycle, i, (phase.k_mod_n + 1) % n))];
                    let f = phase.f;
                    [0, 1, 2].map(|channel| {
                        let a = srgb_to_linear(from[channel]);
                        let b = srgb_to_linear(to[channel]);
                        a + (b - a) * f
                    })
                }
            };
            // Validation guarantees every cycled entry is opaque; alpha stays the destination's.
            let a = f32::from(alpha) / 255.0;
            out[usize::from(i)] = Premul {
                r: colour[0] * a,
                g: colour[1] * a,
                b: colour[2] * a,
                a,
            };
        }
    }
    out
}

/// Evaluates the palette at `t` and quantises it to 8-bit sRGB RGBA. Intended
/// for inspection and tests; the renderer keeps the linear values.
pub fn evaluate_srgb(source: &[[u8; 4]], cycles: &[Cycle], t: SceneTime) -> Vec<[u8; 4]> {
    evaluate_linear(source, cycles, t)
        .into_iter()
        .zip(source)
        .map(|(colour, entry)| {
            // Cycled entries are opaque; translucent entries never change.
            if entry[3] != 255 {
                return *entry;
            }
            let [r, g, b] = [colour.r, colour.g, colour.b].map(crate::colour::linear_to_srgb);
            [r, g, b, 255]
        })
        .collect()
}
