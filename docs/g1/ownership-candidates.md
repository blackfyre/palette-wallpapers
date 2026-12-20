# G1 ownership candidates

This document describes how COSMIC 1.12.0 starts and draws the desktop background. It then assesses the two ownership candidates from handover §6 against the §6 proof items. It is source inspection only. Handover §6.1 states that source inspection cannot satisfy G1. Every claim about runtime behaviour below is a hypothesis for the test plan (`docs/g1/test-plan.md`).

## Sources read

| Repository | Tag | Commit | Licence |
|---|---|---|---|
| `pop-os/cosmic-session` | `epoch-1.12.0` | `3eaaa04844de1f5d8b1327471fd6fa8dd6cc3444` | GPL-3.0-only |
| `pop-os/cosmic-bg` | `epoch-1.12.0` | `54c39c4f387b1bdc3aecd75071342026b7d8aef3` | MPL-2.0 |
| `pop-os/launch-pad` (cosmic-session's process supervisor) | none; pinned in cosmic-session `Cargo.lock:399-401` | `3349902d55c7c51688e7641ab0102b641f118350` | MPL-2.0 |
| `pop-os/cosmic-protocols` (pinned in cosmic-bg `Cargo.lock:525-527`) | none | `815b2c5df84a4a82eb8fb505343f8ebde6aefc38` | MIT (header of the protocol file) |

The Fedora 44 packages build these exact commits without patches (`docs/g1/compatibility-matrix.md`). cosmic-session is built with its default features `logind` and `systemd`. The `autostart` feature is off (`cosmic-session/Cargo.toml:48-52`, Fedora `just build-release` passes no feature flags).

Paths below are relative to each repository root at the listed commit.

## How cosmic-session starts and supervises cosmic-bg

1. `cosmic-session` runs `start()` in a loop. If `start()` returns `Restarted` or an error, the whole session start-up runs again (`cosmic-session/src/main.rs:101-116`).
2. `start()` creates one `launch_pad::ProcessManager` with unlimited restarts and exponential back-off from 10 ms (`src/main.rs:138-144`).
3. It starts the compositor first and waits for cosmic-comp to send its environment over a private socket (`src/main.rs:156-175`, `src/comp.rs:59-117`). If cosmic-comp exits with a non-zero code or a signal, cosmic-session restarts the whole session (`src/comp.rs:89-104`).
4. It starts `cosmic-settings-daemon`, then the panel and notifications, then a fixed list of components in order: `cosmic-app-library`, `cosmic-launcher`, `cosmic-workspaces`, `cosmic-osd`, `cosmic-osk`, `cosmic-bg`, `cosmic-greeter`, `cosmic-files-applet`, `cosmic-idle` (`src/main.rs:224-356`). cosmic-bg starts at `src/main.rs:346-347`.
5. The component list is hard-coded. There is no configuration file, environment variable or D-Bus method that selects a different background component.
6. `start_component()` passes the bare executable name `cosmic-bg` to launch-pad, with the session environment (`src/main.rs:511-566`). launch-pad runs it with `tokio::process::Command::new(&process.executable)` (`launch-pad/src/lib.rs:196-204`). A bare name is resolved through `PATH`. On the target, the `PATH` of `cosmic-session` is `~/.local/bin:~/.local/bin:~/.atuin/bin:/usr/lib64/ccache:/usr/local/bin:/usr/bin:…`, read from `/proc/<pid>/environ`. A file named `cosmic-bg` in `~/.local/bin` or `/usr/local/bin` would therefore run instead of `/usr/bin/cosmic-bg`. This is observed for the PATH value, not tested with a substitute binary.
7. On start, cosmic-session moves the process into a transient systemd user scope named `<command>.scope`, here `cosmic-bg.scope` (`src/main.rs:542-553`, `src/systemd.rs:67-77`). The scope does not supervise. launch-pad supervises.
8. Restart rules in launch-pad:
   - A restart happens only when the exit is not successful: `!ret.success() && (inner.max_restarts > process.restarts)` (`launch-pad/src/lib.rs:483`). If cosmic-bg exits with code 0, it is not restarted for the rest of the session.
   - The delay is `2^restarts × random(0..10 ms)`, capped at 60 s (`launch-pad/src/lib.rs:45`, `:276-299`).
   - The restart counter resets after 60 s of uptime (`launch-pad/src/lib.rs:48`, `:464-469`).
   - The exit handler for components only logs (`cosmic-session/src/main.rs:554-559`).
9. On session exit (D-Bus `Exit`, SIGTERM or SIGINT), cosmic-session aborts the compositor task, stops the settings daemon and waits 2 s (`src/main.rs:467-508`). launch-pad sets `kill_on_drop(true)` on every child (`launch-pad/src/lib.rs:204`, `:331`).

Consequences for G1:

- A process that kills cosmic-bg is fought by launch-pad, which restarts it within at most 60 s. A kill loop is forbidden by §6 and the spec, and also does not work.
- A substitute background component can only enter the session by replacing `/usr/bin/cosmic-bg` or by an earlier `cosmic-bg` in `PATH`.
- A renderer crash inside cosmic-bg is a cosmic-bg crash. launch-pad restarts it.

## How cosmic-bg creates its surfaces

- **Start-up.** cosmic-bg connects to Wayland, binds the globals and enters a calloop event loop (`cosmic-bg/src/main.rs:137-294`). It requires `zwlr_layer_shell_v1`, `wl_shm` and `wp_viewporter` (`.unwrap()` at `:266-269`). It binds `wp_alpha_modifier_v1`, `wl_subcompositor`, `wp_fractional_scale_manager_v1` and `cosmic_session_lock_layer_manager_v1` if present (`:270-273`). The loop ends only when dispatch fails. `exit` is never set to `true` (`:277`, `:285-291`). A lost Wayland connection therefore ends with an error and a non-zero exit, so launch-pad restarts it.
- **One surface per output.** `new_layer()` creates one layer surface per output on `Layer::Background` with namespace `"wallpaper"`, anchored to all edges, exclusive zone `-1` and keyboard interactivity `None` (`src/main.rs:534-577`, settings at `:537-547`). It sets no input region.
- **Shown on the lock screen.** If the compositor offers `cosmic_session_lock_layer_manager_v1`, cosmic-bg calls `set_show_on_lock` on every wallpaper layer surface (`src/main.rs:549-553`). The protocol says that `ext-session-lock-v1` normally hides all other surfaces, and that this request keeps a layer surface visible while the session is locked (`cosmic-protocols/unstable/cosmic-session-lock-layer-v1.xml:25-58`). The request is double-buffered, and `unset_show_on_lock` reverses it. On the target, cosmic-comp advertises this global to ordinary clients.
- **Drawing.** cosmic-bg draws on the CPU into `wl_shm` buffers. On `configure`, it sizes a `SlotPool` of `width × height × 4` bytes and redraws (`src/main.rs:810-854`). `Wallpaper::draw()` decodes and scales the image or colour to the logical size × fractional scale ÷ 120 (`src/wallpaper.rs:94-204`).
- **Transitions.** A new wallpaper fades in on a `wl_subsurface` placed above the layer surface, with `wp_alpha_modifier_v1` driven by frame callbacks. When the fade ends, cosmic-bg redraws the layer surface and drops the subsurface (`src/main.rs:442-531`, `:603-651`). This is the only animation in cosmic-bg, and it uses a subsurface of cosmic-bg's own layer surface.
- **Scale.** With the fractional-scale protocol, cosmic-bg redraws on `preferred_scale` (`src/main.rs:877-907`). Without it, it uses the integer scale (`:580-601`, `:717-741`). The target offers the protocol.
- **Rotation.** `transform_changed` is empty with a `// TODO` (`src/main.rs:653-661`). After rotation, cosmic-bg relies on the layer `configure` with the new size.
- **Outputs.** `new_output` adds a layer for the output if its wallpaper entry has none (`src/main.rs:687-715`). `output_destroyed` removes the output from the state file and drops its layer (`:743-785`). `closed` drops every layer of that output (`:789-808`).

## How cosmic-bg reads its configuration

- **Location.** cosmic-config IDs `com.system76.CosmicBackground.Dark` and `com.system76.CosmicBackground.Light`, version 1, selected by `is_dark` in `com.system76.CosmicTheme.Mode` (`cosmic-bg/config/src/lib.rs:12-73`). On the target, these are `~/.config/cosmic/com.system76.CosmicBackground.{Dark,Light}/v1/{all,same-on-all}`. System defaults are in `/usr/share/cosmic/`. The older shared ID `com.system76.CosmicBackground` seeds the per-mode configurations once (`config/src/lib.rs:98-100`, `:159-192`, `src/main.rs:182-190`).
- **Keys.** `same-on-all`, `all` (the default entry), `backgrounds` (the list of output names) and `output.<name>` (per-output entries) (`config/src/lib.rs:14-16`, `:376-391`, `:412-443`).
- **Entry schema.** `Entry` uses `#[serde(deny_unknown_fields)]`. `Source` is a closed enum with `Path(PathBuf)` and `Color(Color)`. `Color` is `Single([f32; 3])` or `Gradient` (`config/src/lib.rs:199-249`). An entry that fails to parse falls back: the default entry becomes `Entry::fallback()`, and a failed output entry is skipped (`config/src/lib.rs:122-124`, `:380-383`).
- **Live reload.** cosmic-bg watches the mode configuration and both per-mode configurations, and reloads on change (`src/main.rs:202-232`, `:320-365`). `apply_backgrounds()` reuses existing layer surfaces per output (`:367-424`). Native settings edits therefore reach the running cosmic-bg without a restart.
- **State.** cosmic-bg writes the active source per output to the cosmic-config state `com.system76.CosmicBackground` (`config/src/state.rs:8-24`, `src/wallpaper.rs:72-92`). On the target, this is `~/.local/state/cosmic/com.system76.CosmicBackground`. Which other components read this state was not checked.

Consequences for G1:

- No extension point exists. A managed source cannot be expressed in the cosmic-bg 1.12 configuration without a code change, and an unknown variant written into these keys makes stock cosmic-bg fall back to the default wallpaper. Any candidate must keep its own settings in its own configuration namespace and never write unknown values into `com.system76.CosmicBackground.*`. This also protects uninstall and restore.
- COSMIC Settings edits the same keys. Native-mode authority (handover §2.4) means a candidate must read these keys live, as cosmic-bg does.

## Candidate 1: isolated renderer adapter inside cosmic-bg

The adapter is a small module inside cosmic-bg. For an output in managed mode, it presents GPU frames on a surface that cosmic-bg owns. For an output in native mode, stock behaviour runs unchanged. The adapter reads its own configuration namespace and keeps the stock keys untouched.

Two surface options exist. Both keep a single client as the owner of the output's background:

- **(a) Same surface.** The adapter takes over cosmic-bg's layer surface for that output and attaches wgpu buffers instead of `wl_shm` buffers. Returning to native mode attaches an shm buffer again.
- **(b) Subsurface.** The adapter presents on a `wl_subsurface` placed above cosmic-bg's layer surface, as the fade already does (`src/main.rs:442-486`). Stacking between a parent and its subsurface is defined by `wl_subsurface.place_above`, unlike two independent layer surfaces. The subsurface needs an empty input region.

| §6 proof item | Can the candidate address it? | Basis and open point |
|---|---|---|
| Deterministic ownership across login, panel restart, session reconfiguration and renderer failure | Yes | One process owns the only `Layer::Background` surface per output, so no ordering race exists. Panel restart does not touch cosmic-bg. Renderer failure is a cosmic-bg failure, and launch-pad restarts it. Test: a GPU device loss must fall back to shm drawing rather than crash, or the native wallpaper disappears for the restart delay. |
| Switch native ↔ managed, restore the original configuration and ownership, native colour, gradient and light/dark usable | Yes | Native mode is the stock code path. The stock keys are not written. Light/dark is handled by `set_mode()` (`src/main.rs:327-335`). |
| Simultaneous native and managed outputs | Yes | cosmic-bg already holds one wallpaper per output (`src/main.rs:386-419`). [deferred: second display] |
| No input interception, keyboard focus or reserved space | Yes | Inherited from `new_layer()`: exclusive zone `-1`, keyboard `None` (`src/main.rs:545-547`). Option (b) must set an empty input region on the subsurface. |
| Output hotplug, scaling and orientation | Yes, with work | Hotplug and fractional scale are handled. `transform_changed` is a TODO (`src/main.rs:653-661`), so rotation of GPU output must be tested. |
| Lock screen static and functional, no lock input captured | Yes, with a required change | cosmic-bg asks the compositor to show its layer on the lock screen (`src/main.rs:549-553`). A managed surface would therefore be visible while locked. The adapter must call `unset_show_on_lock` on managed surfaces, or show a static poster while locked. Lock-state detection is not in cosmic-bg. |
| Suspend and resume without animation backlog | Yes | The adapter owns its frame clock. The scene core's frozen-phase rule (G3) applies. |
| Clean install and uninstall without a competing layer | Depends on delivery | Upstream merge: nothing to install. Otherwise, the adapter ships inside a modified cosmic-bg, which is candidate 2 in delivery terms. |

Risks:

- **Upstream acceptance is unknown.** cosmic-bg is a small CPU-only shm renderer (`Cargo.toml` has no GPU dependency). Adding wgpu, shaders and a scene format may not fit upstream. If upstream declines, this candidate becomes a fork and must be delivered as candidate 2.
- **Crash coupling.** A renderer panic takes down the native wallpaper for every output until launch-pad restarts cosmic-bg. The back-off can reach 60 s after repeated crashes.
- **Event-loop coupling.** cosmic-bg runs one calloop thread. GPU work on that thread can delay configure, output and configuration events. The adapter needs its own thread, which is a new concurrency boundary in cosmic-bg.
- **Lock exposure.** As stated above.
- **Licence.** Files derived from cosmic-bg keep MPL-2.0 per file (handover §6.1).

What it touches on the system:

- During the spike: a modified cosmic-bg build. To test it without replacing `/usr/bin/cosmic-bg`, the build goes into the boss's `~/.local/bin`, which precedes `/usr/bin` in his session `PATH`. This changes his next session until the file is removed. The boss approved it on 2026-12-20, and only he installs it (test plan, permission requests P2 and P3).
- In production: the distribution's cosmic-bg after an upstream merge, or a replaced cosmic-bg package (candidate 2).

## Candidate 2: distribution-packaged compatible replacement

A separate package provides a `cosmic-bg` executable that keeps native static behaviour: the same configuration keys, live reload, light/dark handling, state file and show-on-lock behaviour for native outputs. It adds managed rendering. The code can be a fork of cosmic-bg (candidate 1's code), or a new program that reuses cosmic-bg's output and surface handling (handover §4.2).

Ways the session can start it, based on §6 above:

- **Package replacement.** An RPM that provides `/usr/bin/cosmic-bg` and declares `Provides`, `Obsoletes` or `Conflicts` against `cosmic-bg`. Installation swaps the distribution package, and uninstallation must reinstall stock cosmic-bg (`dnf swap`). This replaces a distribution-owned executable, so it needs a separate packaging decision (§6).
- **Earlier PATH entry.** A `cosmic-bg` in `/usr/local/bin` (all users) or `~/.local/bin` (one user). No RPM file is replaced. The mechanism depends on the login shell building `PATH`, because `start-cosmic` re-executes through `$SHELL -l`. It is fragile and not distribution-packaged, so it is suitable for the spike only, not for production.

| §6 proof item | Can the candidate address it? | Basis and open point |
|---|---|---|
| Deterministic ownership | Yes | The replacement is the only background client. Supervision is unchanged because cosmic-session starts it by name. |
| Switch native ↔ managed, restore, native settings usable | Yes, if compatibility is complete | It must reproduce every stock behaviour listed under "How cosmic-bg reads its configuration". Each stock release can change these. |
| Simultaneous native and managed outputs | Yes | Same as candidate 1. [deferred: second display] |
| No input interception, focus or reserved space | Yes | Same layer settings as stock. |
| Output hotplug, scaling and orientation | Yes | Same as candidate 1. |
| Lock screen | Yes, with the same required change | Native outputs keep `set_show_on_lock`. Managed outputs must not show animated content on lock. |
| Suspend and resume | Yes | Same as candidate 1. |
| Clean install and uninstall | Testable | Package replacement: uninstall must restore stock cosmic-bg in the same transaction. PATH entry: delete the file and log in again. Both must leave no extra `Layer::Background` surface. |

Risks:

- **Version drift.** Each COSMIC update can change cosmic-bg's configuration schema, state file, protocols or session start-up. The replacement must track every release, and support is limited to verified combinations (§6.1). COSMIC 1.11.0 to 1.12.0 was one month (Fedora changelogs 2026-10-21 and 2026-11-25).
- **Package conflict.** A `dnf upgrade` that brings a newer stock cosmic-bg can conflict with, or replace, the replacement package.
- **Policy.** It replaces a distribution-owned executable or changes which program the session runs. Both need the boss's packaging decision (§6, §6.1).
- **Licence.** A fork keeps MPL-2.0 per file.

What it touches on the system:

- Package replacement: `/usr/bin/cosmic-bg` and the files of the `cosmic-bg` RPM for all users. Root is needed.
- PATH entry: one file in `/usr/local/bin` (all users, root needed) or in one user's `~/.local/bin`.

## Excluded mechanism

A second, independent client with its own `Layer::Background` surface beside cosmic-bg is excluded by §6 and by the spec requirement "Single effective wallpaper surface owner per output". The test plan does not run it on the boss's session. Waywallen issue #99 (cited in the handover) already documents the race.

## Findings that affect feasibility

No finding in the 1.12.0 source makes either candidate infeasible. These findings constrain them:

1. **No configuration hook.** cosmic-session hard-codes the component list (`src/main.rs:331-356`), and cosmic-bg's `Source` enum is closed with `deny_unknown_fields` (`config/src/lib.rs:199-249`). Candidate 1 is only "upstream-compatible" if upstream merges it. Otherwise, both candidates need a modified or replacement `cosmic-bg` executable, which is a packaging decision.
2. **Wallpaper is visible on the lock screen.** cosmic-bg marks its layer surfaces show-on-lock (`src/main.rs:549-553`). This conflicts with the lock requirement unless managed surfaces call `unset_show_on_lock` or show a static image while locked. What cosmic-greeter draws over the wallpaper was not checked. The test plan observes it.
3. **Clean exit means no restart.** launch-pad restarts only on a non-successful exit (`launch-pad/src/lib.rs:483`). A replacement that exits with code 0 on an unrecoverable error leaves the session without a background until the next login. On fatal errors, the renderer must fail to native static drawing in the same process, or exit with a non-zero code.
4. **PATH lookup.** The PATH lookup (`launch-pad/src/lib.rs:196`) allows a per-user test deployment without replacing a distribution file. This is the least intrusive way to run G1 ownership tests. The boss runs them in his own account (no test account, 2026-12-20).

## Not determined

- Whether upstream would accept a GPU renderer adapter in cosmic-bg. This needs contact with upstream, which is a product decision.
- What cosmic-comp draws, in which order, for a show-on-lock background layer under the cosmic-greeter lock surface. The cosmic-comp and cosmic-greeter source was not read.
- Which components read the cosmic-bg state file (`~/.local/state/cosmic/com.system76.CosmicBackground`), for example cosmic-greeter or cosmic-settings.
