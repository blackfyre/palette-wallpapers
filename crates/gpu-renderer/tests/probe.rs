//! Capability probing without a usable adapter (task 1.2). Runs everywhere:
//! an instance with no backends can never initialise.

use gpu_renderer::{GpuBackend, InitError, ProbeOptions};

#[test]
fn forced_init_failure_reports_no_gpu_animation_without_retries() {
    let backend = GpuBackend::probe(ProbeOptions {
        backends: wgpu::Backends::empty(),
        compatible_surface: None,
    });
    let capabilities = backend.capabilities();
    assert!(!capabilities.gpu_animation);
    assert_eq!(capabilities.failure, Some(InitError::NoAdapter));
    assert!(capabilities.adapter.is_none());
    assert!(backend.context().is_none());
    // Reading the state again never makes another attempt.
    for _ in 0..10 {
        assert!(!backend.capabilities().gpu_animation);
    }
    assert_eq!(backend.attempts(), 1);
}

#[test]
fn a_selected_adapter_is_never_a_software_adapter() {
    let backend = GpuBackend::probe(ProbeOptions::default());
    let capabilities = backend.capabilities();
    match capabilities.adapter {
        Some(adapter) => {
            assert!(capabilities.gpu_animation);
            assert_ne!(adapter.device_type, wgpu::DeviceType::Cpu);
        }
        None => assert!(!capabilities.gpu_animation),
    }
}
