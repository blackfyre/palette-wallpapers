# Tasks

Tasks marked "(single display)" run on the target's only display, DP-1. Tasks in section 4 need a second display with a scale and refresh rate different from DP-1, which the boss must source. G1 cannot pass until section 4 is complete.

## 1. Preparation (no desktop changes)

- [x] 1.1 Record the target system's exact COSMIC, cosmic-session, cosmic-bg, compositor and Wayland protocol, kernel, Mesa and GPU driver versions in `docs/g1/compatibility-matrix.md`, and verify every field is filled
- [x] 1.2 Read cosmic-session start-up and cosmic-bg surface and configuration handling, and write `docs/g1/ownership-candidates.md` describing each §6 candidate; verify each candidate lists which §6 proof items it can address
- [x] 1.3 Write a test plan for every G1 item with the exact steps and the evidence to capture, split into single-display steps and steps deferred until a second display is available, and verify it covers each requirement in `specs/platform-integration/spec.md`
- [ ] 1.4 Ask the boss for permission for each step that installs software, changes the session or replaces a binary, and record each answer in the test plan before the step runs

## 2. GPU presentation prototype (single display)

- [ ] 2.1 Add a non-shipping workspace member that presents a wgpu-rendered colour buffer on a configured layer surface, and verify it presents on DP-1
- [ ] 2.2 Exercise fractional scaling, refresh change, rotation, and removal and re-add of DP-1, and verify the report records each result
- [ ] 2.3 Record adapter selection, same-device presentation and multi-adapter behaviour on the Intel Arc Pro B50 workstation, and verify the report states pass or fail per item

## 3. Ownership proof on real COSMIC (single display)

- [ ] 3.1 For each permitted candidate, verify deterministic ownership across repeated logins, panel restart, session reconfiguration and renderer crash, and record the result
- [ ] 3.2 Verify switching between native and managed modes and native settings edits while managed, and record the result
- [ ] 3.3 Verify no input interception, keyboard focus or reserved space, and rotation and scale changes, and record the result
- [ ] 3.4 Verify lock screen behaviour and suspend and resume without backlog, and record the result
- [ ] 3.5 Verify clean install and uninstall without a persistent competing layer, and record the result

## 4. Second-display checks (deferred until the boss sources a second display)

- [ ] 4.1 Record the second display's model, connector, mode, scale and refresh rate in `docs/g1/compatibility-matrix.md`, with scale and refresh rate both different from DP-1
- [ ] 4.2 Verify that the prototype presents on both displays with distinct scale and refresh, and that removing one output releases its surface without a crash or protocol error while the other output continues, and record the result
- [ ] 4.3 For each candidate that passed section 3, verify deterministic ownership on both outputs across repeated logins, panel restart, session reconfiguration and renderer crash, and record the result
- [ ] 4.4 Verify simultaneous native and managed outputs in both role assignments, including native settings edits while one output is managed, and record the result
- [ ] 4.5 Verify that rotation, scale change and hotplug of one output do not restart the other output's surface, and record the result
- [ ] 4.6 Verify lock screen behaviour and clean uninstall with two outputs, and record the result

## 5. Decision

- [ ] 5.1 Write `docs/g1/decision.md` stating pass, fail or incomplete per G1 item, the recommended mechanism or the stop decision, the remaining limitations, and the open decisions it does not settle (fork versus upstream, package ownership, name, app ID, channel), plus the MPL-2.0 per-file constraint for any reused cosmic-bg code; state G1 as incomplete while any section 4 task is open; verify it cites the evidence files
