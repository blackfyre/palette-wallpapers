# G1 feasibility spike (non-shipping)

Spike code for `openspec/changes/prove-cosmic-platform-feasibility`. Nothing here is packaged or shipped. This is a separate Cargo workspace, so its dependencies stay out of the product workspace and its `Cargo.lock`.

| Path | Purpose |
|---|---|
| `crates/g1-evidence` | JSON-lines evidence log under `~/.local/state/palette-wallpapers-g1/`, and the `managed` and `inject` control files under `~/.config/palette-wallpapers-g1/` |
| `crates/g1-gpu` | wgpu test-pattern presenter for a raw Wayland surface |
| `crates/g1-layer-probe` | Layer-surface probe (OpenSpec task 2.1) |
| `candidates/` | Patch and adapter that turn cosmic-bg 1.12.0 into the two candidates, and `build.sh` |
| `scripts/` | Run scripts, the session helpers for `docs/g1/boss-checklist.md`, and evidence collection |

Build:

```sh
cd spikes/g1
cargo build --release --locked -p g1-layer-probe
candidates/build.sh
```

Checks (from `spikes/g1/`):

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --workspace
```

Licences: the workspace crates are MIT. `candidates/g1_adapter.rs` and `candidates/cosmic-bg-1.12.0-g1.patch` modify cosmic-bg and are MPL-2.0, per file, not MIT. Each carries an MPL-2.0 notice, and `candidates/LICENSE.MPL-2.0` is the licence text. `build.sh` fails if a patched file lost its upstream `SPDX-License-Identifier: MPL-2.0` header. The cosmic-bg source itself is cloned at build time into `target/`, which is not committed.

Results: `docs/g1/phase1-report.md`. Plan: `docs/g1/test-plan.md`.
