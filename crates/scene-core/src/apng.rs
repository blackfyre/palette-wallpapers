//! APNG frame timing and composition (handover §3.1, §3.3, G4).
//!
//! - [`decode_apng`] decodes the animation frames of an accepted APNG to RGBA,
//!   skipping a default image that is not part of the animation.
//! - [`ApngTimeline`] maps effective scene time to a frame with exact
//!   rational frame boundaries.
//! - [`ApngPlayer`] composes frames on a premultiplied linear-light canvas
//!   with blend and disposal operations, keeps checkpoints, and reconstructs a
//!   requested frame within a bounded number of composition steps.

use crate::asset::{self, PNG_DATA, expand_rows_to_rgba};
use crate::colour::Premul;
use crate::diag::Code;
use crate::png_scan::{self, ScanError};
use crate::time::SceneTime;

/// What happens to a frame's rectangle after it has been presented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dispose {
    /// Leave the canvas as it is.
    None,
    /// Clear the rectangle to transparent.
    Background,
    /// Restore the rectangle to its contents before the frame was drawn.
    Previous,
}

/// How a frame is drawn into its rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    /// Replace the rectangle.
    Source,
    /// Composite the frame over the rectangle.
    Over,
}

/// One decoded animation frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApngFrame {
    /// Left edge of the frame rectangle in the APNG canvas.
    pub x: u32,
    /// Top edge of the frame rectangle.
    pub y: u32,
    /// Rectangle width.
    pub width: u32,
    /// Rectangle height.
    pub height: u32,
    /// Normalised delay in seconds as `(numerator, denominator)`, both nonzero.
    pub delay: (u32, u32),
    /// Disposal operation.
    pub dispose: Dispose,
    /// Blend operation.
    pub blend: Blend,
    /// Straight 8-bit sRGB RGBA, `width × height` pixels, row-major.
    pub pixels: Vec<u8>,
}

/// A decoded APNG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Apng {
    /// Canvas width.
    pub width: u32,
    /// Canvas height.
    pub height: u32,
    /// Play count; 0 means infinite.
    pub plays: u32,
    /// Animation frames in order. Never empty.
    pub frames: Vec<ApngFrame>,
}

impl Apng {
    /// Bytes held by the decoded frames.
    pub fn frame_bytes(&self) -> u64 {
        self.frames
            .iter()
            .map(|frame| frame.pixels.len() as u64)
            .sum()
    }
}

/// Memory that a prepared APNG holds, computed from the header and frame
/// control records only, before any image data is decompressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApngFootprint {
    /// Canvas width.
    pub width: u32,
    /// Canvas height.
    pub height: u32,
    /// Animation frame count.
    pub frames: u32,
    /// Decoded frames as straight RGBA8: the sum of frame rectangle areas × 4.
    pub frame_bytes: u64,
    /// One composed canvas: canvas area × 16 (premultiplied linear `f32` RGBA).
    pub canvas_bytes: u64,
    /// The largest PREVIOUS save area (× 16), or 0 when no frame after the
    /// first disposes to PREVIOUS.
    pub save_bytes: u64,
    /// The decoder's transient full-canvas output buffer, freed after decoding.
    pub decode_buffer_bytes: u64,
}

impl ApngFootprint {
    /// One composition: a canvas and its save area.
    pub fn composition_bytes(&self) -> u64 {
        self.canvas_bytes.saturating_add(self.save_bytes)
    }
}

/// Computes the [`ApngFootprint`] of APNG bytes from the chunk scan alone.
pub fn footprint(bytes: &[u8]) -> Result<ApngFootprint, ScanError> {
    let scan = png_scan::scan(bytes)?;
    let Some((frames, _)) = scan.animation else {
        return Err((Code::UnsupportedFormat, "apng.not_animated"));
    };
    png_scan::check_dimensions(scan.width, scan.height)?;
    let pixel = std::mem::size_of::<Premul>() as u64;
    let area = |width: u32, height: u32| u64::from(width) * u64::from(height);
    let mut frame_bytes: u64 = 0;
    let mut save_bytes: u64 = 0;
    for (index, frame) in scan.frames.iter().enumerate() {
        let rect = area(frame.width, frame.height);
        frame_bytes = frame_bytes.saturating_add(rect.saturating_mul(4));
        if frame.dispose_op == 2 && index != 0 {
            save_bytes = save_bytes.max(rect.saturating_mul(pixel));
        }
    }
    let canvas = area(scan.width, scan.height);
    Ok(ApngFootprint {
        width: scan.width,
        height: scan.height,
        frames,
        frame_bytes,
        canvas_bytes: canvas.saturating_mul(pixel),
        save_bytes,
        decode_buffer_bytes: canvas.saturating_mul(4),
    })
}

