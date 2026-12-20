# G1 phase 1 report: agent-run single-display steps

Phase 1 ran on 2026-12-20, from 20:55 to 21:08 UTC, in the boss's live session. No harness-ending step ran. Session S2 (boss-run) completed R6.1, R6.6 and R6.8: see `docs/g1/s1-s2-report.md`. G1 stays incomplete: the ownership steps (S3, S4) and the second-display steps (S5) have not run.

- **Version set:** the matrix in `docs/g1/compatibility-matrix.md`, unchanged at the start and end (`docs/g1/evidence/phase1/g1-env-*.txt`). Kernel 7.3.8-200.fc44, COSMIC 1.12.0-2.fc44, Mesa 26.3.2-3.fc44.
- **Build:** branch `blackfyre/g1-phase1`, toolchain 1.100.1, wgpu 31.0.1 (Vulkan only), smithay-client-toolkit 0.20.0.
- **Scripts:** `spikes/g1/scripts/g1-agent-phase1.sh` and `spikes/g1/scripts/g1-agent-randr-check.sh`. Evidence: `docs/g1/evidence/phase1/`, with `summary.md` per process.
- **What was not touched:** cosmic-bg, cosmic-comp and cosmic-panel kept their PIDs (2699520, 2699197). No system file changed. No screenshot was taken, because a screenshot captures the boss's windows. DP-1 was restored to 3440 × 1440 at 59.973 Hz, scale 1, transform normal. `~/.local/state/cosmic-comp/outputs.ron` has the same SHA-256 before and after (`7ea655eb…`).

## Results per item

| Item | Result | Evidence |
|---|---|---|
| 2.1 / R6.1 Probe presents on DP-1 (`Layer::Bottom`, auto adapter, timer pacing, 30 fps, 60 s) | Pass from the log. 1770 frames, median 30 fps, no skipped frame, no protocol error, exit 0. The visual check is open (S2). | `g1-layer-probe-1797796508411-781225.jsonl` |
| R6.1 Probe with frame-callback pacing, 10 s | Unexpected. One frame was presented. No `wl_surface.frame` callback arrived. See finding F3. | `g1-layer-probe-1797796568432-783003.jsonl` |
| 2.3 / R6.2 Adapter list and software adapter | Pass. Vulkan lists the Arc Pro B50 (`8086:e212`, discrete, Mesa 26.3.2) and llvmpipe (CPU). Both report that they support the surface. llvmpipe presents at a median of 28 fps against the 30 fps target. | `…-783270.jsonl` |
| 2.3 / R6.3 Selected adapter and same-device presentation | Pass. `--adapter auto` selects the Arc Pro B50. It is the only DRM device (`card0` and `renderD128` are both PCI `03:00.0`), so rendering and scan-out use the same device. Present modes: Mailbox, Fifo. Formats: Bgra8UnormSrgb, Rgba8UnormSrgb, Rgba16Float, Rgb10a2Unorm, Bgra8Unorm, Rgba8Unorm. The probe uses Bgra8Unorm with Mailbox. | `…-781225.jsonl`, `gpu_adapter_selected` |
| 2.3 Multi-adapter behaviour | Partial. Only the B50 and llvmpipe exist, so only GPU and CPU selection can be shown. Both present on the same surface. A second hardware GPU is not available (matrix, "Other adapters"). | as above |
| R6.4 SIGINT and SIGTERM | Pass. Each run logged the signal, released the surface, exited with code 0 and reported no protocol error. | `…-783527.jsonl` (SIGINT), `…-783664.jsonl` (SIGTERM) |
| 2.2 / R6.5 Fractional scale 1.25, 1.5, 1 | Pass with a workaround. The compositor sent a new configure with the new logical size (2752 × 1152, 2293 × 960, 3440 × 1440). It sent no new `preferred_scale`, so the first run drew 2752 × 1152 buffers at scale 1.25 (blurred). With the derived scale (finding F2), the second run drew 3440 × 1440 buffers at every scale. | `…-783810.jsonl` (first run), `…-791071.jsonl` (with fallback) |
| 2.2 / R6.6 Refresh 143.975 Hz and back | Partial. The probe kept presenting at 30 fps across both changes, with no error and no reconfigure. Presentation timing per refresh rate needs frame-callback pacing, which received no callbacks (F3). S2 repeats it. | `…-783810.jsonl` |
| 2.2 / R6.7 and R4.1 Rotation `rotate90` and back | Pass from the log. Configure 1440 × 3440 with transform `_90`, swapchain 1440 × 3440, then 3440 × 1440 with transform `Normal`. No error. The orientation on screen was not observed. | `…-783810.jsonl` |
| 2.2 / R6.8 Cable unplug and replug | Not run. [boss runs], session S2. | – |
| Candidate builds (3.1 preparation) | Pass. `spikes/g1/candidates/build.sh` builds `cosmic-bg-candidate1` and `cosmic-bg-candidate2` from cosmic-bg 1.12.0 plus `cosmic-bg-1.12.0-g1.patch`. | build output |
| Candidate nested smoke test (not G1 evidence) | Pass for both. In a nested cosmic-comp with a private D-Bus and temporary configuration, each candidate created one `Layer::Background` surface, switched to managed in 1 s, called `unset_show_on_lock`, presented about 30 fps, fell back to native on `device-lost` and retried once after 5 s, returned to native with `set_show_on_lock`, exited with code 1 on `exit0` and with code 101 on `panic`. | `cosmic-bg-candidate{1,2}-*.jsonl`, `g1-nested-smoke-*.log` |

