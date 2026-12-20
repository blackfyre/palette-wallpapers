# Tasks

## 1. Scene core crate and model

- [ ] 1.1 Add the scene core workspace member with no Wayland, GUI or D-Bus dependency, and verify `cargo tree -p <scene-core>` shows none
- [ ] 1.2 Define the typed v1 manifest model with unknown fields rejected, and verify the normative example from handover §3 deserialises
- [ ] 1.3 Implement strict parsing (64 KiB, nesting 16, duplicate-key rejection before schema), and verify unit tests for each limit and a duplicate key
- [ ] 1.4 Define the diagnostic model (code, bounded field path, message key) aligned with the IPC error codes, and verify a test that hostile text never appears in a diagnostic

## 2. Structural and semantic validation (G2)

- [ ] 2.1 Implement text, canvas and layer rules from handover §3.1, and verify one passing and one failing fixture per rule, including 120/121 code-point titles
- [ ] 2.2 Implement path rules with descriptor-relative, symlink-refusing opening and regular-file checks, and verify fixtures for `..`, absolute, backslash, control character, symlink, FIFO and missing file
- [ ] 2.3 Implement cycle rules (presence by type, bounds, ordering, non-overlap, palette length), and verify fixtures for each branch
- [ ] 2.4 Implement package ceilings with checked arithmetic, and verify fixtures for 17 layers, 17 unique files and 256 MiB + 1 byte

## 3. Asset acceptance (G2)

- [ ] 3.1 Implement signature detection and type agreement, and verify the renamed-file and static-as-apng fixtures
- [ ] 3.2 Implement indexed PNG decoding (1/2/4/8-bit, PLTE order, tRNS, opaque-cycle check), and verify fixtures for each bit depth, duplicate colours and a transparent cycle entry
- [ ] 3.3 Implement image PNG and JPEG acceptance with EXIF orientation 1–8, and verify fixtures for every orientation, malformed orientation, 16-bit PNG and CMYK JPEG
- [ ] 3.4 Implement APNG structural checks (frame count, delays, playthrough, rectangles), and verify fixtures for 301 frames, an out-of-canvas rectangle and a 30-minute-plus playthrough
- [ ] 3.5 Implement colour-signalling rules (gAMA/cHRM canonical values, iCCP, cICP, JPEG ICC/EXIF), and verify one fixture per accepted and rejected case
- [ ] 3.6 Enforce decoded dimension bounds from headers before allocation, and verify a header-bomb fixture fails without large allocation

## 4. Standalone import manifest

- [ ] 4.1 Implement standalone-image manifest generation per handover §3.4 with a documented title truncation and empty-name fallback, and verify fixtures for JPEG with orientation, indexed PNG, static PNG and real APNG

## 5. Authoring deliverables (G11)

- [ ] 5.1 Add `scene-v1.schema.json` byte-identical in content to Appendix A, and verify the normative example passes it
- [ ] 5.2 Add a schema-versus-runtime agreement test over every fixture, and verify it runs in `cargo test --locked --workspace`
- [ ] 5.3 Add the validator command with exit codes and stable diagnostics, and verify integration tests for valid, invalid and no-file-modified cases
- [ ] 5.4 Write the indexed palette authoring guide in `docs/authoring/indexed-palette.md`, and verify a fixture built by following it passes the validator
