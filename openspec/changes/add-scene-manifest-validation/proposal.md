# Proposal

## Why

The scene package (handover §3) is the product's central data contract and arrives as hostile input (handover §5). Validation must be one owned implementation that the validator command, the service import and the tests all share (handover §3.4, §4.1). It is step 2 of the build order and can start independently of G1.

## What Changes

- A typed scene manifest model for format v1, with strict JSON parsing that rejects duplicate keys before schema validation.
- Structural validation against JSON Schema Draft 2020-12 (Appendix A), shipped as `scene-v1.schema.json`.
- Semantic validation: canvas pixel product, unique layer IDs, path containment, format and type agreement, decoded dimensions, palette index bounds, range ordering and non-overlap, colour profiles and aggregate resource limits (handover §3.1).
- Asset acceptance rules for `indexed`, `image` and `apng` layers, including PNG colour types, JPEG EXIF orientation and SDR sRGB colour signalling (handover §3.1).
- Package-level ceilings from handover §3.1: manifest, canvas and decoded asset, package and APNG limits.
- Manifest generation for a standalone image import (handover §3.4).
- A local validator command with stable field and code diagnostics, and indexed-palette authoring documentation (handover §3.4).

## Capabilities

### New Capabilities

- `scene-manifest`: manifest format v1, parsing, structural and semantic validation, package ceilings and standalone-image manifest generation.
- `scene-assets`: acceptance and decoding rules for indexed PNG, image (PNG/JPEG) and APNG layer files, including colour signalling.
- `scene-authoring`: the shipped schema file, the local validator command and the authoring documentation.

### Modified Capabilities

None.

## Impact

- New workspace members: scene core crate (manifest and asset modules, no Wayland, GUI or D-Bus dependency) and a validator command crate.
- Dependencies: serde, serde_json (with a duplicate-key-rejecting parse path), png, a JPEG decoder (image crate or a narrower maintained decoder) and a JSON Schema validator for tests (handover §4.2, ADR 0044).
- Consumed later by `add-scene-core-reference`, `add-background-service` (import) and `add-library-window` (diagnostics by code).
- Gates: G2, G11 (schema and validator part; starter packages are in `add-scene-core-reference`).
- ADRs: 0083 (Accepted: data-only manifest, strict allow-lists, boundary validation, safe paths and error rendering), 0044 (Accepted).
