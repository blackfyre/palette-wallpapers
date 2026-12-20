# Tasks

## 1. Scene time (G3)

- [ ] 1.1 Implement the per-output effective-time clock with play, pause, static, speed and freeze transitions from handover FR-03, and verify unit tests for each scenario in `specs/scene-timeline/spec.md`
- [ ] 1.2 Validate speed values (0.25× steps, 0.25–4×), and verify a test rejects 1.1× and accepts 4×

## 2. Palette evaluation (G3)

- [ ] 2.1 Implement cycle evaluation from the immutable palette with Euclidean modulo and k mod n, and verify the [red, green, blue] forward, reverse and wrap fixtures
- [ ] 2.2 Implement step and smooth interpolation in linear light, and verify the black-to-white half-step fixture and alpha invariance
- [ ] 2.3 Verify independent step durations, non-cycling indices, duplicate colours and t = 10^12 ms with tests

## 3. APNG timing and composition (G4)

- [ ] 3.1 Implement delay normalisation and exact accumulation, and verify the 300 × 1/30 s fixture and zero-delay fixtures
- [ ] 3.2 Implement frame composition with SOURCE/OVER, NONE/BACKGROUND/PREVIOUS, first-frame PREVIOUS and default-image exclusion, and verify golden fixtures for each
- [ ] 3.3 Implement finite and infinite loops with reset per loop and last-frame hold, and verify golden fixtures
- [ ] 3.4 Implement bounded checkpoints and reconstruction with degradation on budget exhaustion, and verify the skip-five-frames equivalence test and a budget-exceeded test

## 4. Compositing, poster and geometry (G4, G5)

- [ ] 4.1 Implement premultiplied linear-light compositing with opacity, clipping and single sRGB quantisation, and verify the opacity and off-canvas golden fixtures
- [ ] 4.2 Implement indexed nearest lookup and colour-only linear sampling, and verify a fixture that would differ if indices were interpolated
- [ ] 4.3 Implement the poster (t=0, original palette, first frame), and verify poster equals render at t=0
- [ ] 4.4 Implement scaling geometry for fit, fill, centre and integer fit with tie-up rounding, odd-pixel placement, transforms and fractional scale, and verify table tests including the 3440 × 1440 cases
- [ ] 4.5 Expose the CPU reference renderer with a 640 × 360 preview fit box, and verify output dimensions for wide and tall scenes

## 5. Starter packages (G11)

- [ ] 5.1 Create the palette-only, APNG-only and hybrid packages with licence and provenance files, and verify the validator command accepts each
- [ ] 5.2 Generate and commit expected t=0 posters and timing checkpoints (cycle wrap, finite APNG end, transparency), and verify the CI golden test passes and fails on a deliberate change
