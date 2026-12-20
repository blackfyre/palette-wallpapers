# Proposal

## Why

Handover §4.1 requires one scene core that defines validation, timeline and composition semantics for both a deterministic CPU reference path and the GPU backend. The CPU reference gives exact fixtures for G3 and G4 before any GPU or desktop work, and it serves the library preview and posters (handover §4.1, §4.4). It is step 2 of the build order and is independent of G1.

## What Changes

- Effective scene time: a per-output clock with play, pause, static, speed and suspend semantics (handover FR-03).
- Colour cycle evaluation from the immutable source palette, with step and smooth interpolation (handover §3.2).
- APNG frame timing and composition: delay normalisation, blend, disposal, loops and bounded reconstruction (handover §3.1).
- Layer compositing in premultiplied linear light, poster at t=0 and output scaling geometry for fit, fill, centre and integer fit (handover §3.3, FR-03).
- A CPU reference renderer, bounded to the preview box for preview use (handover §4.4).
- Three original or redistributable starter scene packages with licence and provenance, expected posters and timing checkpoints, run in CI (handover §3.4, G11).

## Capabilities

### New Capabilities

- `scene-timeline`: effective scene time, palette cycle evaluation and APNG frame timing.
- `scene-composition`: layer compositing, APNG frame composition, poster and output scaling geometry, with a CPU reference renderer.
- `starter-scenes`: the shipped starter packages and their golden expectations.

### Modified Capabilities

None.

## Impact

- Extends the scene core crate from `add-scene-manifest-validation`. Still no Wayland, GUI or D-Bus dependency.
- `add-gpu-renderer` must match this reference within stated tolerances. `add-background-service` uses it for posters and previews.
- Gates: G3, G4, G11 (packages and goldens in CI; target-hardware rendering is completed in `add-gpu-renderer`), and the geometry part of G5.
- A working first increment may contain palette-only scenes, but it does not satisfy the full v1 acceptance gates (handover §1).
