//! The deterministic CPU reference renderer (handover §3.3, §4.1, §4.4; G4).
//!
//! # Stable API
//!
//! The background service and the library window use this module for posters
//! and previews. The contract is:
//!
//! 1. Prepare a scene once with [`SceneRenderer::load`] (a scene folder) or
//!    [`SceneRenderer::from_files`] (a manifest and file bytes in memory).
//!    Preparation validates, decodes and enforces the memory budget in
//!    [`RenderLimits`]; it fails with diagnostics, never with a panic.
//! 2. Render with [`SceneRenderer::render`] at an effective scene time
//!    ([`SceneTime`]) into a [`RenderTarget`]:
//!    - [`RenderTarget::Fit`] gives a frame that fits a box without distortion,
//!      such as the 640 × 360 preview box ([`PREVIEW_BOX`]);
//!    - [`RenderTarget::Output`] gives a full output with scaling mode and margins;
//!    - [`RenderTarget::Native`] gives the canvas at 1:1.
//! 3. The result is a [`Frame`]: tightly packed, row-major, opaque sRGB RGBA8,
//!    exactly `width × height × 4` bytes, each dimension at least 1. This is
//!    the `Frame` payload of the IPC contract (handover §4.4) without the
//!    sequence number.
//!
//! ```no_run
//! use scene_core::{PREVIEW_BOX, RenderTarget, SceneDir, SceneRenderer, SceneTime};
//!
//! let dir = SceneDir::open(std::path::Path::new("scenes/starter/harbour-dusk"))?;
//! let mut renderer = SceneRenderer::load(&dir)
//!     .map_err(|diagnostics| std::io::Error::other(format!("{diagnostics:?}")))?;
//! let preview = RenderTarget::Fit { width: PREVIEW_BOX.0, height: PREVIEW_BOX.1 };
//! let poster = renderer.poster(preview);
//! let frame = renderer.render(SceneTime::from_millis(1_500), preview);
//! assert_eq!(frame.rgba.len(), (frame.width * frame.height * 4) as usize);
//! # let _ = poster;
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! [`SceneRenderer`] is `Send`, so a service can prepare and render on a
//! worker thread. Preparation and rendering are synchronous and bounded by
//! [`RenderLimits`].
//!
//! [`SceneRenderer::poster`] renders t=0. The renderer keeps APNG composition
//! state between calls, so rendering increasing times is cheap; any time may be
//! requested. A frame that cannot be reconstructed within the work budget holds
//! the last valid APNG frame and sets [`Frame::degraded`].
//!
//! # Composition rules
//!
//! The scene starts with its opaque background. Layers are composited back to
//! front with source-over in premultiplied linear light, each scaled by its
//! opacity, and clipped to the canvas. Indexed layers look up the evaluated
//! palette with nearest index lookup. Scaling samples composed scene colours:
//! nearest-neighbour, or bilinear in linear light for `sampling: linear`, so
//! indices are never interpolated. The result is quantised to 8-bit sRGB once.
//! All arithmetic is IEEE `f32` addition and multiplication plus constant
//! tables, so output is bit-identical on every machine.

use std::collections::BTreeMap;

use crate::apng::{self, ApngPlayer, ReconstructionLimits};
use crate::asset::{self, RgbaImage};
use crate::colour::{Linear, Premul};
use crate::diag::{Code, Diagnostic, FieldPath};
use crate::fsx::SceneDir;
use crate::geometry::{self, OutputGeometry, Placement, ScalingMode};
use crate::manifest::{self, Cycle, LayerType, Manifest, Sampling};
use crate::palette;
use crate::time::SceneTime;
use crate::validate;

/// The preview fit box in pixels (handover §3.1).
pub const PREVIEW_BOX: (u32, u32) = (640, 360);

/// Resource bounds for one prepared scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderLimits {
    /// Prepared asset memory, including decoded layers, APNG frames, composed
    /// canvases and checkpoints. Default 256 MiB (handover §3.1).
    ///
    /// An APNG layer is charged from its header and frame controls before any
    /// image data is decompressed: its decoded frames (4 bytes per frame
    /// pixel), one composed canvas (16 bytes per canvas pixel, premultiplied
    /// linear `f32`) and the largest PREVIOUS save area. The decoder's
    /// transient output buffer must also fit. Checkpoints and a second, work
    /// canvas are added only while they fit.
    pub memory_bytes: u64,
    /// Memory reserved for APNG checkpoints within `memory_bytes`. Default 64 MiB.
    pub checkpoint_bytes: u64,
    /// Most APNG frames composed for one render call. Default 64; raised to
    /// the checkpoint interval so that a checkpoint always reaches its frames,
    /// and to the frame count when no work canvas fits the budget.
    pub max_compose_steps: u32,
}

