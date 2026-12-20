# Proposal

## Why

Inspection, import, removal, preview, scaling, static mode and settings need more space than the applet popup provides (handover FR-02). The library window is a separate native libcosmic application window. It is part of build step 5 (handover §7). It is split from the applet for the reason stated in `add-panel-applet`.

## What Changes

- A libcosmic application window with library and settings views, two columns on wide windows and stacked when constrained.
- Gallery with paginated poster thumbnails, sort, applied marker and selection independent of application.
- Detail pane with metadata, validation and availability, one bounded preview, and staged draft controls applied atomically.
- Import (file or scene folder via the native local picker) with progress, cancellation and diagnostics.
- Removal with confirmation naming affected assignments and the native fallback, and conflict handling.
- Use COSMIC background and Reset display overrides actions.
- Settings view: per-target speed, frame cap and scaling, diagnostic export, capability status and retained disconnected display profiles.

## Capabilities

### New Capabilities

- `library-window`: the management window's library and settings views, their states and accessibility.

### Modified Capabilities

None.

## Impact

- New workspace member: library window crate using libcosmic, depending on the IPC contract only. The applet and library may share one application window crate with separate views (handover FR-02).
- Depends on `add-background-service` for all operations.
- Gate: G10.
- Topic guidance "Frontend Boundary Patterns" (handover §8): service authority, shared DTOs, invalidation and local UI drafts.
