# Tasks

## 1. Renderer crate and offscreen path

- [x] 1.1 Add the renderer workspace member with wgpu and WGSL, and verify it builds with `--locked` and depends on the scene core
- [x] 1.2 Implement capability probing and adapter selection with native-static fallback when wgpu fails, and verify a test that a forced init failure reports `gpu_animation` false without retries
- [x] 1.3 Implement R8Uint index and 256-entry palette textures, static textures and streamed APNG frames, and verify an upload-counter test for palette-only ticks and still scenes

## 2. Compositing parity (G4)

- [x] 2.1 Implement linear-light compositing, scaling pass and single sRGB quantisation, and verify offscreen renders of every golden fixture match the CPU reference within tolerance
- [x] 2.2 Implement output transform and fractional scale handling, and verify the scaling-geometry fixtures offscreen

## 3. Budgets and failure handling (G6)

- [x] 3.1 Implement the allocation ledger with the 256 MiB per-scene, 512 MiB aggregate and separate 512 MiB render-target budgets as configuration constants, and verify `ResourceLimit` before assignment change with an oversized fixture
- [x] 3.2 Implement replace-after-preparation and device-loss handling with one bounded recovery, and verify tests using injected device loss
- [x] 3.3 Implement the presentation-state model per output, and verify state-transition tests including post-commit presentation failure

## 4. Scheduling (G6)

- [x] 4.1 Implement due-time scheduling with frame caps, readiness and bounded pending frames, and verify tests for the 400 ms step at 30 FPS and the stalled-compositor case
- [x] 4.2 Implement idle rules (paused, static, disconnected, locked, sleeping, suspended, unmapped) and reduced-motion handling, and verify redraw-counter tests
- [x] 4.3 Verify per-output isolation with a test where one output's failure does not delay another

## 5. Output adapter (requires G1 pass)

- [ ] 5.1 Implement the output adapter for the mechanism selected in `docs/g1/decision.md`, and verify presentation on both test displays
- [ ] 5.2 Verify hotplug, rotation, scale change and reconnect on real hardware without restarting unrelated outputs (G5), and record results

## 6. Measurement (G6)

- [x] 6.1 Add instrumentation for uploads, scheduled and due frames, missed deadlines, render latency and memory ledger, and verify counters appear in diagnostics
- [ ] 6.2 Run the handover §7 performance protocol (still, palette-only and hybrid scenes; 60-second steady state; 30-minute repeated-change run; second output; static baseline and hardware-decoded video comparison), and record results in `docs/g6/` as measurements, not conformance claims
