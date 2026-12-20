# Tasks

## 1. Preparation (no desktop changes)

- [ ] 1.1 Record the target system's exact COSMIC, cosmic-session, cosmic-bg, compositor and Wayland protocol, kernel, Mesa and GPU driver versions in `docs/g1/compatibility-matrix.md`, and verify every field is filled
- [ ] 1.2 Read cosmic-session start-up and cosmic-bg surface and configuration handling, and write `docs/g1/ownership-candidates.md` describing each §6 candidate; verify each candidate lists which §6 proof items it can address
- [ ] 1.3 Write a test plan for every G1 item with the exact steps and the evidence to capture, and verify it covers each requirement in `specs/platform-integration/spec.md`
- [ ] 1.4 Ask the boss for permission for each step that installs software, changes the session or replaces a binary, and record each answer in the test plan before the step runs

## 2. GPU presentation prototype

- [ ] 2.1 Add a non-shipping workspace member that presents a wgpu-rendered colour buffer on a configured layer surface, and verify it presents on both displays
- [ ] 2.2 Exercise fractional scaling, rotation, output removal and re-add, and verify the report records each result
- [ ] 2.3 Record adapter selection, same-device presentation and multi-adapter behaviour on the Intel Arc Pro B50 workstation, and verify the report states pass or fail per item

## 3. Ownership proof on real COSMIC

- [ ] 3.1 For each permitted candidate, verify deterministic ownership across repeated logins, panel restart, session reconfiguration and renderer crash, and record the result
- [ ] 3.2 Verify switching between native and managed modes, simultaneous native and managed outputs, and native settings edits while managed, and record the result
- [ ] 3.3 Verify no input interception, keyboard focus or reserved space, and record the result
- [ ] 3.4 Verify lock screen behaviour and suspend and resume without backlog, and record the result
- [ ] 3.5 Verify clean install and uninstall without a persistent competing layer, and record the result

## 4. Decision

- [ ] 4.1 Write `docs/g1/decision.md` stating pass or fail per G1 item, the recommended mechanism or the stop decision, the remaining limitations, and the open decisions it does not settle (fork versus upstream, package ownership, name, app ID, channel), plus the MPL-2.0 per-file constraint for any reused cosmic-bg code; verify it cites the evidence files
