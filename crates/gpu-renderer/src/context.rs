//! The device, queue, shader pipelines and constant tables.

use wgpu::util::DeviceExt;

use crate::block::block_on;
use crate::probe::{AdapterSummary, InitError};

/// Format of the intermediate linear-light targets: premultiplied-free
/// linear RGB in `f32`, the reference renderer's working precision.
pub(crate) const LINEAR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// Format of the output colour buffer: SDR sRGB codes stored as unorm, so the
/// quantisation in the shader is the only one (handover §4.3).
pub const OUTPUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// An initialised GPU: device, queue and the compositing pipelines.
pub struct GpuContext {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    adapter: AdapterSummary,
    limits: wgpu::Limits,
    pub(crate) tables: wgpu::BindGroup,
    pub(crate) layer_layout: wgpu::BindGroupLayout,
    pub(crate) image_layout: wgpu::BindGroupLayout,
    pub(crate) indexed_layout: wgpu::BindGroupLayout,
    pub(crate) apng_layout: wgpu::BindGroupLayout,
    pub(crate) output_layout: wgpu::BindGroupLayout,
    pub(crate) image_pipeline: wgpu::RenderPipeline,
    pub(crate) indexed_pipeline: wgpu::RenderPipeline,
    pub(crate) apng_pipeline: wgpu::RenderPipeline,
    pub(crate) output_pipeline: wgpu::RenderPipeline,
}

/// Little-endian bytes of `f32` values, as WGSL storage and textures expect.
pub(crate) fn f32_bytes(values: impl IntoIterator<Item = f32>) -> Vec<u8> {
    values.into_iter().flat_map(f32::to_le_bytes).collect()
}

fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

const FLOAT: wgpu::TextureSampleType = wgpu::TextureSampleType::Float { filterable: false };
const UINT: wgpu::TextureSampleType = wgpu::TextureSampleType::Uint;

fn buffer_entry(binding: u32, ty: wgpu::BufferBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

const STORAGE: wgpu::BufferBindingType = wgpu::BufferBindingType::Storage { read_only: true };

impl GpuContext {
    pub(crate) fn new(adapter: &wgpu::Adapter) -> Result<GpuContext, InitError> {
        let info = adapter.get_info();
        let limits = adapter.limits();
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("gpu-renderer"),
            required_features: wgpu::Features::empty(),
            required_limits: limits.clone(),
            ..wgpu::DeviceDescriptor::default()
        }))
        .map_err(|error| InitError::Device(error.to_string()))?;

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("composite.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("composite.wgsl").into()),
        });

        let tables_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tables"),
            entries: &[buffer_entry(0, STORAGE)],
        });
        let decode = scene_core::colour::srgb_decode_table().iter().copied();
        // The same f32 division the reference uses for alpha.
        let alpha = (0..=255u8).map(|code| f32::from(code) / 255.0);
        let thresholds = scene_core::colour::srgb_thresholds()
            .iter()
            .copied()
            .chain([f32::INFINITY]);
        let tables_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("srgb tables"),
            contents: &f32_bytes(decode.chain(alpha).chain(thresholds)),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let tables = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tables"),
            layout: &tables_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: tables_buffer.as_entire_binding(),
            }],
        });

        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let layer_layout = layout(
            "layer",
            &[
                texture_entry(0, FLOAT),
                buffer_entry(1, wgpu::BufferBindingType::Uniform),
            ],
        );
        let image_layout = layout("image", &[texture_entry(0, UINT)]);
        let indexed_layout = layout(
            "indexed",
            &[texture_entry(0, UINT), texture_entry(1, FLOAT)],
        );
        let apng_layout = layout("apng", &[texture_entry(0, FLOAT)]);
        let output_layout = layout(
            "output",
            &[
                texture_entry(0, FLOAT),
                buffer_entry(1, wgpu::BufferBindingType::Uniform),
                buffer_entry(2, STORAGE),
                buffer_entry(3, STORAGE),
            ],
        );

        let pipeline = |label, entry: &str, groups: &[&wgpu::BindGroupLayout], format| {
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_fullscreen"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let image_pipeline = pipeline(
            "composite image",
            "fs_image",
            &[&tables_layout, &layer_layout, &image_layout],
            LINEAR_FORMAT,
        );
        let indexed_pipeline = pipeline(
            "composite indexed",
            "fs_indexed",
            &[&tables_layout, &layer_layout, &indexed_layout],
            LINEAR_FORMAT,
        );
        let apng_pipeline = pipeline(
            "composite apng",
            "fs_apng",
            &[&tables_layout, &layer_layout, &apng_layout],
            LINEAR_FORMAT,
        );
        let output_pipeline = pipeline(
            "output",
            "fs_output",
            &[&tables_layout, &output_layout],
            OUTPUT_FORMAT,
        );

        Ok(GpuContext {
            device,
            queue,
            adapter: AdapterSummary {
                name: info.name,
                driver: info.driver,
                device_type: info.device_type,
                backend: info.backend,
            },
            limits,
            tables,
            layer_layout,
            image_layout,
            indexed_layout,
            apng_layout,
            output_layout,
            image_pipeline,
            indexed_pipeline,
            apng_pipeline,
            output_pipeline,
        })
    }

    /// The adapter in use.
    pub fn adapter(&self) -> &AdapterSummary {
        &self.adapter
    }

    /// The device limits, equal to the adapter's supported limits.
    pub fn limits(&self) -> &wgpu::Limits {
        &self.limits
    }
}
