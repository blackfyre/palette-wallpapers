# Design

## Context

Handover §2.4, §4.4 and §4.5 define the domain model, the method behaviour and the durability contract. The renderer from `add-gpu-renderer` provides preparation, presentation state and capabilities. The IPC crate from `add-ipc-contract` provides types. G1 decides where the service process lives.

## Goals / Non-Goals

**Goals:**
- One writer that serialises every durable mutation, with crash-safe commits.
- Clear separation of requested profile, effective profile and presentation state.

**Non-Goals:**
- UI behaviour (`add-panel-applet`, `add-library-window`).
- Packaging, unit files and installation (`add-release-packaging`).
- A competing wallpaper daemon (handover §4.1).

## Decisions

- **Actor-style core.** One task owns durable state and processes commands in order. Import validation runs on a bounded worker and enters the core only for commit. This gives "one writer serialises all mutations" and "atomic commit is serialized with profile mutations" (handover §4.4, §4.5).
- **State file format.** One versioned JSON file with `schema_version`, validated on load with the same strictness as manifests (duplicate keys rejected). It is written with temp file, fsync, rename, directory fsync (handover §4.5). A previous validated snapshot is kept beside it.
- **Configuration module.** XDG paths are resolved once at start-up by one configuration module (ADR 0005). Runtime assignments are domain state, not configuration.
- **Import pipeline.** Mark the request durably as in-flight → open the source with `O_NOFOLLOW` and descriptor-relative access → copy referenced regular files into a private staging directory on the managed-data filesystem → close the original handles → validate the staged bytes with the scene core → commit (rename to fresh ID, sync, state write with entry and receipt). Matches handover §4.5 step by step.
- **Receipts keyed by fingerprint.** SHA-256 of kind plus exact submitted UTF-8 path. The external path itself is not stored (handover §4.5).
- **Async runtime.** Use the runtime already compatible with libcosmic and Wayland integration. No second runtime stack without evidence (handover §4.2).
- **Diagnostics.** `tracing` to the journal or rotated local files. Redaction happens at the field level by type (paths, serials and manifest strings are never logged).

## Risks / Trade-offs

- [Crash between steps] → Restart tests at each transaction boundary (handover §4.5).
- [Ambiguous revision scope] → The handover increments the revision on output and capability changes too, which also invalidates library pagination. This design follows the handover as written. Clients restart pagination on Conflict.
- [Same-UID attacker] → Documented limitation. The writer lock and peer checks are cooperative, not a privilege boundary (handover §4.4, §5).

## Migration Plan

First release has `schema_version` 1. Later migrations are explicit and forward-only, write a separately validated state, keep a backup and leave the original intact on failure (handover §4.5).

## Open Questions

- The job state enum (queued, staging, validating, committing, succeeded, failed, cancelled) has no `interrupted` value, but §4.4 and §4.5 say interrupted jobs become "failed/interrupted". This design reports them as `failed` with a dedicated diagnostic reference, which does not change the contract. Confirm or add a minor-version value later.
- `queued` exists although only one job executes and Busy is returned otherwise. This design uses `queued` only for the short interval between acceptance and staging.
- The handover does not name the error code for a third service-wide preview or for a peer that uses another peer's preview ID. This design returns `Busy` and `NotFound` respectively, both existing codes, so the contract does not change.
