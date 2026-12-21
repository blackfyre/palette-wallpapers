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
//! Layers composite back to front into a linear-light `f32` target at canvas
//! size, one pass per layer. One output pass then maps every output pixel to
//! the scene with the reference renderer's exact pixel mapping, samples
//! (nearest, or bilinear in linear light), fills margins with the background
//! and quantises to sRGB once, into an ordinary [`OUTPUT_FORMAT`] colour buffer.
//! The compositor receives no palette data.

use std::sync::Arc;

use scene_core::colour::Premul;
use scene_core::manifest::Sampling;
use scene_core::{Frame, LayerSource, Placement, RenderTarget, SceneRenderer, SceneTime};
use wgpu::util::DeviceExt;

use crate::context::{GpuContext, LINEAR_FORMAT, OUTPUT_FORMAT, f32_bytes};
use crate::uploads::{Upload, UploadCounters, UploadPlan};

/// Why a scene or output cannot be prepared on this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuError {
    /// A texture would exceed the adapter's 2D texture dimension limit.
    ExceedsAdapterLimits {
        /// The requested width.
        width: u32,
        /// The requested height.
        height: u32,
        /// The adapter's `max_texture_dimension_2d`.
        limit: u32,
    },
    /// The device did not complete a read-back, for example because it was lost.
    ReadBack,
}

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GpuError::ExceedsAdapterLimits {
                width,
                height,
                limit,
            } => write!(
                f,
                "{width} × {height} exceeds the adapter texture limit {limit}"
            ),
            GpuError::ReadBack => f.write_str("the device did not complete a read-back"),
        }
    }
}

impl std::error::Error for GpuError {}

enum LayerTextures {
    Image,
    Indexed { palette: wgpu::Texture },
    Apng { canvas: wgpu::Texture },
}

struct GpuLayer {
    textures: LayerTextures,
    /// Group 2: the layer's own textures.
    source: wgpu::BindGroup,
    /// Group 1 reading intermediate 0 and intermediate 1.
    pass: [wgpu::BindGroup; 2],
}

struct OutputTarget {
    placement: Placement,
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
    layers: Vec<GpuLayer>,
    intermediate: [wgpu::TextureView; 2],
    plan: UploadPlan,
    uploads: UploadCounters,
    output: Option<OutputTarget>,
    last: Option<RenderedFrame>,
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

fn premul_bytes(colours: &[Premul]) -> Vec<u8> {
    f32_bytes(colours.iter().flat_map(|c| [c.r, c.g, c.b, c.a]))
}

impl GpuScene {
    /// Prepares `renderer` on `context`: creates and uploads every static
    /// texture once. Palettes and APNG frames upload on the first render.
    pub fn prepare(
        context: Arc<GpuContext>,
        renderer: SceneRenderer,
    ) -> Result<GpuScene, GpuError> {
        let limit = context.limits().max_texture_dimension_2d;
        let check = |width: u32, height: u32| {
            if width > limit || height > limit {
                Err(GpuError::ExceedsAdapterLimits {
                    width,
                    height,
                    limit,
                })
            } else {
                Ok(())
            }
        };
        let (width, height) = (renderer.width(), renderer.height());
        check(width, height)?;
        for layer in renderer.layers() {
            check(layer.width, layer.height)?;
        }
        let device = &context.device;
        let mut uploads = UploadCounters::default();

        let intermediate = [0, 1].map(|index| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(if index == 0 {
                        "intermediate 0"
                    } else {
                        "intermediate 1"
                    }),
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
                .create_view(&wgpu::TextureViewDescriptor::default())
        });

