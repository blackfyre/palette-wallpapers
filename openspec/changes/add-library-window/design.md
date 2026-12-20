# Design

## Context

Handover FR-02 defines the window regions and behaviour. The service is authoritative. The window holds only a local draft and the last confirmed snapshot.

## Goals / Non-Goals

**Goals:**
- Selection, preview, draft and applied state stay strictly separate.
- One Apply call per user Apply action.

**Non-Goals:**
- An artwork editor, converter or auto-quantiser (handover §1, §3.4).
- Animated gallery thumbnails.

## Decisions

- **Draft per target.** The detail controls form a draft keyed by target. Apply sends one Apply with wallpaper ID and a ProfilePatch of edited fields only. A target change with a dirty draft asks for confirmation before discarding.
- **Settings view uses absolute mutations.** SetPlayback, SetScaling and ClearOverride, separate from the Apply draft (handover FR-02).
- **Preview loop.** Poll GetPreviewFrame at no more than 15 FPS only while the window is visible, one request in flight, discard responses whose preview ID or selection is stale. End the preview on selection change, close, reliable hide or opening another preview.
- **Pagination.** Fetch pages with the current revision. On Conflict, restart from offset 0 and keep the selection by ID if still present.
- **Import picker.** Use the native portal or libcosmic file chooser for a local path. The path is passed as data. The window never reads or validates the files itself.

## Risks / Trade-offs

- [Revision increments for output changes force pagination restarts] → Accept, as handover §4.4 defines. The restart cost is at most 1000 entries at 100 per page.
- [Removal conflicts after confirmation] → Remove uses the revision seen at confirmation. On Conflict, refresh and ask again with the new affected assignments.