impl Default for RenderLimits {
    fn default() -> Self {
        RenderLimits {
            memory_bytes: 256 * 1024 * 1024,
            checkpoint_bytes: 64 * 1024 * 1024,
            max_compose_steps: 64,
        }
    }
}

/// Where and how large to render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderTarget {
    /// The canvas at 1:1.
    Native,
    /// The whole scene fitted into a box without distortion; the frame has the
    /// fitted size, not the box size.
    Fit {
        /// Box width, at least 1.
        width: u32,
        /// Box height, at least 1.
        height: u32,
    },
    /// A full output with a scaling mode; uncovered margins use the background.
    Output {
        /// The presented output extent.
        output: OutputGeometry,
        /// The scaling mode.
        mode: ScalingMode,
    },
}

/// A rendered frame: opaque sRGB RGBA8, row-major, tightly packed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Width in pixels, at least 1.
    pub width: u32,
    /// Height in pixels, at least 1.
    pub height: u32,
    /// `width × height × 4` bytes.
    pub rgba: Vec<u8>,
    /// Whether an APNG layer held its last valid frame because the requested
    /// frame could not be reconstructed within budget.
    pub degraded: bool,
}

#[derive(Debug, Clone)]
enum Source {
    Image(RgbaImage),
    Indexed {
        indices: Vec<u8>,
        palette: Vec<[u8; 4]>,
        cycles: Vec<Cycle>,
        evaluated: Vec<Premul>,
    },
    Apng(Box<ApngPlayer>),
}

#[derive(Debug, Clone)]
struct PreparedLayer {
    x: i64,
    y: i64,
    width: u32,
    height: u32,
    opacity: f32,
    source: Source,
}

impl PreparedLayer {
    /// The premultiplied colour at layer pixel `(x, y)`, which must be inside.
    fn pixel(&self, x: usize, y: usize) -> Premul {
        let index = y * self.width as usize + x;
        match &self.source {
            Source::Image(image) => {
                let p = &image.pixels[index * 4..index * 4 + 4];
                Premul::from_srgba([p[0], p[1], p[2], p[3]])
            }
            Source::Indexed {
                indices, evaluated, ..
            } => evaluated
                .get(usize::from(indices[index]))
                .copied()
                .unwrap_or(Premul::TRANSPARENT),
            Source::Apng(player) => player.canvas()[index],
        }
    }
}

/// Read-only view of one prepared layer, for a backend that renders the same
/// prepared scene elsewhere (the GPU renderer). Values are those that the
/// reference renderer composites after the last [`SceneRenderer::advance`].
#[derive(Debug, Clone, Copy)]
pub struct LayerView<'a> {
    /// Left edge in canvas pixels; may be negative.
    pub x: i64,
    /// Top edge in canvas pixels; may be negative.
    pub y: i64,
    /// Layer width in pixels.
    pub width: u32,
    /// Layer height in pixels.
    pub height: u32,
    /// Opacity at working precision.
    pub opacity: f32,
    /// The pixel source.
    pub source: LayerSource<'a>,
}

/// The pixel source of a [`LayerView`].
#[derive(Debug, Clone, Copy)]
pub enum LayerSource<'a> {
    /// A static image: straight sRGB RGBA8, row-major.
    Image(&'a RgbaImage),
    /// An indexed layer: one index per pixel and the palette.
    Indexed {
        /// Row-major indices, one byte per pixel.
        indices: &'a [u8],
        /// The source palette in PLTE order.
        palette: &'a [[u8; 4]],
        /// The layer's cycles.
        cycles: &'a [Cycle],
        /// The palette evaluated at the last [`SceneRenderer::advance`],
        /// premultiplied linear light. Indices at or beyond its length are
        /// transparent. Empty before the first advance.
        evaluated: &'a [Premul],
    },
    /// An APNG layer: the composed canvas at the last advance.
    Apng {
        /// The presented frame index.
        frame: usize,
        /// The presented canvas, premultiplied linear light, row-major.
        canvas: &'a [Premul],
        /// The layer's timeline.
        timeline: &'a apng::ApngTimeline,
    },
}

