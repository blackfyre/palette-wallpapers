# Design

## Context

Handover §3.1 gives the field rules, Appendix A gives the schema, and §3.1 also lists semantic checks that the schema cannot express. Handover §4.1 requires the scene core to have no Wayland, GUI or D-Bus dependency, and §3.4 requires that code and schema originate from the same owned contract and are tested together.

## Goals / Non-Goals

**Goals:**
- One validation pipeline: bytes → strict JSON → schema shape → typed model → semantic and byte checks → validated scene.
- Stable diagnostics: each failure has a code and a bounded field path, shared by the validator command and the service.

**Non-Goals:**
- Import staging, copying and commit (owned by `add-background-service`).
- Palette evaluation, APNG frame composition and compositing (`add-scene-core-reference`).
- ZIP packaging, LBM/ILBM import, directory watching, auto-quantisation (handover §1, not v1).

## Decisions

- **Duplicate keys rejected by parser.** serde_json accepts duplicate keys by default, so parsing goes through a path that detects them (for example a custom visitor) before schema validation. Required by handover §3.1 and Appendix A.
- **Schema file is the test oracle, not the runtime validator.** The runtime enforces the same shape with an explicit mapping from the strictly parsed JSON tree to the typed model, which rejects unknown fields and reports each failure with its field path, plus explicit checks. (Implementation note: serde's `deny_unknown_fields` was not used because its errors carry no stable field path.) A test runs every fixture through both the shipped `scene-v1.schema.json` and the runtime path and asserts they agree on structural acceptance. Alternative: run a JSON Schema engine at runtime. Rejected under ADR 0044 to keep runtime dependencies small. This satisfies "code and schema originate from the same owned contract; test them together".
- **Validation operates on owned bytes.** The validator API takes an already-opened directory handle and reads only referenced regular files, without following symlinks (descriptor-relative opening). The service reuses the same API on its staging copy (handover §5).
- **Diagnostic model.** `{code, field_path, message_key}`. Codes align with the IPC error taxonomy (`InvalidManifest`, `UnsupportedFormat`, `ResourceLimit`, `InvalidPath`, `MissingAsset`, `UnsupportedVersion`) plus finer sub-codes for the validator output. Hostile text is never echoed (ADR 0083).
- **Counting rules.** String lengths count Unicode code points. KiB, MiB and GiB are binary units. All size arithmetic is checked (handover §3.1).
- **Standalone-image manifest generation** is a pure function in the scene core, so the service import and tests share it.

## Risks / Trade-offs

- [JSON Schema `maxLength` counts code points, Rust `len()` counts bytes] → Tests include multi-byte titles at 120 and 121 code points.
- [Decoder bomb in ancillary chunks or compressed data] → Check dimensions and frame counts from headers before allocation, and cap decoder memory.
- [Schema and runtime drift] → Agreement test over all fixtures in CI.

## Open Questions

- Handover §3.4 requires a title from the basename "with explicit truncation/empty fallback" but does not give the fallback string or the truncation marker. This change uses a fixed, documented fallback and truncation to 120 code points; the exact text is a localisation detail that does not change validation. Implemented in `scene_core::standalone::title_from_file_name` and documented in `docs/authoring/indexed-palette.md` (GitHub issue #8).
