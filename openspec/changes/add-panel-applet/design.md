# Design

## Context

Handover FR-01 gives the wireframe, the region table and the interaction states. It requires composition of native libcosmic widgets and the system theme, with no custom design system or pixel-perfect mockup.

## Goals / Non-Goals

**Goals:**
- A thin client: all state comes from GetStatus and StateChanged, all changes go through IPC.
- No validation logic duplicated from the service (handover §4.1).

**Non-Goals:**
- Import, removal, preview, scaling and static mode controls, which belong to the library window.
- A global pause or broadcast control (handover §2.4, FR-01).
- Live-playing thumbnails, a palette editor or a custom drawing canvas.

## Decisions

- **Confirmed-state model.** The applet keeps the last confirmed Status snapshot and a per-target pending flag. Controls show confirmed values and update only after acknowledgement. On Conflict it refreshes and does not retry automatically (handover §4.4).
- **Speed slider settles before sending.** Send SetPlayback when the slider is released or after a short idle debounce, never per motion event.
- **Target state is local.** The selected target is transient UI state and is not persisted (handover §4.4).
- **Posters only.** Thumbnails use GetPoster with a box fitted to the widget size. Popup close releases poster resources.

## Risks / Trade-offs

- [libcosmic API churn] → Pin the libcosmic revision with the applet template, as handover §4.2 requires COSMIC-compatible pinned revisions.
- [Reduced-motion signal may be missing on COSMIC] → Show the capability state and keep manual static mode, which the library window provides.

## Open Questions

- Handover FR-01 says the header settings button opens "the management window's settings view", and the popup region table says static mode belongs in the library. Neither shows a static toggle in the popup. This change follows the wireframe and does not add one.
