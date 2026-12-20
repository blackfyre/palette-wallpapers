# G1 test plan

This plan covers every requirement in `openspec/changes/prove-cosmic-platform-feasibility/specs/platform-integration/spec.md`. Each section gives the steps, the evidence to capture and the pass and fail criteria. G1 passes only when every section passes, including every step marked [deferred: second display]. Handover §6.1 states that source inspection, the preview window or one apparently good login cannot satisfy G1.

Inputs: `docs/g1/compatibility-matrix.md` (version set) and `docs/g1/ownership-candidates.md` (candidates and source findings).

## Markers

| Marker | Meaning |
|---|---|
| [agent] | An agent can run the step without the boss, in the boss's current session, with no change to the system. |
| [boss at desk] | The boss must be at the workstation: to log in, lock, unlock, suspend, wake, edit settings, plug cables or observe the screen. |
| [permission] | The step installs software, changes a session or replaces or shadows a binary. It runs only after the boss approves the numbered request in [Permission requests](#permission-requests). The answer is recorded there before the step runs (OpenSpec task 1.4). |
| [deferred: second display] | The step needs a second display with a scale and refresh rate different from DP-1. It runs after the boss sources one. G1 cannot pass before it runs. |
| [single display] | The step runs now, on DP-1 alone. |

## Rules for every run

1. Never kill cosmic-bg in a loop. A step that stops cosmic-bg does so once and states it.
2. Do not reboot during a run unless the step says so. Kernel 7.3.9 is installed but 7.3.8 runs, so a reboot can change the version set. If a reboot happens, record `uname -r` again and update the matrix.
3. Run ownership tests (sections R1, R3, R4 ownership parts, R5, R7) in the test account `g1test` or on a disposable install, never in the boss's main account.
4. Store evidence under `docs/g1/evidence/<step-id>/`. Each run records the date, `uname -r`, `rpm -q cosmic-session cosmic-bg cosmic-comp mesa-vulkan-drivers`, the candidate's build commit, the steps run, the observed result and any remaining limitation (handover §7).
5. Do not store personal paths, hardware serial numbers or artwork in evidence files (handover §5). Use the test pattern only.
6. If a step fails in a way that leaves the desktop without a background or with a stuck surface, stop the run and restore with the undo steps of the permission request in use.

## Test artefacts that later tasks build

The steps refer to two programs. Neither exists yet. OpenSpec tasks 2.1 to 2.3 and the candidate work in section 3 build them in a non-shipping workspace member.

- **`g1-layer-probe`** (OpenSpec task 2.1). A wgpu client that presents a test pattern on a layer surface. Required behaviour:
  - Options: `--layer bottom|background`, `--output <name>|all`, `--adapter auto|<name substring>`, `--fps <n>`, `--log <file>`.
  - The default layer is `bottom`, so the probe never competes with cosmic-bg on `Layer::Background`. Exclusive zone `-1`, keyboard interactivity `None`, empty input region, no `wl_seat` bind, no `set_show_on_lock`.
  - The test pattern shows the output name, the frame number, the logical size, the buffer size and the scale, and has a moving bar, so frozen or replayed frames are visible.
  - The log is one line per event: adapter list and selected adapter, surface format, configure (size, scale, transform), output add and remove, presented frame count per second, surface errors, Wayland protocol errors and exit code.
- **Candidate build** (OpenSpec task 3.1). A `cosmic-bg` executable for each permitted candidate, with the same logging, plus a fault-injection file `~/.config/palette-wallpapers-g1/inject`. Writing `panic`, `device-lost` or `exit0` into the file makes the renderer fail once in that way. This avoids killing processes for failure tests.

## Test account

Ownership tests need the COSMIC session start-up, but must not change the boss's main session. The plan uses a separate local account, `g1test` (permission request P1). COSMIC 1.12 starts `cosmic-bg` by name through `PATH` (`ownership-candidates.md`, "How cosmic-session starts and supervises cosmic-bg", item 6). Fedora's `/etc/skel/.bashrc` puts `~/.local/bin` first in `PATH`. A candidate build in `/home/g1test/.local/bin/cosmic-bg` therefore replaces cosmic-bg in that account's sessions only, and no distribution file changes.

greetd runs one session on VT 1. The boss must log out of the main account before logging in as `g1test`. Logging out can end processes in the main session, including agent terminals. Schedule sessions S3 and S4 for a time when the main account is not in use.

A disposable install is the alternative: a second Fedora 44 COSMIC installation on a spare disk in the same workstation, at the same version set. It is the only safe place for the package-replacement variant of candidate 2 (permission request P5).

## Execution order

Non-intrusive steps run first.

| Order | Steps | Marker | Where |
|---|---|---|---|
| 1 | A.1 | [agent] | Done on 2026-12-20 (matrix) |
| 2 | A.2 | [boss at desk] | Main account, read-only with sudo |
| 3 | R6.1 to R6.4 | [agent] | Main account, ordinary client on `Layer::Bottom` |
| 4 | R6.5 to R6.8, R4.1, R5.1 | [boss at desk] | Main account, display settings and lock |
| 5 | B.1 | [permission] [boss at desk] | Create `g1test` |
| 6 | R1, R2, R3, R4.2 to R4.4, R5.2 to R5.5, R7 for candidate 1 | [permission] [boss at desk] | `g1test` |
| 7 | Same set for candidate 2 | [permission] [boss at desk] | `g1test`, or a disposable install for the package variant |
| 8 | All steps marked [deferred: second display] | [deferred: second display] [boss at desk] | `g1test` and main account (R6 parts) |
| 9 | R8, R9 | [agent] | Decision record |

## Boss-at-desk sessions

The time per session is an estimate. It assumes that the probe and the candidate builds exist and were run by an agent before the session.

| Session | Content | Estimated time |
|---|---|---|
| S1 | A.2 (read the firmware versions and the default kernel with sudo) | 5 minutes |
| S2 | R6.5 to R6.8, R4.1, R5.1: scale, refresh and rotation changes on DP-1, cable unplug and replug, lock and unlock with the probe running | 30 minutes |
| S3 | B.1, then candidate 1 in `g1test`: install, 10 logins, panel and compositor restart, fault injection, native and managed switching, settings edits, lock, two suspends, uninstall | 90 minutes |
| S4 | Candidate 2, same content as S3 (PATH variant in `g1test`, or the package variant on a disposable install) | 90 minutes, plus about 60 minutes to set up a disposable install if P5 is approved |
| S5 | All deferred second-display steps for the remaining candidates, and the R6 second-display steps | 60 to 90 minutes, depending on the number of candidates left |

## Permission requests

Each line states what the step does, how it is undone and which steps use it. "Answer" records the boss's decision before the step runs (OpenSpec task 1.4). No request has been put to the boss yet.

| ID | Request | Undo | Used by | Answer |
|---|---|---|---|---|
| P1 | Create a local account `g1test` (`sudo useradd -m -s /bin/bash g1test`, `sudo passwd g1test`). | `sudo userdel -r g1test` after logging it out. | B.1 and all ownership steps | pending |
| P2 | Log out of the main account during S3 to S5 and log in as `g1test` at the greeter. | Log out of `g1test` and log in as the main user. | S3, S4, S5 | pending |
| P3 | Install candidate 1 as `/home/g1test/.local/bin/cosmic-bg`. This shadows `/usr/bin/cosmic-bg` in `g1test` sessions only. No root is needed after P1. | `rm /home/g1test/.local/bin/cosmic-bg` and `rm -r /home/g1test/.config/palette-wallpapers-g1`, then log out and in again. | R1 to R5, R7 (candidate 1) | pending |
| P4 | Install candidate 2 (PATH variant) the same way as P3. | Same as P3. | R1 to R5, R7 (candidate 2, PATH variant) | pending |
| P5 | Install a disposable Fedora 44 COSMIC system on a spare disk, and on it replace the `cosmic-bg` RPM with the candidate 2 package (`sudo dnf swap cosmic-bg ./<candidate>.rpm`). | `sudo dnf swap <candidate> cosmic-bg` on the disposable install, then `rpm -V cosmic-bg`. Remove the disposable install by wiping the spare disk. The main install is not touched. | R7.4 to R7.6 (package variant) | pending |
| P6 | In `g1test` sessions only, stop COSMIC processes once each for recovery tests: `pkill -x cosmic-panel` (R1.4), `pkill -x cosmic-comp` (R1.5), and one `kill -SEGV` of the candidate (R1.7). | launch-pad restarts the panel and the candidate. A cosmic-comp exit restarts the whole `g1test` session. If the session does not come back, switch to VT 2 with Ctrl+Alt+F2, log in and run `sudo systemctl restart greetd`. | R1.4, R1.5, R1.7 | pending |
| P7 | In the main account, change DP-1's scale, refresh rate and rotation with `cosmic-randr`, and unplug and replug its cable once. | Set DP-1 back to `3440x1440 --refresh 59.973 --scale 1 --transform normal`. Display settings changes are user configuration, not a session change. They are listed because they change the boss's desktop. | R6.5 to R6.8, R4.1 | pending |
| P8 | In `g1test`, suspend the machine twice (`systemctl suspend`). | Wake with a key press. | R5.4, R5.5 | pending |
| P9 | Install `wayland-utils` (provides `wayland-info`) on the main install. Optional: the registry probe in the matrix already covers it. | `sudo dnf remove wayland-utils` | A.1 re-check only | pending |

## A. Read-only probing

### A.1 Version set [agent] [single display]

Steps:

1. Run the commands listed in the "Source command" column of `docs/g1/compatibility-matrix.md`.
2. Run the registry probe from the matrix.

Evidence: the matrix itself.

Pass: every field in the matrix has a value or a stated reason and a closing step. Done on 2026-12-20. Open fields: the loaded firmware versions and the default boot kernel (A.2), and the second display (section D).

### A.2 Root-only reads [boss at desk] [single display]

Steps:

1. Run `sudo dmesg | grep -iE 'xe .*(guc|huc|dmc|gsc)'`.
2. Run `sudo grubby --default-kernel`.

Evidence: both outputs in `docs/g1/evidence/A.2/`. Update the matrix.

Pass: GuC, HuC and DMC versions and the default boot kernel are in the matrix. If the default kernel is not 7.3.8-200.fc44, record that the next reboot changes the version set.

### B.1 Create the test account [permission P1] [boss at desk]

Steps:

1. Run `sudo useradd -m -s /bin/bash g1test`.
2. Run `sudo passwd g1test`.
3. Log out of the main account (P2).
4. Log in as `g1test` with the COSMIC session.
5. In a terminal, run `tr '\0' '\n' < /proc/$(pgrep -u g1test -x cosmic-session)/environ | grep ^PATH=`.
6. Run `readlink /proc/$(pgrep -u g1test -x cosmic-bg)/exe`.

Evidence: outputs of steps 5 and 6.

Pass: `PATH` starts with `/home/g1test/.local/bin`, and cosmic-bg runs from `/usr/bin/cosmic-bg`. Fail: if `~/.local/bin` is not before `/usr/bin`, the PATH method does not work for this account. Record it, and use only the disposable install (P5) for ownership tests.

## R1. Single effective wallpaper surface owner per output

Spec scenarios: "Competing daemon rejected", "Ownership is deterministic".

Common evidence for every R1 step:

- `pgrep -a -u g1test -x cosmic-bg` and `readlink /proc/<pid>/exe`. Exactly one process, running from the candidate path.
- The candidate log: one `get_layer_surface` on `Layer::Background` per output, namespace `wallpaper`.
- A screenshot with `cosmic-screenshot --interactive=false --modal=false --notify=false --save-dir docs/g1/evidence/<step-id>/` showing the managed test pattern on each managed output, and the native wallpaper on each native output.
- `journalctl --user -b --since <step start>` filtered for `cosmic-bg`, `launch_pad` and the candidate.

Steps, per permitted candidate (run in `g1test`):

| Step | Action | Marker |
|---|---|---|
| R1.1 | Competing daemon: no run. Record in the decision record that an independent `Layer::Background` client beside cosmic-bg is rejected by §6. Each candidate's log must show that only the candidate creates `Layer::Background` surfaces. | [agent] |
| R1.2 | Install the candidate (P3 or P4). Set DP-1 to managed in the candidate's own configuration. Log out and in 10 times. After each login, capture the common evidence within 10 s and again at 60 s. | [permission] [boss at desk] [single display] |
| R1.3 | Repeat R1.2 with DP-1 native. | [permission] [boss at desk] [single display] |
| R1.4 | Panel restart: `pkill -x cosmic-panel` once. Capture the evidence before, and 10 s after the panel returns. | [permission P6] [boss at desk] [single display] |
| R1.5 | Compositor and session restart: `pkill -x cosmic-comp` once. cosmic-session restarts the session (`cosmic-session/src/comp.rs:89-104`). Capture the evidence after the session returns. | [permission P6] [boss at desk] [single display] |
| R1.6 | Output reconfiguration: change the DP-1 refresh rate and scale with `cosmic-randr mode DP-1 3440 1440 --refresh 99.982`, then `--scale 1.25`, then restore. Run each command with `--test` first. Capture the evidence after each change. | [permission] [boss at desk] [single display] |
| R1.7 | Renderer failure: write `panic`, then `device-lost`, then `exit0` into the inject file, one at a time. Then `kill -SEGV` the candidate once. After each, record the time until the background returns, what is shown in the meantime and the launch-pad back-off in the journal. | [permission P6] [boss at desk] [single display] |
| R1.8 | Repeat R1.2 with two outputs: DP-1 managed and the second display native, then the reverse. | [deferred: second display] |
| R1.9 | Repeat R1.4 to R1.7 with two outputs connected. | [deferred: second display] |

Pass:

- In every capture, exactly one candidate process exists, it owns exactly one `Layer::Background` surface per output, and each output shows the expected content.
- After a `panic`, `device-lost` or SEGV, the candidate is restarted by launch-pad or falls back in-process to native static drawing. The output is never left on a stale or competing surface.
- After `exit0`, the background is still drawn. launch-pad does not restart a successful exit (`launch-pad/src/lib.rs:483`), so a candidate that exits with code 0 and leaves no background fails.

Fail: any capture with zero or two background owners, a wrong output content, a missing background after a failure or a different result between logins.

## R2. No destructive platform workarounds

Spec scenarios: "Kill loop", "Spike needs a session change".

Steps:

| Step | Action | Marker |
|---|---|---|
| R2.1 | Review each candidate's code and start-up path. Confirm that it never signals or terminates another process, and that its ownership does not depend on cosmic-bg being stopped. | [agent] |
| R2.2 | At the end of R1.2 to R1.7, count the process starts in the candidate log (one start line per process). Also run `journalctl --user -b \| grep -c 'restarting process cosmic-bg'`. launch-pad logs this message through the `log` crate, so it may not reach the journal. If the count is 0, rely on the candidate log. | [permission] [boss at desk] [single display] |
| R2.3 | Before each [permission] step, confirm that the Answer column of [Permission requests](#permission-requests) says approved, with a date. | [agent] |

Evidence: the R2.1 review note, the R2.2 count and the permission table.

Pass: no kill in candidate code. In R2.2, the number of process starts equals the number of logins and session restarts plus the deliberate failures in R1.7, and no more. Every [permission] step that ran has an approved answer recorded before its run date.

Fail: any candidate that terminates cosmic-bg, any unexplained restart, or any intrusive step run without a recorded approval.

## R3. Native and managed mode switching

Spec scenarios: "Restore native", "Mixed outputs".

Steps (in `g1test`, per candidate):

| Step | Action | Marker |
|---|---|---|
| R3.1 | Record the native configuration: `sha256sum ~/.config/cosmic/com.system76.CosmicBackground*/v1/*` and a screenshot. | [permission] [boss at desk] [single display] |
| R3.2 | Switch DP-1 to managed. Then, in COSMIC Settings > Desktop > Wallpaper, change the native wallpaper to a solid colour. Then to a gradient. Then toggle Settings > Appearance between light and dark. | [permission] [boss at desk] [single display] |
| R3.3 | After each edit in R3.2, capture a screenshot. | [permission] [boss at desk] [single display] |
| R3.4 | Restore DP-1 to native through the candidate. Capture a screenshot. | [permission] [boss at desk] [single display] |
| R3.5 | Compare `sha256sum` of the stock keys with R3.1, allowing only the edits made in COSMIC Settings in R3.2. | [agent] |
| R3.6 | Mixed outputs: set DP-1 managed and the second display native. Edit the native wallpaper and toggle light and dark. Then swap the roles. | [deferred: second display] |

Evidence: screenshots, checksums and the candidate log.

Pass:

- While managed, native edits do not change DP-1's content and do not end managed mode (handover §2.4).
- After restore, DP-1 shows the current native setting, which is the last colour or gradient and the current light or dark mode, not a stale snapshot.
- The candidate writes nothing to `com.system76.CosmicBackground.*`.
- In R3.6, both outputs show their expected content at the same time, in both role assignments.

Fail: any of the above not met. If R3.6 cannot be met, G1 fails (spec, "Mixed outputs").

## R4. Surface does not interfere with input or layout

Spec scenarios: "Click on desktop background", "Rotated output".

Steps:

| Step | Action | Marker |
|---|---|---|
| R4.1 | With `g1-layer-probe` running on DP-1 in the main account, rotate DP-1 with `cosmic-randr mode DP-1 3440 1440 --transform rotate90`, then `normal`. Run each with `--test` first. | [permission P7] [boss at desk] [single display] |
| R4.2 | In `g1test` with the candidate managed on DP-1, click on the empty desktop, type into a focused terminal, open and maximise a window, and move a window to each screen edge. | [permission] [boss at desk] [single display] |
| R4.3 | In R4.2, capture the candidate log, which must show no `wl_seat` bind and no keyboard or pointer events. Capture the maximised window geometry with a screenshot. | [permission] [boss at desk] [single display] |
| R4.4 | Repeat R4.1 for the candidate in `g1test`, and change the scale from 1 to 1.25 and back. | [permission] [boss at desk] [single display] |
| R4.5 | With two outputs, rotate one output and change its scale. Confirm that the other output's surface is not recreated: its surface ID and frame counter continue in the log. | [deferred: second display] |
| R4.6 | Hotplug: unplug and replug the second display's cable while both outputs are managed, then while one is native. | [deferred: second display] |

Evidence: logs, screenshots and window geometry.

Pass:

- No keyboard focus moves to the surface, and keystrokes reach the focused window.
- A maximised window covers the full output, so the exclusive zone is not reserved.
- After rotation or a scale change, the surface follows the new size and transform without a restart. In R4.5 and R4.6, the other output continues.

Fail: any focus change, reserved area, wrong orientation, protocol error, or a restart of an unaffected output.

## R5. Lock screen and suspend safety

Spec scenarios: "Session locks", "Resume from suspend". Source finding: cosmic-bg marks its layer surfaces show-on-lock (`ownership-candidates.md`, "Findings that affect feasibility", item 2).

Steps:

| Step | Action | Marker |
|---|---|---|
| R5.1 | Baseline in the main account with stock cosmic-bg and the probe running on `Layer::Bottom`. Lock with `loginctl lock-session`. Note what is visible behind the lock screen: the native wallpaper, the probe, or neither. Unlock. | [boss at desk] [single display] |
| R5.2 | In `g1test` with the candidate managed on DP-1, lock with `loginctl lock-session`. Wait 60 s. Type a wrong password once, then unlock. | [permission] [boss at desk] [single display] |
| R5.3 | During R5.2, capture the candidate log: frames presented on managed surfaces while locked, input events and `set_show_on_lock` or `unset_show_on_lock` calls. The boss describes or photographs the lock screen, because the lock screen may block screenshots. | [permission] [boss at desk] [single display] |
| R5.4 | With the candidate managed, run `systemctl suspend`. Wait at least 2 minutes. Wake with a key press. | [permission P8] [boss at desk] [single display] |
| R5.5 | During R5.4, capture the scene phase before suspend and after resume, and the presented frames per second for the first 5 s after resume. Repeat R5.4 once. | [permission P8] [boss at desk] [single display] |
| R5.6 | Repeat R5.2 with one output managed and one native. | [deferred: second display] |

Evidence: logs, the boss's description or photograph, and journal entries for lock and resume.

Pass:

- While locked, the native lock screen shows and accepts the password. No animated or custom wallpaper is visible on the lock screen. Either the managed surface is hidden (`unset_show_on_lock`), or a static image is shown. The candidate receives no input.
- After resume, the phase continues from the frozen value, and the frame rate in the first 5 s does not exceed the frame cap (no replay of missed frames).

Fail: any animated or custom content visible while locked, any input reaching the candidate, a broken lock screen, or a frame burst above the cap after resume.

## R6. GPU presentation path proven on a layer surface

Spec scenarios: "Output removed during presentation", "Adapter selection on the workstation". These steps run first, because the probe is an ordinary client on `Layer::Bottom` and changes nothing on the system.

| Step | Action | Marker |
|---|---|---|
| R6.1 | Run `g1-layer-probe --output DP-1 --adapter auto --fps 30 --log <file>` for 60 s. | [agent] [single display] |
| R6.2 | Record the adapter list and the selected adapter. Run again with `--adapter llvmpipe`, and record whether presentation works and at what frame rate. | [agent] [single display] |
| R6.3 | Record same-device presentation: the adapter that renders must be the one that the compositor scans out from (`card0`, Arc Pro B50). Record the surface formats and present modes offered. | [agent] [single display] |
| R6.4 | Close the probe with SIGINT and SIGTERM, one run each. Record a clean surface destruction and exit code 0 in the log, and no protocol error. | [agent] [single display] |
| R6.5 | Fractional scale: with the probe running, run `cosmic-randr mode DP-1 3440 1440 --scale 1.25`, then `1.5`, then `1`. Run each with `--test` first. Record the logical size, buffer size and scale per configure. | [permission P7] [boss at desk] [single display] |
| R6.6 | Refresh: `cosmic-randr mode DP-1 3440 1440 --refresh 143.975`, then `59.973`. Record presentation timing before and after. | [permission P7] [boss at desk] [single display] |
| R6.7 | Rotation: as R4.1. Record the transform and buffer size per configure. | [permission P7] [boss at desk] [single display] |
| R6.8 | Output removal with one display: unplug DP-1's cable for 10 s, then replug it. Record the output removal event, the surface release, the absence of a crash or protocol error, and the surface recreation on replug. | [permission P7] [boss at desk] [single display] |
| R6.9 | Output removal with two displays: run the probe on both outputs. Unplug the second display. Record that the probe releases that surface without a crash or protocol error, and that DP-1 keeps presenting with an uninterrupted frame counter. Replug it. | [deferred: second display] |
| R6.10 | Distinct scale and refresh: run the probe on both outputs with different scales and refresh rates. Record per-output buffer size, scale and presentation rate. | [deferred: second display] |

Evidence: probe logs and screenshots in `docs/g1/evidence/R6.<n>/`.

Pass: the probe presents correctly in every step, follows every configure, releases surfaces on removal without a crash or protocol error, and the report states the selected adapter and the same-device result. If wgpu cannot do this, the report records the concrete limitation and evaluates raw Vulkan (handover §4.2).

Fail: a crash, a protocol error, wrong scaling, an unreleased surface, or a selected adapter that is not the Arc Pro B50 under `--adapter auto`.

## R7. Clean install and uninstall

Spec scenario: "Uninstall".

Steps, per candidate and per delivery variant:

| Step | Action | Marker |
|---|---|---|
| R7.1 | Before install, record `sha256sum` of the stock keys (as R3.1), `rpm -V cosmic-bg`, and a screenshot. | [permission] [boss at desk] [single display] |
| R7.2 | PATH variant: install as in P3 or P4. Log out and in. Use the candidate with DP-1 managed. | [permission] [boss at desk] [single display] |
| R7.3 | PATH variant: uninstall with the undo commands of P3 or P4. Log out and in. Capture `readlink /proc/$(pgrep -u g1test -x cosmic-bg)/exe`, `pgrep -c -u g1test -x cosmic-bg`, the checksums, `rpm -V cosmic-bg` and a screenshot. | [permission] [boss at desk] [single display] |
| R7.4 | Package variant, on the disposable install: install with P5. Use it with DP-1 managed. | [permission P5] [boss at desk] [single display] |
| R7.5 | Package variant: uninstall with the undo commands of P5. Reboot is not needed: log out and in. Capture the same evidence as R7.3, plus `rpm -q cosmic-bg`. | [permission P5] [boss at desk] [single display] |
| R7.6 | Repeat R7.3 or R7.5 with two outputs, one of them managed before uninstall. | [deferred: second display] |

Pass: after uninstall, exactly one cosmic-bg process runs from `/usr/bin/cosmic-bg`, `rpm -V cosmic-bg` reports no change, the stock keys match the pre-install checksums, each output shows the native wallpaper, and no extra wallpaper surface or candidate file remains.

Fail: any residual process, surface, file or changed stock key.

## R8. Recorded compatibility matrix and decision

Spec scenario: "Unverified release".

Steps:

1. [agent] At the start and end of each boss-at-desk session, run the A.1 commands and compare with the matrix.
2. [agent] If any version differs, stop. Record the new version set as a separate matrix column, and rerun every completed step on it.
3. [agent] In `docs/g1/decision.md` (OpenSpec task 5.1), list only the verified version sets as supported.

Evidence: the matrix and the decision record.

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