/// A prepared scene that renders frames.
#[derive(Debug, Clone)]
pub struct SceneRenderer {
    width: u32,
    height: u32,
    background: Linear,
    background_srgb: [u8; 3],
    sampling: Sampling,
    layers: Vec<PreparedLayer>,
    prepared_bytes: u64,
}

fn file_diag(layer: usize, code: Code, key: &'static str) -> Diagnostic {
    Diagnostic::new(
        code,
        FieldPath::root().field("layers").index(layer).field("file"),
        key,
    )
}

impl SceneRenderer {
    /// Validates and prepares the scene folder behind `dir` with default limits.
    pub fn load(dir: &SceneDir) -> Result<SceneRenderer, Vec<Diagnostic>> {
        SceneRenderer::load_with_limits(dir, RenderLimits::default())
    }

    /// Validates and prepares the scene folder behind `dir`.
    pub fn load_with_limits(
        dir: &SceneDir,
        limits: RenderLimits,
    ) -> Result<SceneRenderer, Vec<Diagnostic>> {
        let scene = validate::validate_scene(dir)?;
        let mut files = BTreeMap::new();
        for (index, layer) in scene.manifest.layers.iter().enumerate() {
            if files.contains_key(&layer.file) {
                continue;
            }
            let bytes = dir
                .open_regular(&layer.file)
                .and_then(|file| file.read_all())
                .map_err(|_| vec![file_diag(index, Code::MissingAsset, "asset.unreadable")])?;
            files.insert(layer.file.clone(), bytes);
        }
        SceneRenderer::from_files(&scene.manifest, &files, limits)
    }

