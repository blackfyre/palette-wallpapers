# Tasks

## 1. Workspace

- [ ] 1.1 Create the virtual workspace `Cargo.toml` with a `crates/` member layout and verify `cargo metadata --locked` succeeds
- [ ] 1.2 Add `rust-toolchain.toml` pinning an exact stable release with `rustfmt` and `clippy`, and verify `rustup show` selects it
- [ ] 1.3 Commit `Cargo.lock` and verify `cargo build --locked --workspace` succeeds on a clean checkout
- [ ] 1.4 Set `license = "MIT"` in `[workspace.package]` and inherit it in every member, and verify `cargo metadata --locked` reports MIT for each workspace package
- [ ] 1.5 Set workspace lints so that `unsafe_code` is forbidden by default, and verify a probe `unsafe` block fails to compile

## 2. Continuous integration (G8)

- [ ] 2.1 Add a CI job that runs `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked --workspace` and `cargo build --locked --release`, and verify a deliberate clippy warning fails it
- [ ] 2.2 Add vulnerability and licence checks over the locked graph, and verify a disallowed licence in a probe branch fails the job

## 3. Dependency governance

- [ ] 3.1 Write `docs/dependency-inventory.md` listing each direct dependency, its purpose and its ADR 0044 justification, and verify every direct dependency in `Cargo.toml` appears in it
- [ ] 3.2 Document in the inventory that telemetry, crash-reporting and network-listener dependencies are prohibited (handover §5), and verify the licence and advisory configuration contains no exception for them
