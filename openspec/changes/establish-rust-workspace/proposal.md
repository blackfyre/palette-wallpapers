# Proposal

## Why

Every later stage needs one Cargo workspace, a pinned toolchain and the G8 checks (handover §4.1, §4.2, §5, §7). The G1 spike and the scene core can proceed in parallel (handover §7, Build order), so the shared foundation must exist first. Otherwise two parallel changes would each create the workspace and conflict.

This change is not a separate stage in handover §7. It is split out from the first stages so that the G1 spike and the scene core do not both own workspace setup.

## What Changes

- One Cargo workspace with a committed `Cargo.lock` and a pinned `rust-toolchain.toml`.
- Locked continuous-integration checks for G8: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked --workspace` and a locked release build.
- An explicit dependency inventory, plus vulnerability and licence checks that run in CI.
- The project licence is MIT (decided by the boss on 20 December 2026). Files derived from cosmic-bg, if any, keep MPL-2.0 per file.
- A rule that the workspace carries no telemetry, crash-reporting or network-listener dependency.

## Capabilities

### New Capabilities

- `build-and-supply-chain`: reproducible locked build, pinned toolchain, mandatory checks and dependency governance for the whole workspace.

### Modified Capabilities

None.

## Impact

- New files: `LICENSE` (MIT, already added with the OpenSpec changes), `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, CI configuration and a dependency inventory document.
- No runtime behaviour. Later changes add crates to this workspace.
- Gate: G8 (partial: the build, lint, test and dependency checks; package signing and the desktop-profile assessment belong to `add-release-packaging`).
- ADRs: 0044 (Accepted), 0061 (Proposed, adopted as a project choice), 0064 (Proposed, adapted: Cargo and `rust-toolchain.toml` suffice, no satellite services).