    /// Prepares a manifest whose layer files are given as bytes keyed by the
    /// manifest's `file` value. Applies the manifest semantic checks and the
    /// asset acceptance rules to the given bytes.
    pub fn from_files(
        manifest: &Manifest,
        files: &BTreeMap<String, Vec<u8>>,
        limits: RenderLimits,
    ) -> Result<SceneRenderer, Vec<Diagnostic>> {
        let diagnostics = manifest::check_semantics(manifest);
        if !diagnostics.is_empty() {
            return Err(diagnostics);
        }
        let canvas = &manifest.canvas;
        let mut used: u64 = 0;
        let charge = |used: &mut u64, layer: usize, bytes: u64| {
            *used = used.saturating_add(bytes);
            if *used > limits.memory_bytes {
                Err(vec![file_diag(layer, Code::ResourceLimit, "render.memory")])
            } else {
                Ok(())
            }
        };
        let mut layers = Vec::with_capacity(manifest.layers.len());
        // Decoded once per file and layer type, as layers may share a file.
        // A shared file still costs its full size per layer: each layer owns its copy.
        let mut decoded: BTreeMap<(&str, u8), (PreparedLayer, u64)> = BTreeMap::new();
        for (index, layer) in manifest.layers.iter().enumerate() {
            let bytes = files
                .get(&layer.file)
                .ok_or_else(|| vec![file_diag(index, Code::MissingAsset, "asset.missing")])?;
            let fail = |(code, key): (Code, &'static str)| vec![file_diag(index, code, key)];
            let kind_key = match layer.kind {
                LayerType::Image => 0,
                LayerType::Indexed => 1,
                LayerType::Apng => 2,
            };
            let cached = decoded.get(&(layer.file.as_str(), kind_key)).cloned();
            let mut prepared = match cached {
                Some((prepared, cost)) => {
                    charge(&mut used, index, cost)?;
                    prepared
                }
                None => {
                    let before = used;
                    let prepared = match layer.kind {
                        LayerType::Image => {
                            let image = asset::decode_image_rgba(bytes).map_err(fail)?;
                            charge(&mut used, index, image.pixels.len() as u64)?;
                            PreparedLayer {
                                x: 0,
                                y: 0,
                                width: image.width,
                                height: image.height,
                                opacity: 1.0,
                                source: Source::Image(image),
                            }
                        }
                        LayerType::Indexed => {
                            let image = asset::decode_indexed(bytes).map_err(fail)?;
                            charge(&mut used, index, image.indices.len() as u64 + 256 * 20)?;
                            PreparedLayer {
                                x: 0,
                                y: 0,
                                width: image.width,
                                height: image.height,
                                opacity: 1.0,
                                source: Source::Indexed {
                                    indices: image.indices,
                                    palette: image.palette,
                                    cycles: Vec::new(),
                                    evaluated: Vec::new(),
                                },
                            }
                        }
                        LayerType::Apng => {
                            // Charge from the header and frame controls before
                            // decompressing anything (handover §3.1): frames, the
                            // presented canvas and the PREVIOUS save area.
                            let footprint = apng::footprint(bytes).map_err(fail)?;
                            let held = footprint
                                .frame_bytes
                                .saturating_add(footprint.composition_bytes());
                            charge(&mut used, index, held)?;
                            // The decoder's output buffer exists only while decoding.
                            if used.saturating_add(footprint.decode_buffer_bytes)
                                > limits.memory_bytes
                            {
                                return Err(vec![file_diag(
                                    index,
                                    Code::ResourceLimit,
                                    "render.memory",
                                )]);
                            }
                            let decoded = apng::decode_apng(bytes).map_err(fail)?;
                            if decoded.frame_bytes() != footprint.frame_bytes {
                                return Err(fail(asset::PNG_DATA));
                            }
                            let per_composition = footprint.composition_bytes().max(1);
                            let remaining = |used: u64| limits.memory_bytes.saturating_sub(used);
                            // Checkpoints within the checkpoint budget.
                            let count =
                                limits.checkpoint_bytes.min(remaining(used)) / per_composition;
                            let frames = u64::from(footprint.frames);
                            let interval = if count == 0 || frames <= 1 {
                                0
                            } else {
                                (frames - 1).div_ceil(count).max(1)
                            };
                            if let Some(checkpoints) = (frames - 1).checked_div(interval) {
                                charge(&mut used, index, checkpoints * per_composition)?;
                            }
                            // A work composition only when it fits; otherwise every
                            // frame is reached within one presentation instead.
                            let partial_work = remaining(used) >= per_composition;
                            if partial_work {
                                charge(&mut used, index, per_composition)?;
                            }
                            let interval = u32::try_from(interval).unwrap_or(u32::MAX);
                            let player = ApngPlayer::new(
                                decoded,
                                ReconstructionLimits {
                                    max_steps: limits.max_compose_steps.max(interval),
                                    checkpoint_interval: interval,
                                    partial_work,
                                },
                            )
                            .ok_or_else(|| fail(asset::PNG_DATA))?;
                            PreparedLayer {
                                x: 0,
                                y: 0,
                                width: player.apng().width,
                                height: player.apng().height,
                                opacity: 1.0,
                                source: Source::Apng(Box::new(player)),
                            }
                        }
                    };
                    decoded.insert(
                        (layer.file.as_str(), kind_key),
                        (prepared.clone(), used - before),
                    );
                    prepared
                }
            };
            prepared.x = i64::from(layer.x);
            prepared.y = i64::from(layer.y);
            // Opacity is validated to 0..=1; f32 is the working precision.
            prepared.opacity = layer.opacity as f32;
            if let Source::Indexed {
                cycles, palette, ..
            } = &mut prepared.source
            {
                *cycles = layer.cycles.clone().unwrap_or_default();
                if cycles
                    .iter()
                    .any(|cycle| usize::from(cycle.last) >= palette.len())
                {
                    return Err(vec![Diagnostic::new(
                        Code::InvalidManifest,
                        FieldPath::root()
                            .field("layers")
                            .index(index)
                            .field("cycles"),
                        "cycle.palette_range",
                    )]);
                }
            }
            layers.push(prepared);
        }
        Ok(SceneRenderer {
            width: canvas.width,
            height: canvas.height,
            background: Linear::from_srgb(canvas.background_rgb()),
            background_srgb: canvas.background_rgb(),
            sampling: canvas.sampling,
            layers,
            prepared_bytes: used,
        })
    }

    /// Canvas width.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Canvas height.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Bytes charged against [`RenderLimits::memory_bytes`] at preparation.
    pub fn prepared_bytes(&self) -> u64 {
        self.prepared_bytes
    }

    /// The APNG frame presented by layer `layer` after the last render, if it
    /// is an APNG layer.
    pub fn apng_frame(&self, layer: usize) -> Option<usize> {
        match &self.layers.get(layer)?.source {
            Source::Apng(player) => Some(player.presented_frame()),
            _ => None,
        }
    }

    /// The timeline of APNG layer `layer`.
    pub fn apng_timeline(&self, layer: usize) -> Option<&apng::ApngTimeline> {
        match &self.layers.get(layer)?.source {
            Source::Apng(player) => Some(player.timeline()),
            _ => None,
        }
    }

    /// The opaque background in linear light.
    pub fn background(&self) -> Linear {
        self.background
    }

    /// The opaque background as 8-bit sRGB, used for uncovered margins.
    pub fn background_srgb(&self) -> [u8; 3] {
        self.background_srgb
    }

    /// The prepared layers, back to front.
    pub fn layers(&self) -> impl ExactSizeIterator<Item = LayerView<'_>> {
        self.layers.iter().map(|layer| LayerView {
            x: layer.x,
            y: layer.y,
            width: layer.width,
            height: layer.height,
            opacity: layer.opacity,
            source: match &layer.source {
                Source::Image(image) => LayerSource::Image(image),
                Source::Indexed {
                    indices,
                    palette,
                    cycles,
                    evaluated,
                } => LayerSource::Indexed {
                    indices,
                    palette,
                    cycles,
                    evaluated,
                },
                Source::Apng(player) => LayerSource::Apng {
                    frame: player.presented_frame(),
                    canvas: player.canvas(),
                    timeline: player.timeline(),
                },
            },
        })
    }

