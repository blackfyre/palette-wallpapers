# Design

## Context

The repository holds only the handover and OpenSpec. Handover §4.2 fixes the build approach: Cargo workspace, `Cargo.lock`, pinned `rust-toolchain.toml` and COSMIC-compatible pinned dependency revisions. Exact dependency and protocol revisions are an open decision until after the GPU and COSMIC viability proof (handover §8, Open decisions).

## Goals / Non-Goals

**Goals:**
- One workspace that every later change extends.
- CI that runs the G8 commands in locked mode from the first commit.

**Non-Goals:**
- Choosing libcosmic, wgpu or zbus revisions. Each later change pins its own dependencies when it adds them.
- Package signing, Fedora packaging and the MASVS-derived assessment (`add-release-packaging`).

## Decisions

- **Workspace layout.** A virtual workspace manifest at the repository root with members under `crates/`. Handover §4.1 asks for small crates separated by genuine boundaries. Planned members: scene core, renderer, IPC contract, service, applet and library UI, and validator command. Each later change adds its own member. Alternative: one crate with modules. Rejected because the scene core must stay free of Wayland, GUI and D-Bus dependencies, and a crate boundary enforces that mechanically.
- **Toolchain pin.** `rust-toolchain.toml` pins an exact stable release with `rustfmt` and `clippy` components. The exact version is chosen at implementation time and recorded in the compatibility matrix later (handover §6.1).
- **Dependency checks.** Use a locally runnable licence and advisory checker in CI (for example `cargo-deny`). The tool choice is an implementation decision, governed by ADR 0044 (minimise vendor dependencies) and ADR 0061 (Proposed: lockfiles, scanning and update cadence, adopted as a project choice per handover §8).
- **No satellite services.** ADR 0064 (Proposed) recommends mise and Docker Compose. Handover §8 adapts it: Cargo and `rust-toolchain.toml` suffice.

## Risks / Trade-offs

- [The advisory database needs network access in CI] → The CI runner fetches it. The product itself makes no network traffic. This is a development-time exception only.
- [Pinned toolchain may lag libcosmic requirements] → Update the pin in the change that adds libcosmic, and record the reason.

## Licence decision

- **Project licence: MIT.** Decided by the boss on 20 December 2026. The repository carries a `LICENSE` file (MIT, copyright holder Blackfyre, year 2026), and every workspace crate declares `license = "MIT"`. This settles the licence item that handover §6.1 and §8 list as open.
- **Constraint, not a decision:** if any code is later derived from cosmic-bg (MPL-2.0, handover §6.1), those files keep MPL-2.0 per file, with their notices. The dependency licence allow-list must therefore admit MPL-2.0 and must not assume that all code in the repository is MIT.