/// Decodes an APNG that the asset checks accept for an `apng` layer.
///
/// This allocates every decoded frame. Callers that enforce a memory budget
/// charge [`footprint`] first.
pub fn decode_apng(bytes: &[u8]) -> Result<Apng, ScanError> {
    let info = asset::inspect(crate::manifest::LayerType::Apng, bytes)?;
    let scan = png_scan::scan(bytes)?;
    let plays = match info.kind {
        asset::AssetKind::Apng { plays, .. } => plays,
        _ => return Err(PNG_DATA),
    };
    let mut decoder = asset::png_decoder(bytes);
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|_| PNG_DATA)?;
    let mut buffer = vec![0u8; reader.output_buffer_size().ok_or(PNG_DATA)?];
    let full_stride = reader.output_line_size(scan.width).ok_or(PNG_DATA)?;
    if !scan.default_image_is_frame {
        // The default image is not part of the animation and is never shown.
        reader.next_frame(&mut buffer).map_err(|_| PNG_DATA)?;
    }
    let mut frames = Vec::with_capacity(scan.frames.len());
    for control in &scan.frames {
        let output = reader.next_frame(&mut buffer).map_err(|_| PNG_DATA)?;
        if output.width != control.width || output.height != control.height {
            return Err(PNG_DATA);
        }
        // png 0.18 writes interlaced subframes with the stride of the full image.
        let stride = if reader.info().interlaced {
            full_stride
        } else {
            output.line_size
        };
        let pixels = expand_rows_to_rgba(&buffer, &output, stride)?;
        frames.push(ApngFrame {
            x: control.x_offset,
            y: control.y_offset,
            width: control.width,
            height: control.height,
            delay: asset::frame_delay(control),
            dispose: match control.dispose_op {
                0 => Dispose::None,
                1 => Dispose::Background,
                _ => Dispose::Previous,
            },
            blend: if control.blend_op == 0 {
                Blend::Source
            } else {
                Blend::Over
            },
            pixels,
        });
    }
    if frames.is_empty() {
        return Err((Code::UnsupportedFormat, "apng.not_animated"));
    }
    Ok(Apng {
        width: scan.width,
        height: scan.height,
        plays,
        frames,
    })
}

/// Time units per second used when the frame denominators have no common
/// multiple below this value: picoseconds. Each frame delay is then rounded
/// once to the nearest picosecond, never to whole milliseconds, and the
/// playthrough is the sum of those rounded delays.
const FALLBACK_UNITS_PER_SECOND: u64 = 1_000_000_000_000;

/// Frame boundaries of one APNG playthrough as exact multiples of
/// `1 / units_per_second` seconds.
///
/// `units_per_second` is the least common multiple of the frame delay
/// denominators when it is at most 10^12, so every boundary is exact: 300
/// frames of 1/30 s last exactly 10 s. Otherwise it is 10^12 (picoseconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApngTimeline {
    units_per_second: u64,
    starts: Vec<u64>,
    playthrough: u64,
    plays: u32,
}

/// Where a scene time falls in an APNG animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FramePosition {
    /// The frame to present.
    pub frame: usize,
    /// Zero-based playthrough number. For an ended finite animation this is the
    /// play count.
    pub playthrough: u64,
    /// Whether a finite animation has ended and holds its last frame.
    pub ended: bool,
}

impl ApngTimeline {
    /// Builds the timeline from normalised delays (nonzero numerators and
    /// denominators) and a play count (0 = infinite).
    pub fn new(delays: &[(u32, u32)], plays: u32) -> ApngTimeline {
        let mut lcm: u64 = 1;
        let mut exact = true;
        for &(_, denominator) in delays {
            let denominator = u64::from(denominator.max(1));
            let next = lcm / gcd(lcm, denominator) * denominator;
            if next > FALLBACK_UNITS_PER_SECOND {
                exact = false;
                break;
            }
            lcm = next;
        }
        let units_per_second = if exact {
            lcm
        } else {
            FALLBACK_UNITS_PER_SECOND
        };
        let mut starts = Vec::with_capacity(delays.len());
        let mut total: u64 = 0;
        for &(numerator, denominator) in delays {
            starts.push(total);
            let numerator = u128::from(numerator.max(1)) * u128::from(units_per_second);
            let denominator = u128::from(denominator.max(1));
            // Exact when units_per_second is the LCM; otherwise rounded half up.
            let units = (numerator + denominator / 2) / denominator;
            total = total.saturating_add(u64::try_from(units).unwrap_or(u64::MAX).max(1));
        }
        ApngTimeline {
            units_per_second,
            starts,
            playthrough: total.max(1),
            plays,
        }
    }

