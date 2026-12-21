//! A scene prepared on the GPU, rendered offscreen (handover §4.3; G4).
//!
//! [`GpuScene`] owns a prepared [`SceneRenderer`], which evaluates time on the
//! CPU exactly (palettes, APNG composition), and the device resources that
//! composite it:
//!
//! - an indexed layer is an R8Uint index texture plus a 256 × 1 palette texture
//!   of premultiplied linear entries; a palette-only tick uploads only the
//!   palette;
//! - a static image is an Rgba8Uint texture of its sRGB codes, uploaded once;
//! - an APNG layer is a streamed texture of its composed canvas, uploaded when
//!   the presented frame changes.
//!
//! Layers composite back to front into one linear-light `f32` target at canvas
//! size, in one pass generated for the scene's layers. One output pass then
//! maps every output pixel to
//! the scene with the reference renderer's exact pixel mapping, samples
//! (nearest, or bilinear in linear light), fills margins with the background
//! and quantises to sRGB once, into an ordinary [`OUTPUT_FORMAT`] colour buffer.
//! The compositor receives no palette data.

use std::sync::Arc;

use scene_core::colour::Premul;
use scene_core::manifest::Sampling;
use scene_core::{Frame, LayerSource, Placement, RenderTarget, SceneRenderer, SceneTime};
use wgpu::util::DeviceExt;

use crate::block::block_on;
use crate::context::{
    FLOAT, GpuContext, LINEAR_FORMAT, OUTPUT_FORMAT, UINT, buffer_entry, f32_bytes,
    render_pipeline, texture_entry,
};
use crate::ledger::{Ledger, LimitExceeded, Owner, Pool, Reservation, Retention};
use crate::shader::{self, Kind};
use crate::uploads::{Upload, UploadCounters, UploadPlan};

/// Why preparing or rendering failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuError {
    /// A budget or an adapter limit refused the request (`ResourceLimit`).
    /// Nothing was allocated for it.
    ResourceLimit(LimitExceeded),
    /// The device ran out of memory while creating resources.
    OutOfMemory,
    /// The device is lost or reported an error; nothing was rendered.
    Device,
    /// The device did not complete a read-back.
    ReadBack,
}

impl GpuError {
    /// Whether this failure is a resource limit: a budget, an adapter limit
    /// or device memory. Such a failure is reported as `ResourceLimit`.
    pub fn is_resource_limit(&self) -> bool {
        matches!(self, GpuError::ResourceLimit(_) | GpuError::OutOfMemory)
    }
}

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GpuError::ResourceLimit(limit) => write!(f, "resource limit: {limit}"),
            GpuError::OutOfMemory => f.write_str("the GPU ran out of memory"),
            GpuError::Device => f.write_str("the GPU device is lost or reported an error"),
            GpuError::ReadBack => f.write_str("the device did not complete a read-back"),
        }
    }
}

impl std::error::Error for GpuError {}

/// A failed preparation. The CPU-side scene is returned so that the caller
/// keeps it, for example as the poster fallback.
#[derive(Debug)]
pub struct PrepareFailure {
    /// Why preparation failed.
    pub error: GpuError,
    /// The scene that was to be prepared.
    pub renderer: SceneRenderer,
}

impl From<LimitExceeded> for GpuError {
    fn from(limit: LimitExceeded) -> Self {
        GpuError::ResourceLimit(limit)
    }
}

enum LayerTextures {
    Image,
    Indexed { palette: wgpu::Texture },
    Apng { canvas: wgpu::Texture },
}

struct OutputTarget {
    placement: Placement,
    _reservation: Reservation,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind: wgpu::BindGroup,
}

/// The metadata of the frame most recently rendered by [`GpuScene::render`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderedFrame {
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Whether an APNG layer held its last valid frame.
    pub degraded: bool,
}

/// A scene prepared on one device.
pub struct GpuScene {
    context: Arc<GpuContext>,
    renderer: SceneRenderer,
    ledger: Ledger,
    owner: Owner,
    _assets: Reservation,
    _intermediate: Reservation,
    layers: Vec<LayerTextures>,
    composite_pipeline: wgpu::RenderPipeline,
    composite: wgpu::BindGroup,
    intermediate: wgpu::TextureView,
    plan: UploadPlan,
    uploads: UploadCounters,
    output: Option<OutputTarget>,
    last: Option<RenderedFrame>,
}

/// Device resources of a scene whose preparation succeeded.
struct Prepared {
    assets: Reservation,
    intermediate_charge: Reservation,
    layers: Vec<LayerTextures>,
    composite_pipeline: wgpu::RenderPipeline,
    composite: wgpu::BindGroup,
    intermediate: wgpu::TextureView,
    uploads: UploadCounters,
}

