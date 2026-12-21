# G1 sessions S1 and S2 report: boss-run single-display steps

The boss ran S1 and S2 on 2026-12-20 in his own session, from `docs/g1/boss-checklist.md`. S1 ran from 20:29:29 to 20:29:32 UTC. S2 ran from 20:30:39 to 20:36:46 UTC. G1 stays incomplete: the ownership steps (S3, S4) and the second-display steps (S5) have not run.

- **Version set:** the matrix in `docs/g1/compatibility-matrix.md`. `env-start.txt` and `env-end.txt` of both sessions are identical apart from the date. Kernel 7.3.8-200.fc44, COSMIC 1.12.0-2.fc44, Mesa 26.3.2-3.fc44.
- **Next reboot:** the default boot kernel is 7.3.9-200.fc44 (S1). A reboot therefore changes the version set, and test plan R8 applies.
- **Build:** the probe was built in P0 from `main` at `2af9f78` (merge of PR #30). It was built with `cargo build` directly, so its logs show `build_commit: unknown`.
- **Stock session:** in both sessions, one cosmic-bg ran from `/usr/bin/cosmic-bg` (pid 2699520), and there was no shadow binary. DP-1 was at 3440 × 1440, 59.973 Hz, scale 100 %, transform normal at the start and end of both sessions.
- **Evidence:** `docs/g1/evidence/S1/` and `docs/g1/evidence/S2/`, with `summary.md` per session and the boss's notes in `S2/notes.md`. The raw journal extract of S2 (26 MB) is not committed, because all of its 272,500 lines are the known `wl_shm_pool` flood (finding F4 of phase 1).

## Results per requirement

| Item | Result | Evidence |
|---|---|---|
| A.2 Firmware and default kernel (S1) | Pass. DMC v2.6 (`i915/bmg_dmc.bin`). GuC 70.83.0 on GT0 and GT1 (`xe/bmg_guc_70.bin`). HuC 8.2.10 on GT1 (`xe/bmg_huc.bin`). The default boot kernel is `/boot/vmlinuz-7.3.9-200.fc44.x86_64`, not the running 7.3.8. | `S1/firmware.txt`, `S1/default-kernel.txt` |
| R6.1 Visual check, frame-callback pacing, 45 s, run twice | Pass. The boss saw the pattern on DP-1 and saw it move. Frame callbacks arrived at a median of 60 per second (minimum 52), one callback per presented frame. The runs presented 2687 and 2683 frames, with no error, exit code 0. | `g1-layer-probe-1797798646859-898712.jsonl`, `…-1797798738061-907667.jsonl` |
| R6.6 Refresh 143.975 Hz and back, frame-callback pacing, 50 s | Pass. See [Refresh pacing](#refresh-pacing). The callback rate followed the refresh rate in both directions. There was no reconfigure, no swapchain recreation and no error. The boss noted no black frame or flicker. | `g1-layer-probe-1797798792575-909337.jsonl` |
| R6.8 Cable unplug and replug, timer pacing | Pass. See [Cable replug](#cable-replug). The probe released the surface on removal, created a new one on return, and presented again. No crash, no protocol error. DP-1 returned at 3440 × 1440, 59.973 Hz, scale 1. | `g1-layer-probe-1797798862017-911178.jsonl` |
| R5.1 Lock baseline, stock cosmic-bg, probe on `Layer::Bottom` | Pass as a baseline. Behind the lock screen, the boss saw the normal wallpaper from stock cosmic-bg, but not the probe pattern (no bar, border or gradient). The probe kept presenting at 30 fps while locked, with no error. | `g1-layer-probe-1797798968174-913813.jsonl`, `S2/notes.md`, the boss's confirmation on 2026-12-20 |

With these results, R6.1 to R6.8 have passed on the single display. R6.9 and R6.10 are [deferred: second display].

### Refresh pacing

Frames and callbacks per second, from the probe's `fps` events (one event per second):

| Seconds after start | DP-1 refresh rate | Frames per second | Callbacks per second |
|---|---|---|---|
| 1 to 15 | 59.973 Hz | 59 to 60 | 58 to 60 |
| 15.005 | change to 143.975 Hz (`output_updated`, two events) | – | – |
| 16 | transition | 110 | 110 |
| 17 to 30 | 143.975 Hz | 144 (142 in one second) | 144 (142 in one second) |
| 30.014 | change to 59.973 Hz (`output_updated`, two events) | – | – |
| 31 | transition | 48 | 48 |
| 32 to 50 | 59.973 Hz | 59 to 60 | 59 to 60 |

At 143.975 Hz, the compositor sent one frame callback per refresh cycle, and the probe presented one frame per callback. The swapchain kept its configuration (Mailbox, Bgra8Unorm, 3440 × 1440) across both changes. The phase-1 run with timer pacing showed only that presentation continued. This run shows that frame-callback pacing follows the refresh rate.

### Cable replug

| ms after start | Event |
|---|---|
| 0 to 58,009 | Timer pacing at 29 to 30 fps, 1729 frames |
| 58,975 | `output_removed` DP-1, then `surface_released` with reason `output_removed` in the same millisecond |
| 68,075 | `output_added` DP-1, 3440 × 1440, 59.973 Hz, scale 1 |
| 68,076 to 68,080 | `surface_created`, `preferred_scale` 1.0, `configure` 3440 × 1440, `swapchain_configured` |
| 68,280 to 84,407 | Presentation resumed at 29 to 30 fps. The frame counter restarted at 0 on the new surface. |
| 85,207 | SIGINT (Ctrl+C), clean surface release, exit code 0 |

The output was absent for 9.1 s. The probe needed 5 ms from `output_added` to a configured swapchain.

## Findings

- **F5. Frame callbacks arrive on a visible `Layer::Bottom` surface (settles F3, issue #28).** On an empty workspace, callbacks arrived once per refresh cycle at 59.973 Hz and at 143.975 Hz. Frame-callback pacing is therefore usable on this layer. The phase-1 run that received no callbacks had windows over the whole desktop. That cosmic-comp withholds callbacks from hidden surfaces remains the likely explanation, but this was not tested directly.
- **F6. The lock screen hides the `Layer::Bottom` probe, and timer pacing continues while locked.** The probe presented 30 fps for the whole lock and unlock, but none of it was visible on the lock screen. A renderer that paces with a timer therefore keeps rendering while it cannot be seen. A managed surface needs frame-callback pacing or a lock-state check to save power while locked.
- **F7. `g1-collect.sh` stopped before writing the summary in S1 and S2.** When every user-journal line matched the `wl_shm_pool` flood pattern (S2), or the extract was empty (S1), `grep -v` exited with code 1. With `set -o pipefail`, this ended the script before it deleted `.journal.raw` and wrote `summary.md`. The script now tolerates an empty result. The two summaries were generated afterwards with `g1-summarise.py`, with the session start markers as `--since-ms`.
- **F8. Ctrl+C ends the S2 helper before it records the end of a step.** The boss stopped the replug run at 85 s and the lock run at 23 s with Ctrl+C. The probe handled SIGINT cleanly in both runs. The lock run has no `lock-end` record in `g1-s2-1797798968172-913799.jsonl`, because Ctrl+C also ended `g1-s2.sh`. The probe log covers the whole run, so no evidence is missing.
- **F9. Stock cosmic-bg's wallpaper is visible behind the lock screen.** The boss confirmed that the normal wallpaper showed behind the lock screen, while the `Layer::Bottom` probe did not. This confirms finding 2 in `ownership-candidates.md`: cosmic-bg's layer surfaces are show-on-lock. A managed candidate must therefore call `unset_show_on_lock` on its managed surfaces, or present a static image while locked. S4 must verify this for candidate 2: what shows behind the lock screen, and whether the candidate stops redrawing while locked (checklist S4 steps 16 and 17). The boss removed S3 on 2026-12-21, so candidate 1 is not verified.

## Remaining limitations

- The journal flood (phase-1 finding F4, issue #29) continued during S2 at about 44,000 lines per minute.
- The boss described the visual result in words. There is no photograph or screen capture.
- R5.1 is a baseline only. The lock behaviour of candidate 2 is R5.2 to R5.5, in S4. S3 was removed on 2026-12-21.
