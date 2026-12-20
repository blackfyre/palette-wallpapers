# Spec Delta

## Purpose

Keeps the whole workspace reproducible and governed: one locked Cargo workspace, a pinned toolchain, mandatory format, lint and test checks, and explicit dependency inventory and scanning.

## ADDED Requirements

### Requirement: Single locked Cargo workspace
The project SHALL be one Cargo workspace with a committed `Cargo.lock` and a pinned `rust-toolchain.toml`, and all builds in CI SHALL run with `--locked`. Verified by G8. Source: handover §4.2.

#### Scenario: Lockfile drift fails the build
- **WHEN** a dependency change alters resolution without an updated committed `Cargo.lock`
- **THEN** the CI build run with `--locked` fails

#### Scenario: Toolchain is pinned
- **WHEN** a contributor builds the workspace
- **THEN** the toolchain version comes from the committed `rust-toolchain.toml`

### Requirement: Mandatory G8 checks
CI SHALL run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked --workspace` and a locked release build, and a failure of any one SHALL fail the pipeline. Verified by G8. Source: handover §7.

#### Scenario: Clippy warning blocks merge
- **WHEN** a change introduces a clippy warning
- **THEN** the clippy check fails and the pipeline fails

#### Scenario: Formatting drift blocks merge
- **WHEN** a change contains code that `cargo fmt --check` would reformat
- **THEN** the pipeline fails

### Requirement: Dependency inventory and scanning
The project SHALL keep an explicit dependency inventory, and CI SHALL run vulnerability and licence checks against the locked dependency graph. Verified by G8. Source: handover §5. ADRs 0044 and 0061.

#### Scenario: Known vulnerable dependency
- **WHEN** the locked graph contains a crate version with a known advisory that is not explicitly accepted
- **THEN** the dependency check fails

#### Scenario: Disallowed licence
- **WHEN** a dependency carries a licence outside the configured allow-list
- **THEN** the licence check fails

### Requirement: No network, telemetry or crash-reporting dependencies
The workspace SHALL NOT include telemetry, third-party crash-reporting or error-tracking SDKs, or any component that opens a network listener. Verified by G8. Source: handover §5. ADR 0082 (Proposed, offline carve-out).

#### Scenario: Telemetry SDK proposed
- **WHEN** a change adds a telemetry, DSN-based error-tracking or crash-reporting dependency
- **THEN** review rejects it and the dependency inventory does not list it

### Requirement: Unsafe code isolation
Crates SHALL forbid `unsafe` code by default, and any necessary unsafe or raw-handle calls SHALL be confined to reviewed platform-integration modules. Verified by G8. Source: handover §5.

#### Scenario: Unsafe outside platform integration
- **WHEN** a crate other than a designated platform-integration crate contains an `unsafe` block
- **THEN** the build fails because that crate forbids unsafe code

### Requirement: Project licence
The project's own code SHALL be licensed under MIT, with a `LICENSE` file naming Blackfyre as copyright holder for 2026, and any file derived from cosmic-bg SHALL keep its MPL-2.0 licence per file. Verified by G8. Source: boss decision of 20 December 2026; handover §6.1.

#### Scenario: Workspace package metadata
- **WHEN** `cargo metadata --locked` lists the workspace packages
- **THEN** each package declares the MIT licence

#### Scenario: Derived cosmic-bg file
- **WHEN** a file is derived from cosmic-bg source
- **THEN** it keeps its MPL-2.0 notice and the licence check accepts it