impl Prepared {
    fn into_scene(
        self,
        context: Arc<GpuContext>,
        renderer: SceneRenderer,
        ledger: &Ledger,
        owner: Owner,
    ) -> GpuScene {
        GpuScene {
            context,
            plan: UploadPlan::new(&renderer),
            renderer,
            ledger: ledger.clone(),
            owner,
            _assets: self.assets,
            _intermediate: self.intermediate_charge,
            layers: self.layers,
            composite_pipeline: self.composite_pipeline,
            composite: self.composite,
            intermediate: self.intermediate,
            uploads: self.uploads,
            output: None,
            last: None,
        }
    }
}

/// One output column or row, as the shader's `Axis`.
fn axis_bytes(axis: Option<(i64, f64)>) -> [u8; 16] {
    let (nearest, base, frac, inside) = match axis {
        None => (0i32, 0i32, 0f32, 0u32),
        Some((nearest, continuous)) => {
            let floor = continuous.floor();
            // The reference converts the fraction to f32 after subtracting in f64.
            let frac = (continuous - floor) as f32;
            // Scene coordinates lie within -1..=8192, so these conversions are exact.
            (
                i32::try_from(nearest).unwrap_or(i32::MAX),
                floor as i32,
                frac,
                1,
            )
        }
    };
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&nearest.to_le_bytes());
    out[4..8].copy_from_slice(&base.to_le_bytes());
    out[8..12].copy_from_slice(&frac.to_le_bytes());
    out[12..16].copy_from_slice(&inside.to_le_bytes());
    out
}

/// Maps output pixel `p` to the scene exactly as the reference renderer does:
/// `u = (p − origin + 0.5) × scene / extent`.
fn axis(p: u32, origin: i64, extent: u64, scene: u32) -> Option<(i64, f64)> {
    let relative = i64::from(p) - origin;
    if relative < 0 || relative as u64 >= extent {
        return None;
    }
    let numerator = (2 * i128::from(relative) + 1) * i128::from(scene);
    let denominator = 2 * i128::from(extent);
    let nearest = i64::try_from(numerator / denominator).unwrap_or(0);
    let continuous = numerator as f64 / denominator as f64 - 0.5;
    Some((nearest, continuous))
}

/// Prepared-asset bytes of `renderer` on the CPU and the GPU together: the
/// scene core's prepared bytes (decoded layers, APNG frames, compositions and
/// checkpoints) plus each layer's device textures by format.
pub fn asset_bytes(renderer: &SceneRenderer) -> u64 {
    let gpu: u64 = renderer
        .layers()
        .map(|layer| {
            let pixels = u64::from(layer.width) * u64::from(layer.height);
            match layer.source {
                LayerSource::Image(_) => pixels * 4,
                LayerSource::Indexed { .. } => pixels + PALETTE_BYTES,
                LayerSource::Apng { .. } => pixels * 16,
            }
        })
        .sum();
    renderer.prepared_bytes().saturating_add(gpu)
}

/// Bytes of one palette texture: 256 entries of four `f32`.
const PALETTE_BYTES: u64 = 256 * 16;

/// Render-target bytes of the linear composite target at canvas size.
pub fn intermediate_bytes(width: u32, height: u32) -> u64 {
    u64::from(width) * u64::from(height) * 16
}

/// Render-target bytes of `buffers` output buffers of `width × height`.
pub fn output_bytes(width: u32, height: u32, buffers: u32) -> u64 {
    u64::from(width) * u64::from(height) * 4 * u64::from(buffers)
}

fn check_dimensions(context: &GpuContext, width: u32, height: u32) -> Result<(), LimitExceeded> {
    let limit = context.limits().max_texture_dimension_2d;
    if width > limit || height > limit {
        return Err(LimitExceeded::AdapterLimit {
            width,
            height,
            limit,
        });
    }
    Ok(())
}

fn premul_bytes(colours: &[Premul]) -> Vec<u8> {
    f32_bytes(colours.iter().flat_map(|c| [c.r, c.g, c.b, c.a]))
}

