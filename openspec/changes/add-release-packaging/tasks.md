# Tasks

## 1. Pre-conditions

- [ ] 1.1 Confirm `docs/g1/decision.md` records a G1 pass and the selected mechanism; if the mechanism needs a cosmic-bg replacement, confirm the boss's separate packaging decision exists; verify both references in `docs/release-checklist.md`
- [ ] 1.2 Create `docs/release-checklist.md` with one line per gate G1–G11 and the open decisions (name, application ID, distribution channel, fork versus upstream, package ownership), recording the licence as MIT with the MPL-2.0 per-file constraint, and verify it marks release blocked

## 2. Packages (G8)

- [ ] 2.1 Write the backend and applet package definitions with user-session integration per the G1 mechanism, and verify a local build produces both packages
- [ ] 2.2 Configure signing, and verify signature checks pass on install
- [ ] 2.3 Configure bounded supervised restart with native static fallback, and verify a forced-crash test on COSMIC records the reason and stops restarting

## 3. Lifecycle verification (G8, G1)

- [ ] 3.1 Verify install leaves outputs native until opt-in, and record the result
- [ ] 3.2 Verify upgrade, rollback and uninstall preserve native settings and leave no competing surface, and record the results
- [ ] 3.3 Verify removing the applet does not stop playback, and record the result

## 4. Documentation and diagnostics

- [ ] 4.1 Write user documentation for each topic in the user-documentation requirement, and verify each procedure by following it on the test system
- [ ] 4.2 Ship the diagnostics command, and verify its output contains no home path or serial number

## 5. Security and evidence (G8)

- [ ] 5.1 Perform the MASVS 2.1.0-derived desktop profile assessment, and verify every control has a recorded result in `docs/security/masvs-desktop-profile.md`
- [ ] 5.2 Capture network traffic for a full test session, and verify no product-originated packets
- [ ] 5.3 Fill the release checklist with evidence links for G1–G11, and verify no line is empty before any release claim
