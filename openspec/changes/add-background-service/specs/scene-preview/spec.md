# Spec Delta

## Purpose

Defines bounded, isolated animated previews that the service renders with the CPU reference path for the library window, without touching assignments or wallpaper surfaces.

## ADDED Requirements

### Requirement: Preview limits
BeginPreview SHALL accept only a validated available asset, allow one preview per bus peer and at most two service-wide, and replace an older preview of the same peer by closing its handle. Verified by G6 and G7. Source: handover §3.1, §4.4.

#### Scenario: Third peer
- **WHEN** two peers each hold a preview and a third peer calls BeginPreview
- **THEN** the call returns `Busy`

#### Scenario: Same peer opens another
- **WHEN** a peer with an open preview calls BeginPreview for another wallpaper
- **THEN** the old preview handle is closed

### Requirement: Preview frames
GetPreviewFrame SHALL be nonblocking, return only the latest frame with no queue, at most 15 FPS, absent when unchanged or unready, at most 640 × 360, using the CPU reference composition rules, with an independent t=0 clock, and falling back to the poster if work exceeds budget. Verified by G6 and G7. Source: handover §3.1, §4.4.

#### Scenario: Unchanged frame
- **WHEN** GetPreviewFrame is called with the latest sequence already delivered
- **THEN** it returns absent

### Requirement: Preview lifetime and isolation
EndPreview SHALL release resources and be idempotent for the caller's own closed handle, previews SHALL close on peer disappearance or 30 seconds idle, other peers SHALL NOT read or close them, and previewing SHALL never write assignments or acquire a wallpaper surface. Verified by G7. Source: handover §4.1, §4.4.

#### Scenario: Other peer reads a preview
- **WHEN** peer B calls GetPreviewFrame with peer A's preview ID
- **THEN** the call fails with `NotFound`

#### Scenario: Idle expiry
- **WHEN** a preview receives no call for 30 seconds
- **THEN** it is closed and its resources are released
