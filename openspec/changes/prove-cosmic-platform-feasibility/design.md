# Design

## Context

Handover §6 lists the known constraint (cosmic-session starts cosmic-bg, layer-shell ordering within one layer is undefined, Waywallen issue #99 demonstrates the race). Handover §4.2 states that wgpu is not yet a proven COSMIC wallpaper backend. The SCTK wgpu example uses xdg-shell, so it does not prove layer-shell presentation (handover §9).

Target system, as confirmed by the boss on 2026-12-20 and recorded in `docs/g1/compatibility-matrix.md`: Fedora 44, COSMIC 1.12.0-2.fc44, Wayland session, kernel 7.3.8-200.fc44, Mesa 26.3.2, Intel Arc Pro B50. The workstation has one display (DP-1, 3440 × 1440). The boss must source a second display.

Source inspection of cosmic-session and cosmic-bg at tag `epoch-1.12.0` is in `docs/g1/ownership-candidates.md`. The test plan is `docs/g1/test-plan.md`.

## Goals / Non-Goals

**Goals:**
- Produce evidence for each G1 item on real Fedora 44 / COSMIC, on the Intel Arc Pro B50 workstation with a second display of distinct scale and refresh (handover §6.1).
- Leave a recommendation, with evidence, for the ownership mechanism.

**Non-Goals:**
- Choosing between a maintained compatible cosmic-bg fork and upstream support. This stays a product and packaging decision (handover §6).
- Any production installation, session change or replacement of distribution-owned executables.
- Proving G1 with the preview window, source inspection alone or a second layer-shell client that appears to work on one login (handover §6.1).

## Decisions

- **Evidence first, mechanism second.** The spike tests candidates against the §6 proof list and records pass or fail per item. Selecting a mechanism without the full list is not allowed.
- **Candidates to evaluate, in order of preference from handover §6:**
  1. A small, isolated renderer adapter inside the existing background service, upstream-compatible if possible.
  2. An explicitly selected, distribution-packaged compatible replacement that retains native static behaviour.
  A separate background daemon competing on the same layer is excluded by §6.
- **Isolated experiments only.** Any experiment that would change the installed session, replace a binary or alter the session start-up runs only after the boss approves it in writing. The boss approved the requests on 2026-12-20 and declined a test account and a disposable installation (`docs/g1/test-plan.md`, Permission requests).
- **Prototype stack.** smithay-client-toolkit and wayland-client for the layer surface, wgpu with WGSL for presentation (handover §4.2). Raw Vulkan only if the prototype identifies a concrete wgpu limitation.
- **Single display now, second display deferred.** Every G1 check is classed as "single display, runs now" or "needs second display, deferred". Deferred checks are simultaneous native and managed outputs, distinct scale and refresh, removal or hotplug of one output while another continues, and the per-output independence of ownership, rotation, lock and uninstall. Single-display checks run first. A single-display pass is partial evidence. G1 passes only after every deferred check has passed, and until then the decision record states G1 as incomplete. The requirements do not change.
- **Ownership tests in the boss's own account.** cosmic-session 1.12.0 starts `cosmic-bg` by name through `PATH`, and `~/.local/bin` precedes `/usr/bin` in the boss's session `PATH`. Ownership tests therefore run in the boss's own account with the candidate in `~/.local/bin` (boss, 2026-12-20: no test account). No distribution file changes. Logging out, stopping cosmic-comp or cosmic-panel, and suspending also end the agent harness, so only the boss runs those steps, from `docs/g1/boss-checklist.md`. Each installation has its undo beside it: `rm ~/.local/bin/cosmic-bg`, then log in again. The package-replacement variant of candidate 2 is not tested, because the boss declined a disposable install; the decision record states it as unverified.
- **Trimmed live session (boss, 2026-12-21).** Only candidate 2 runs in the boss's session, in one session (S4) of about 35 minutes. About half of the planned checks re-tested established COSMIC behaviour (login supervision, display mode changes, launch-pad restarts, compositor restart), not our code. Without an upstream configuration hook, both candidates ship as a replacement cosmic-bg binary, so candidate 2 is the realistic delivery route. Candidate 1 has the nested smoke test and a partial S3 run (install, 5 managed logins, uninstall) from before the decision. The requirements do not change. `docs/g1/test-plan.md` records which G1 items now rest on vendor behaviour.
- **Spike code location.** The probe, the evidence logger and the candidate build live in `spikes/g1/`, a separate non-shipping Cargo workspace. Its dependencies (wgpu, smithay-client-toolkit, a patched cosmic-bg) stay out of the product workspace, its `Cargo.lock` and its licence checks.
- **Recording.** Each run records version set, hardware, steps, observed result and remaining limitation in `docs/g1/` (handover §7, last paragraph).

## Risks / Trade-offs

- [No supported ownership mechanism exists] → G1 fails. Stop desktop activation work and keep only the standalone preview and core (handover §6).
- [Experiments could disturb the user's desktop] → Permission gate before each intrusive step; the boss runs every step that affects his session, with a printed undo. Never repeatedly kill cosmic-bg.
- [wgpu cannot present on a layer surface correctly] → Record the limitation; evaluate raw Vulkan as the fallback named in §4.2.
- [The second display arrives late] → Single-display work proceeds, but G1 stays incomplete and activation-dependent work stays blocked until the deferred checks pass.
- [A reboot changes the version set] → Kernel 7.3.9 is installed while 7.3.8 runs. Record `uname -r` at every session and rerun completed steps if a version changes.
- [Results hold only for one version set] → Declare support only for verified combinations (handover §6.1).

## Open Questions

These remain open by handover decision and must not be settled by this change:
- cosmic-bg fork versus upstream support (handover §6).
- Final package ownership and service method (handover §6.1).
- Product name, application ID and distribution channel (handover §6.1, §8). The project licence is settled as MIT. If cosmic-bg code is reused, those files keep MPL-2.0 per file.
