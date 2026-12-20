# Proposal

## Why

Handover §4.1 makes the background service the single owner of library mutations, persisted assignments, monitor state, renderer lifecycle and IPC. Playback must continue independently of the panel (handover §1). Build order step 4 covers the service, persistence contracts and recovery (handover §7).

## What Changes

- Field-level profile inheritance and the exact action semantics from handover §2.4, including native mode and recents.
- Persistent output identity with matching rules and retained disconnected profiles (handover FR-03, §4.4).
- Session scoping, one renderer owner per session and a cooperative writer lock (handover §4.4).
- Bounded import jobs with staging, all-or-nothing commit and durable receipts. Removal with reference reconciliation. Paginated listing (handover FR-02, §4.4, §4.5).
- Posters and bounded previews as pure service operations (handover §4.4).
- Persistence with an atomic commit contract, migrations, recovery and a poster cache (handover §4.5).
- Local, redacted, rotated diagnostics and a user-initiated export (handover §5).
- Implementation of every v1 method and signal from `add-ipc-contract`.

## Capabilities

### New Capabilities

- `wallpaper-profiles`: default profile and display overrides, field-level resolution, assignment, playback and scaling mutations, native mode, recents and unavailable-source fallback.
- `output-identity`: persistent output IDs, matching rules, retained disconnected profiles and capacity limits.
- `session-ownership`: session scoping, renderer ownership per session, the shared library writer lock and the same-UID threat boundary.
- `wallpaper-library`: import jobs and receipts, removal, listing and pagination, posters and availability.
- `scene-preview`: bounded preview sessions.
- `service-persistence`: XDG layout, durable state, atomic commit, migration, recovery and cache.
- `local-diagnostics`: structured local logging and the redacted diagnostic export.

### Modified Capabilities

None.

## Impact

- New workspace member: service crate, depending on the scene core, renderer and IPC contract.
- The deployment form (inside the existing background owner, per G1) comes from `docs/g1/decision.md`. Domain, persistence and IPC tasks can proceed before G1. Session-integration tasks are blocked on G1.
- Gates: G7 (primary), G5 (inheritance and output behaviour), G6 (bounded preview and memory under repeated assignments), G2 (import staging), G8 (offline and privacy).
- ADRs: 0005 (Accepted: single validated startup configuration module; runtime assignments separate), 0072 (Proposed, adapted: local staged intake, containment and bounds), 0082 (Proposed, offline carve-out: local-only diagnostics), 0083 (Accepted), 0062 (Accepted). Topic guidance "Background Job Patterns" and "Structured Data Imports" (handover §8) inspected and adapted.
