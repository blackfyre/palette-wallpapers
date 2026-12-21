//! The device, queue, shader pipelines and constant tables.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use wgpu::util::DeviceExt;

use crate::block::block_on;
use crate::probe::{AdapterSummary, InitError};
use crate::shader;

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
    lost: Arc<AtomicBool>,
    errors: Arc<AtomicU64>,
    pub(crate) tables_layout: wgpu::BindGroupLayout,
    pub(crate) tables: wgpu::BindGroup,
    pub(crate) output_layout: wgpu::BindGroupLayout,
    pub(crate) output_pipeline: wgpu::RenderPipeline,
}

/// Little-endian bytes of `f32` values, as WGSL storage and textures expect.
pub(crate) fn f32_bytes(values: impl IntoIterator<Item = f32>) -> Vec<u8> {
    values.into_iter().flat_map(f32::to_le_bytes).collect()
}

pub(crate) fn texture_entry(
    binding: u32,
    sample_type: wgpu::TextureSampleType,
) -> wgpu::BindGroupLayoutEntry {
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

pub(crate) const FLOAT: wgpu::TextureSampleType =
    wgpu::TextureSampleType::Float { filterable: false };
pub(crate) const UINT: wgpu::TextureSampleType = wgpu::TextureSampleType::Uint;

pub(crate) fn buffer_entry(
    binding: u32,
    ty: wgpu::BufferBindingType,
) -> wgpu::BindGroupLayoutEntry {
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
        let lost = Arc::new(AtomicBool::new(false));
        let errors = Arc::new(AtomicU64::new(0));
        {
            let lost = Arc::clone(&lost);
            device.set_device_lost_callback(move |_, _| lost.store(true, Ordering::Release));
        }
        {
            // The default handler panics. A device error must fail the frame
            // instead (handover §4.3), so count it; callers compare the count
            // around their work.
            let errors = Arc::clone(&errors);
            device.on_uncaptured_error(Arc::new(move |_| {
                errors.fetch_add(1, Ordering::AcqRel);
            }));
        }

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("output.wgsl"),
            source: wgpu::ShaderSource::Wgsl(
                format!("{}{}", shader::PRELUDE, shader::OUTPUT).into(),
            ),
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
        let output_layout = layout(
            "output",
            &[
                texture_entry(0, FLOAT),
                buffer_entry(1, wgpu::BufferBindingType::Uniform),
                buffer_entry(2, STORAGE),
                buffer_entry(3, STORAGE),
            ],
        );

        let output_pipeline = render_pipeline(
            &device,
            &module,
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
            lost,
            errors,
            tables_layout,
            tables,
            output_layout,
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

    /// Whether the device is lost. Processes pending device callbacks first.
    pub fn is_lost(&self) -> bool {
        // Polling runs the device-lost callback when a loss is pending.
        let _ = self.device.poll(wgpu::PollType::Poll);
        self.lost.load(Ordering::Acquire)
    }

    /// Device errors reported outside error scopes since creation.
    pub fn error_count(&self) -> u64 {
        self.errors.load(Ordering::Acquire)
    }

    /// Destroys the device as a real loss would, for fault-injection tests.
    /// Every later preparation or render on this context fails.
    pub fn simulate_device_loss(&self) {
        self.device.destroy();
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }
}

/// A full-screen render pipeline with one colour target and no blending.
pub(crate) fn render_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    label: &str,
    entry: &str,
    groups: &[&wgpu::BindGroupLayout],
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: groups,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_fullscreen"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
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
}
