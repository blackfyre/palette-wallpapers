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

None yet.

## Development dependencies

| Crate | Used by | Purpose | ADR 0044 justification |
|---|---|---|---|

None yet.
