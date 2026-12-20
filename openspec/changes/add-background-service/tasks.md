# Tasks

## 1. Service skeleton

- [x] 1.1 Add the service workspace member with a single-writer core task on the libcosmic-compatible async runtime, and verify `cargo tree` shows one async runtime
- [x] 1.2 Add the configuration module resolving XDG paths once with 0700 directories (ADR 0005), and verify a test for paths and permissions
- [x] 1.3 Refuse to start with effective UID 0, and verify a test

## 2. Profiles and outputs (G5, G7)

- [x] 2.1 Implement the default profile, field-level overrides and resolution, and verify tests for every row of the handover §2.4 action table
- [x] 2.2 Implement Apply, SetPlayback, SetScaling, ClearOverride and RestoreNative with revision checks, and verify tests for each scenario in `specs/wallpaper-profiles/spec.md`
- [x] 2.3 Implement prepare-before-commit and present-after-commit with degraded reporting, and verify tests with an injected renderer failure
- [x] 2.4 Implement recents rules, and verify tests for the fourth wallpaper, reassignment and removal
- [x] 2.5 Implement output identity matching, ambiguity handling, 64 retained profiles and capacity exhaustion, and verify table tests including two identical serial-less monitors
- [x] 2.6 Implement unavailable-source fallback and RetryTarget without tight retries, and verify tests with missing asset files

## 3. Persistence (G7)

- [x] 3.1 Implement the versioned state file with strict parsing, previous snapshot and atomic commit, and verify disk-full and sync-failure tests with a fault-injecting filesystem layer
- [x] 3.2 Implement read-only native mode for newer or invalid state and the migration framework, and verify tests with newer and corrupt state files
- [x] 3.3 Implement the poster cache with 128 MiB LRU, and verify eviction and regeneration tests

## 4. Library (G2, G7)

- [x] 4.1 Implement the import pipeline (durable in-flight marker, race-safe copy, validation on staged bytes, commit sequence) with one job, 120-second deadline and Busy, and verify tests including the swapped-source case
- [x] 4.2 Implement CancelImport, request-ID idempotency, fingerprint receipts (7 days, 256 records) and interrupted-job handling, and verify tests for each scenario
- [x] 4.3 Implement library limits (2 GiB, 1000 entries, free-space preflight), and verify a full-library test
- [x] 4.4 Implement Remove with reconciliation and the deletion retry list, and verify tests for default and display references
- [x] 4.5 Implement ListWallpapers sorting and stale-revision rejection, and verify tie-break and Conflict tests
- [x] 4.6 Implement availability checks and GetPoster, and verify corrupt-asset and box-fit tests
- [ ] 4.7 Implement restart tests at each transaction boundary (staging, data rename, state rename, removal commit, disk-full, interrupted sync, renderer failure), and verify the invariants in `specs/service-persistence/spec.md`

## 5. Preview (G6, G7)

- [x] 5.1 Implement preview sessions with per-peer and service-wide limits, 15 FPS, latest-frame-only and 30-second expiry, and verify tests including peer isolation and peer disappearance

## 6. IPC and sessions (G7)

- [ ] 6.1 Bind every contract method and signal on the session bus, and verify an integration test suite against a private bus
- [ ] 6.2 Implement session scoping, single renderer owner and the cooperative writer lock with read-only Busy, and verify a two-session test on a private bus
- [x] 6.3 Document the same-UID threat limitation in `docs/security.md`, and verify the document names the lock as cooperative

## 7. Diagnostics (G8)

- [ ] 7.1 Implement structured, rotated local logging with type-level redaction, and verify a test that paths, serials and manifest text never reach the log
- [ ] 7.2 Implement the diagnostic status and previewable export, and verify a redaction test on the export

## 8. Session integration (requires G1 pass)

- [ ] 8.1 Integrate the service into the background owner selected in `docs/g1/decision.md`, and verify on real COSMIC that playback continues across popup close, panel restart and no open window
- [ ] 8.2 Verify on real hardware the G5 items for inheritance, native settings edits while managed, hotplug and ambiguous identity, and record results

## Implementation notes

- **Interim native still adapter (issue #34).** With G1 not passed, "present" means writing the stock cosmic-bg configuration through cosmic-config for both theme modes (dark and light): `same-on-all` and `all` for the default, `output.<connector>` and `backgrounds` for a display. Prior key contents and file modes are recorded durably in `native-snapshot.json`, apart from the state, before the first write, and restored on RestoreNative, in read-only native mode and by `scripts/uninstall.sh` (`--restore-native`, which reads only the snapshot). Symbolic-link keys are never written. A key changed by native settings after the service's last write is left as the user set it. Only one-layer still scenes are applied; Apply with an animated wallpaper returns `Unavailable`, and `gpu_animation` is false. The theme bundle is not synchronised.
- **2.3** The injected failure is a native configuration write failure after commit: the output reports `degraded` with an error and the durable selection stays. There is no GPU renderer yet.
- **2.5** Outputs are discovered from DRM connectors in sysfs every 5 seconds; cosmic-comp names Wayland outputs after the same connectors. A Wayland-based discovery belongs to the G1 renderer owner.
- **3.2** No older schema exists, so the migration framework is the version gate in `state::parse`: newer or older versions run read-only in native mode (the desktop is restored from the separate snapshot) and leave the file untouched.
- **3.3** The poster cache is in memory (128 MiB LRU), so deleting it is a restart; posters regenerate on request.
- **4.6** Availability compares recorded file sizes cheaply; Apply, posters and previews validate the managed bytes again, and a failure marks the entry `invalid` until it is removed and imported again.
- **5.1** Previews use the scene-core reference renderer (`SceneRenderer`), 15 FPS by wall-clock time, latest frame only. Peer disappearance is taken from `NameOwnerChanged`.

## Not done

- **4.7** Restart tests cover a crash during staging (in-flight import becomes a failed receipt, staging cleaned), an orphan library directory, newer state, disk full and sync failure at the state layer, and a native write failure after commit. A crash after the data rename, after the state rename and during removal are not yet covered as restart tests.
- **6.1** The peer-to-peer D-Bus test covers GetStatus, StartImport, GetImportJob, ListWallpapers, GetPoster, the preview methods and Apply. The other methods are tested at the core level, not over a bus, and there is no private-bus (dbus-daemon) suite for the service.
- **6.2** Session scoping (DoNotQueue bus name) and the cooperative writer lock in the runtime directory with read-only `Busy` exist and have unit tests. The two-session test on a private bus does not exist.
- **7.1** Logging writes structured lines to standard error, which the user unit sends to the journal (design allows the journal). Redaction is by a restricted API (event names and codes only, filtered character set), not by type; there are no rotated files.
- **7.2** No diagnostic status or export exists.
- **8.1, 8.2** Need G1.