    /// The time unit as a fraction of a second: `1 / units_per_second`.
    pub fn units_per_second(&self) -> u64 {
        self.units_per_second
    }

    /// The start of `frame` within a playthrough, in units.
    pub fn frame_start(&self, frame: usize) -> Option<u64> {
        self.starts.get(frame).copied()
    }

    /// The length of one playthrough, in units.
    pub fn playthrough(&self) -> u64 {
        self.playthrough
    }

    /// The first scene time at which a finite animation has ended, or `None`
    /// for an infinite one.
    pub fn end_time(&self) -> Option<SceneTime> {
        if self.plays == 0 {
            return None;
        }
        let units = u128::from(self.playthrough) * u128::from(self.plays);
        Some(SceneTime::from_nanos(self.ceil_nanos(units)))
    }

    /// The first scene time at which `frame` of playthrough `playthrough` is shown.
    pub fn frame_time(&self, playthrough: u64, frame: usize) -> Option<SceneTime> {
        let start = self.frame_start(frame)?;
        let units = u128::from(self.playthrough) * u128::from(playthrough) + u128::from(start);
        Some(SceneTime::from_nanos(self.ceil_nanos(units)))
    }

    fn ceil_nanos(&self, units: u128) -> u64 {
        let per = u128::from(self.units_per_second);
        u64::try_from((units * 1_000_000_000).div_ceil(per)).unwrap_or(u64::MAX)
    }

    /// The frame shown at scene time `t`.
    pub fn position(&self, t: SceneTime) -> FramePosition {
        // Everything is compared in units of 1 / (units_per_second × 10^9) s:
        // t is at most 1.8 × 10^19 ns and units_per_second at most 10^12.
        let scaled = u128::from(t.as_nanos()) * u128::from(self.units_per_second);
        let period = u128::from(self.playthrough) * 1_000_000_000;
        let playthrough = scaled / period;
        let last = self.starts.len().saturating_sub(1);
        if self.plays != 0 && playthrough >= u128::from(self.plays) {
            return FramePosition {
                frame: last,
                playthrough: u64::from(self.plays),
                ended: true,
            };
        }
        let within = scaled % period;
        let frame = self
            .starts
            .partition_point(|&start| u128::from(start) * 1_000_000_000 <= within)
            .saturating_sub(1);
        FramePosition {
            frame,
            playthrough: u64::try_from(playthrough).unwrap_or(u64::MAX),
            ended: false,
        }
    }
}

