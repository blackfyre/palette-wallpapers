# G1 test plan

This plan covers every requirement in `openspec/changes/prove-cosmic-platform-feasibility/specs/platform-integration/spec.md`. Each section gives the steps, the evidence to capture and the pass and fail criteria. G1 passes only when every section passes, including every step marked [deferred: second display]. Handover §6.1 states that source inspection, the preview window or one apparently good login cannot satisfy G1.

Inputs: `docs/g1/compatibility-matrix.md` (version set), `docs/g1/ownership-candidates.md` (candidates and source findings) `docs/g1/phase1-report.md` (results of the agent-run steps) `docs/g1/s1-s2-report.md` (results of sessions S1 and S2) and `docs/g1/s4-report.md` (results of session S4). Steps marked [descoped 2026-12-21] no longer run (see [Scope decision of 2026-12-21](#scope-decision-of-2026-12-21)). The boss runs the steps marked [boss runs] from `docs/g1/boss-checklist.md`.

## Markers

| Marker | Meaning |
|---|---|
| [agent] | An agent can run the step in the boss's current session without the boss. |
| [boss runs] | Only the boss runs the step, at the desk, from `docs/g1/boss-checklist.md`. The step logs out, logs in, stops cosmic-comp or cosmic-panel, suspends, locks the session or needs the boss's hands. Logging out, stopping cosmic-comp or cosmic-panel, and suspending also end the agent harness, so agents never run these steps. |
| [permission Pn] | The step uses an approved request from [Permission requests](#permission-requests). The boss answered all requests on 2026-12-20 (OpenSpec task 1.4). |
| [deferred: second display] | The step needs a second display with a scale and refresh rate different from DP-1. It runs after the boss sources one. G1 cannot pass before it runs. |
| [single display] | The step runs now, on DP-1 alone. |
| [descoped 2026-12-21] | The boss removed the step from the live sessions on 2026-12-21. The step text stays for reference. The requirement it tested does not change. |

## Rules for every run

1. Never kill cosmic-bg in a loop. A step that stops a cosmic-bg process does so once and states it.
2. Do not reboot during a run unless the step says so. Kernel 7.3.9 is installed but 7.3.8 runs, so a reboot can change the version set. If a reboot happens, record `uname -r` again and update the matrix.
3. Ownership tests (sections R1, R3, R5.2 to R5.5 and R7) run in the boss's own account. The candidate shadows `/usr/bin/cosmic-bg` through `~/.local/bin/cosmic-bg` (permission P4. P3 is unused, because S3 was removed). There is no test account and no disposable install (boss, 2026-12-20).
4. Every candidate installation has a one-line undo printed beside it: `rm ~/.local/bin/cosmic-bg`, then log out and log in again.
5. Store evidence under `docs/g1/evidence/<session-id>/` with `spikes/g1/scripts/g1-collect.sh`. Each session records the date, the version set (`g1-env.sh`), the candidate's build commit, the steps run, the observed result and any remaining limitation (handover §7).
6. Do not store personal paths, hardware serial numbers or artwork in evidence files (handover §5). `g1-collect.sh` replaces the home directory, the user name and the host name. Use the test pattern only.
7. If a step leaves the desktop without a background or with a stuck surface, stop the run and use the step's undo.
8. `cosmic-randr mode … --test` applied the change on this system in phase 1 (`docs/g1/phase1-report.md`, finding F1). Treat `--test` as an apply. Every display change has the restore command as its undo.
9. Before any stock-key checksum (R3.1, R3.5, R7.1, R7.3, R7.6), stop `palette-wallpapers.service`, or record `systemctl --user is-active palette-wallpapers.service` with the checksums. The service writes these keys (`s4-report.md`, F13).

## Test artefacts

Both exist on `main` in `spikes/g1/`, a separate non-shipping Cargo workspace (toolchain 1.100.1). Its dependencies do not enter the product's `Cargo.lock`.

- **`g1-layer-probe`** (OpenSpec task 2.1, `spikes/g1/crates/g1-layer-probe`). A wgpu client that presents a test pattern on a layer surface.
  - Options: `--layer bottom|background`, `--output <name>|all`, `--adapter auto|<name substring>`, `--fps <n>`, `--duration <s>`, `--pace callback|timer`.
  - The default layer is `bottom`, so the probe never competes with cosmic-bg on `Layer::Background`. Exclusive zone `-1`, keyboard interactivity `None`, empty input region, no `wl_seat` bind, no `set_show_on_lock`.
  - `--pace callback` renders on `wl_surface.frame` callbacks. `--pace timer` renders from a timer at `--fps`.
  - The test pattern has a hue per output, an 8-pixel white border at the buffer edge, a yellow bar that crosses the output every 4 s, and 24 squares that show the frame number in binary. Names and sizes are in the log, not on screen.
  - If the compositor sends no new `preferred_scale` after a scale change, the probe derives the scale from the mode and the logical size and logs `scale_mismatch` (phase-1 finding F2).
- **Candidates** (OpenSpec task 3.1). `spikes/g1/candidates/build.sh` patches upstream cosmic-bg 1.12.0 (commit `54c39c4f`) and builds two executables:
  - `cosmic-bg-candidate1`: an isolated adapter that presents the GPU pattern on a `wl_subsurface` above cosmic-bg's own layer surface, with an empty input region.
  - `cosmic-bg-candidate2`: the compatible-replacement shape. It presents the GPU pattern on cosmic-bg's layer surface itself and skips the stock shm drawing for that surface.
  - In both, the stock native code path is unchanged, and the stock keys `com.system76.CosmicBackground.*` are never written. Managed outputs get `unset_show_on_lock`. Native outputs keep `set_show_on_lock`.
  - Control file `~/.config/palette-wallpapers-g1/managed`: one output name per line, or `all`. Absent or empty means native. The candidate reads it every second.
  - Fault-injection file `~/.config/palette-wallpapers-g1/inject`, read and deleted every second. `panic` panics (exit code 101). `device-lost` releases the GPU, shows native and retries once after 5 s. `exit0` runs the fatal path, which exits with code 1, because launch-pad does not restart a process that exits with code 0. This avoids killing processes for failure tests.
- **Evidence.** The probe and the candidates write JSON lines to `~/.local/state/palette-wallpapers-g1/`, and mirror each line to stderr with the prefix `G1 `. The directory survives logouts and compositor restarts. `spikes/g1/scripts/g1-collect.sh start|end <session-id>` collects the logs, a filtered user journal, the version set and a summary into `docs/g1/evidence/<session-id>/`.

## Candidate deployment

COSMIC 1.12 starts `cosmic-bg` by name through `PATH` (`ownership-candidates.md`, "How cosmic-session starts and supervises cosmic-bg", item 6). In the boss's running session, the `PATH` of `cosmic-session` starts with `~/.local/bin`. A candidate copied to `~/.local/bin/cosmic-bg` therefore replaces cosmic-bg in the boss's next session. No distribution file changes, and no root is needed.

This affects the boss's real session. Only the boss installs it, as a checklist step, with the undo beside it: `rm ~/.local/bin/cosmic-bg`, then log in again.

The package-replacement variant of candidate 2 (an RPM that replaces `cosmic-bg`) is not tested. It would need a disposable install, which the boss declined on 2026-12-20. The decision record must state that this delivery variant is unverified.

## Scope decision of 2026-12-21

On 2026-12-21 the boss removed session S3 and trimmed S4 to one short session for candidate 2. Reason (boss): about half of the S3 and S4 checks re-tested established COSMIC behaviour, not our code. Without an upstream configuration hook, both candidates ship as a replacement cosmic-bg binary, so candidate 2 is the realistic delivery route.

The requirements in the spec do not change. The descoped steps keep their text below, marked [descoped 2026-12-21].

| Descoped | Vendor behaviour it re-tested |
|---|---|
| The rest of S3: candidate 1 in the live session | None. Candidate 2 is the delivery route. Part of S3 ran before the descope (see [Partial S3 result](#partial-s3-result-2026-12-21)). |
| R1.2, R1.3: 10 managed and 10 native logins | Login supervision: cosmic-session starts `cosmic-bg` by name through `PATH`. |
| R1.4: panel restart | launch-pad restarts. |
| R1.5: compositor restart | Compositor restart: cosmic-session restarts the session. |
| R1.6, R4.4: refresh, scale and rotation with `cosmic-randr` under the candidate | Display mode changes. |
| R1.7: `panic`, `exit0` and SEGV | launch-pad restarts. `device-lost` stays, because it exercises our fallback code. |
| R4.2 and the boss's part of R4.3: click, type, maximise | Candidate 2 keeps cosmic-bg's stock layer surface and input settings. The step is not in the trimmed S4. |
| R5.2: the wrong password | The lock screen is vendor code. |
| R5.5: the second suspend | Repeat of the same check. |

Evidence that each G1 requirement now rests on, on the single display:

| Requirement | Evidence from our code (S4, unless stated) | Rests on vendor behaviour, not observed with a candidate |
|---|---|---|
| R1. Single owner | One login with the owner check (S4 step 7). The candidate log: one `layer_created` per output per start (R1.1). Recovery from `device-lost` (S4 step 22). | Deterministic ownership across repeated logins, panel restart, compositor restart, display changes and process crashes. Source: `ownership-candidates.md`, "How cosmic-session starts and supervises cosmic-bg", items 1 to 8. |
| R2. No destructive workarounds | R2.1 code review, R2.2 count from S4, R2.3 permission table. | – |
| R3. Mode switching | S4 steps 8 to 15, and the stock-key checksums (R3.1, R3.5). | – |
| R4. Input and layout | The candidate log `seat_bound: false` (R4.3). Probe rotation and scale on `Layer::Bottom` in phase 1 (R4.1, R6.5, R6.7). | Keyboard focus and exclusive zone of cosmic-bg's stock layer surface, which candidate 2 keeps. Rotation and scale with the candidate active. |
| R5. Lock and suspend | S2 baseline (R5.1). S4 lock (steps 16 to 18) and one suspend (steps 19 to 21). | Lock screen input handling, including a wrong password. |
| R6. GPU presentation | Phase 1 and S2, unchanged. | – |
| R7. Install and uninstall | S4 steps 2, 3 and 23 to 27, PATH variant only. | – |

### Partial S3 result (2026-12-21)

The boss ran part of S3 on 2026-12-21, from 05:45 to 07:13 (UTC+1), before the descope. Evidence: `docs/g1/evidence/S3/`. There are no boss notes (`notes.md`), so nothing visual was recorded.

- Version set: kernel `7.3.9-200.fc44.x86_64`, not the 7.3.8 of phase 1, S1 and S2. The COSMIC, Mesa and firmware packages match the matrix (`env-start.txt`, `env-end.txt`).
- R7.1: `rpm -V cosmic-bg` exited 0, and the stock-key checksums were recorded. Pass.
- Install (R7.2): `g1-login-check.sh S3-install` showed `processes=1 exe=~/.local/bin/cosmic-bg` twice.
- R1.2 for candidate 1: 5 of 5 logins with DP-1 managed had one owner. Every check showed `processes=1 exe=~/.local/bin/cosmic-bg` twice. The journal shows 7 cosmic-session starts in total: the install login, 5 managed logins and the uninstall login. Checks `S3-managed-5` to `S3-managed-10` ran within 81 s (07:09:32 to 07:10:53) in the same session, with the same candidate process (pid 175844), so they count as one login, not six.
- The candidate logs: 6 starts, one per login with the candidate installed. Each start has one `layer_created` on `Layer::Background`, namespace `wallpaper`, and `seat_bound: false` (R1.1, R4.3). Each managed start called `show_on_lock` with `show: false`. No error-like events.
- R7.3: after the uninstall, `g1-login-check.sh S3-uninstalled` showed `processes=1 exe=/usr/bin/cosmic-bg` twice. `rpm -V cosmic-bg` exited 0. The stock-key checksums match the ones from before the install. Pass.
- Not run: R1.3 to R1.7, R3, R4.2, R4.4 and R5 for candidate 1.
- The stock-key files had the home directory replaced with `~` before the commit (rule 6). The other files are unchanged copies.

The decision record (R8, R9) must state that candidate 1 was tested in the live session only in this partial S3, and which items rest on vendor behaviour.

The second-display steps in section D still repeat descoped single-display steps (R1.9 repeats R1.4 to R1.7). The 2026-12-21 decision covers S3 and S4 only, so section D needs a boss decision before S5.

## Execution order

| Order | Steps | Marker | Where | State |
|---|---|---|---|---|
| 1 | A.1 | [agent] | Matrix | Done 2026-12-20 |
| 2 | R6.1 to R6.7, R4.1 | [agent] [permission P7] | Boss's session, probe on `Layer::Bottom` | Done 2026-12-20 (phase 1) |
| 3 | Candidate builds and nested smoke tests | [agent] | Nested cosmic-comp with temporary configuration | Done 2026-12-20 (phase 1) |
| 4 | A.2 | [boss runs] | Session S1 | Done 2026-12-20 |
| 5 | R6.8, R6.1 visual check, R5.1 | [boss runs] | Session S2 | Done 2026-12-20 |
| 6 | R1, R2.2, R3, R4.2 to R4.4, R5.2 to R5.5, R7 for candidate 1 | [boss runs] [permission P2, P3, P6, P8] | Session S3 | Partly run, then removed 2026-12-21 (boss): R7.1, R1.2 (5 logins), R7.3 |
| 7 | R1.1, R1.7 (`device-lost` only), R2.2, R3.1 to R3.5, R4.3 (log only), R5.2 to R5.5, R7.1 to R7.3 for candidate 2 | [boss runs] [permission P2, P4, P8] | Session S4 | Run 2026-12-21. Results in `docs/g1/s4-report.md`. All in-scope items pass. R3.5 rests on an inference from key content (`s4-report.md`, "Stock keys"). |
| 8 | All steps marked [deferred: second display] | [deferred: second display] [boss runs] | Session S5 | Deferred |
| 9 | R8, R9 | [agent] | Decision record | Written 2026-12-21: G1 incomplete (`docs/g1/decision.md`) |

## Boss-run sessions

The times are estimates for the boss at the desk. They assume an agent built the probe and the candidates before the session. The exact steps are in `docs/g1/boss-checklist.md`.

| Session | Content | Estimated time |
|---|---|---|
| S1 | A.2: read the firmware versions and the default kernel with sudo | 5 minutes |
| S2 | R6.1 visual check, R6.6 frame-callback timing, R6.8 cable unplug and replug, R5.1 lock and unlock, all with the probe running | 20 minutes |
| S3 | Partly run on 2026-12-21 before the boss removed it: install, R1.2 for candidate 1 at 5 of 5 managed logins, R7.1 and R7.3 clean, no boss notes. See [Partial S3 result](#partial-s3-result-2026-12-21). | about 90 minutes, as run |
| S4 | Candidate 2: install, one login with an owner check, native and managed switching, one native settings edit and a light/dark switch while managed, lock, one suspend, one injected device loss, uninstall | about 35 minutes |
| S5 | All deferred second-display steps for the remaining candidates, and the R6 second-display steps | 60 to 90 minutes, depending on the number of candidates left |

## Permission requests

The boss answered on 2026-12-20. Removed requests keep their IDs, so references stay stable.

| ID | Request | Undo | Used by | Answer |
|---|---|---|---|---|
| P1 | Create a local test account. | – | – | Removed. No test account: everything runs in the boss's own account (boss, 2026-12-20). |
| P2 | Log out of and in to the boss's own account during S3 and S4. | Log in again. | S4 (S3 removed 2026-12-21) | Approved 2026-12-20, [boss runs] only. Logging out ends the agent harness. |
| P3 | Install candidate 1 as `~/.local/bin/cosmic-bg` in the boss's own account. This shadows `/usr/bin/cosmic-bg` in his sessions. | `rm ~/.local/bin/cosmic-bg`, then log out and log in. Also `rm -r ~/.config/palette-wallpapers-g1`. | Unused: S3 removed 2026-12-21 | Approved 2026-12-20, [boss runs] only, undo printed beside the step. |
| P4 | Install candidate 2 the same way as P3. | Same as P3. | R1 to R5, R7 (candidate 2) | Approved 2026-12-20, [boss runs] only, undo printed beside the step. |
| P5 | Disposable Fedora install for the package variant of candidate 2. | – | – | Removed. Not allowed and not needed (boss, 2026-12-20). |
| P6 | Stop COSMIC processes once each for recovery tests in the boss's own session: `pkill -x cosmic-panel` (R1.4), `pkill -x cosmic-comp` (R1.5), and one `kill -SEGV` of the candidate (R1.7). | launch-pad restarts the panel and the candidate. A cosmic-comp exit restarts the session. If the session does not come back, switch to VT 2 with Ctrl+Alt+F2, log in, run `rm ~/.local/bin/cosmic-bg`, then `sudo systemctl restart greetd`. | Unused: R1.4, R1.5 and the SEGV in R1.7 descoped 2026-12-21 | Approved 2026-12-20, [boss runs] only. These steps end the agent harness. |
| P7 | Change DP-1's scale, refresh rate and rotation with `cosmic-randr`, and unplug and replug its cable once. | `cosmic-randr mode DP-1 3440 1440 --refresh 59.973 --scale 1 --transform normal` | R6.5 to R6.8, R4.1, R1.6, R4.4 | Approved 2026-12-20. Agents ran the scale, refresh and rotation changes in phase 1 and restored DP-1. The cable replug is [boss runs]. |
| P8 | Suspend the machine twice (`systemctl suspend`). | Wake with a key press. | R5.4, R5.5 (once, in S4, since 2026-12-21) | Approved 2026-12-20, [boss runs] only. Suspend ends the agent harness. |
| P9 | Install `wayland-utils`. | – | – | Removed. Not needed (boss, 2026-12-20). The registry probe in the matrix covers it. |

## A. Read-only probing

### A.1 Version set [agent] [single display]

Steps:

1. Run the commands listed in the "Source command" column of `docs/g1/compatibility-matrix.md`.
2. Run the registry probe from the matrix.

Evidence: the matrix itself. `spikes/g1/scripts/g1-env.sh` prints the version set at the start and end of each session.

Pass: every field in the matrix has a value or a stated reason and a closing step. Done on 2026-12-20. Open fields: the loaded firmware versions and the default boot kernel (A.2), and the second display (section D).

### A.2 Root-only reads [boss runs] [single display]

Steps: session S1 in `docs/g1/boss-checklist.md`.

Evidence: both outputs in `docs/g1/evidence/S1/`. Update the matrix.

Pass: GuC, HuC and DMC versions and the default boot kernel are in the matrix. If the default kernel is not 7.3.8-200.fc44, record that the next reboot changes the version set.

Result (S1, 2026-12-20): pass. DMC v2.6, GuC 70.83.0 on GT0 and GT1, HuC 8.2.10. The default boot kernel is 7.3.9-200.fc44, so the next reboot changes the version set. Both are in the matrix.

### B.1 PATH order in the boss's session [agent]

Steps:

1. Run `tr '\0' '\n' < /proc/$(pgrep -u "$USER" -x cosmic-session)/environ | grep ^PATH=`.
2. Run `readlink /proc/$(pgrep -u "$USER" -x cosmic-bg)/exe`.

Evidence: recorded in `ownership-candidates.md`, item 6. Each candidate also logs `path_local_bin_first` at start.

Pass: `PATH` has `~/.local/bin` before `/usr/bin`, and cosmic-bg runs from `/usr/bin/cosmic-bg` before any candidate is installed. Observed on 2026-12-20. Fail: if `~/.local/bin` is not before `/usr/bin`, the PATH method does not work. Record it and stop the ownership tests.

## R1. Single effective wallpaper surface owner per output

Spec scenarios: "Competing daemon rejected", "Ownership is deterministic".

Common evidence for every R1 step:

- `spikes/g1/scripts/g1-env.sh`: exactly one `cosmic-bg` process, running from `~/.local/bin/cosmic-bg`.
- The candidate log: one `layer_created` on `Layer::Background`, namespace `wallpaper`, per output, per process start.
- The boss's observation of the screen: the test pattern on each managed output and the native wallpaper on each native output. A screenshot is optional, because it captures the boss's windows.
- The user journal, collected by `g1-collect.sh`.

Steps, per candidate, in the boss's own account:

| Step | Action | Marker |
|---|---|---|
| R1.1 | Competing daemon: no run. Record in the decision record that an independent `Layer::Background` client beside cosmic-bg is rejected by §6. Each candidate's log must show that only the candidate creates `Layer::Background` surfaces. | [agent]. Since 2026-12-21, from the candidate 2 log of S4 only. |
| R1.2 | Install the candidate (P3 or P4). Set DP-1 to managed in the candidate's control file. Log out and in 10 times. After each login, capture the common evidence within 10 s and again at 60 s. | [descoped 2026-12-21]. S4 has one login with the candidate, checked by `g1-login-check.sh S4-install`. |
| R1.3 | Repeat R1.2 with DP-1 native. | [descoped 2026-12-21] |
| R1.4 | Panel restart: `pkill -x cosmic-panel` once. Capture the evidence before, and 10 s after the panel returns. | [descoped 2026-12-21] |
| R1.5 | Compositor and session restart: `pkill -x cosmic-comp` once. cosmic-session restarts the session (`cosmic-session/src/comp.rs:89-104`). Capture the evidence after the session returns. | [descoped 2026-12-21] |
| R1.6 | Output reconfiguration: change DP-1 to 99.982 Hz, then to scale 1.25, then restore. Capture the evidence after each change. | [descoped 2026-12-21] |
| R1.7 | Renderer failure: write `panic`, then `device-lost`, then `exit0` into the inject file, one at a time. Then `kill -SEGV` the candidate once. After each, record the time until the background returns, what is shown in the meantime and the launch-pad back-off in the journal. | [boss runs] [single display] for `device-lost` only (S4 step 22). `panic`, `exit0` and SEGV [descoped 2026-12-21]. |
| R1.8 | Repeat R1.2 with two outputs: DP-1 managed and the second display native, then the reverse. | [deferred: second display] |
| R1.9 | Repeat R1.4 to R1.7 with two outputs connected. | [deferred: second display]. Not changed by the 2026-12-21 decision, which covers S3 and S4 only. Needs a boss decision before S5. |

Pass:

- In every capture, exactly one candidate process exists, it owns exactly one `Layer::Background` surface per output, and each output shows the expected content.
- After a `panic` or SEGV, launch-pad restarts the candidate (descoped 2026-12-21). After `device-lost`, the candidate falls back in-process to native static drawing and retries once. The output is never left on a stale or competing surface.
- After `exit0` (descoped 2026-12-21), the candidate exits with a non-zero code and launch-pad restarts it, so the background is drawn again. A candidate that exits with code 0 and leaves no background fails (`launch-pad/src/lib.rs:483`).

Fail: any capture with zero or two background owners, a wrong output content, a missing background after a failure or a different result between logins.

## R2. No destructive platform workarounds

Spec scenarios: "Kill loop", "Spike needs a session change".

| Step | Action | Marker |
|---|---|---|
| R2.1 | Review each candidate's code and start-up path. Confirm that it never signals or terminates another process, and that its ownership does not depend on cosmic-bg being stopped. | [agent] |
| R2.2 | At the end of S4, count the process starts (`start` records) in the candidate logs. Also count `restarting process cosmic-bg` in the journal. launch-pad logs this message through the `log` crate, so it may not reach the journal. If the count is 0, rely on the candidate logs. | [agent], after S4 |
| R2.3 | Before each [boss runs] step, confirm that the Answer column of [Permission requests](#permission-requests) says approved, with a date. | [agent] |

Evidence: the R2.1 review note, the R2.2 count and the permission table.

Pass: no kill in candidate code. In R2.2, the number of process starts equals the number of logins with the candidate installed (one in S4), and no more. `device-lost` recovers in-process and adds no start. Every step that needed permission has an approved answer recorded before its run date.

Fail: any candidate that terminates cosmic-bg, any unexplained restart, or any intrusive step run without a recorded approval.

## R3. Native and managed mode switching

Spec scenarios: "Restore native", "Mixed outputs".

Steps (boss's own account, per candidate):

| Step | Action | Marker |
|---|---|---|
| R3.1 | Record the native configuration: `sha256sum ~/.config/cosmic/com.system76.CosmicBackground*/v1/*`. | [boss runs] [single display] |
| R3.2 | Switch DP-1 to managed. Then, in COSMIC Settings > Desktop > Wallpaper, change the native wallpaper to a solid colour. Then to a gradient. Then toggle Settings > Appearance between light and dark. | [boss runs] [single display]. Since 2026-12-21, one change to a solid colour or a gradient, then the light/dark toggle (S4 steps 11 and 12). |
| R3.3 | After each edit in R3.2, note what DP-1 shows. | [boss runs] [single display] |
| R3.4 | Restore DP-1 to native through the candidate's control file. Note what DP-1 shows. | [boss runs] [single display] |
| R3.5 | Compare `sha256sum` of the stock keys with R3.1, allowing only the edits made in COSMIC Settings in R3.2. | [agent] |
| R3.6 | Mixed outputs: set DP-1 managed and the second display native. Edit the native wallpaper and toggle light and dark. Then swap the roles. | [deferred: second display] |

Evidence: the boss's notes, checksums and the candidate log.

Pass:

- While managed, native edits do not change DP-1's content and do not end managed mode (handover §2.4).
- After restore, DP-1 shows the current native setting, which is the last colour or gradient and the current light or dark mode, not a stale snapshot.
- The candidate writes nothing to `com.system76.CosmicBackground.*`.
- In R3.6, both outputs show their expected content at the same time, in both role assignments.

Fail: any of the above not met. If R3.6 cannot be met, G1 fails (spec, "Mixed outputs").

## R4. Surface does not interfere with input or layout

Spec scenarios: "Click on desktop background", "Rotated output".

| Step | Action | Marker |
|---|---|---|
| R4.1 | With `g1-layer-probe` running on DP-1, rotate DP-1 to `rotate90`, then back to `normal`. | [agent] [permission P7] [single display]. Done in phase 1. |
| R4.2 | With the candidate managed on DP-1, click on the empty desktop, type into a focused terminal, open and maximise a window, and move a window to each screen edge. | [descoped 2026-12-21] |
| R4.3 | In R4.2, the candidate log must show `seat_bound: false`. The boss notes whether the maximised window covers the full output. | [agent], log part only, from the S4 log. The boss's observation is [descoped 2026-12-21]. |
| R4.4 | Repeat R4.1 for the candidate, and change the scale from 1 to 1.25 and back. | [descoped 2026-12-21] |
| R4.5 | With two outputs, rotate one output and change its scale. Confirm that the other output's surface is not recreated: its surface ID and frame counter continue in the log. | [deferred: second display] |
| R4.6 | Hotplug: unplug and replug the second display's cable while both outputs are managed, then while one is native. | [deferred: second display] |

Evidence: logs and the boss's notes.

Pass:

- No keyboard focus moves to the surface, and keystrokes reach the focused window.
- A maximised window covers the full output, so no exclusive zone is reserved.
- After rotation or a scale change, the surface follows the new size and transform without a restart. In R4.5 and R4.6, the other output continues.

Fail: any focus change, reserved area, wrong orientation, protocol error, or a restart of an unaffected output.

## R5. Lock screen and suspend safety

Spec scenarios: "Session locks", "Resume from suspend". Source finding: cosmic-bg marks its layer surfaces show-on-lock (`ownership-candidates.md`, "Findings that affect feasibility", item 2).

| Step | Action | Marker |
|---|---|---|
| R5.1 | Baseline with stock cosmic-bg and the probe running on `Layer::Bottom`. Lock with `loginctl lock-session`. Note what is visible behind the lock screen: the native wallpaper, the probe, or neither. Unlock. | [boss runs] [single display]. Done in S2: the stock wallpaper was visible behind the lock screen, and the probe was not. This confirms that cosmic-bg's surfaces are show-on-lock. R5.2 and R5.3 must show that a managed candidate unsets show-on-lock or presents a static image while locked. |
| R5.2 | With the candidate managed on DP-1, lock with `loginctl lock-session`. Wait 60 s. Type a wrong password once, then unlock. | [boss runs] [single display]. The wrong password is [descoped 2026-12-21]. |
| R5.3 | During R5.2, the candidate log records `show_on_lock` calls and frames presented while locked. The boss describes or photographs the lock screen, because the lock screen may block screenshots. | [boss runs] [single display] |
| R5.4 | With the candidate managed, run `systemctl suspend`. Wait at least 2 minutes. Wake with a key press. | [boss runs] [permission P8] [single display] |
| R5.5 | During R5.4, the candidate log records `scene_time_s` before suspend and after resume, and the frames per second in the first seconds after resume. Repeat R5.4 once. | [boss runs] [permission P8] [single display]. The repeat is [descoped 2026-12-21]. |
| R5.6 | Repeat R5.2 with one output managed and one native. | [deferred: second display] |

Evidence: logs, the boss's description or photograph, and journal entries for lock and resume.

Pass:

- While locked, the native lock screen shows and accepts the password. No animated or custom wallpaper is visible on the lock screen. The candidate receives no input.
- After resume, `scene_time_s` continues from the value before suspend (CLOCK_MONOTONIC stops in suspend, while `boot_ms` in each record includes it), and the frame rate does not exceed the 30 fps cap (no replay of missed frames).

Fail: any animated or custom content visible while locked, any input reaching the candidate, a broken lock screen, or a frame burst above the cap after resume.

## R6. GPU presentation path proven on a layer surface

Spec scenarios: "Output removed during presentation", "Adapter selection on the workstation". The probe is an ordinary client on `Layer::Bottom` and changes nothing on the system.

| Step | Action | Marker |
|---|---|---|
| R6.1 | Run `g1-layer-probe --output DP-1 --adapter auto --fps 30 --pace timer --duration 60`. | [agent] [single display]. Done in phase 1. The visual check passed in S2. |
| R6.2 | Record the adapter list and the selected adapter. Run again with `--adapter llvmpipe`, and record whether presentation works and at what frame rate. | [agent] [single display]. Done in phase 1. |
| R6.3 | Record same-device presentation: the adapter that renders must be the one that the compositor scans out from (`card0`, Arc Pro B50). Record the surface formats and present modes offered. | [agent] [single display]. Done in phase 1. |
| R6.4 | Close the probe with SIGINT and SIGTERM, one run each. Record a clean surface release and exit code 0, and no protocol error. | [agent] [single display]. Done in phase 1. |
| R6.5 | Fractional scale: with the probe running, set DP-1 to scale 1.25, then 1.5, then 1. Record the logical size, buffer size and scale per configure. | [agent] [permission P7] [single display]. Done in phase 1. |
| R6.6 | Refresh: set DP-1 to 143.975 Hz, then 59.973 Hz. Record presentation timing before and after. | [agent] [permission P7] [single display]. Done in phase 1 with timer pacing. Done in S2 with frame-callback pacing: 60, then 144, then 60 callbacks per second. |
| R6.7 | Rotation: as R4.1. Record the transform and buffer size per configure. | [agent] [permission P7] [single display]. Done in phase 1. |
| R6.8 | Output removal with one display: unplug DP-1's cable for 10 s, then replug it. Record the output removal event, the surface release, the absence of a crash or protocol error, and the surface recreation on replug. | [boss runs] [permission P7] [single display]. Done in S2. |
| R6.9 | Output removal with two displays: run the probe on both outputs. Unplug the second display. Record that the probe releases that surface without a crash or protocol error, and that DP-1 keeps presenting with an uninterrupted frame counter. Replug it. | [deferred: second display] |
| R6.10 | Distinct scale and refresh: run the probe on both outputs with different scales and refresh rates. Record per-output buffer size, scale and presentation rate. | [deferred: second display] |

Evidence: probe logs in `docs/g1/evidence/phase1/` and `docs/g1/evidence/S2/`. Results: `docs/g1/phase1-report.md` and `docs/g1/s1-s2-report.md`. R6.1 to R6.8 passed on the single display.

Pass: the probe presents correctly in every step, follows every configure, releases surfaces on removal without a crash or protocol error, and the report states the selected adapter and the same-device result. If wgpu cannot do this, the report records the concrete limitation and evaluates raw Vulkan (handover §4.2).

Fail: a crash, a protocol error, wrong scaling, an unreleased surface, or a selected adapter that is not the Arc Pro B50 under `--adapter auto`.

## R7. Clean install and uninstall

Spec scenario: "Uninstall". Only the PATH variant runs. The package variant is not tested (see [Candidate deployment](#candidate-deployment)).

| Step | Action | Marker |
|---|---|---|
| R7.1 | Before install, record `sha256sum` of the stock keys (as R3.1) and `rpm -V cosmic-bg`. | [boss runs] [single display] |
| R7.2 | Install as in P3 or P4. Log out and in. Use the candidate with DP-1 managed. | [boss runs] [single display] |
| R7.3 | Uninstall with the undo of P3 or P4. Log out and in. Capture `g1-env.sh` (one cosmic-bg from `/usr/bin/cosmic-bg`, no shadow binary), the checksums and `rpm -V cosmic-bg`. | [boss runs] [single display] |
| R7.6 | Repeat R7.3 with two outputs, one of them managed before uninstall. | [deferred: second display] |

Pass: after uninstall, exactly one cosmic-bg process runs from `/usr/bin/cosmic-bg`, `rpm -V cosmic-bg` reports no change, the stock keys match the pre-install checksums, each output shows the native wallpaper, and no extra wallpaper surface or candidate file remains.

Fail: any residual process, surface, file or changed stock key.

## R8. Recorded compatibility matrix and decision

Spec scenario: "Unverified release".

Steps:

1. [agent] At the start and end of each session, `g1-collect.sh` runs `g1-env.sh`. Compare its output with the matrix.
2. [agent] If any version differs, stop. Record the new version set as a separate matrix column, and rerun every completed step on it.
3. [agent] In `docs/g1/decision.md` (OpenSpec task 5.1), list only the verified version sets as supported.

Pass: every result in the decision record names the exact version set it ran on, and only fully verified sets are declared supported. The second display's model, mode, scale and refresh are recorded in the matrix after section D runs.

Fail: any result without a version set, or support declared for a set with an open or failed step.

## R9. Stop rule when G1 fails

Spec scenario: "No viable mechanism".

Steps:

1. [agent] After all sections ran, list each candidate with pass or fail per section, including the deferred steps.
2. [agent] If every candidate fails at least one item, write "G1 failed" in `docs/g1/decision.md`. Mark the activation-dependent tasks in `add-gpu-renderer`, `add-background-service` and `add-release-packaging` as blocked.
3. [agent] If deferred steps have not run, write "G1 incomplete: second-display checks not run" instead of a pass.

Pass: the decision record states pass, fail or incomplete according to these rules, and cites the evidence files.

## D. Second-display checks

These steps are listed in their sections and repeated here, so they can be run as one session (S5) when the second display arrives: R1.8, R1.9, R3.6, R4.5, R4.6, R5.6, R6.9, R6.10, R7.6.

Preparation:

1. Connect the second display.
2. Record its model, connector, mode, refresh rate and scale with `cosmic-randr list`.
3. Set its scale and refresh rate so that both differ from DP-1.
4. Add it to the matrix.

G1 cannot pass until these steps have passed for the selected candidate.
