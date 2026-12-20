# Design

## Context

Handover §3.2 and §3.3 define palette and compositing maths exactly. FR-03 defines clock transitions and scaling geometry. These are pure functions of (validated scene, effective time, output geometry), so they can be tested deterministically on the CPU.

## Goals / Non-Goals

**Goals:**
- Bit-reproducible CPU output for golden fixtures on any CI machine.
- A single definition of time, palette, APNG and compositing semantics that the GPU path is tested against.

**Non-Goals:**
- GPU rendering, scheduling and Wayland presentation (`add-gpu-renderer`).
- Persisting playback state or driving real outputs (`add-background-service`).

## Decisions

- **Integer milliseconds plus fractional accumulator for time.** Effective time is held as a monotonic value in a wide integer unit (for example nanoseconds as `u128` or `u64` with wrap-safe modular use). The palette step index uses `k mod n` before indexing, so long runtimes cannot overflow (handover §3.2).
- **APNG delays as exact rationals.** Accumulate frame durations as rationals or in a common fine unit, never by rounding each frame to whole milliseconds (handover §3.1).
- **Linear-light working space in `f32` with explicit sRGB transfer functions.** Quantise to 8-bit sRGB only once at output. Golden comparisons use an exact match for step interpolation and nearest sampling, and a tolerance of ±1 code value per channel for smooth interpolation and linear sampling. The tolerance is a test parameter recorded with each fixture.
- **Checkpoints for APNG reconstruction.** Keep composited checkpoints at bounded intervals within the memory budget, so seeking (for example after a pause or a static return) reconstructs from the nearest valid checkpoint or loop start within bounded decode work.
- **Scaling geometry as a separate pure function** returning destination rectangle, sampling mode and margin rectangles in physical pixels, applying output transform and scale once.
- **Starter artwork.** Create original art for the three packages (palette-only water/light, APNG-only transparent moving object, hybrid multi-layer) under a licence compatible with redistribution. The illustrative mockup art in the handover is not a functional package and is not reused as one.

## Risks / Trade-offs

- [Floating-point differences across CPUs] → Exact goldens only where maths is integer or nearest; tolerances elsewhere.
- [APNG reconstruction exceeds budget on adversarial files] → Hold the last valid frame and report degradation, never emit corrupt content (handover §3.1).
- [Starter artwork quality] → Functional correctness is the gate, not artistic quality.

## Open Questions

- Licence for the starter artwork: the project code licence is MIT. The artwork licence must be redistributable and recorded per package; the exact artwork licence is chosen when the art is made and does not change the specs.
