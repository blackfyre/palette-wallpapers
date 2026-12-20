# Spec Delta

## Purpose

Defines the versioned v1 D-Bus contract shared by the service, applet and library: value types, methods, signals, result envelope, error taxonomy, optimistic revisions and compatibility rules.

## ADDED Requirements

### Requirement: Session bus only, no network listener
The contract SHALL be exposed only on the D-Bus user session bus under an owner-controlled reverse-domain application ID with interface suffix 1, and SHALL NOT be exposed through any TCP or HTTP listener. Verified by G7 and G8. Source: handover §4.4.

#### Scenario: Port scan
- **WHEN** the service runs
- **THEN** it holds no listening network socket

### Requirement: Closed typed value sets
Value-set strings SHALL be closed enums with unknown values rejected, DTOs SHALL be ordered structs, lists typed arrays, Optional a typed array of zero or one element, and the contract SHALL use no arbitrary variants or untyped maps. Verified by G7. Source: handover §4.4.

#### Scenario: Unknown scaling value
- **WHEN** a client sends scaling `stretch`
- **THEN** the call fails with `InvalidArgument` and nothing changes

#### Scenario: Optional with two elements
- **WHEN** an Optional field arrives as an array of two elements
- **THEN** the call fails with `InvalidArgument`

### Requirement: Value type definitions
The contract SHALL define Id, Target, Revision, Source, Playback, Profile, Overrides, Field, ProfilePatch, PresentationState, Capabilities, Output, Status, Wallpaper, Frame, Job and Error with exactly the fields and permitted values in handover §4.4. Verified by G7. Source: handover §4.4.

#### Scenario: Playback bounds
- **WHEN** a Playback value has `speed_milli` 4250 or `fps` 24
- **THEN** it is rejected

#### Scenario: Target without output ID
- **WHEN** a Target has kind `display` and no `output_id`
- **THEN** it is rejected

#### Scenario: Source with stray ID
- **WHEN** a Source has kind `native` and a `wallpaper_id`
- **THEN** it is rejected

### Requirement: Frame payload invariants
A Frame SHALL be tightly packed row-major sRGB RGBA8 with each dimension at least 1, dimensions within the requested 640 × 360 fit box, exactly width × height × 4 bytes and at most 921,600 bytes, with poster sequence zero and preview sequences starting at one and increasing. Verified by G7. Source: handover §4.4.

#### Scenario: Short payload
- **WHEN** a Frame claims 640 × 360 but carries 921,599 bytes
- **THEN** the response invariant check fails

### Requirement: Result envelope
Every method SHALL return a typed Result mapped to an envelope with exactly one success or error, and connection failure SHALL surface as a namespaced D-Bus transport error. Verified by G7. Source: handover §4.4.

#### Scenario: Envelope with both parts
- **WHEN** a client receives an envelope with both success and error present
- **THEN** the client treats it as a contract violation

### Requirement: Error taxonomy
Errors SHALL use the codes InvalidManifest, UnsupportedFormat, ResourceLimit, InvalidPath, MissingAsset, NotFound, UnsupportedOutput, Unavailable, Conflict, IoFailure, RendererFailure, Busy, Cancelled, Timeout, InvalidArgument and UnsupportedVersion, with a safe bounded field path, a reference Id, a retryable flag and optional current revision, and no raw internal path, provider payload or hostile text. Verified by G7. Source: handover §4.4, §5.

#### Scenario: I/O failure
- **WHEN** the service fails to read `/home/user/.local/share/...`
- **THEN** the error carries `IoFailure` and a reference ID, and the path does not appear in the error

### Requirement: Optimistic revision on durable mutations
Methods that alter durable state SHALL take an expected Revision, a mismatch SHALL return Conflict with the current revision and no mutation, and success SHALL return the updated Revision. Verified by G7. Source: handover §4.4.

#### Scenario: Stale revision
- **WHEN** a client calls SetScaling with an expected revision older than the current one
- **THEN** the call returns `Conflict` with the current revision and nothing changes

### Requirement: Revision semantics
Revision SHALL be (epoch, number) with a new epoch on every service process start, the number incremented on any committed library or profile change or materially changed output or capability state, and never incremented for animation frames or job-progress ticks. Verified by G7. Source: handover §4.4.

#### Scenario: Service restart
- **WHEN** the service restarts
- **THEN** GetStatus returns a revision with a new epoch

#### Scenario: Import progress
- **WHEN** an import job reports progress
- **THEN** the revision does not change

### Requirement: Method and signal set
Contract v1 SHALL define GetStatus, ListWallpapers, GetPoster, BeginPreview, GetPreviewFrame, EndPreview, StartImport, GetImportJob, CancelImport, Apply, SetPlayback, SetScaling, ClearOverride, RestoreNative, Remove and RetryTarget, and the signals StateChanged and ImportJobChanged, with the arguments and results in handover §4.4. Verified by G7. Source: handover §4.4.

#### Scenario: Signature snapshot
- **WHEN** the contract test suite runs
- **THEN** every method and signal signature matches the committed snapshot

### Requirement: Argument bounds in the contract
The contract SHALL reject ListWallpapers limits outside 1–100, GetPoster boxes outside 1–640 by 1–360, import paths over 4096 UTF-8 bytes, empty ProfilePatch and SetPlayback calls with no field, and empty or duplicate ClearOverride field lists, with `InvalidArgument`. Verified by G7. Source: handover §4.4.

#### Scenario: Limit 101
- **WHEN** ListWallpapers is called with limit 101
- **THEN** it fails with `InvalidArgument`

#### Scenario: Duplicate fields
- **WHEN** ClearOverride lists `fps` twice
- **THEN** it fails with `InvalidArgument`

### Requirement: Version compatibility
Status SHALL carry api_major and api_minor, clients SHALL reject a major mismatch before invoking mutations, compatible additions SHALL increment the minor version without changing existing method signatures or struct shapes, and new capabilities MAY be exposed through added methods. Verified by G7. Source: handover §4.4.

#### Scenario: Major mismatch
- **WHEN** a client built for major 1 connects to a service reporting major 2
- **THEN** the client invokes no mutation and shows the service as unavailable

### Requirement: Signals are hints
StateChanged SHALL be emitted only on a meaningful snapshot change and ImportJobChanged on meaningful job progress, and clients SHALL NOT assume exactly-once delivery and SHALL re-fetch state on reconnect, invalidating a stale epoch. Verified by G7. Source: handover §4.4.

#### Scenario: Missed signal
- **WHEN** a client misses a StateChanged signal and later reconnects
- **THEN** it fetches GetStatus and discards cached data from the old epoch
