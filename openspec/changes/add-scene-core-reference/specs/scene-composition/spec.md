# Spec Delta

## Purpose

Defines how a validated scene becomes pixels: APNG frame composition, layer compositing in linear light, the t=0 poster and output scaling geometry, with a deterministic CPU reference renderer that the GPU backend must match.

## ADDED Requirements

### Requirement: APNG frame composition
Each playthrough SHALL start from a transparent canvas, APNG_SOURCE SHALL replace its rectangle and APNG_OVER SHALL composite it, disposal SHALL apply after presentation and before the next frame including restoration of saved contents for PREVIOUS, PREVIOUS on the first frame SHALL act as BACKGROUND, and the default image outside the animation SHALL NOT be a frame. Verified by G4. Source: handover §3.1.

#### Scenario: Partial rectangle with OVER
- **WHEN** frame 2 covers a 10 × 10 rectangle with APNG_OVER on top of frame 1
- **THEN** pixels outside the rectangle equal frame 1 and pixels inside are frame 2 composited over frame 1

#### Scenario: PREVIOUS disposal
- **WHEN** frame 3 uses DISPOSE_OP_PREVIOUS
- **THEN** after frame 3 is presented, its rectangle is restored to the content before frame 3

#### Scenario: Default image excluded
- **WHEN** the APNG's default image is not part of the animation
- **THEN** it is never shown as an animation frame

#### Scenario: Reset per loop
- **WHEN** a playthrough restarts
- **THEN** composition starts again from a transparent canvas

### Requirement: Skipped presentation keeps composition state
Skipping presentation of overdue frames SHALL NOT skip required blend or disposal transitions, and reconstruction SHALL start from a valid checkpoint or loop start within bounded decode work, holding the last valid frame and reporting degradation if no valid frame can be reconstructed in budget. Verified by G4. Source: handover §3.1, §4.3.

#### Scenario: Jump over five frames
- **WHEN** presentation jumps from frame 1 to frame 6
- **THEN** the result equals sequential composition of frames 1 to 6

#### Scenario: Reconstruction budget exceeded
- **WHEN** reconstruction cannot finish within the decode budget
- **THEN** the last valid frame stays visible and a degraded state is reported

### Requirement: Layer compositing
Every scene SHALL start with its opaque canvas background and compose layers back-to-front with source-over alpha in premultiplied linear light using each layer's opacity, clipping out-of-canvas portions, with alpha linear and output quantised once to 8-bit sRGB. Verified by G4. Source: handover §3.3.

#### Scenario: Opacity 0.85 layer
- **WHEN** an opaque white layer with opacity 0.85 covers an sRGB black background
- **THEN** the output channel equals sRGB-encode(0.85) within the fixture tolerance

#### Scenario: Layer partly off canvas
- **WHEN** a layer at x = −50 extends 50 pixels left of the canvas
- **THEN** only the in-canvas part is drawn and other layers are unaffected

### Requirement: Indexed lookup and sampling
Indexed textures SHALL use nearest index lookup without interpolating indices, and linear scene sampling SHALL interpolate rendered colours only. Verified by G4. Source: handover §3.3.

#### Scenario: Linear sampling on indexed art
- **WHEN** a scene with `sampling: linear` is scaled up
- **THEN** interpolation happens between rendered colours and no intermediate palette index is ever looked up

### Requirement: Independent clocks for APNG and palette
APNG frames and palette cycles SHALL be evaluated against the same effective scene time with their own durations, a change to one SHALL NOT manufacture extra APNG frames, and at a finite APNG end the palette SHALL continue cycling. Verified by G4. Source: handover §3.3.

#### Scenario: Hybrid scene
- **WHEN** a hybrid scene's palette changes every 125 ms and its APNG frame lasts 1 s
- **THEN** the APNG frame index changes only at its own frame boundaries

### Requirement: Poster
The poster SHALL evaluate the scene at t=0 with the original palette and first animation frame, static previews SHALL match the poster with normal output scaling, and no poster asset SHALL be required. Verified by G4 and G11. Source: handover §3.3.

#### Scenario: Poster of a hybrid scene
- **WHEN** the poster is rendered
- **THEN** it equals the CPU reference render at t=0

### Requirement: Output scaling geometry
The composed scene SHALL be scaled as a whole in physical output pixels, applying output transform and scale once: fit is the largest uniform scale showing all content, fill the smallest covering with centre crop, centre 1:1 with centred crop or margins, and integer fit the largest whole-number fitting scale or centred 1:1 crop when larger. Verified by G5. Source: handover FR-03.

#### Scenario: Fill on an ultrawide output
- **WHEN** a 640 × 360 scene fills a 3440 × 1440 output
- **THEN** the scale is 3440/640, the destination is 3440 × 1935 and it is cropped vertically around the centre

#### Scenario: Integer fit
- **WHEN** a 640 × 360 scene uses integer fit on a 3440 × 1440 output
- **THEN** the scale is 4, the destination is 2560 × 1440, and nearest-neighbour sampling is used

#### Scenario: Integer fit larger than output
- **WHEN** a scene is larger than the output at scale 1 under integer fit
- **THEN** a centred 1:1 crop is shown

### Requirement: Scaling rounding and margins
Destination extents SHALL round to the nearest integer with ties upward, centring SHALL put the extra odd pixel on the right or bottom, uncovered margins SHALL use `canvas.background`, integer fit SHALL always use nearest-neighbour and other modes scene sampling, and rotation and fractional scaling SHALL not accumulate rounding. Verified by G5. Source: handover FR-03.

#### Scenario: Odd margin
- **WHEN** fit leaves 3 uncovered columns
- **THEN** 1 column is on the left and 2 are on the right, filled with `canvas.background`

#### Scenario: Fractional scale
- **WHEN** the output has scale 1.25 and is rotated 90 degrees
- **THEN** the destination rectangle is computed once in physical pixels and matches the geometry fixture exactly

### Requirement: CPU reference renderer
The scene core SHALL provide a deterministic CPU reference renderer for posters, previews bounded to a 640 × 360 fit box, and golden fixtures, using the same composition rules as the GPU backend. Verified by G4. Source: handover §4.1, §4.4.

#### Scenario: Preview box
- **WHEN** a 3440 × 1440 scene is rendered for preview
- **THEN** the output fits within 640 × 360 without distortion