impl GpuScene {
    /// Prepares `renderer` on `context` for `owner`, charging `ledger` first:
    /// the prepared assets against the per-scene and aggregate budgets, and the
    /// composite target against the render-target budget. A refusal returns
    /// `ResourceLimit` before any device resource is created. Every static
    /// texture is then created and uploaded once; palettes and APNG frames
    /// upload on the first render.
    pub fn prepare(
        context: Arc<GpuContext>,
        renderer: SceneRenderer,
        ledger: &Ledger,
        owner: Owner,
    ) -> Result<GpuScene, PrepareFailure> {
        match GpuScene::prepare_resources(&context, &renderer, ledger, &owner) {
            Ok(resources) => Ok(resources.into_scene(context, renderer, ledger, owner)),
            Err(error) => Err(PrepareFailure { error, renderer }),
        }
    }

    fn prepare_resources(
        context: &Arc<GpuContext>,
        renderer: &SceneRenderer,
        ledger: &Ledger,
        owner: &Owner,
    ) -> Result<Prepared, GpuError> {
        let (width, height) = (renderer.width(), renderer.height());
        check_dimensions(context, width, height)?;
        for layer in renderer.layers() {
            check_dimensions(context, layer.width, layer.height)?;
        }
        let kinds: Vec<Kind> = renderer
            .layers()
            .map(|layer| match layer.source {
                LayerSource::Image(_) => Kind::Image,
                LayerSource::Indexed { .. } => Kind::Indexed,
                LayerSource::Apng { .. } => Kind::Apng,
            })
            .collect();
        let needed: u32 = kinds.iter().map(|kind| kind.textures()).sum();
        let texture_limit = context.limits().max_sampled_textures_per_shader_stage;
        if needed > texture_limit {
            return Err(LimitExceeded::AdapterTextures {
                needed,
                limit: texture_limit,
            }
            .into());
        }
        if context.is_lost() {
            return Err(GpuError::Device);
        }
        let assets = ledger.reserve(
            owner,
            Pool::Assets,
            asset_bytes(renderer),
            Retention::Retained,
        )?;
        let intermediate_charge = ledger.reserve(
            owner,
            Pool::RenderTargets,
            intermediate_bytes(width, height),
            Retention::Retained,
        )?;
        let device = &context.device;
        let errors = context.error_count();
        let scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let mut uploads = UploadCounters::default();

        let intermediate = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("composite"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: LINEAR_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());

        let texture = |label, size, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let mut layers = Vec::with_capacity(kinds.len());
        // The views bound to the composite pass, in binding order after the uniform.
        let mut views = Vec::new();
        let mut uniform = f32_bytes({
            let background = renderer.background();
            [background.r, background.g, background.b, 1.0]
        });
        for view in renderer.layers() {
            let size = wgpu::Extent3d {
                width: view.width,
                height: view.height,
                depth_or_array_layers: 1,
            };
            let default_view =
                |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
            let textures = match view.source {
                LayerSource::Image(image) => {
                    let t = texture("image", size, wgpu::TextureFormat::Rgba8Uint);
                    write(context, &t, &image.pixels, 4);
                    uploads.image_textures += 1;
                    uploads.bytes += image.pixels.len() as u64;
                    views.push(default_view(&t));
                    LayerTextures::Image
                }
                LayerSource::Indexed { indices, .. } => {
                    let t = texture("indices", size, wgpu::TextureFormat::R8Uint);
                    write(context, &t, indices, 1);
                    uploads.index_textures += 1;
                    uploads.bytes += indices.len() as u64;
                    let palette = texture(
                        "palette",
                        wgpu::Extent3d {
                            width: 256,
                            height: 1,
                            depth_or_array_layers: 1,
                        },
                        LINEAR_FORMAT,
                    );
                    views.push(default_view(&t));
                    views.push(default_view(&palette));
                    LayerTextures::Indexed { palette }
                }
                LayerSource::Apng { .. } => {
                    let canvas = texture("apng canvas", size, LINEAR_FORMAT);
                    views.push(default_view(&canvas));
                    LayerTextures::Apng { canvas }
                }
            };
            // Positions come from validated manifests (i32), so they fit.
            let x = i32::try_from(view.x).unwrap_or(i32::MAX);
            let y = i32::try_from(view.y).unwrap_or(i32::MAX);
            let start = uniform.len();
            for value in [x, y, view.width as i32, view.height as i32] {
                uniform.extend_from_slice(&value.to_le_bytes());
            }
            uniform.extend(f32_bytes([view.opacity, 0.0, 0.0, 0.0]));
            debug_assert_eq!(uniform.len() - start, shader::LAYER_STRIDE);
            layers.push(textures);
        }
        if layers.is_empty() {
            // The uniform array has at least one entry.
            uniform.resize(16 + shader::LAYER_STRIDE, 0);
        }
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("composite"),
            contents: &uniform,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let mut entries = vec![buffer_entry(0, wgpu::BufferBindingType::Uniform)];
        let mut binding = 1;
        for kind in &kinds {
            match kind {
                Kind::Image => entries.push(texture_entry(binding, UINT)),
                Kind::Indexed => {
                    entries.push(texture_entry(binding, UINT));
                    entries.push(texture_entry(binding + 1, FLOAT));
                }
                Kind::Apng => entries.push(texture_entry(binding, FLOAT)),
            }
            binding += kind.textures();
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("composite"),
            entries: &entries,
        });
        let mut bind_entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        }];
        for (index, view) in views.iter().enumerate() {
            bind_entries.push(wgpu::BindGroupEntry {
                binding: index as u32 + 1,
                resource: wgpu::BindingResource::TextureView(view),
            });
        }
        let composite = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("composite"),
            layout: &layout,
            entries: &bind_entries,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("composite"),
            source: wgpu::ShaderSource::Wgsl(shader::composite_source(&kinds).into()),
        });
        let composite_pipeline = render_pipeline(
            device,
            &module,
            "composite",
            "fs_composite",
            &[&context.tables_layout, &layout],
            LINEAR_FORMAT,
        );
        if block_on(scope.pop()).is_some() {
            return Err(GpuError::OutOfMemory);
        }
        if context.error_count() != errors {
            return Err(GpuError::Device);
        }
        Ok(Prepared {
            assets,
            intermediate_charge,
            layers,
            composite_pipeline,
            composite,
            intermediate,
            uploads,
        })
    }

    /// The prepared CPU-side scene.
    pub fn renderer(&self) -> &SceneRenderer {
        &self.renderer
    }

    /// Releases every device resource and ledger charge and returns the
    /// CPU-side scene, which can still render the poster fallback.
    pub fn into_renderer(self) -> SceneRenderer {
        self.renderer
    }

    /// Releases the output buffer and its render-target charge. The next
    /// render allocates them again.
    pub fn release_output(&mut self) {
        self.output = None;
    }

    /// Upload counters since preparation.
    pub fn uploads(&self) -> UploadCounters {
        self.uploads
    }

    /// The output texture of the most recent render, in [`OUTPUT_FORMAT`].
    pub fn output_texture(&self) -> Option<&wgpu::Texture> {
        self.output.as_ref().map(|output| &output.texture)
    }

    /// Renders the scene at effective time `t` into the output texture.
    pub fn render(
        &mut self,
        t: SceneTime,
        target: RenderTarget,
    ) -> Result<RenderedFrame, GpuError> {
        if self.context.is_lost() {
            return Err(GpuError::Device);
        }
        let errors = self.context.error_count();
        let placement = self.renderer.placement(target);
        self.ensure_output(placement)?;
        let degraded = self.renderer.advance(t);
        for upload in self.plan.plan(&self.renderer) {
            self.upload(upload);
        }
        let context = Arc::clone(&self.context);
        let mut encoder = context
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        let mut pass = begin(&mut encoder, &self.intermediate, "composite");
        pass.set_pipeline(&self.composite_pipeline);
        pass.set_bind_group(0, &context.tables, &[]);
        pass.set_bind_group(1, &self.composite, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        let output = self.output.as_ref().expect("ensured above");
        let mut pass = begin(&mut encoder, &output.view, "output");
        pass.set_pipeline(&context.output_pipeline);
        pass.set_bind_group(0, &context.tables, &[]);
        pass.set_bind_group(1, &output.bind, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        context.queue.submit([encoder.finish()]);
        if context.is_lost() || context.error_count() != errors {
            return Err(GpuError::Device);
        }
        let frame = RenderedFrame {
            width: placement.output.width,
            height: placement.output.height,
            degraded,
        };
        self.last = Some(frame);
        Ok(frame)
    }

    /// Renders and reads the frame back: tightly packed opaque sRGB RGBA8, the
    /// same layout as [`SceneRenderer::render`].
    pub fn render_frame(&mut self, t: SceneTime, target: RenderTarget) -> Result<Frame, GpuError> {
        let rendered = self.render(t, target)?;
        let texture = self.output_texture().expect("rendered above");
        Ok(Frame {
            width: rendered.width,
            height: rendered.height,
            rgba: read_back(&self.context, texture)?,
            degraded: rendered.degraded,
        })
    }

    fn upload(&mut self, upload: Upload) {
        let (layer, view) = match upload {
            Upload::Palette { layer } | Upload::ApngFrame { layer } => (
                layer,
                self.renderer
                    .layers()
                    .nth(layer)
                    .expect("planned from these layers"),
            ),
        };
        match (&self.layers[layer], view.source) {
            (LayerTextures::Indexed { palette }, LayerSource::Indexed { evaluated, .. }) => {
                let mut entries = evaluated.to_vec();
                entries.truncate(256);
                entries.resize(256, Premul::TRANSPARENT);
                let bytes = premul_bytes(&entries);
                write(&self.context, palette, &bytes, 16);
                self.uploads.palette_uploads += 1;
                self.uploads.bytes += bytes.len() as u64;
            }
            (LayerTextures::Apng { canvas }, LayerSource::Apng { canvas: pixels, .. }) => {
                let bytes = premul_bytes(pixels);
                write(&self.context, canvas, &bytes, 16);
                self.uploads.apng_frame_uploads += 1;
                self.uploads.bytes += bytes.len() as u64;
            }
            _ => {}
        }
    }

    fn ensure_output(&mut self, placement: Placement) -> Result<(), GpuError> {
        if self
            .output
            .as_ref()
            .is_some_and(|output| output.placement == placement)
        {
            return Ok(());
        }
        let (width, height) = (placement.output.width, placement.output.height);
        // Keep the buffer and its charge when only the placement changed;
        // otherwise release them before charging the new size.
        let reuse = self
            .output
            .take()
            .filter(|output| output.placement.output == placement.output);
        let device = &self.context.device;
        let scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let (texture, reservation) = match reuse {
            Some(output) => (output.texture, output._reservation),
            None => {
                check_dimensions(&self.context, width, height)?;
                let reservation = self.ledger.reserve(
                    &self.owner,
                    Pool::RenderTargets,
                    output_bytes(width, height, 1),
                    Retention::Retained,
                )?;
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("output"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: OUTPUT_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                (texture, reservation)
            }
        };
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let dest = placement.dest;
        let (scene_width, scene_height) = (self.renderer.width(), self.renderer.height());
        let columns: Vec<u8> = (0..width)
            .flat_map(|p| axis_bytes(axis(p, dest.x, dest.width, scene_width)))
            .collect();
        let rows: Vec<u8> = (0..height)
            .flat_map(|p| axis_bytes(axis(p, dest.y, dest.height, scene_height)))
            .collect();
        let storage = |label, contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: wgpu::BufferUsages::STORAGE,
            })
        };
        let columns = storage("columns", &columns);
        let rows = storage("rows", &rows);
        let [r, g, b] = self.renderer.background_srgb();
        let mut uniform = Vec::with_capacity(32);
        let linear = u32::from(placement.sampling == Sampling::Linear);
        for value in [scene_width, scene_height, linear, 0] {
            uniform.extend_from_slice(&value.to_le_bytes());
        }
        for value in [r, g, b, 255].map(u32::from) {
            uniform.extend_from_slice(&value.to_le_bytes());
        }
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("output"),
            contents: &uniform,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let scene = &self.intermediate;
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("output"),
            layout: &self.context.output_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(scene),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: columns.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: rows.as_entire_binding(),
                },
            ],
        });
        if block_on(scope.pop()).is_some() {
            return Err(GpuError::OutOfMemory);
        }
        self.output = Some(OutputTarget {
            placement,
            _reservation: reservation,
            texture,
            view,
            bind,
        });
        Ok(())
    }
}