    /// The placement of the scene for `target`.
    pub fn placement(&self, target: RenderTarget) -> Placement {
        let (output, mode) = match target {
            RenderTarget::Native => (
                OutputGeometry {
                    width: self.width,
                    height: self.height,
                },
                ScalingMode::Centre,
            ),
            RenderTarget::Fit { width, height } => {
                let (width, height) = geometry::fit_size(self.width, self.height, width, height);
                (OutputGeometry { width, height }, ScalingMode::Fit)
            }
            RenderTarget::Output { output, mode } => (
                OutputGeometry {
                    width: output.width.max(1),
                    height: output.height.max(1),
                },
                mode,
            ),
        };
        let mut placement = geometry::place(self.width, self.height, output, mode, self.sampling);
        if let RenderTarget::Fit { .. } = target {
            // The frame is the fitted size; cover it exactly.
            placement.dest.x = 0;
            placement.dest.y = 0;
            placement.dest.width = u64::from(output.width);
            placement.dest.height = u64::from(output.height);
        }
        placement
    }

    /// The t=0 poster: original palette and first animation frame.
    pub fn poster(&mut self, target: RenderTarget) -> Frame {
        self.render(SceneTime::ZERO, target)
    }

    /// Renders the scene at effective time `t`.
    pub fn render(&mut self, t: SceneTime, target: RenderTarget) -> Frame {
        let degraded = self.advance(t);
        let placement = self.placement(target);
        let (width, height) = (placement.output.width, placement.output.height);
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        let dest = placement.dest;
        let background = [
            self.background_srgb[0],
            self.background_srgb[1],
            self.background_srgb[2],
            255,
        ];
        // Map output pixel centres to scene coordinates exactly:
        // u = (p − dest.x + 0.5) × scene / dest.
        let axis = |p: u32, origin: i64, extent: u64, scene: u32| -> Option<(i64, f64)> {
            let relative = i64::from(p) - origin;
            if relative < 0 || relative as u64 >= extent {
                return None;
            }
            let numerator = (2 * i128::from(relative) + 1) * i128::from(scene);
            let denominator = 2 * i128::from(extent);
            let nearest = i64::try_from(numerator / denominator).unwrap_or(0);
            let continuous = numerator as f64 / denominator as f64 - 0.5;
            Some((nearest, continuous))
        };
        let columns: Vec<Option<(i64, f64)>> = (0..width)
            .map(|p| axis(p, dest.x, dest.width, self.width))
            .collect();
        let scene_buffer = self.scene_buffer_if_worthwhile(&placement);
        for py in 0..height {
            let row = axis(py, dest.y, dest.height, self.height);
            for column in &columns {
                let (Some((nx, cx)), Some((ny, cy))) = (*column, row) else {
                    rgba.extend_from_slice(&background);
                    continue;
                };
                let colour = match placement.sampling {
                    Sampling::Nearest => self.scene_pixel(scene_buffer.as_deref(), nx, ny),
                    Sampling::Linear => self.bilinear(scene_buffer.as_deref(), cx, cy),
                };
                let [r, g, b] = colour.to_srgb();
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        Frame {
            width,
            height,
            rgba,
            degraded,
        }
    }

    /// Evaluates every layer's time-dependent state at `t` without producing
    /// pixels: palettes and APNG canvases, as [`SceneRenderer::render`] does
    /// first. Returns whether an APNG layer is degraded. A GPU backend calls
    /// this and then reads [`SceneRenderer::layers`].
    pub fn advance(&mut self, t: SceneTime) -> bool {
        let mut degraded = false;
        for layer in &mut self.layers {
            match &mut layer.source {
                Source::Image(_) => {}
                Source::Indexed {
                    palette,
                    cycles,
                    evaluated,
                    ..
                } => *evaluated = palette::evaluate_linear(palette, cycles, t),
                Source::Apng(player) => degraded |= !player.present(t),
            }
        }
        degraded
    }

    /// The composed scene colour at canvas pixel `(x, y)`, clamped to the canvas.
    fn composite(&self, x: i64, y: i64) -> Linear {
        let x = x.clamp(0, i64::from(self.width) - 1);
        let y = y.clamp(0, i64::from(self.height) - 1);
        let mut colour = self.background;
        for layer in &self.layers {
            let (lx, ly) = (x - layer.x, y - layer.y);
            if lx < 0 || ly < 0 || lx >= i64::from(layer.width) || ly >= i64::from(layer.height) {
                continue;
            }
            // In range, so the casts are exact.
            let pixel = layer.pixel(lx as usize, ly as usize);
            colour = colour.under(pixel.scale(layer.opacity));
        }
        colour
    }

    fn scene_pixel(&self, buffer: Option<&[Linear]>, x: i64, y: i64) -> Linear {
        match buffer {
            Some(buffer) => {
                let x = x.clamp(0, i64::from(self.width) - 1) as usize;
                let y = y.clamp(0, i64::from(self.height) - 1) as usize;
                buffer[y * self.width as usize + x]
            }
            None => self.composite(x, y),
        }
    }

    /// Bilinear sampling of composed colours with clamp-to-edge.
    fn bilinear(&self, buffer: Option<&[Linear]>, u: f64, v: f64) -> Linear {
        let (x0, y0) = (u.floor(), v.floor());
        let (fx, fy) = ((u - x0) as f32, (v - y0) as f32);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let c00 = self.scene_pixel(buffer, x0, y0);
        let c10 = self.scene_pixel(buffer, x0 + 1, y0);
        let c01 = self.scene_pixel(buffer, x0, y0 + 1);
        let c11 = self.scene_pixel(buffer, x0 + 1, y0 + 1);
        let lerp = |a: Linear, b: Linear, f: f32| Linear {
            r: a.r + (b.r - a.r) * f,
            g: a.g + (b.g - a.g) * f,
            b: a.b + (b.b - a.b) * f,
        };
        lerp(lerp(c00, c10, fx), lerp(c01, c11, fx), fy)
    }

    /// Composes the whole canvas once when the frame samples more scene
    /// pixels than the canvas has and the canvas is small enough to buffer.
    fn scene_buffer_if_worthwhile(&self, placement: &Placement) -> Option<Vec<Linear>> {
        const MAX_BUFFER_PIXELS: u64 = 4 * 1024 * 1024;
        let canvas = u64::from(self.width) * u64::from(self.height);
        let visible_width = placement.dest.width.min(u64::from(placement.output.width));
        let visible_height = placement
            .dest
            .height
            .min(u64::from(placement.output.height));
        let taps = match placement.sampling {
            Sampling::Nearest => 1,
            Sampling::Linear => 4,
        };
        let samples = visible_width * visible_height * taps;
        if canvas > MAX_BUFFER_PIXELS || samples <= canvas {
            return None;
        }
        let mut buffer = Vec::with_capacity(canvas as usize);
        for y in 0..i64::from(self.height) {
            for x in 0..i64::from(self.width) {
                buffer.push(self.composite(x, y));
            }
        }
        Some(buffer)
    }
}