fn is_consistent(apng: &Apng) -> bool {
    let canvas_ok = apng.width > 0
        && apng.height > 0
        && png_scan::check_dimensions(apng.width, apng.height).is_ok();
    canvas_ok
        && !apng.frames.is_empty()
        && apng.frames.iter().all(|frame| {
            let area = u64::from(frame.width) * u64::from(frame.height);
            frame.width > 0
                && frame.height > 0
                && u64::from(frame.x) + u64::from(frame.width) <= u64::from(apng.width)
                && u64::from(frame.y) + u64::from(frame.height) <= u64::from(apng.height)
                && frame.delay.0 > 0
                && frame.delay.1 > 0
                && frame.pixels.len() as u64 == area * 4
        })
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// The composition state after presenting one frame.
#[derive(Debug, Clone, PartialEq)]
struct Composition {
    /// The presented frame.
    frame: usize,
    /// The canvas as presented, premultiplied linear light.
    canvas: Vec<Premul>,
    /// The frame rectangle before drawing, kept when the frame disposes to PREVIOUS.
    saved: Vec<Premul>,
}

impl Composition {
    /// A playthrough start: a transparent canvas with frame 0 drawn.
    fn start(apng: &Apng) -> Composition {
        let pixels = apng.width as usize * apng.height as usize;
        let mut composition = Composition {
            frame: 0,
            canvas: vec![Premul::TRANSPARENT; pixels],
            saved: Vec::new(),
        };
        composition.draw(apng, 0);
        composition
    }

    /// Starts a new playthrough in place.
    fn restart(&mut self, apng: &Apng) {
        self.canvas.fill(Premul::TRANSPARENT);
        self.draw(apng, 0);
    }

    /// Copies `other` into this composition, reusing its allocations.
    fn restore(&mut self, other: &Composition) {
        self.canvas.copy_from_slice(&other.canvas);
        self.saved.clear();
        self.saved.extend_from_slice(&other.saved);
        self.frame = other.frame;
    }

    fn rect_rows(apng: &Apng, frame: &ApngFrame) -> impl Iterator<Item = std::ops::Range<usize>> {
        let width = apng.width as usize;
        let (x, y) = (frame.x as usize, frame.y as usize);
        let (w, h) = (frame.width as usize, frame.height as usize);
        (y..y + h).map(move |row| row * width + x..row * width + x + w)
    }

    fn draw(&mut self, apng: &Apng, index: usize) {
        let frame = &apng.frames[index];
        self.saved.clear();
        // PREVIOUS on the first frame acts as BACKGROUND, so nothing is saved.
        if frame.dispose == Dispose::Previous && index != 0 {
            for range in Self::rect_rows(apng, frame) {
                self.saved.extend_from_slice(&self.canvas[range]);
            }
        }
        let mut source = frame.pixels.as_chunks::<4>().0.iter();
        for range in Self::rect_rows(apng, frame) {
            for target in &mut self.canvas[range] {
                let Some(rgba) = source.next() else {
                    return;
                };
                let colour = Premul::from_srgba(*rgba);
                *target = match frame.blend {
                    Blend::Source => colour,
                    Blend::Over => colour.over(*target),
                };
            }
        }
        self.frame = index;
    }

    fn dispose(&mut self, apng: &Apng) {
        let frame = &apng.frames[self.frame];
        let previous = frame.dispose == Dispose::Previous && self.frame != 0;
        match frame.dispose {
            Dispose::None => {}
            Dispose::Background | Dispose::Previous if !previous => {
                for range in Self::rect_rows(apng, frame) {
                    self.canvas[range].fill(Premul::TRANSPARENT);
                }
            }
            _ => {
                let mut saved = self.saved.iter();
                for range in Self::rect_rows(apng, frame) {
                    for target in &mut self.canvas[range] {
                        if let Some(colour) = saved.next() {
                            *target = *colour;
                        }
                    }
                }
            }
        }
    }

    /// Disposes the presented frame and draws the next one. After the last
    /// frame a new playthrough starts from a transparent canvas.
    fn advance(&mut self, apng: &Apng) {
        if self.frame + 1 >= apng.frames.len() {
            self.restart(apng);
        } else {
            self.dispose(apng);
            self.draw(apng, self.frame + 1);
        }
    }

    fn bytes(&self) -> u64 {
        ((self.canvas.len() + self.saved.capacity()) * std::mem::size_of::<Premul>()) as u64
    }
}

/// Bounds for APNG reconstruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconstructionLimits {
    /// Most frames composed for one presentation.
    pub max_steps: u32,
    /// A checkpoint is kept every this many frames; 0 keeps none.
    pub checkpoint_interval: u32,
    /// Whether a second composition may be kept to make progress toward a
    /// frame that is over budget. Without it, `max_steps` is raised to the
    /// frame count, so every frame is reachable from the loop start in one
    /// presentation and no extra canvas is ever allocated.
    pub partial_work: bool,
}

/// Plays one decoded APNG: presents the composed canvas for any scene time,
/// with bounded reconstruction work.
#[derive(Debug, Clone)]
pub struct ApngPlayer {
    apng: Apng,
    timeline: ApngTimeline,
    limits: ReconstructionLimits,
    presented: Composition,
    /// Partial progress toward a frame that could not be reached in budget.
    work: Option<Composition>,
    checkpoints: Vec<Composition>,
    degraded: bool,
}

