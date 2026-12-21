//! wgpu test-pattern presenter for raw Wayland surfaces (G1 spike only).
//!
//! The pattern has a hue that identifies the output, an 8-pixel white border at
//! the buffer edge (shows buffer size and viewport errors), a vertical bar that
//! moves with scene time (frozen or replayed frames are visible), and a row of
//! 24 squares that shows the frame number in binary, least significant bit on
//! the left. Text is not drawn; the evidence log carries names and sizes.

pub mod pacing;

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use serde_json::{Value, json};

const SHADER: &str = r#"
struct Params {
    size: vec2<f32>,
    time: f32,
    frame: u32,
    hue: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};
@group(0) @binding(0) var<uniform> p: Params;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn hsv(h: f32, s: f32, v: f32) -> vec3<f32> {
    let k = vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0);
    let q = abs(fract(vec3<f32>(h) + k) * 6.0 - 3.0);
    return v * mix(vec3<f32>(1.0), clamp(q - 1.0, vec3<f32>(0.0), vec3<f32>(1.0)), s);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / p.size;
    var c = hsv(p.hue + uv.x * 0.15, 0.55, 0.25 + 0.35 * uv.y);
    // Border: exactly 8 buffer pixels on every edge.
    if (pos.x < 8.0 || pos.y < 8.0 || pos.x > p.size.x - 8.0 || pos.y > p.size.y - 8.0) {
        c = vec3<f32>(1.0);
    }
    // Moving bar: one sweep every 4 s of scene time.
    let bx = fract(p.time * 0.25) * p.size.x;
    if (abs(pos.x - bx) < 20.0) {
        c = vec3<f32>(0.95, 0.95, 0.2);
    }
    // Frame counter: 24 squares of 24 px, 32 px from the top-left corner.
    let cell = (pos.xy - vec2<f32>(32.0, 32.0)) / 28.0;
    if (cell.x >= 0.0 && cell.x < 24.0 && cell.y >= 0.0 && cell.y < 1.0
        && fract(cell.x) < 0.86) {
        let bit = (p.frame >> u32(cell.x)) & 1u;
        c = select(vec3<f32>(0.05), vec3<f32>(1.0), bit == 1u);
    }
    return vec4<f32>(c, 1.0);
}
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterPref {
    /// `request_adapter` with high-performance preference and a compatible surface.
    Auto,
    /// First adapter whose name contains this substring, case-insensitive.
    Name(String),
}

impl AdapterPref {
    pub fn parse(s: &str) -> Self {
        if s == "auto" {
            AdapterPref::Auto
        } else {
            AdapterPref::Name(s.to_lowercase())
        }
    }
}

pub struct Gpu {
    instance: wgpu::Instance,
    display: RawDisplayHandle,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    lost: Arc<AtomicBool>,
    lost_reason: Arc<std::sync::Mutex<Option<String>>>,
}

pub struct Target {
    surface: wgpu::Surface<'static>,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    config: Option<wgpu::SurfaceConfiguration>,
    pub hue: f32,
}

#[derive(Debug)]
pub enum FrameResult {
    Presented,
    /// The surface needs `configure` again (outdated or suboptimal).
    Reconfigure(&'static str),
    Skipped(&'static str),
    Lost,
}

fn adapter_json(a: &wgpu::Adapter, surface: Option<&wgpu::Surface<'_>>) -> Value {
    let i = a.get_info();
    json!({
        "name": i.name,
        "vendor": format!("{:#06x}", i.vendor),
        "device": format!("{:#06x}", i.device),
        "device_type": format!("{:?}", i.device_type),
        "driver": i.driver,
        "driver_info": i.driver_info,
        "backend": format!("{:?}", i.backend),
        "surface_supported": surface.map(|s| a.is_surface_supported(s)),
    })
}

fn display_handle(display: NonNull<c_void>) -> RawDisplayHandle {
    RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display))
}

