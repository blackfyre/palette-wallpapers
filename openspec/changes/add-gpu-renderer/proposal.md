# Proposal

## Why

Handover §4.3 requires indexed artwork to stay indexed until GPU rendering, palette-only changes to avoid image re-uploads, and bounded per-output scheduling. This is step 3 of the build order. Its output adapter depends on the ownership mechanism that G1 selects (handover §6).

## What Changes

- GPU representation of indexed layers (R8Uint index texture plus a palette texture of up to 256 RGBA entries), static textures, and streamed or cached APNG frames (handover §4.3).
- GPU compositing that matches the CPU reference from `add-scene-core-reference`.
- Per-output bounded scheduling with frame cap, readiness and zero redraws when idle (handover §4.3, FR-03).
- Memory budgets for prepared assets and render targets, with ResourceLimit rejection before an assignment changes (handover §3.1).
- Capability probing, adapter selection, device-loss handling and the presentation-state model (handover §4.3).
- An output adapter that presents through the mechanism that G1 selects.
- Instrumentation and measurement for G6 and the initial performance targets (handover §7).

## Capabilities

### New Capabilities

- `gpu-renderer`: GPU resource ownership, texture representation, compositing parity, memory budgets, capability probing, device loss and presentation state.
- `frame-scheduling`: per-output frame scheduling, frame caps, idle behaviour and output isolation.

### Modified Capabilities

None.

## Impact

- New workspace member: renderer crate with wgpu and WGSL (handover §4.2), depending on the scene core.
- Output adapters use smithay-client-toolkit and wayland-client, reusing upstream cosmic-bg output and surface handling where integrating (handover §4.2). If that reuse copies cosmic-bg code, those files keep MPL-2.0 per file.
- Blocked on G1 for the output adapter and real-desktop tasks. Offscreen rendering and parity tests can proceed earlier.
- Gates: G4 (GPU parity), G5 (output behaviour), G6 (resource behaviour), G1 (presentation path is re-verified on the selected mechanism).
