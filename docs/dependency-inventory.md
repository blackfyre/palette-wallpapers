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
| `serde` | `scene-core`, `ipc-contract` | Derive JSON serialisation for generated manifests; drives the strict-parsing visitor. | Named by handover §4.2 for the manifest. Maintained by the Rust ecosystem's core serialisation project; not reasonably small. |
| `serde_json` | `scene-core` | Tokenise manifest JSON and serialise generated manifests. | Named by handover §4.2. A correct JSON tokeniser with number edge cases is not reasonably small. |
| `png` | `scene-core` | Decode PNG and APNG image data and verify CRCs and compression. | Named by handover §4.2, which forbids implementing PNG from scratch. Maintained by the image-rs organisation. |
| `zune-jpeg` | `scene-core` | Decode baseline and progressive JPEG to verify image data and expand to RGBA. | Handover §4.2 allows "a sufficiently narrow existing decoder"; `zune-jpeg` is the JPEG decoder that the `image` crate itself uses, without the rest of `image`. Default features are off, so it builds without its SIMD intrinsics. |
| `zune-core` | `scene-core` | Decoder options and byte-cursor types that the `zune-jpeg` API requires. | Required by `zune-jpeg`'s public API; same maintainer. |
| `zbus` | `ipc-contract` | D-Bus interface, proxy and wire types for the v1 contract, with the `tokio`, `proxy` and `service` features and default features off. | Named by handover §4.2 for IPC. libcosmic at the COSMIC 1.12.0 pin uses zbus 6 with `tokio`, so the UI links one zbus and one runtime. Pinned to 6.5.0, the version that `cosmic-applets` epoch-1.12.0 locks. |
| `rustix` | `scene-core` | `openat`, `fstatat` and `fstat` for descriptor-relative, symlink-refusing file access (handover §5). | The standard library has no stable `openat`, and the workspace forbids `unsafe` code. Maintained by the Bytecode Alliance. Only the `fs` and `std` features are enabled. |

The JPEG marker scan, the minimal EXIF reader and the PNG chunk scanner are in-house (ADR 0044, item 2): each is a few hundred lines of bounded parsing, and they enforce the handover limits before a decoder allocates anything.

## Development dependencies

| Crate | Used by | Purpose | ADR 0044 justification |
|---|---|---|---|
| `jsonschema` | `scene-core` tests | Run every manifest fixture through the shipped `scene-v1.schema.json` and compare with the runtime structural checks (handover §3.4: "test them together"). | A Draft 2020-12 evaluator is not reasonably small, and an independent implementation is the point of the agreement test. Default features are off, which removes its HTTP retrieval. Test-only: not in any shipped binary. |
| `tokio` | `ipc-contract` tests | Runtime for the peer-to-peer D-Bus contract tests. | The runtime that zbus and libcosmic already use (handover §4.2: no competing runtime). |
| `zbus` with `p2p` | `ipc-contract` tests | Serve the interface over a private socket pair for the signature snapshot and round-trip tests, without a session bus. | Same crate as the runtime dependency; only adds a feature. |
| `serde_json` | `scene-validator` tests | Edit fixture manifests in the command's integration tests. | Already a runtime dependency of `scene-core`. |

## Release age

ADR 0061, item 6, asks that non-security updates do not adopt a version published within the last 7 days. On 20 December 2026 the newest `zune-jpeg` (0.5.17), `zune-core` (0.5.5) and `jsonschema` (0.67.0) were younger than that, so `Cargo.lock` pins `zune-jpeg` 0.5.15, `zune-core` 0.5.4 and `jsonschema` 0.65.0. The release age of transitive dependencies was not checked.

For `ipc-contract` (20 December 2026), every crate new to `Cargo.lock` was checked against the 7-day rule. `zbus` and `zbus_macros` are pinned to 6.5.0 (6.8.0 and 6.7.0 were younger), `tokio` to 1.54.2 (1.55.0 was published on 20 December) and `ordered-stream` to 0.2.0 (0.2.1 was published on 20 December).
