# Spec Delta

## Purpose

Defines which image files each layer type accepts, how they are decoded without modifying the source, and the SDR sRGB colour rules, so hostile or unsupported files are rejected with actionable diagnostics.

## ADDED Requirements

### Requirement: Format detection by signature
Asset validation SHALL identify formats by file signature, not by extension, and SHALL reject a file whose signature does not match the declared layer type. Verified by G2. Source: handover §3.1.

#### Scenario: JPEG renamed to PNG
- **WHEN** an `image` layer references `art.png` whose bytes are JPEG
- **THEN** validation decides by signature and treats the file as JPEG

#### Scenario: Static PNG declared as apng
- **WHEN** an `apng` layer references a PNG without animation metadata
- **THEN** validation fails with `UnsupportedFormat`

### Requirement: Indexed layer assets
An `indexed` layer SHALL be a non-animated colour-type-3 PNG with 1, 2, 4 or 8 bits per index, PLTE order SHALL be preserved including duplicate colours, indices SHALL be unpacked to 8 bits internally, and the source SHALL NOT be repalettised. Verified by G2 and G3. Source: handover §3.1.

#### Scenario: Truecolour PNG as indexed
- **WHEN** an `indexed` layer references a colour-type-6 PNG
- **THEN** validation fails with `UnsupportedFormat`

#### Scenario: Duplicate palette colours
- **WHEN** the palette contains the same RGB value at indices 3 and 40
- **THEN** both entries remain distinct in the decoded palette

#### Scenario: 2-bit indices
- **WHEN** an indexed PNG uses 2 bits per index
- **THEN** the decoded index buffer holds one 8-bit value per pixel equal to the original index

### Requirement: Indexed transparency rules
The decoder SHALL read `tRNS`, treat omitted alpha entries as fully opaque, and SHALL reject a cycle that contains any non-opaque entry, while non-cycling entries MAY be transparent. Verified by G2. Source: handover §3.1.

#### Scenario: Transparent entry inside a cycle
- **WHEN** palette entry 34 has alpha 0 and a cycle covers 32–39
- **THEN** validation fails with a field diagnostic on that cycle

#### Scenario: Short tRNS
- **WHEN** `tRNS` lists 4 alpha values for a 16-entry palette
- **THEN** entries 4–15 are fully opaque

### Requirement: Image layer assets
An `image` layer SHALL be a non-animated PNG (greyscale or indexed at 1/2/4/8 bits where PNG allows, other colour types at 8 bits per sample) or an 8-bit greyscale or RGB JPEG, expanded to RGBA without modifying the source, and 16-bit samples, CMYK JPEG and other formats SHALL be rejected with an actionable diagnostic. Verified by G2. Source: handover §3.1.

#### Scenario: 16-bit PNG
- **WHEN** an `image` layer references a 16-bit-per-sample PNG
- **THEN** validation fails with `UnsupportedFormat` and a diagnostic naming the sample depth

#### Scenario: CMYK JPEG
- **WHEN** an `image` layer references a CMYK JPEG
- **THEN** validation fails with `UnsupportedFormat`

#### Scenario: Packed indexed PNG without cycles
- **WHEN** an `image` layer references a 1-bit indexed PNG
- **THEN** validation succeeds and the layer is expanded to RGBA

### Requirement: JPEG orientation
JPEG validation SHALL apply valid EXIF orientation 1–8 before deriving dimensions, SHALL treat missing orientation as 1, and SHALL reject malformed explicit orientation. Verified by G2. Source: handover §3.1.

#### Scenario: Orientation 6
- **WHEN** a 400 × 300 JPEG has EXIF orientation 6
- **THEN** its decoded dimensions are 300 × 400

#### Scenario: Orientation 9
- **WHEN** a JPEG has EXIF orientation value 9
- **THEN** validation fails

### Requirement: APNG layer assets
An `apng` layer SHALL be a standard APNG with the same sample types as image layers, at most 300 frames per layer, no single frame delay over 60 seconds and one complete playthrough of at most 30 minutes, with frame rectangles validated against the APNG canvas before commit. Verified by G2 and G4. Source: handover §3.1.

#### Scenario: 301 frames
- **WHEN** an APNG has 301 frames
- **THEN** validation fails with `ResourceLimit`

#### Scenario: Frame rectangle outside canvas
- **WHEN** a frame's x offset plus width exceeds the APNG canvas width
- **THEN** validation fails

#### Scenario: Playthrough too long
- **WHEN** the normalised frame delays sum to more than 30 minutes
- **THEN** validation fails with `ResourceLimit`

### Requirement: Decoded dimension bounds
Every decoded asset SHALL be at most 8192 pixels in each dimension and 33,554,432 pixels in total, checked from headers before allocation, with no unbounded decompression. Verified by G2. Source: handover §3.1, §5.

#### Scenario: Header claims a huge image
- **WHEN** a PNG header declares 100,000 × 10 pixels
- **THEN** validation fails with `ResourceLimit` without allocating a pixel buffer for it

### Requirement: SDR sRGB colour signalling
All v1 assets SHALL be treated as SDR sRGB: untagged and recognised sRGB material SHALL be accepted, PNG `gAMA` or `cHRM` SHALL be accepted only when absent or matching the canonical sRGB fallback values, and `iCCP`, `cICP`, conflicting metadata and non-sRGB or ICC-tagged JPEGs SHALL be rejected with conversion guidance. Verified by G2 and G4. Source: handover §3.1.

#### Scenario: PNG with iCCP
- **WHEN** a PNG contains an `iCCP` chunk
- **THEN** validation fails with a diagnostic advising conversion in an authoring tool

#### Scenario: Matching gAMA
- **WHEN** a PNG has `gAMA` equal to the canonical sRGB fallback value and no other colour chunk
- **THEN** validation succeeds

#### Scenario: JPEG with ICC profile
- **WHEN** a JPEG embeds an ICC profile
- **THEN** validation fails with conversion guidance

### Requirement: Sources are never modified
Validation and decoding SHALL never alter the original source files. Verified by G2. Source: handover §3.1, §3.4.

#### Scenario: Validation run
- **WHEN** a scene folder is validated, successfully or not
- **THEN** every file in the folder has the same bytes and modification time as before
