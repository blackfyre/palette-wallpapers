# G1 decision record

**G1 is incomplete: the second-display checks have not run.** No G1 item has failed. Candidate 2 is the recommended ownership mechanism. Its use depends on the conditions in [Recommendation](#recommendation). Activation-dependent tasks in `add-gpu-renderer`, `add-background-service` and `add-release-packaging` stay blocked until G1 passes (spec, "Second-display checks not yet run").

Date: 2026-12-21. OpenSpec change `prove-cosmic-platform-feasibility`, task 5.1. Test plan: `docs/g1/test-plan.md`.

## Evidence

| Run | Date | Version set | Report | Evidence |
|---|---|---|---|---|
| Phase 1, agent-run probe steps | 2026-12-20 | Set A: kernel 7.3.8-200.fc44 | `docs/g1/phase1-report.md` | `docs/g1/evidence/phase1/` |
| S1, S2, boss-run probe steps | 2026-12-20 | Set A | `docs/g1/s1-s2-report.md` | `docs/g1/evidence/S1/`, `docs/g1/evidence/S2/` |
| S3, candidate 1, partial | 2026-12-21 | Set B: kernel 7.3.9-200.fc44 | `docs/g1/test-plan.md`, "Partial S3 result (2026-12-21)" | `docs/g1/evidence/S3/` |
| S4, candidate 2 | 2026-12-21 | Set B | `docs/g1/s4-report.md` | `docs/g1/evidence/S4/` |

Sets A and B differ only in the kernel. Both use Fedora 44, COSMIC 1.12.0-2.fc44, Mesa 26.3.2-3.fc44 and the Intel Arc Pro B50 on DP-1 (3440 × 1440, 59.973 Hz, scale 1). See `docs/g1/compatibility-matrix.md`.

## Result per G1 item

"Single display" is the result on DP-1 alone. G1 needs both columns to pass.

| Item (spec requirement) | Single display | Two outputs | Overall | Evidence |
|---|---|---|---|---|
| R1. Single effective wallpaper surface owner per output | Pass for candidate 2: one owner after the login, one `Layer::Background` surface, and in-process recovery from `device-lost`. Candidate 1: 5 of 5 managed logins with one owner. | Not run (R1.8, R1.9) | Incomplete | `s4-report.md`; `evidence/S4/cosmic-bg-candidate2-1797834814431-234223.jsonl` L1, L2, L335 to L344; `evidence/S3/login-checks-S3-*.log` |
| R2. No destructive platform workarounds | Pass. Neither candidate signals or terminates another process. The only exit is the candidate's own fatal path, `std::process::exit(1)` (`spikes/g1/candidates/g1_adapter.rs`, line 607). S4 had one candidate start for one login (R2.2). Every intrusive step had approval dated 2026-12-20 (R2.3). | Not applicable | Pass for the spike | `s4-report.md` R2.2; `test-plan.md`, "Permission requests" |
| R3. Native and managed mode switching | Pass for candidate 2: switching in both directions, native edits while managed, and restore to the current native setting. The candidate writes no stock key. | Not run (R3.6, "Mixed outputs") | Incomplete. If R3.6 fails, G1 fails. | `s4-report.md` R3.1 to R3.5 and "Stock keys"; `evidence/S4/notes.md` |
| R4. Surface does not interfere with input or layout | Pass on the evidence that remains: the candidate binds no seat, and the probe followed rotation and scale changes. The boss's input check and rotation and scale with the candidate were descoped. | Not run (R4.5, R4.6) | Incomplete | `s4-report.md` R4.3; `phase1-report.md` R4.1, R6.5, R6.7 |
| R5. Lock screen and suspend safety | Pass for candidate 2. The normal wallpaper, not the pattern, showed behind the lock screen. After resume: no frame burst and no scene-time jump. Finding F10 (rendering continues while locked) must be fixed before release. | Not run (R5.6) | Incomplete | `s4-report.md` R5.2 to R5.5, F10; `evidence/S4/notes.md` step 16 |
| R6. GPU presentation path proven on a layer surface | Pass: R6.1 to R6.8 (wgpu on `Layer::Bottom`, adapter selection, scale, refresh, rotation, cable replug). | Not run (R6.9, R6.10) | Incomplete | `phase1-report.md`; `s1-s2-report.md` |
| R7. Clean install and uninstall | Pass for the PATH variant, for both candidates: `rpm -V cosmic-bg` exit 0 before and after, one cosmic-bg from `/usr/bin/cosmic-bg` after the uninstall, and no shadow binary. The package-replacement variant of candidate 2 is unverified. | Not run (R7.6) | Incomplete | `s4-report.md` R7.1 to R7.3; `evidence/S3/rpm-V-*.txt`; `evidence/S3/stock-keys-*.txt` |
| R8. Recorded compatibility matrix and decision | The matrix records set A in full. Set B is not complete, because its firmware versions are not read. No set has all steps: the probe steps ran on set A, the ownership steps on set B. | Second display not recorded | Incomplete. No version set is declared supported. | `compatibility-matrix.md`; `evidence/*/env-start.txt` |
| R9. Stop rule when G1 fails | Not triggered. No candidate failed an item. | – | Not triggered | This record |

## Recommendation

Use **candidate 2**, a compatible cosmic-bg replacement that draws managed content on cosmic-bg's own wallpaper surface. Do not use candidate 1, the subsurface adapter.

Reasons:
- COSMIC 1.12 starts `cosmic-bg` by name and offers no configuration hook for another background component (`docs/g1/ownership-candidates.md`). Without an upstream hook, both candidates ship as a replacement cosmic-bg binary. Candidate 2 is the simpler shape of that binary, because it keeps one surface per output (boss, 2026-12-21).
- Candidate 2 passed every single-display item that S4 tested.

Conditions before activation or release:
1. **Fix F10 in our code.** Candidate 2 keeps rendering at 30 fps while the session is locked (`s4-report.md`, F10). The managed renderer must stop drawing while locked, through a lock-state check or frame-callback pacing.
2. **Run the second-display checks** (tasks 4.1 to 4.6, test-plan section D), including R3.6 "Mixed outputs". If R3.6 fails, G1 fails. Section D still repeats checks that the 2026-12-21 decision descoped for one display (R1.9), so it needs a boss decision before S5.
3. **Verify one complete version set.** Read the firmware versions under kernel 7.3.9 and rerun the probe steps on it, or rerun the ownership steps on the kernel in use (test plan R8, step 2).
4. **Make the packaging decision.** Shipping a replacement cosmic-bg binary needs a separate product or packaging decision (spec, "No destructive platform workarounds"; handover §6). The package-replacement variant is unverified.
5. **Settle the interplay with the background service.** The product service writes the stock cosmic-bg keys for still wallpapers (interim native adapter, issue #34). It was running during S3 and S4 (`s4-report.md`, F13). The design for managed and native mode under candidate 2 must decide whether that adapter stays.

## Scope decision of 2026-12-21 and items resting on vendor behaviour

On 2026-12-21 the boss removed S3 and trimmed S4 (`test-plan.md`, "Scope decision of 2026-12-21"). The following parts were not observed with a candidate. They rest on established COSMIC behaviour:

- Deterministic ownership across repeated logins, panel restart, compositor restart, display mode changes and process crashes (R1.2 to R1.7 apart from `device-lost`). cosmic-session starts `cosmic-bg` by name through `PATH`, and launch-pad restarts it after a non-zero exit (`ownership-candidates.md`, "How cosmic-session starts and supervises cosmic-bg", items 1 to 8).
- Keyboard focus and exclusive zone of cosmic-bg's stock layer surface, which candidate 2 keeps (R4.2, R4.3).
- Rotation and scale changes with the candidate active (R1.6, R4.4). The probe evidence from phase 1 covers our presentation code.
- Lock-screen input handling, including a wrong password (R5.2).

**Candidate 1** was tested in the live session only in the partial S3: the install, 5 managed logins and the uninstall. It also passed the nested smoke test in phase 1. Its lock, suspend, settings and failure behaviour is not tested.

## Remaining limitations

- G1 stays incomplete while any task in section 4 of `openspec/changes/prove-cosmic-platform-feasibility/tasks.md` is open.
- The package-replacement variant of candidate 2 is unverified. Only the PATH variant (`~/.local/bin/cosmic-bg`) ran.
- The evidence spans two kernels, and the firmware versions under 7.3.9 are not read.
- The owner check after the S4 install login is missing. The journal and the candidate log cover it (`s4-report.md`, F12).
- The R3.5 result is an inference from key content and code (`s4-report.md`, "Stock keys").
- Visual results come from the boss's descriptions. There are no photographs or screen captures.
- The component that drew the wallpaper behind the lock screen is not identified (`s4-report.md`, F11).

## Open decisions this record does not settle

- A maintained compatible cosmic-bg fork or upstream support (handover §6).
- Final package ownership and service method (handover §6.1).
- Product name, application ID and distribution channel (handover §6.1, §8).

## Licence constraint

The project licence is MIT. Any reused cosmic-bg code keeps MPL-2.0 per file. This applies to the candidates' patch to cosmic-bg 1.12.0 (`spikes/g1/candidates/cosmic-bg-1.12.0-g1.patch`, `spikes/g1/candidates/LICENSE.MPL-2.0`) and to any product code derived from it.
