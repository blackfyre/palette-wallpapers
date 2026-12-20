# Tasks

## 1. Service skeleton

- [ ] 1.1 Add the service workspace member with a single-writer core task on the libcosmic-compatible async runtime, and verify `cargo tree` shows one async runtime
- [ ] 1.2 Add the configuration module resolving XDG paths once with 0700 directories (ADR 0005), and verify a test for paths and permissions
- [ ] 1.3 Refuse to start with effective UID 0, and verify a test

## 2. Profiles and outputs (G5, G7)

- [ ] 2.1 Implement the default profile, field-level overrides and resolution, and verify tests for every row of the handover §2.4 action table
- [ ] 2.2 Implement Apply, SetPlayback, SetScaling, ClearOverride and RestoreNative with revision checks, and verify tests for each scenario in `specs/wallpaper-profiles/spec.md`
- [ ] 2.3 Implement prepare-before-commit and present-after-commit with degraded reporting, and verify tests with an injected renderer failure
- [ ] 2.4 Implement recents rules, and verify tests for the fourth wallpaper, reassignment and removal
- [ ] 2.5 Implement output identity matching, ambiguity handling, 64 retained profiles and capacity exhaustion, and verify table tests including two identical serial-less monitors
- [ ] 2.6 Implement unavailable-source fallback and RetryTarget without tight retries, and verify tests with missing asset files

## 3. Persistence (G7)

- [ ] 3.1 Implement the versioned state file with strict parsing, previous snapshot and atomic commit, and verify disk-full and sync-failure tests with a fault-injecting filesystem layer
- [ ] 3.2 Implement read-only native mode for newer or invalid state and the migration framework, and verify tests with newer and corrupt state files
- [ ] 3.3 Implement the poster cache with 128 MiB LRU, and verify eviction and regeneration tests

## 4. Library (G2, G7)

- [ ] 4.1 Implement the import pipeline (durable in-flight marker, race-safe copy, validation on staged bytes, commit sequence) with one job, 120-second deadline and Busy, and verify tests including the swapped-source case
- [ ] 4.2 Implement CancelImport, request-ID idempotency, fingerprint receipts (7 days, 256 records) and interrupted-job handling, and verify tests for each scenario
- [ ] 4.3 Implement library limits (2 GiB, 1000 entries, free-space preflight), and verify a full-library test
- [ ] 4.4 Implement Remove with reconciliation and the deletion retry list, and verify tests for default and display references
- [ ] 4.5 Implement ListWallpapers sorting and stale-revision rejection, and verify tie-break and Conflict tests
- [ ] 4.6 Implement availability checks and GetPoster, and verify corrupt-asset and box-fit tests
- [ ] 4.7 Implement restart tests at each transaction boundary (staging, data rename, state rename, removal commit, disk-full, interrupted sync, renderer failure), and verify the invariants in `specs/service-persistence/spec.md`

## 5. Preview (G6, G7)

- [ ] 5.1 Implement preview sessions with per-peer and service-wide limits, 15 FPS, latest-frame-only and 30-second expiry, and verify tests including peer isolation and peer disappearance

## 6. IPC and sessions (G7)

- [ ] 6.1 Bind every contract method and signal on the session bus, and verify an integration test suite against a private bus
- [ ] 6.2 Implement session scoping, single renderer owner and the cooperative writer lock with read-only Busy, and verify a two-session test on a private bus
- [ ] 6.3 Document the same-UID threat limitation in `docs/security.md`, and verify the document names the lock as cooperative

## 7. Diagnostics (G8)

- [ ] 7.1 Implement structured, rotated local logging with type-level redaction, and verify a test that paths, serials and manifest text never reach the log
- [ ] 7.2 Implement the diagnostic status and previewable export, and verify a redaction test on the export

## 8. Session integration (requires G1 pass)

- [ ] 8.1 Integrate the service into the background owner selected in `docs/g1/decision.md`, and verify on real COSMIC that playback continues across popup close, panel restart and no open window
- [ ] 8.2 Verify on real hardware the G5 items for inheritance, native settings edits while managed, hotplug and ambiguous identity, and record results