/// # Safety
/// `display` and `surface` must be live `wl_display` and `wl_surface` pointers that
/// outlive the returned surface.
unsafe fn make_surface(
    instance: &wgpu::Instance,
    display: RawDisplayHandle,
    surface: NonNull<c_void>,
) -> Result<wgpu::Surface<'static>, String> {
    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(display),
        raw_window_handle: RawWindowHandle::Wayland(WaylandWindowHandle::new(surface)),
    };
    unsafe { instance.create_surface_unsafe(target) }.map_err(|e| format!("create_surface: {e}"))
}

impl Gpu {
    /// Create the instance, select an adapter against the first surface, and
    /// return the GPU plus that surface's target. `report` receives the adapter
    /// list and the selection as JSON.
    ///
    /// # Safety
    /// `display` and `surface` must be live `wl_display` and `wl_surface` pointers;
    /// the surface must outlive the returned `Target`, and the display must
    /// outlive the `Gpu`.
    pub unsafe fn new(
        display: NonNull<c_void>,
        surface: NonNull<c_void>,
        pref: &AdapterPref,
        report: &mut dyn FnMut(&str, Value),
    ) -> Result<(Gpu, Target), String> {
        let display = display_handle(display);
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::VULKAN;
        let instance = wgpu::Instance::new(desc);
        let wsurface = unsafe { make_surface(&instance, display, surface)? };

        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
        report(
            "gpu_adapters",
            json!({
                "adapters": adapters.iter().map(|a| adapter_json(a, Some(&wsurface))).collect::<Vec<_>>(),
            }),
        );

        let adapter = match pref {
            AdapterPref::Auto => {
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: false,
                    compatible_surface: Some(&wsurface),
                    ..Default::default()
                }))
                .map_err(|e| format!("request_adapter: {e}"))?
            }
            AdapterPref::Name(n) => adapters
                .into_iter()
                .find(|a| a.get_info().name.to_lowercase().contains(n.as_str()))
                .ok_or_else(|| format!("no adapter name contains {n:?}"))?,
        };
        let caps = wsurface.get_capabilities(&adapter);
        report(
            "gpu_adapter_selected",
            json!({
                "preference": format!("{pref:?}"),
                "adapter": adapter_json(&adapter, Some(&wsurface)),
                "surface_formats": caps.formats.iter().map(|f| format!("{f:?}")).collect::<Vec<_>>(),
                "present_modes": caps.present_modes.iter().map(|m| format!("{m:?}")).collect::<Vec<_>>(),
                "alpha_modes": caps.alpha_modes.iter().map(|m| format!("{m:?}")).collect::<Vec<_>>(),
            }),
        );
        if !adapter.is_surface_supported(&wsurface) {
            return Err("selected adapter cannot present to this surface".into());
        }

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("g1-gpu"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| format!("request_device: {e}"))?;

        let lost = Arc::new(AtomicBool::new(false));
        let lost_reason = Arc::new(std::sync::Mutex::new(None));
        {
            let lost = lost.clone();
            let lost_reason = lost_reason.clone();
            device.set_device_lost_callback(move |reason, msg| {
                if let Ok(mut r) = lost_reason.lock() {
                    *r = Some(format!("{reason:?}: {msg}"));
                }
                lost.store(true, Ordering::SeqCst);
            });
        }

        // Prefer a non-sRGB 8-bit format so the pattern colours are the shader values.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                )
            })
            .or_else(|| caps.formats.first().copied())
            .ok_or("surface reports no formats")?;

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("g1-pattern"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("g1-params"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("g1-layout"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("g1-pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let gpu = Gpu {
            instance,
            display,
            adapter,
            device,
            queue,
            pipeline,
            layout,
            format,
            lost,
            lost_reason,
        };
        let target = gpu.wrap(wsurface);
        Ok((gpu, target))
    }

    fn wrap(&self, surface: wgpu::Surface<'static>) -> Target {
        let uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("g1-params"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("g1-params"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Target {
            surface,
            uniform,
            bind,
            config: None,
            hue: 0.6,
        }
    }

    /// # Safety
    /// As for [`Gpu::new`]: `surface` must be a live `wl_surface` that outlives the target.
    pub unsafe fn target(&self, surface: NonNull<c_void>) -> Result<Target, String> {
        let s = unsafe { make_surface(&self.instance, self.display, surface)? };
        if !self.adapter.is_surface_supported(&s) {
            return Err("adapter cannot present to this surface".into());
        }
        Ok(self.wrap(s))
    }

    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::SeqCst)
    }

    pub fn lost_reason(&self) -> Option<String> {
        self.lost_reason.lock().ok().and_then(|r| r.clone())
    }

    pub fn adapter_name(&self) -> String {
        self.adapter.get_info().name
    }
}

impl Target {
    /// Configure the swapchain for a buffer of `width` × `height` pixels.
    /// Prefers Mailbox so `get_current_texture` never blocks the caller's event
    /// loop; the caller paces frames itself.
    pub fn configure(&mut self, gpu: &Gpu, width: u32, height: u32) -> Value {
        let caps = self.surface.get_capabilities(&gpu.adapter);
        let present_mode = [wgpu::PresentMode::Mailbox, wgpu::PresentMode::Fifo]
            .into_iter()
            .find(|m| caps.present_modes.contains(m))
            .unwrap_or(wgpu::PresentMode::Fifo);
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto)
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: gpu.format,
            width: width.max(1),
            height: height.max(1),
            present_mode,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        self.surface.configure(&gpu.device, &config);
        let info = json!({
            "buffer_width": config.width,
            "buffer_height": config.height,
            "format": format!("{:?}", config.format),
            "present_mode": format!("{:?}", config.present_mode),
            "alpha_mode": format!("{:?}", config.alpha_mode),
        });
        self.config = Some(config);
        info
    }

    pub fn buffer_size(&self) -> Option<(u32, u32)> {
        self.config.as_ref().map(|c| (c.width, c.height))
    }

    /// Render one frame. The caller sets up any double-buffered `wl_surface`
    /// state (frame callback, viewport) before this call, because present commits.
    pub fn render(&mut self, gpu: &Gpu, time: f32, frame: u64) -> FrameResult {
        if gpu.is_lost() {
            return FrameResult::Lost;
        }
        let Some((w, h)) = self.buffer_size() else {
            return FrameResult::Skipped("not configured");
        };
        let tex = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                drop(t);
                return FrameResult::Reconfigure("suboptimal");
            }
            wgpu::CurrentSurfaceTexture::Outdated => return FrameResult::Reconfigure("outdated"),
            wgpu::CurrentSurfaceTexture::Timeout => return FrameResult::Skipped("timeout"),
            wgpu::CurrentSurfaceTexture::Occluded => return FrameResult::Skipped("occluded"),
            wgpu::CurrentSurfaceTexture::Lost => return FrameResult::Lost,
            #[allow(unreachable_patterns)]
            _ => return FrameResult::Skipped("validation"),
        };
        let mut params = [0u8; 32];
        params[0..4].copy_from_slice(&(w as f32).to_le_bytes());
        params[4..8].copy_from_slice(&(h as f32).to_le_bytes());
        params[8..12].copy_from_slice(&time.to_le_bytes());
        params[12..16].copy_from_slice(&((frame & 0xffff_ffff) as u32).to_le_bytes());
        params[16..20].copy_from_slice(&self.hue.to_le_bytes());
        gpu.queue.write_buffer(&self.uniform, 0, &params);

        let view = tex
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("g1-pattern"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&gpu.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([enc.finish()]);
        gpu.queue.present(tex);
        FrameResult::Presented
    }
}

/// A stable hue in 0..1 for an output name, so each output has its own colour.
pub fn hue_for(name: &str) -> f32 {
    let h = name.bytes().fold(2166136261u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    });
    (h % 1000) as f32 / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapter_pref_parse() {
        assert_eq!(AdapterPref::parse("auto"), AdapterPref::Auto);
        assert_eq!(
            AdapterPref::parse("LLVMpipe"),
            AdapterPref::Name("llvmpipe".into())
        );
    }

    #[test]
    fn hue_is_stable_and_in_range() {
        let a = hue_for("DP-1");
        assert_eq!(a, hue_for("DP-1"));
        assert!((0.0..1.0).contains(&a));
        assert_ne!(a, hue_for("HDMI-A-1"));
    }
}
