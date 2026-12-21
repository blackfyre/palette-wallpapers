# Dependency inventory

This file lists every direct dependency of the workspace, its purpose and its justification under ADR 0044 (Accepted, minimise vendor code dependencies). ADR 0061 (Proposed, adopted as a project choice per handover §8) sets the lockfile, scanning and update rules. CI enforces the licence, advisory, ban and source rules in `deny.toml` with `cargo deny --locked check`.

Update this file in the same pull request that adds, removes or changes a direct dependency.

## Prohibited dependencies

Handover §5 prohibits these categories in the workspace, directly or transitively:

- telemetry, analytics or usage-reporting SDKs;
- third-party crash-reporting or error-tracking SDKs, including DSN-based ones;
- any component that opens a network listener, and any HTTP client that the product would use for automatic network traffic.

`deny.toml` names known crates in these categories under `[bans] deny`. It contains no licence, advisory or ban exception for them. Review rejects a crate in these categories even when `deny.toml` does not name it.

## Toolchain and development tools

| Tool | Version | Where | Purpose |
|---|---|---|---|
| Rust toolchain with `rustfmt` and `clippy` | 1.100.1 | `rust-toolchain.toml` | Build, format and lint (handover §4.2). |
| `cargo-deny` | 0.22.3 | CI only, `.github/workflows/ci.yml` | Vulnerability, licence, ban and source checks over the locked graph (ADR 0061, items 1 to 3). |
| Python 3.11 or later, standard library only | Provided by the CI runner | CI only, `scripts/check-workspace-policy.py` | Check that every workspace package inherits the workspace lints and declares MIT. |
| `actions/checkout` | v7.0.1, pinned by commit | CI only | Check out the repository. |
| `taiki-e/install-action` | v2.91.5, pinned by commit | CI only | Install a checksum-verified `cargo-deny` binary instead of compiling it on every run. |

## Runtime dependencies

