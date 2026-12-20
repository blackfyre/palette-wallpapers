# Proposal

## Why

Users control wallpapers from a small native COSMIC panel applet (handover FR-01). The applet is a controller, not the renderer: playback must not depend on it (handover §1). This is part of build step 5 (handover §7).

The handover groups the applet and the library as one step. This change splits them because they are separate surfaces with separate gates (G9 and G10) and can be built and verified independently on the same IPC contract.

## What Changes

- A libcosmic panel applet with one monochrome, theme-aware symbolic icon and a native anchored popup.
- Popup content in the wireframe's reading order: header with settings, current wallpaper poster and play/pause, display target, animation speed, frame limit, recent wallpapers and Manage wallpapers.
- Interaction states: loading, playing and paused, pending, empty library, service unavailable and missing display.
- Accessibility: keyboard reachability in reading order, accessible names and tooltips, reduced-motion respect, manual static mode.

## Capabilities

### New Capabilities

- `panel-applet`: the COSMIC panel applet and popup behaviour, states and accessibility.

### Modified Capabilities

None.

## Impact

- New workspace member: applet crate using libcosmic from the official COSMIC applet template (handover §4.2), depending on the IPC contract only.
- Settings and Manage wallpapers open the window from `add-library-window`.
- Panel integration depends on the G1 result and on `add-background-service`.
- Gate: G9.
- ADR 0018 (Accepted): no i18n requirement in v1; if enabled, BCP 47 tags with en-GB as default unless decided otherwise.
