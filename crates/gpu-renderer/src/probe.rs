//! Capability probing and adapter selection (handover §4.3; G1, G6).
//!
//! [`GpuBackend::probe`] makes exactly one initialisation attempt. When wgpu
//! cannot initialise, or only a software adapter exists, the backend is
//! unavailable: outputs stay native static, [`Capabilities::gpu_animation`] is
//! false, and nothing retries by itself. There is no software animation
//! backend. A new attempt needs a new probe, which the caller makes only on a
//! device or output change or an explicit Retry.

use std::fmt;
use std::sync::Arc;

use crate::block::block_on;
use crate::context::GpuContext;

/// What to probe.
#[derive(Clone, Copy)]
pub struct ProbeOptions<'a> {
    /// Backends to try. The product uses Vulkan only (handover §4.2).
    pub backends: wgpu::Backends,
    /// The output surface, when one exists. An adapter that cannot present to
    /// it is not compositor-compatible and is never chosen.
    pub compatible_surface: Option<&'a wgpu::Surface<'a>>,
}

impl Default for ProbeOptions<'_> {
    fn default() -> Self {
        ProbeOptions {
            backends: wgpu::Backends::VULKAN,
            compatible_surface: None,
        }
    }
}

/// Why GPU initialisation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitError {
    /// No adapter exists for the requested backends.
    NoAdapter,
    /// Adapters exist, but each is a software (CPU) adapter. They are refused:
    /// the handover permits no software animation backend.
    SoftwareOnly,
    /// No hardware adapter can present to the given surface.
    NoCompatibleAdapter,
    /// The chosen adapter refused to create a device.
    Device(String),
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InitError::NoAdapter => f.write_str("no GPU adapter"),
            InitError::SoftwareOnly => f.write_str("only software GPU adapters"),
            InitError::NoCompatibleAdapter => {
                f.write_str("no GPU adapter can present to the output surface")
            }
            InitError::Device(reason) => write!(f, "device creation failed: {reason}"),
        }
    }
}

impl std::error::Error for InitError {}

/// The adapter in use, for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterSummary {
    /// Adapter name, such as "Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)".
    pub name: String,
    /// Driver name.
    pub driver: String,
    /// Device type.
    pub device_type: wgpu::DeviceType,
    /// Backend.
    pub backend: wgpu::Backend,
}

/// The published capability state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capabilities {
    /// Whether animated GPU rendering is available.
    pub gpu_animation: bool,
    /// The adapter in use, when available.
    pub adapter: Option<AdapterSummary>,
    /// Why the backend is unavailable, when it is.
    pub failure: Option<InitError>,
}

/// The result of one probe.
pub struct GpuBackend {
    state: Result<Arc<GpuContext>, InitError>,
    attempts: u32,
}

impl GpuBackend {
    /// Makes one initialisation attempt.
    pub fn probe(options: ProbeOptions<'_>) -> GpuBackend {
        GpuBackend {
            state: initialise(options).map(Arc::new),
            attempts: 1,
        }
    }

    /// The capability state. Never retries.
    pub fn capabilities(&self) -> Capabilities {
        match &self.state {
            Ok(context) => Capabilities {
                gpu_animation: true,
                adapter: Some(context.adapter().clone()),
                failure: None,
            },
            Err(error) => Capabilities {
                gpu_animation: false,
                adapter: None,
                failure: Some(error.clone()),
            },
        }
    }

    /// The GPU context, when available.
    pub fn context(&self) -> Option<&Arc<GpuContext>> {
        self.state.as_ref().ok()
    }

    /// Initialisation attempts this backend made: always 1.
    pub fn attempts(&self) -> u32 {
        self.attempts
    }
}

fn rank(device_type: wgpu::DeviceType) -> Option<u8> {
    match device_type {
        wgpu::DeviceType::DiscreteGpu => Some(0),
        wgpu::DeviceType::IntegratedGpu => Some(1),
        wgpu::DeviceType::VirtualGpu => Some(2),
        wgpu::DeviceType::Other => Some(3),
        wgpu::DeviceType::Cpu => None,
    }
}

fn initialise(options: ProbeOptions<'_>) -> Result<GpuContext, InitError> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: options.backends,
        // No debug or validation flags, also in debug builds: with them wgpu
        // names every Vulkan object through VK_EXT_debug_utils, and the Vulkan
        // loader crashed in SetDebugUtilsObjectNameEXT (SIGSEGV in
        // loader_get_icd_and_device) while several devices were in use on
        // different threads. WGPU_DEBUG and WGPU_VALIDATION still enable them.
        flags: wgpu::InstanceFlags::empty().with_env(),
        ..wgpu::InstanceDescriptor::default()
    });
    let adapters = block_on(instance.enumerate_adapters(options.backends));
    if adapters.is_empty() {
        return Err(InitError::NoAdapter);
    }
    let mut hardware: Vec<(u8, wgpu::Adapter)> = adapters
        .into_iter()
        .filter_map(|adapter| rank(adapter.get_info().device_type).map(|rank| (rank, adapter)))
        .collect();
    if hardware.is_empty() {
        return Err(InitError::SoftwareOnly);
    }
    if let Some(surface) = options.compatible_surface {
        hardware.retain(|(_, adapter)| adapter.is_surface_supported(surface));
        if hardware.is_empty() {
            return Err(InitError::NoCompatibleAdapter);
        }
    }
    // Stable: equal ranks keep enumeration order.
    hardware.sort_by_key(|(rank, _)| *rank);
    let (_, adapter) = hardware.swap_remove(0);
    GpuContext::new(&adapter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_adapters_are_never_ranked() {
        assert_eq!(rank(wgpu::DeviceType::Cpu), None);
        let order = [
            wgpu::DeviceType::DiscreteGpu,
            wgpu::DeviceType::IntegratedGpu,
            wgpu::DeviceType::VirtualGpu,
            wgpu::DeviceType::Other,
        ]
        .map(rank);
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
