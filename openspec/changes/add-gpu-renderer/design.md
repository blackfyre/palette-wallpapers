# Design

## Context

Handover §4.2 names wgpu with WGSL as a candidate, pending direct layer-surface presentation and power measurements. §4.3 fixes the rendering contract. The G1 decision fixes how surfaces are owned. The CPU reference in the scene core defines correct output.

## Goals / Non-Goals

**Goals:**
- GPU output equal to the CPU reference within the fixture tolerances.
- Bounded memory and bounded scheduling per output.

**Non-Goals:**
- A software animation fallback. If wgpu cannot initialise, rendering stays native static (handover §4.3).
- Persistence, IPC and profile resolution (`add-background-service`).
- Choosing the ownership mechanism (`prove-cosmic-platform-feasibility`).

## Decisions

- **Palette in a texture, evaluated per tick on the CPU.** The scene core already evaluates palettes exactly. Uploading a 256-entry palette per due change is cheap and keeps one definition of cycle maths. A shader-side evaluation is the alternative permitted by §4.3. Choose it only if measurement shows the upload matters.
- **Compositing pass in linear light.** Index lookup uses `textureLoad` on R8Uint (no filtering). Layers composite into a linear intermediate target, then one pass scales into the output buffer with the scene sampling mode (nearest for integer fit), and quantises to sRGB once.
- **Scheduling by due time.** Each output computes the next content-change time from palette steps and APNG frame boundaries, clamps it by the frame cap and output readiness (frame callbacks), and sleeps otherwise. Smooth interpolation is due at the cap rate. This avoids fictitious repeated frames (handover §7, performance targets).
- **Budget accounting.** A shared allocator ledger counts retained RGBA and index textures, APNG checkpoints and render targets by actual format and buffer count. Asset budget and render-target budget are separate (handover §3.1).
- **Output isolation.** Each output has its own scheduler state. A slow or failed output does not block others.
- **Device loss.** On loss, release the failed resources, show the poster or native fallback, and allow one bounded recovery on device or output change or explicit Retry. After repeated failure, stay degraded.

## Risks / Trade-offs

- [wgpu presentation on the selected surface type misbehaves] → G1 prototype evidence decides. Raw Vulkan only on a concrete limitation (handover §4.2).
- [Power use worse than expected] → G6 compares against the static baseline and hardware-decoded video. Establish baselines before setting power thresholds (handover §7).
- [Resource limits are proposed values, not benchmarks] → Make them configuration constants and confirm on target hardware (handover §3.1, §8).

## Open Questions

- Exact wgpu, smithay-client-toolkit and wayland-client revisions are an open decision until after the GPU and COSMIC viability proof (handover §8). They do not change the specs.
