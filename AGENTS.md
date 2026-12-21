# Palette Wallpapers

A native COSMIC panel applet, with a background service and renderer, for still and animated wallpapers on Linux/Wayland. True colour cycling of indexed PNG artwork is a first-class feature. "Palette Wallpapers" is a working title, not the product name.

This project follows the VeryCreatives architecture framework.

The project is free and open source software under the MIT licence (`LICENSE`).

## Source of truth

- **Handover specification v0.3** (20 December 2026): `docs/handover/palette-wallpapers-handover-v0.3.html`. Open it in a browser; it holds the wireframes, scene manifest (Appendix A), IPC contract, gates G1 to G11 and the VeryADR decision record.
- Turn the handover into OpenSpec specifications and changes before implementing. Where an OpenSpec specification and the handover disagree, surface the conflict.

## Status

The Cargo workspace, toolchain pin and CI checks exist (OpenSpec change `establish-rust-workspace`). The scene manifest and asset validation, the shipped schema (`schema/scene-v1.schema.json`) and the `scene-validate` command exist (OpenSpec change `add-scene-manifest-validation`, gates G2 and G11 in part). Scene time, palette and APNG evaluation, composition rules, the CPU reference renderer (`scene_core::render`) and three starter scene packages with golden checkpoints (`scenes/`) exist (OpenSpec change `add-scene-core-reference`, gates G3, G4 and G11 in part). The v1 D-Bus contract (`ipc-contract`, `docs/ipc.md`) and the background service (`wallpaper-service`, `docs/service.md`, OpenSpec change `add-background-service` up to the G1 boundary) exist; the service shows still wallpapers through the stock cosmic-bg configuration until G1 (issue #34). The offscreen GPU renderer with budgets, device-loss recovery and per-output frame scheduling (`gpu-renderer`, OpenSpec change `add-gpu-renderer`, gates G4, G6 and G11 in part) exists; it draws nothing on a desktop until G1 passes. No UI is implemented, and G1 has not been run.

Build order from the handover (§7):

1. G1 platform feasibility spike on real Fedora 44 / COSMIC. Make no installation or production changes to the desktop without the boss's permission.
2. Scene schema and scene core, with deterministic CPU fixtures.
3. GPU backend.
4. Service, persistence contracts and recovery.
5. Applet and library UI, then package delivery.

The preview and scene core can proceed independently of G1, but cannot satisfy it.

## Workflow

- The project uses **OpenSpec**. Specifications live in `openspec/specs/`, changes in `openspec/changes/`. Propose new behaviour as an OpenSpec change before implementing it.
- Rust, one Cargo workspace with a committed `Cargo.lock` and a pinned `rust-toolchain.toml` (handover §4.2).
- Track bugs, open questions and follow-up work as GitHub issues in `blackfyre/palette-wallpapers`, not in local files.

## Checks (handover G8)

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --release --workspace
cargo deny --locked check   # vulnerability, licence, ban and source checks (deny.toml)
python3 scripts/check-workspace-policy.py   # every member inherits workspace lints and is MIT
```

CI (`.github/workflows/ci.yml`) runs all of these. The toolchain comes from `rust-toolchain.toml`; an exported `RUSTUP_TOOLCHAIN` overrides it, so unset that variable. Record every direct dependency in `docs/dependency-inventory.md`.

## Constraints

- Local-only: no telemetry, no network listener, no automatic network traffic.
- Never kill or replace `cosmic-bg` or other distribution-owned executables, and never alter the system session, without a separate decision by the boss (handover §6).
- Treat manifests, image bytes and imported paths as hostile input (handover §5).
- Heavy test containers on this machine run with memory limits.
- Target browsers for any web tooling are Chrome and Firefox only.