| Crate | Used by | Purpose | ADR 0044 justification |
|---|---|---|---|
| `serde` | `scene-core`, `ipc-contract`, `wallpaper-service` | Derive JSON serialisation for generated manifests; drives the strict-parsing visitor. | Named by handover §4.2 for the manifest. Maintained by the Rust ecosystem's core serialisation project; not reasonably small. |
| `serde_json` | `scene-core`, `wallpaper-service` | Tokenise manifest JSON and serialise generated manifests; the service's versioned state file. | Named by handover §4.2. A correct JSON tokeniser with number edge cases is not reasonably small. |
| `png` | `scene-core` | Decode PNG and APNG image data and verify CRCs and compression. | Named by handover §4.2, which forbids implementing PNG from scratch. Maintained by the image-rs organisation. |
| `zune-jpeg` | `scene-core` | Decode baseline and progressive JPEG to verify image data and expand to RGBA. | Handover §4.2 allows "a sufficiently narrow existing decoder"; `zune-jpeg` is the JPEG decoder that the `image` crate itself uses, without the rest of `image`. Default features are off, so it builds without its SIMD intrinsics. |
| `zune-core` | `scene-core` | Decoder options and byte-cursor types that the `zune-jpeg` API requires. | Required by `zune-jpeg`'s public API; same maintainer. |
| `libcosmic` | `palette-wallpapers-ui` | COSMIC toolkit for the panel applet and the library window: applet popup, widgets, theme, file dialogs through the desktop portal, and accessibility (handover FR-01, FR-02). Features `a11y`, `applet`, `dbus-config`, `multi-window`, `tokio`, `wayland`, `winit` and `xdg-portal`; default features off. | Named by handover §4.2; the official COSMIC applet toolkit, maintained by System76. Git-only: `Cargo.lock` pins commit `be7937d5c2495d002311709d0e68c3f8f845265a`, the commit that `cosmic-applets` tag `epoch-1.12.0` locks (COSMIC 1.12.0). Its git dependencies are pinned to the commits that the same lock uses, and `deny.toml` lists each git source. |
| `getrandom` | `palette-wallpapers-ui` | Random 128-bit request IDs for `StartImport` (handover §4.4 idempotency key). | Already in the graph through libcosmic (`ashpd`), at the same version; reading the operating system's random source safely needs it, as the workspace forbids `unsafe`. |
| `tokio` | `palette-wallpapers-ui`, `wallpaper-service` | Timer for the UI's speed slider settle delay (only `time`); in the service, the current-thread runtime, blocking workers for import and rendering, timers and signal handling (`rt`, `macros`, `sync`, `time`, `signal`). | The runtime that zbus and libcosmic already use (handover §4.2: no competing runtime). |
| `zbus` | `ipc-contract`, `palette-wallpapers-ui`, `wallpaper-service` | D-Bus interface, proxy and wire types for the v1 contract, with the `tokio`, `proxy` and `service` features and default features off. | Named by handover §4.2 for IPC. libcosmic at the COSMIC 1.12.0 pin uses zbus 6 with `tokio`, so the UI links one zbus and one runtime. Pinned to 6.5.0, the version that `cosmic-applets` epoch-1.12.0 locks. |
| `rustix` | `scene-core`, `wallpaper-service` | `openat`, `fstatat` and `fstat` for descriptor-relative, symlink-refusing file access (handover §5); in the service also `flock` for the writer lock, `statvfs` for the free-space preflight and `geteuid` to refuse root. | The standard library has no stable `openat`, `flock` or `geteuid`, and the workspace forbids `unsafe` code. Maintained by the Bytecode Alliance. Only the `fs`, `std` and (service) `process` features are enabled. |
| `cosmic-config` | `wallpaper-service` | Read and write the stock cosmic-bg configuration for the interim native still adapter (issue #34). | The configuration store COSMIC Settings itself uses, so the keys, format and atomic writes match. Git dependency on libcosmic; `Cargo.lock` pins revision `be7937d5c2495d002311709d0e68c3f8f845265a` (COSMIC 1.12.0), the same copy the UI's `libcosmic` uses. Default features off. Brings `notify` (CC0-1.0, licence exception in `deny.toml`) and a git fork of `atomicwrites` pinned by `Cargo.lock`. |
| `wgpu` | `gpu-renderer` | GPU device, textures, render pipelines and WGSL shaders for scene compositing (handover §4.3). Features `std`, `parking_lot`, `vulkan` and `wgsl`; default features off, so no GL, Metal, DX12 or WebGPU backend. | Named by handover §4.2 as the candidate GPU API, and proven on a layer surface by G1 R6. Version 28.0.0 is the one that libcosmic at the COSMIC 1.12.0 pin already locks, so the workspace links one wgpu and the renderer adds no crate to `Cargo.lock`. Blocking on its futures uses the standard library's no-op waker instead of a runtime crate. |
| `futures-util` | `wallpaper-service` | `StreamExt::next` on the zbus `NameOwnerChanged` stream (preview sessions end when their peer leaves). | Already in the graph through zbus; default features off. |

The JPEG marker scan, the minimal EXIF reader and the PNG chunk scanner are in-house (ADR 0044, item 2): each is a few hundred lines of bounded parsing, and they enforce the handover limits before a decoder allocates anything.

## Development dependencies

| Crate | Used by | Purpose | ADR 0044 justification |
|---|---|---|---|
| `jsonschema` | `scene-core` tests | Run every manifest fixture through the shipped `scene-v1.schema.json` and compare with the runtime structural checks (handover §3.4: "test them together"). | A Draft 2020-12 evaluator is not reasonably small, and an independent implementation is the point of the agreement test. Default features are off, which removes its HTTP retrieval. Test-only: not in any shipped binary. |
| `tokio` | `ipc-contract` and `palette-wallpapers-ui` tests | Runtime for the peer-to-peer D-Bus contract tests. | The runtime that zbus and libcosmic already use (handover §4.2: no competing runtime). |
| `png` | `wallpaper-service` tests | Encode concrete PNG fixtures for import, poster and preview tests. | Already a runtime dependency of `scene-core`. |
| `zbus` with `p2p` | `ipc-contract` and `wallpaper-service` tests | Serve the interface over a private socket pair for the signature snapshot and round-trip tests, without a session bus. | Same crate as the runtime dependency; only adds a feature. |
| `serde_json` | `scene-validator` tests | Edit fixture manifests in the command's integration tests. | Already a runtime dependency of `scene-core`. |
| `png` | `gpu-renderer` tests | Decode the starter scenes' golden PNGs for the GPU parity tests. | Already a runtime dependency of `scene-core`. |
| `serde_json` | `gpu-renderer` tests | Read the starter scenes' `checkpoints.json`. | Already a runtime dependency of `scene-core`. |

## Release age

ADR 0061, item 6, asks that non-security updates do not adopt a version published within the last 7 days. On 20 December 2026 the newest `zune-jpeg` (0.5.17), `zune-core` (0.5.5) and `jsonschema` (0.67.0) were younger than that, so `Cargo.lock` pins `zune-jpeg` 0.5.15, `zune-core` 0.5.4 and `jsonschema` 0.65.0. The release age of transitive dependencies was not checked.

For `ipc-contract` (20 December 2026), every crate new to `Cargo.lock` was checked against the 7-day rule. `zbus` and `zbus_macros` are pinned to 6.5.0 (6.8.0 and 6.7.0 were younger), `tokio` to 1.54.2 (1.55.0 was published on 20 December) and `ordered-stream` to 0.2.0 (0.2.1 was published on 20 December).

For `palette-wallpapers-ui` (20 December 2026), every registry crate new to `Cargo.lock` was checked. Most are at the version that `cosmic-applets` tag `epoch-1.12.0` (tagged 24 November 2026) locks. The others were looked up on crates.io: `android_system_properties` 0.1.7, `combine` 4.6.10, `hybrid-array` 0.4.16, `jiff`, `jiff-core` and `jiff-static` 1.1.1, `windows-link` 0.101.0, `windows-sys` 0.101.0, `zocket` 0.2.1, `owned_ttf_parser` 0.25.3 and `ab_glyph` 0.2.33 were published on or before 11 December 2026. `owned_ttf_parser` 0.25.1, which `cosmic-applets` locks, is yanked; 0.25.3 needs `ab_glyph` 0.2.33. `android-activity` (0.6.1), `async-io` (2.6.0), `block-buffer` (0.12.1), `jni` and `jni-macros` (0.22.4) are held back because their newest versions were published after 13 December 2026. Licence exceptions and advisory ignores for libcosmic's dependencies are in `deny.toml` (issue #38). `zbus` 5.19 also enters the graph through libcosmic's accessibility stack (`accesskit`); the UI's own D-Bus code uses zbus 6.5.0 only.

For `gpu-renderer` (21 December 2026), no crate is new to `Cargo.lock`: `wgpu` 28.0.0 and its dependencies were already locked through libcosmic, and the test-only `png` and `serde_json` through `scene-core`.

For `wallpaper-service` (20 December 2026), every crate new to `Cargo.lock` was checked against the 7-day rule, and none was younger. The newest were `tracing-core` 0.1.37 and `tracing-attributes` 0.1.32, published on 11 December 2026. The libcosmic revision is from 18 November 2026 and the `atomicwrites` fork revision from 15 November 2023.
