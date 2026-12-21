# G1 session S4 report: candidate 2 in the boss's session

The boss ran S4 on 2026-12-21 in his own session, from `docs/g1/boss-checklist.md`. The session record ran from 06:30:43 to 06:43:32 UTC (07:30:43 to 07:43:32 local, UTC+1). Times below are local. G1 stays incomplete: the second-display steps (S5) have not run, and some S4 results need the boss's observations (see [Observations needed from the boss](#observations-needed-from-the-boss)).

- **Version set:** kernel `7.3.9-200.fc44.x86_64`, as in the partial S3. COSMIC 1.12.0-2.fc44, Mesa 26.3.2-3.fc44. `env-start.txt` and `env-end.txt` differ only in the date and the stock cosmic-bg pid.
- **Build:** candidate 2 from `main` at `2af9f78`.
- **Evidence:** `docs/g1/evidence/S4/`. `summary.md` is the generated summary. `notes.md` holds the boss's observations. The home directory is replaced with `~` in the two `stock-keys-*.txt` files. The other files are unchanged copies.
- **Log references:** `Ln` is line n of `cosmic-bg-candidate2-1797834814431-234223.jsonl`. `Jn` is line n of `journal.txt`.

## Timeline

| Local time | Evidence | Checklist step |
|---|---|---|
| 07:31:31 and 07:33:01 | `login-checks-S4-install.log` lines 1 to 4: `processes=1 exe=/usr/bin/cosmic-bg pids=187047` | 7, run before the logout. pid 187047 is the stock cosmic-bg of the session that started at 07:12 (S3 uninstall). |
| 07:33:29 | J35: the previous session exits | 6, log out |
| 07:33:33 to 07:33:34 | J37 session start, J48 one `starting process … cosmic-bg`, J56 one `cosmic-bg.scope`, L1 `start` with `exe ~/.local/bin/cosmic-bg`, `path_local_bin_first: true` | 6, log in |
| 07:33:35 | L4 `managed_changed` None to DP-1, 1 s after start | 8. The control file already existed at login. |
| 07:34:02 | L37 to L39 `managed_changed` to None, `show_on_lock` true, `managed_off` | 9 |
| 07:34:11 | L40 to L43 managed again, swapchain configured | 10 |
| 07:34:11 to 07:35:26 | no `managed_changed` and no swapchain change in L44 to L118 | 11, 12 (settings edits) |
| 07:35:26 | L119 to L121 native | 13 |
| 07:35:43 | L122 to L125 managed again | 15 |
| 07:35:43 to 07:38:54 | 191 `fps` records, one per second, 29 or 30 frames each (L126 to L316) | 16 to 18 (lock) |
| 07:38:54 to 07:41:15 | L316 to L317: `boot_ms` advances 141.0 s, `mono_ms` 4.6 s | 19 to 21 (suspend, about 136 s) |
| 07:41:32 | L335 `inject_read` device-lost, L336 `fallback_native`, L337 `show_on_lock` true, L338 `managed_off` | 22 |
| 07:41:37 | L339 `gpu_retry` (5.07 s later), L340 to L344 managed again, swapchain configured | 22 |
| 07:41:49 | L357 to L359 native: the control directory was removed | 23 |
| 07:42:05 to 07:42:11 | J457 session exit, J459 new session, J470 one `starting process … cosmic-bg`, J477 one `cosmic-bg.scope` | 24 |
| 07:42:31 and 07:43:11 | `login-checks-S4-uninstalled.log`: `processes=1 exe=/usr/bin/cosmic-bg pids=248475` twice | 25 |

## Results per requirement