The nested smoke test runs no cosmic-session, so it proves nothing about ownership, restarts or lock behaviour. It only shows that the candidates start and that their control paths work before the boss installs them.

## Findings

- **F1. `cosmic-randr mode … --test` applies the change.** A test-only call (`cosmic-randr mode DP-1 3440 1440 --refresh 59.973 --scale 1.25 --test`, exit code 0) left DP-1 at 125 % five seconds later. The probe received the configure before the command returned. Expected: no change. Consequence: `--test` is not a safety step on this version set. The test plan and the checklist treat it as an apply, with the restore command as the undo. Evidence: `g1-agent-randr-check-1797796715872-791060.jsonl` (`test-only-after-5s`, `scale_now: 125%`), probe log `…-791071.jsonl`.
- **F2. No new `preferred_scale` after an output scale change.** After each of eight scale changes in two runs, the layer surface received a configure with the new logical size but no `wp_fractional_scale_v1.preferred_scale` event. The `wl_output` integer scale changed to 2. A client that relies on `preferred_scale` draws at the old scale. Stock cosmic-bg redraws on `preferred_scale` (`ownership-candidates.md`, "Scale"), so it is probably affected too. This is not verified. The probe and both candidates now derive the scale from the current mode and the logical size, and log `scale_mismatch` when the two disagree.
- **F3. No frame callbacks for the probe's `Layer::Bottom` surface.** With frame-callback pacing, the probe presented one frame and then received no callback for 10 s. The likely cause is that windows covered the whole desktop, and the compositor withholds callbacks from hidden surfaces. This is not verified. S2 repeats the run on an empty workspace. If the compositor throttles hidden background surfaces, that is useful for power (G6). If it withholds callbacks from visible ones, frame-callback pacing is not usable on this layer. S2 settled this: callbacks arrive on a visible surface (`docs/g1/s1-s2-report.md`, finding F5).
- **F4. Pre-existing journal flood.** Since unix time 1797781066 (about 4.3 hours before phase 1 started), a child of cosmic-session has logged `Protocol error 2 on object wl_shm_pool@19` at 20,000 to 50,000 lines per minute. The flood was still running after phase 1 (79,999 lines in 2 minutes). Phase 1 did not cause it. The source component was not identified. `g1-collect.sh` counts these lines instead of copying them.

## Remaining limitations

- No visual confirmation yet. Every pass above comes from logs. S2 adds the visual checks.
- Frame pacing in the candidates is a 30 fps timer on the cosmic-bg event-loop thread. This is the "event-loop coupling" risk in `ownership-candidates.md`. The spike does not measure how much it delays configure handling.
- Both candidates link `wayland-backend` with `client_system`, so cosmic-bg uses libwayland instead of the pure-Rust backend. wgpu needs the `wl_display` pointer. Stock cosmic-bg does not do this.
- Candidate 2's layer surface keeps the stock input handling (no input region set), as stock cosmic-bg does. Candidate 1's subsurface has an empty input region. R4.2 tests both.
- The package-replacement variant of candidate 2 is not tested (no disposable install).
