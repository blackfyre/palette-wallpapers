# Spec Delta

## Purpose

Defines the v1 scene manifest contract: how a scene folder's `scene.json` is parsed, structurally and semantically validated, bounded, and generated for a standalone image import.

## ADDED Requirements

### Requirement: Strict manifest parsing
The parser SHALL accept only UTF-8 JSON of at most 64 KiB with nesting of at most 16 levels, and SHALL reject duplicate object keys before schema validation. Verified by G2. Source: handover §3.1, Appendix A.

#### Scenario: Duplicate key
- **WHEN** `scene.json` contains `"title"` twice in one object
- **THEN** validation fails with `InvalidManifest` before schema validation runs

#### Scenario: Oversized manifest
- **WHEN** `scene.json` is 65,537 bytes
- **THEN** validation fails with `ResourceLimit`

#### Scenario: Deep nesting
- **WHEN** the JSON nesting depth is 17
- **THEN** validation fails with `ResourceLimit`

### Requirement: Manifest shape conforms to schema v1
The manifest SHALL conform to the Draft 2020-12 schema in handover Appendix A, unknown fields SHALL be rejected, and `version` SHALL be exactly 1. Verified by G2. Source: handover §3.1, Appendix A.

#### Scenario: Normative example accepted
- **WHEN** the handover §3 normative example is validated with its referenced assets present and valid
- **THEN** validation succeeds

#### Scenario: Unknown field
- **WHEN** a layer contains a field not defined by the schema
- **THEN** validation fails with `InvalidManifest`

#### Scenario: Unsupported version
- **WHEN** `version` is 2
- **THEN** validation fails with `UnsupportedVersion`

### Requirement: Text field bounds
`title` SHALL be required with 1–120 Unicode code points, `author` optional with 1–120, `license` optional with 1–160 and `source` optional with 1–512, and `source` SHALL never be fetched, interpreted as code or opened automatically. Verified by G2. Source: handover §3.1, §5.

#### Scenario: Multi-byte title at the limit
- **WHEN** the title has 120 code points of multi-byte characters
- **THEN** validation succeeds

#### Scenario: Title too long
- **WHEN** the title has 121 code points
- **THEN** validation fails with a field diagnostic on `title`

#### Scenario: Source is a URL
- **WHEN** `source` contains a URL
- **THEN** the system stores it only as attribution text and makes no network request

### Requirement: Canvas rules
`canvas.width` and `canvas.height` SHALL be integers 1–8192 with a product of at most 33,554,432 pixels, `canvas.background` SHALL be an opaque `#RRGGBB` sRGB colour, and `canvas.sampling` SHALL be `nearest` or `linear` and required. Verified by G2. Source: handover §3.1.

#### Scenario: Pixel product exceeded
- **WHEN** the canvas is 8192 × 8192
- **THEN** validation fails with `ResourceLimit` because the product exceeds 33,554,432

#### Scenario: Alpha in background
- **WHEN** `canvas.background` is `#11162980`
- **THEN** validation fails with a field diagnostic on `canvas.background`

### Requirement: Layer list rules
`layers` SHALL hold 1–16 records ordered back-to-front, each `id` SHALL be a unique ASCII identifier of 1–64 letters, digits, underscores or hyphens, `type` SHALL be `image`, `indexed` or `apng`, `x` and `y` SHALL be integers −8192 to 8192, and `opacity` SHALL be a finite number 0–1 inclusive. Verified by G2. Source: handover §3.1.

#### Scenario: Duplicate layer ID
- **WHEN** two layers have the id `harbour`
- **THEN** validation fails with a field diagnostic on the second layer's `id`

#### Scenario: Seventeen layers
- **WHEN** `layers` has 17 records
- **THEN** validation fails

#### Scenario: Position out of range
- **WHEN** a layer has `x` = 8193
- **THEN** validation fails with a field diagnostic on that layer's `x`

### Requirement: Layer file path containment
`layer.file` SHALL be a relative UTF-8 POSIX path of 1–200 code points with no empty, `.` or `..` components, backslashes, NUL or control characters, absolute paths or symlinks, and SHALL resolve to a regular file inside the scene folder. Verified by G2. Source: handover §3.1, §5.

