# Design

## Context

Handover §6.1 recommends a native Fedora package with user-session integration and an independently enabled applet, and defers Flatpak and other desktops. The ownership mechanism comes from the G1 decision. The project licence is MIT.

## Goals / Non-Goals

**Goals:**
- A package set that can be installed, activated by opt-in, rolled back and removed without leaving a competing surface.
- Evidence for every gate recorded before any release claim.

**Non-Goals:**
- Flatpak packaging and other desktop environments (deferred by handover §6.1).
- Deciding name, application ID, distribution channel or fork versus upstream.

## Decisions

- **Two packages.** One package for the backend (service and renderer inside the G1-selected owner) and one for the applet, so the applet can be enabled, disabled or removed independently. Removing the applet does not stop playback (handover §6.1).
- **Opt-in activation.** Installing does not change the active wallpaper. The user activates managed wallpapers explicitly; native stays the default.
- **Supervision.** Run under COSMIC session supervision as selected by G1. A bounded restart policy prevents loops. When the backend cannot safely recover, it falls back to native static and records the reason.
- **Signing.** Packages are signed. The signing key and channel follow the distribution-channel decision, which stays open.
- **Release checklist** in `docs/release-checklist.md`: one line per gate G1–G11 with evidence link, environment, results, limitations and approved exceptions, plus the open-decision list. Release is blocked while any line is empty.

## Risks / Trade-offs

- [G1 selects a mechanism that needs a cosmic-bg replacement] → That requires a separate product and packaging decision by the boss (handover §6). The packaging tasks stay blocked until it exists.
- [Application ID undecided] → Package names, bus names and desktop files use a placeholder that the release checklist forbids shipping.

## Open Questions

These stay open by handover decision; this change only records them as release blockers:
- Product name and application ID (handover §6.1, §8).
- Distribution channel (handover §6.1, §8).
- cosmic-bg fork versus upstream support, and final package ownership and service method (handover §6, §6.1).