| Item | Result | Evidence |
|---|---|---|
| R1.1 Only the candidate creates `Layer::Background` surfaces | Pass. One `start` and one `layer_created` (`Background`, namespace `wallpaper`, DP-1) in the only candidate process. The journal shows one cosmic-bg start in the candidate session. | L1, L2, J48, J56 |
| R7.2 Install and owner after login | Pass, with a gap in the evidence. The owner check (step 7) ran twice before the logout, so it shows the old stock process. After the login, the journal shows exactly one cosmic-bg start, and the candidate log shows that it ran from `~/.local/bin/cosmic-bg`. No `g1-login-check.sh` record exists for the candidate session. | `login-checks-S4-install.log` lines 1 to 4, J35, J48, J56, L1 |
| R1.7 `device-lost` | Pass from the log. The candidate fell back to native in the same millisecond, retried after 5.07 s, and presented again. The process did not restart. The visual result (wallpaper within 2 s, pattern about 5 s later) needs the boss's step 22 observation. | L335 to L344 |
| R2.2 Process starts | Pass. One candidate process start for one login with the candidate installed. The journal has no `restarting process` line. `device-lost` added no start. | L1, J48, J470 |
| R3.1 Native configuration recorded | Pass. | `stock-keys-before.txt` |
| R3.2, R3.3 Native edits while managed | Partly determined. Managed mode stayed on for the whole edit window: no `managed_changed` and no swapchain change from 07:34:11 to 07:35:26. Whether DP-1 kept the test pattern needs the boss's steps 11 and 12 observations. | L40 to L119 |
| R3.4 Restore native | Not determinable without the boss. The switches happened in both directions (L4, L37, L40, L119, L122, L357). Whether DP-1 showed the new colour or gradient in the new mode after step 13 needs the boss's step 13 observation. | L119 to L121 |
| R3.5 Stock keys changed only by COSMIC Settings | Not determinable without the boss. Only `CosmicBackground.Dark/v1/all` differs (line 1 of both files). Before S4 it equalled `CosmicBackground.Light/v1/all`, and after S4 it does not. The candidate code never writes these keys (`spikes/g1/candidates/g1_adapter.rs`, line 9). The change fits the step 11 edit and an inexact restore in step 14, but the evidence cannot show this. All four key files now have a modification time of 07:44:41, after the session ended, so their times cannot be used. | `stock-keys-before.txt`, `stock-keys-after.txt` |
| R4.3 No seat, log part | Pass. `seat_bound: false`. Candidate 2 keeps the stock layer surface input region (`input_region: stock layer surface (none set)`). | L2, L6, L42, L124 |
| R5.2, R5.3 Lock | Pass for what shows, with a power finding (F10). The boss saw his normal wallpaper behind the lock screen, not the test pattern. The candidate had unset show-on-lock on its surface since 07:35:43 (L123). The candidate receives no input (`seat_bound: false`). The candidate did not stop redrawing while locked (F10). The wrong-password step is descoped. | `notes.md` step 16, L123, L126 to L316 |
| R5.4, R5.5 Suspend and resume | Pass from the log. The machine slept for about 136 s. `scene_time_s` continued from the value before suspend: 320.2 s, then 324.8 s, with no jump of 136 s. In the first second after resume, the candidate presented 13 frames, then 29 or 30. No `fps` record in S4 exceeds 30. The visual result (no fast catch-up) needs the boss's step 21 observation. | L316 to L334 |
| R7.1 Before install | Pass. `rpm -V cosmic-bg` exited 0. The stock keys were recorded. | `rpm-V-before.txt`, `stock-keys-before.txt` |
| R7.3 Uninstall | Pass, apart from the stock keys. After the uninstall, one cosmic-bg runs from `/usr/bin/cosmic-bg`. `rpm -V cosmic-bg` exited 0. `env-end.txt` has `shadow_binary: none`. The stock-key checksums do not match the pre-install ones for `Dark/v1/all`, so this criterion depends on R3.5. | `login-checks-S4-uninstalled.log`, `rpm-V-after.txt`, `env-end.txt`, `stock-keys-after.txt` |

## Findings

- **F10. Candidate 2 keeps rendering at 30 fps while the session is locked.** From the last managed switch at 07:35:43 to the suspend at 07:38:54, every one of 191 `fps` records shows 29 or 30 frames. The lock (steps 16 to 18) lies inside this window. The exact lock time is not recorded. This matches S2 finding F6 for the probe. A managed renderer needs a lock-state check or frame-callback pacing to stop drawing while locked. The test plan's R5 pass criteria do not cover power use, so this finding does not fail R5.
- **F11. Behind the lock screen, the normal wallpaper shows even though candidate 2 unset show-on-lock on its only surface.** The evidence does not show which component drew that wallpaper. Candidate 2 presents the test pattern on cosmic-bg's own surface (L6, `present_surface_id` 15), so cosmic-bg did not draw a native wallpaper there. The lock screen probably draws its own wallpaper, but this was not tested.
- **F12. The owner check after the install login is missing.** The boss ran `g1-login-check.sh S4-install` before the logout (step 7 before step 6). The journal and the candidate log cover the result. For later sessions, run the check only after the login.

## Observations needed from the boss

Write each answer as one line in `docs/g1/evidence/S4/notes.md`, with the step number.

1. Step 9: did the wallpaper return within 2 seconds?
2. Steps 8 and 10: did the test pattern appear within 2 seconds each time?
3. Step 11: which did you choose, a solid colour or a gradient? Did DP-1 keep the test pattern?
4. Step 12: which mode did you switch to? Did DP-1 keep the test pattern?
5. Step 13: did DP-1 show the colour or gradient from step 11 in the mode from step 12?
6. Step 14: did you set the same wallpaper and mode as before step 11? Did you choose it from the same source? This decides R3.5 and the stock-key part of R7.3.
7. Step 16: the time of day when you locked. Did anything move behind the lock screen?
8. Step 18: was the test pattern back after the unlock?
9. Step 21: did the bar continue from about where it stopped, with no fast catch-up?
10. Step 22: did your wallpaper appear within 2 seconds, and did the pattern return about 5 seconds later?
11. Did you change the wallpaper between the end of S3 (07:13) and the start of S4 (07:30)? The `Dark/v1/all` key changed in that interval too.

## Remaining limitations

- The verdicts that depend on the boss's observations stay open until `notes.md` has the answers above.
- There is no photograph or screen capture.
- S4 ran on kernel 7.3.9. The firmware versions under 7.3.9 have not been read.