        let mut layers = Vec::with_capacity(renderer.layers().len());
        for view in renderer.layers() {
            let size = wgpu::Extent3d {
                width: view.width,
                height: view.height,
                depth_or_array_layers: 1,
            };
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
            let bind = |layout, textures: &[&wgpu::Texture]| {
                let views: Vec<wgpu::TextureView> = textures
                    .iter()
                    .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()))
                    .collect();
                let entries: Vec<wgpu::BindGroupEntry> = views
                    .iter()
                    .enumerate()
                    .map(|(binding, view)| wgpu::BindGroupEntry {
                        binding: binding as u32,
                        resource: wgpu::BindingResource::TextureView(view),
                    })
                    .collect();
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout,
                    entries: &entries,
                })
            };
            let (textures, source) = match view.source {
                LayerSource::Image(image) => {
                    let t = texture("image", size, wgpu::TextureFormat::Rgba8Uint);
                    write(&context, &t, &image.pixels, 4);
                    uploads.image_textures += 1;
                    uploads.bytes += image.pixels.len() as u64;
                    let source = bind(&context.image_layout, &[&t]);
                    (LayerTextures::Image, source)
                }
                LayerSource::Indexed { indices, .. } => {
                    let t = texture("indices", size, wgpu::TextureFormat::R8Uint);
                    write(&context, &t, indices, 1);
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
                    let source = bind(&context.indexed_layout, &[&t, &palette]);
                    (LayerTextures::Indexed { palette }, source)
                }
                LayerSource::Apng { .. } => {
                    let canvas = texture("apng canvas", size, LINEAR_FORMAT);
                    let source = bind(&context.apng_layout, &[&canvas]);
                    (LayerTextures::Apng { canvas }, source)
                }
            };
            let mut uniform = Vec::with_capacity(32);
            // Positions are validated to i32 range; offsets of layers prepared
            // by the scene core always fit.
            let x = i32::try_from(view.x).unwrap_or(i32::MAX);
            let y = i32::try_from(view.y).unwrap_or(i32::MAX);
            for value in [x, y, view.width as i32, view.height as i32] {
                uniform.extend_from_slice(&value.to_le_bytes());
            }
            uniform.extend(f32_bytes([view.opacity, 0.0, 0.0, 0.0]));
            let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("layer"),
                contents: &uniform,
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let pass = [0, 1].map(|input: usize| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("layer pass"),
                    layout: &context.layer_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&intermediate[input]),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: uniform.as_entire_binding(),
                        },
                    ],
                })
            });
            layers.push(GpuLayer {
                textures,
                source,
                pass,
            });
        }
        let plan = UploadPlan::new(&renderer);
        Ok(GpuScene {
            context,
            renderer,
            layers,
            intermediate,
            plan,
            uploads,
            output: None,
            last: None,
        })
    }

    /// The prepared CPU-side scene.
    pub fn renderer(&self) -> &SceneRenderer {
        &self.renderer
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
        let degraded = self.renderer.advance(t);
        for upload in self.plan.plan(&self.renderer) {
            self.upload(upload);
        }
        let placement = self.renderer.placement(target);
        self.ensure_output(placement)?;
        let context = Arc::clone(&self.context);
        let mut encoder = context
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        let background = self.renderer.background();
        clear(&mut encoder, &self.intermediate[0], background);
        let mut input = 0;
        for layer in &self.layers {
            let pipeline = match layer.textures {
                LayerTextures::Image => &context.image_pipeline,
                LayerTextures::Indexed { .. } => &context.indexed_pipeline,
                LayerTextures::Apng { .. } => &context.apng_pipeline,
            };
            let mut pass = begin(&mut encoder, &self.intermediate[1 - input], "layer");
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &context.tables, &[]);
            pass.set_bind_group(1, &layer.pass[input], &[]);
            pass.set_bind_group(2, &layer.source, &[]);
            pass.draw(0..3, 0..1);
            drop(pass);
            input = 1 - input;
        }
        let output = self.output.as_ref().expect("ensured above");
        let mut pass = begin(&mut encoder, &output.view, "output");
        pass.set_pipeline(&context.output_pipeline);
        pass.set_bind_group(0, &context.tables, &[]);
        pass.set_bind_group(1, &output.bind, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        context.queue.submit([encoder.finish()]);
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
        match (&self.layers[layer].textures, view.source) {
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
        let limit = self.context.limits().max_texture_dimension_2d;
        if width > limit || height > limit {
            return Err(GpuError::ExceedsAdapterLimits {
                width,
                height,
                limit,
            });
        }
        let device = &self.context.device;
        let reuse = self
            .output
            .take()
            .filter(|output| output.placement.output == placement.output);
        let texture = match reuse {
            Some(output) => output.texture,
            None => device.create_texture(&wgpu::TextureDescriptor {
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
            }),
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
        let scene = &self.intermediate[self.layers.len() % 2];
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
        self.output = Some(OutputTarget {
            placement,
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

/// Clears `view` to the opaque background in linear light. The f32 values
/// round-trip exactly through the f64 clear colour.
fn clear(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    background: scene_core::colour::Linear,
) {
    let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("background"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: f64::from(background.r),
                    g: f64::from(background.g),
                    b: f64::from(background.b),
                    a: 1.0,
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    drop(pass);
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
