# Design

## Context

Handover §6 lists the known constraint (cosmic-session starts cosmic-bg, layer-shell ordering within one layer is undefined, Waywallen issue #99 demonstrates the race). Handover §4.2 states that wgpu is not yet a proven COSMIC wallpaper backend. The SCTK wgpu example uses xdg-shell, so it does not prove layer-shell presentation (handover §9).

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
- **Isolated experiments only.** Any experiment that would change the installed session, replace a binary or alter the session start-up runs only after the boss approves it in writing. Where possible, use a separate test user account or a disposable test installation.
- **Prototype stack.** smithay-client-toolkit and wayland-client for the layer surface, wgpu with WGSL for presentation (handover §4.2). Raw Vulkan only if the prototype identifies a concrete wgpu limitation.
- **Recording.** Each run records version set, hardware, steps, observed result and remaining limitation in `docs/g1/` (handover §7, last paragraph).

## Risks / Trade-offs

- [No supported ownership mechanism exists] → G1 fails. Stop desktop activation work and keep only the standalone preview and core (handover §6).
- [Experiments could disturb the user's desktop] → Permission gate before each intrusive step; prefer a test account. Never repeatedly kill cosmic-bg.
- [wgpu cannot present on a layer surface correctly] → Record the limitation; evaluate raw Vulkan as the fallback named in §4.2.
- [Results hold only for one version set] → Declare support only for verified combinations (handover §6.1).

## Open Questions

These remain open by handover decision and must not be settled by this change:
- cosmic-bg fork versus upstream support (handover §6).
- Final package ownership and service method (handover §6.1).
- Product name, application ID and distribution channel (handover §6.1, §8). The project licence is settled as MIT. If cosmic-bg code is reused, those files keep MPL-2.0 per file.