impl ApngPlayer {
    /// Prepares a player presenting frame 0. Composes one playthrough to fill
    /// the checkpoints. Returns `None` when `apng` is inconsistent: no frames,
    /// an empty or out-of-canvas rectangle, a zero delay part, or pixel data
    /// that does not match its rectangle. [`decode_apng`] never produces such
    /// an `Apng`, but the type is public.
    pub fn new(apng: Apng, mut limits: ReconstructionLimits) -> Option<ApngPlayer> {
        if !is_consistent(&apng) {
            return None;
        }
        if !limits.partial_work {
            let frames = u32::try_from(apng.frames.len()).unwrap_or(u32::MAX);
            limits.max_steps = limits.max_steps.max(frames);
        }
        let delays: Vec<(u32, u32)> = apng.frames.iter().map(|frame| frame.delay).collect();
        let timeline = ApngTimeline::new(&delays, apng.plays);
        let presented = Composition::start(&apng);
        let mut checkpoints = Vec::new();
        if limits.checkpoint_interval > 0 {
            let interval = limits.checkpoint_interval as usize;
            let mut cursor = presented.clone();
            for index in 1..apng.frames.len() {
                cursor.advance(&apng);
                if index % interval == 0 {
                    checkpoints.push(cursor.clone());
                }
            }
        }
        Some(ApngPlayer {
            apng,
            timeline,
            limits,
            presented,
            work: None,
            checkpoints,
            degraded: false,
        })
    }

    /// Bytes currently held by compositions and checkpoints, excluding the
    /// decoded frames.
    pub fn composition_bytes(&self) -> u64 {
        self.presented.bytes()
            + self.work.as_ref().map_or(0, Composition::bytes)
            + self.checkpoints.iter().map(Composition::bytes).sum::<u64>()
    }

    /// The decoded APNG.
    pub fn apng(&self) -> &Apng {
        &self.apng
    }

    /// The timeline.
    pub fn timeline(&self) -> &ApngTimeline {
        &self.timeline
    }

    /// The presented frame index.
    pub fn presented_frame(&self) -> usize {
        self.presented.frame
    }

    /// Whether the last presentation could not reach its frame within budget
    /// and held the last valid frame instead.
    pub fn is_degraded(&self) -> bool {
        self.degraded
    }

    /// The presented canvas, premultiplied linear light, row-major.
    pub fn canvas(&self) -> &[Premul] {
        &self.presented.canvas
    }

    /// Presents the frame for scene time `t`. Returns false and keeps the last
    /// valid frame when the frame cannot be reconstructed within
    /// `max_steps` compositions; progress is kept for the next call.
    pub fn present(&mut self, t: SceneTime) -> bool {
        let target = self.timeline.position(t).frame;
        self.degraded = !self.seek(target);
        !self.degraded
    }

    /// Presents `target`, composing every intermediate frame so that no blend
    /// or disposal transition is skipped.
    fn seek(&mut self, target: usize) -> bool {
        if self.presented.frame == target {
            self.work = None;
            return true;
        }
        // Candidate starts and the compositions each needs; a playthrough start costs one.
        enum Start {
            Presented,
            Work,
            Checkpoint(usize),
            Fresh,
        }
        let mut best = (Start::Fresh, target + 1);
        let mut consider = |start: Start, frame: usize| {
            if frame <= target && target - frame < best.1 {
                best = (start, target - frame);
            }
        };
        consider(Start::Presented, self.presented.frame);
        if let Some(work) = &self.work {
            consider(Start::Work, work.frame);
        }
        for (index, checkpoint) in self.checkpoints.iter().enumerate() {
            consider(Start::Checkpoint(index), checkpoint.frame);
        }
        let (start, cost) = best;
        let budget = self.limits.max_steps.max(1) as usize;
        let fresh = matches!(start, Start::Fresh);
        if cost <= budget {
            // Reuse the presented canvas: no second canvas is allocated.
            match start {
                Start::Presented => {}
                Start::Work => {
                    if let Some(work) = self.work.take() {
                        self.presented = work;
                    }
                }
                Start::Checkpoint(index) => self.presented.restore(&self.checkpoints[index]),
                Start::Fresh => self.presented.restart(&self.apng),
            }
            while self.presented.frame != target {
                self.presented.advance(&self.apng);
            }
            self.work = None;
            return true;
        }
        let composition = match start {
            Start::Work => self.work.take(),
            Start::Checkpoint(index) => Some(self.checkpoints[index].clone()),
            Start::Presented | Start::Fresh => None,
        };
        // Over budget: advance a separate composition and keep presenting the last valid frame.
        let mut work = match composition {
            Some(composition) => composition,
            None if fresh => Composition::start(&self.apng),
            None => self.presented.clone(),
        };
        let mut steps = usize::from(fresh);
        while steps < budget && work.frame != target {
            work.advance(&self.apng);
            steps += 1;
        }
        let reached = work.frame == target;
        if reached {
            self.presented = work;
        } else {
            self.work = Some(work);
        }
        reached
    }
}