fn write(context: &GpuContext, texture: &wgpu::Texture, data: &[u8], bytes_per_pixel: u32) {
    let size = texture.size();
    context.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size.width * bytes_per_pixel),
            rows_per_image: Some(size.height),
        },
        size,
    );
}

fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &'e wgpu::TextureView,
    label: &'static str,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                // Every pixel is written by the full-screen triangle.
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// Copies an [`OUTPUT_FORMAT`] texture to the CPU, removing row padding.
fn read_back(context: &GpuContext, texture: &wgpu::Texture) -> Result<Vec<u8>, GpuError> {
    let size = texture.size();
    let row = size.width * 4;
    let padded =
        row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = context.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("read back"),
        size: u64::from(padded) * u64::from(size.height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = context
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("read back"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(size.height),
            },
        },
        size,
    );
    context.queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result.is_ok());
    });
    context
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|_| GpuError::ReadBack)?;
    if receiver.try_recv() != Ok(true) {
        return Err(GpuError::ReadBack);
    }
    let mapped = slice.get_mapped_range();
    let mut out = Vec::with_capacity((row * size.height) as usize);
    for line in mapped.chunks(padded as usize) {
        out.extend_from_slice(&line[..row as usize]);
    }
    drop(mapped);
    buffer.unmap();
    Ok(out)
}