#### Scenario: Parent traversal
- **WHEN** `file` is `../secret.png`
- **THEN** validation fails with `InvalidPath`

#### Scenario: Symlinked asset
- **WHEN** `file` names a symlink, even one pointing inside the folder
- **THEN** validation fails with `InvalidPath`

#### Scenario: Special file
- **WHEN** `file` names a FIFO or device node
- **THEN** validation fails with `InvalidPath` and the file is not opened for reading

#### Scenario: Missing file
- **WHEN** `file` names an entry that does not exist
- **THEN** validation fails with `MissingAsset`

### Requirement: Referenced files only
Validation SHALL accept only referenced unique regular files, SHALL NOT traverse or copy unreferenced directory entries, and SHALL allow repeated references to one validated asset. Verified by G2. Source: handover §3.1.

#### Scenario: Unreferenced file in folder
- **WHEN** the scene folder contains an extra `notes.txt`
- **THEN** validation ignores it and the accepted file set does not include it

#### Scenario: Two layers share one file
- **WHEN** two layers reference the same `foreground.png`
- **THEN** validation succeeds and counts that file once towards the unique-file limit

### Requirement: Colour cycle declaration rules
`cycles` SHALL be a required nonempty array of at most 32 entries for `indexed` layers and SHALL be absent for other types; each cycle SHALL have `first` < `last` < palette length, `step_ms` 16–60,000, `direction` `forward` or `reverse`, `interpolation` `step` or `smooth`, and cycles in one layer SHALL NOT overlap. Verified by G2. Source: handover §3.1.

#### Scenario: Cycles on an image layer
- **WHEN** an `image` layer has a `cycles` field
- **THEN** validation fails

#### Scenario: Range beyond palette
- **WHEN** the PNG palette has 32 entries and a cycle has `last` = 32
- **THEN** validation fails with a field diagnostic on that cycle's `last`

#### Scenario: Overlapping ranges
- **WHEN** one layer has cycles 32–39 and 36–44
- **THEN** validation fails

#### Scenario: Inverted range
- **WHEN** a cycle has `first` = 40 and `last` = 40
- **THEN** validation fails because `first` must be less than `last`

### Requirement: Package ceilings
A package SHALL have at most 16 layers, at most 16 unique referenced files and at most 256 MiB encoded total, and the checks SHALL use checked arithmetic before allocation. Verified by G2. Source: handover §3.1.

#### Scenario: Encoded total exceeded
- **WHEN** the referenced files total 256 MiB plus one byte
- **THEN** validation fails with `ResourceLimit`

### Requirement: No silent normalisation
Validation SHALL NOT silently normalise manifest content, except for the stated codec timing and orientation rules. Verified by G2. Source: handover §3.1.

#### Scenario: Background in lower case
- **WHEN** `canvas.background` is `#11a6f9`
- **THEN** validation accepts it as given and the validated model reports the colour exactly

### Requirement: Standalone image manifest generation
For a single PNG, JPEG or APNG import, the system SHALL generate a one-layer manifest with canvas equal to the decoded oriented dimensions, background `#000000`, x and y 0, opacity 1, and title from the basename with explicit truncation and an empty-name fallback. Verified by G2. Source: handover §3.4.

#### Scenario: Plain JPEG
- **WHEN** a 1920 × 1080 JPEG with EXIF orientation 6 is imported
- **THEN** the generated canvas is 1080 × 1920, the layer type is `image` and sampling is `linear`

#### Scenario: Indexed PNG without manifest
- **WHEN** a colour-type-3 PNG is imported as a single file
- **THEN** the layer type is `image`, sampling is `nearest`, and no cycles are inferred

#### Scenario: Animated PNG
- **WHEN** the file carries actual APNG animation metadata
- **THEN** the layer type is `apng` and sampling is `linear`

#### Scenario: Bounds exceeded
- **WHEN** the decoded image exceeds 8192 pixels in one dimension
- **THEN** generation fails with `ResourceLimit` before any commit
