# Spec Delta

## Purpose

Defines how scenes are rendered on the GPU: indexed texture representation, compositing parity with the CPU reference, memory budgets, capability probing, device loss and the presentation-state model.

## ADDED Requirements

### Requirement: Indexed layer representation
An indexed layer SHALL be held as an unsigned single-channel index texture (R8Uint) and a palette texture of up to 256 RGBA entries, and the compositor SHALL receive only an ordinary colour buffer with no palette data. Verified by G4 and G6. Source: handover §4.3.

#### Scenario: Palette-only tick
- **WHEN** a palette cycle advances one step
- **THEN** only palette data is updated and no image texture is re-decoded or re-uploaded

### Requirement: Upload discipline
Static textures SHALL be uploaded once per device or resource lifetime, and APNG layers SHALL advance only as required by their frame clock using cached or streamed RGBA frames. Verified by G6. Source: handover §4.3.

#### Scenario: Still scene running
- **WHEN** a still scene is displayed for 60 seconds
- **THEN** the upload counter shows one upload per texture

### Requirement: GPU parity with the CPU reference
GPU output SHALL equal the CPU reference renderer for every golden fixture within the fixture's recorded tolerance. Verified by G4 and G11. Source: handover §4.1, §3.4.

#### Scenario: Golden fixture on target hardware
- **WHEN** the starter packages' checkpoints are rendered on the Intel Arc Pro B50
- **THEN** each matches its golden within tolerance

### Requirement: Prepared asset memory budget
Prepared asset and cache memory SHALL be at most 256 MiB per scene and 512 MiB aggregate CPU plus GPU for active scenes and previews, counting retained RGBA and index textures and animation checkpoints, with disposable caches evicted first. Verified by G6. Source: handover §3.1.

#### Scenario: Scene exceeds the budget at activation
- **WHEN** a valid scene cannot be prepared within the aggregate budget or adapter limits
- **THEN** activation is rejected with `ResourceLimit` before the assignment changes

#### Scenario: Another scene is active
- **WHEN** preparing a new scene would need resources held by another active scene
- **THEN** those resources are not evicted without a safe handover

### Requirement: Render target budget
Render targets SHALL have a separate 512 MiB process-wide budget including intermediate and output surfaces, estimated from actual formats and buffer count and checked against supported adapter limits. Verified by G6. Source: handover §3.1.

#### Scenario: Output reconfiguration exceeds budget
- **WHEN** an output's new mode would exceed the render-target budget for an active scene
- **THEN** the requested profile is kept, unnecessary resources are released, and that output uses the poster or native fallback

### Requirement: Capability probing and adapter selection
GPU capability probing SHALL precede activation and choose the compositor-compatible adapter where supported, and if wgpu cannot initialise, native static rendering SHALL be retained with the animation capability reported unavailable, without a software animation backend or busy retries. Verified by G1 and G6. Source: handover §4.3.

#### Scenario: No usable adapter
- **WHEN** wgpu fails to initialise
- **THEN** outputs stay native, `gpu_animation` is false, and no retry loop runs

### Requirement: Device loss handling
On device loss the renderer SHALL release failed resources, use the poster or native fallback, and attempt at most one bounded recovery on device or output change or explicit Retry, remaining degraded after repeated failure. Verified by G6. Source: handover §4.3.

#### Scenario: Repeated loss
- **WHEN** the device is lost, recovery is attempted and the device is lost again
- **THEN** the output stays degraded with the fallback and no further automatic recovery runs until an explicit Retry or a device or output change

### Requirement: Replace only after successful preparation
A new prepared scene SHALL replace the old frame only after its preparation succeeds, and a failure SHALL leave the prior assignment usable. Verified by G6 and G7. Source: handover §4.3.

#### Scenario: Preparation fails
- **WHEN** preparing a new scene fails with a decode error
- **THEN** the previous scene keeps rendering

### Requirement: Presentation state model
The renderer SHALL report a presentation state per output of native, preparing, rendering, paused, static, suspended, degraded or unavailable, distinct from the requested profile and the effective settings, and SHALL NOT report a durable configuration as a displayed frame. Verified by G6 and G7. Source: handover §4.3.

#### Scenario: Presentation fails after commit
- **WHEN** an assignment is durably committed but presentation then fails
- **THEN** the output reports degraded and the requested profile is retained

### Requirement: Single output colour buffer per output
The renderer SHALL composite all layers into an ordinary output colour buffer in SDR sRGB per output, applying the output transform and scale once. Verified by G4 and G5. Source: handover §3.1, §4.3, FR-03.

#### Scenario: Rotated, fractionally scaled output
- **WHEN** an output has transform 90 degrees and scale 1.5
- **THEN** the presented buffer matches the scaling-geometry fixture for that output

### Requirement: Performance measurement
The project SHALL measure, for a 640 × 360 hybrid scene on a 3440 × 1440 physical output at 30 FPS on the Intel Arc Pro B50, p95 renderer work per scheduled new frame against the unverified target of below 33.3 ms, and missed due presentations against the unverified target of at most 1%, over 60 seconds steady state. Verified by G6. Source: handover §7.

#### Scenario: Measurement report
- **WHEN** the G6 run completes
- **THEN** the report records delivered versus due frames, missed deadlines, render latency, GPU, CPU, RSS and power, with the static baseline and second-output repeat

#### Scenario: Memory settles
- **WHEN** a 30-minute repeated-change run completes
- **THEN** memory remains bounded and settles
