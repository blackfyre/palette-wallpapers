# Tasks

Tasks marked "(single display)" run on the target's only display, DP-1. Tasks in section 4 need a second display with a scale and refresh rate different from DP-1, which the boss must source. G1 cannot pass until section 4 is complete.

Tasks marked "(boss runs)" log out, log in, stop cosmic-comp or cosmic-panel, suspend, lock or need the boss's hands. These steps also end the agent harness, so only the boss runs them, from `docs/g1/boss-checklist.md`. Everything runs in the boss's own account: there is no test account and no disposable install (boss, 2026-12-20).

## 1. Preparation (no desktop changes)

- [x] 1.1 Record the target system's exact COSMIC, cosmic-session, cosmic-bg, compositor and Wayland protocol, kernel, Mesa and GPU driver versions in `docs/g1/compatibility-matrix.md`, and verify every field is filled
- [x] 1.2 Read cosmic-session start-up and cosmic-bg surface and configuration handling, and write `docs/g1/ownership-candidates.md` describing each §6 candidate; verify each candidate lists which §6 proof items it can address
- [x] 1.3 Write a test plan for every G1 item with the exact steps and the evidence to capture, split into single-display steps and steps deferred until a second display is available, and verify it covers each requirement in `specs/platform-integration/spec.md`
- [x] 1.4 Ask the boss for permission for each step that installs software, changes the session or replaces a binary, and record each answer in the test plan before the step runs (answered 2026-12-20; P1, P5 and P9 removed)
- [x] 1.5 (boss runs) Read the loaded GPU firmware versions and the default boot kernel with sudo (session S1), and record them in the matrix

## 2. GPU presentation prototype (single display)

- [x] 2.1 Add a non-shipping workspace member that presents a wgpu-rendered colour buffer on a configured layer surface, and verify it presents on DP-1 (probe built in `spikes/g1/`; 1770 frames presented on DP-1 without error in phase 1; the visual check passed in session S2, `docs/g1/s1-s2-report.md`)
- [x] 2.2 Exercise fractional scaling, refresh change, rotation, and removal and re-add of DP-1, and verify the report records each result (scale, refresh and rotation done in phase 1, `docs/g1/phase1-report.md`; frame-callback refresh timing and the cable replug done in session S2, `docs/g1/s1-s2-report.md`)
- [x] 2.3 Record adapter selection, same-device presentation and multi-adapter behaviour on the Intel Arc Pro B50 workstation, and verify the report states pass or fail per item

## 3. Ownership proof on real COSMIC (single display)

- [x] 3.0 Build both candidates from cosmic-bg 1.12.0 with structured evidence logging and fault injection, and smoke-test them in a nested compositor without touching the live session
- [ ] 3.1 (boss runs, session S4) For candidate 2, verify ownership after one login and recovery from one injected device loss, and record the result. Candidate 1, repeated logins, panel restart, compositor restart, session reconfiguration and the other renderer crashes were descoped by the boss on 2026-12-21, because they re-test COSMIC behaviour, not our code (`docs/g1/test-plan.md`, "Scope decision of 2026-12-21")
- [ ] 3.2 (boss runs, session S4) Verify switching between native and managed modes in both directions and one native settings edit and a light/dark switch while managed, and record the result
- [x] 3.3 (agent, from the S4 log) Verify that the candidate binds no seat, and record the result. The boss's input check and the rotation and scale changes with the candidate were descoped on 2026-12-21. They rest on the phase-1 probe results and on cosmic-bg's stock layer surface, which candidate 2 keeps
- [x] 3.4 (boss runs, session S4) Verify lock screen behaviour and one suspend and resume without backlog, and record the result (`docs/g1/s4-report.md`: the normal wallpaper showed behind the lock screen; no frame burst and no scene-time jump after resume; finding F10: the candidate keeps rendering while locked)
- [ ] 3.5 (boss runs, session S4) Verify clean install and uninstall without a persistent competing layer, and record the result (PATH variant only; the package-replacement variant is not tested)

## 4. Second-display checks (deferred until the boss sources a second display)

- [ ] 4.1 Record the second display's model, connector, mode, scale and refresh rate in `docs/g1/compatibility-matrix.md`, with scale and refresh rate both different from DP-1
- [ ] 4.2 Verify that the prototype presents on both displays with distinct scale and refresh, and that removing one output releases its surface without a crash or protocol error while the other output continues, and record the result
- [ ] 4.3 (boss runs) For each candidate that passed section 3, verify deterministic ownership on both outputs across repeated logins, panel restart, session reconfiguration and renderer crash, and record the result
- [ ] 4.4 (boss runs) Verify simultaneous native and managed outputs in both role assignments, including native settings edits while one output is managed, and record the result
- [ ] 4.5 (boss runs) Verify that rotation, scale change and hotplug of one output do not restart the other output's surface, and record the result
- [ ] 4.6 (boss runs) Verify lock screen behaviour and clean uninstall with two outputs, and record the result

## 5. Decision

- [ ] 5.1 Write `docs/g1/decision.md` stating pass, fail or incomplete per G1 item, the recommended mechanism or the stop decision, the remaining limitations, and the open decisions it does not settle (fork versus upstream, package ownership, name, app ID, channel), plus the MPL-2.0 per-file constraint for any reused cosmic-bg code; state G1 as incomplete while any section 4 task is open; state the package-replacement variant of candidate 2 as unverified; state that candidate 1 was tested in the live session only in the partial S3 run, and which G1 items rest on vendor behaviour after the 2026-12-21 scope decision; verify it cites the evidence files
