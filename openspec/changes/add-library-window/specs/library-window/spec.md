# Spec Delta

## Purpose

Defines the native library and settings window: gallery, selection and preview, staged atomic Apply, import, removal, native and reset actions, settings, states and keyboard accessibility.

## ADDED Requirements

### Requirement: Window and layout
The library SHALL be a separate native libcosmic application window, with library and settings views that MAY share one window, using two columns on sufficiently wide windows and stacked layout when space is constrained. Verified by G10. Source: handover FR-02.

#### Scenario: Narrow window
- **WHEN** the window is resized narrower than the two-column threshold
- **THEN** gallery and detail stack vertically and every control stays reachable

### Requirement: Target model
The window SHALL use the same default and display target model as the applet, with the initial target taken from the calling applet's selection if present, otherwise default, and target changes SHALL never create overrides by themselves. Verified by G10. Source: handover FR-02.

#### Scenario: Opened from applet with display B
- **WHEN** the applet opens the window with display B selected
- **THEN** the target shows B

### Requirement: Gallery
The gallery SHALL show paginated static poster thumbnails sorted by title ascending by default, optionally descending, with stable ID breaking ties, and SHALL mark the entry applied to the selected target independently of gallery selection. Verified by G10. Source: handover FR-02, §4.4.

#### Scenario: Applied versus selected
- **WHEN** the user selects entry Forest while Harbour is applied to the target
- **THEN** Harbour shows the applied marker and Forest shows selection

### Requirement: Selection does not apply
A gallery click SHALL change only selection and preview, and the current wallpaper SHALL stay unchanged until Apply. Verified by G10. Source: handover FR-02.

#### Scenario: Browse gallery
- **WHEN** the user clicks five entries in turn
- **THEN** no Apply call is sent

### Requirement: Detail pane
The detail pane SHALL show title, author and licence if present, asset types, validation and availability, one selected preview, and scaling and playback mode controls, and unavailable entries SHALL not be applicable until reimported or removed. Verified by G10. Source: handover FR-02.

#### Scenario: Missing entry
- **WHEN** the selected entry's availability is missing
- **THEN** it is visibly unavailable and Apply is disabled

### Requirement: Staged atomic Apply
Detail controls SHALL be a draft for the target submitted atomically with the chosen wallpaper in one Apply, an assignment with no edited fields SHALL change only the source override, edited fields SHALL become overrides, and a dirty draft SHALL be discarded on target change only after confirmation. Verified by G10. Source: handover FR-02.

#### Scenario: Apply with edited scaling
- **WHEN** the user edits scaling to fit and presses Apply
- **THEN** one Apply call carries the wallpaper and a patch with only scaling

#### Scenario: Dirty draft and target change
- **WHEN** the draft is dirty and the user changes target
- **THEN** a confirmation appears before the draft is discarded

#### Scenario: Double submission
- **WHEN** the user presses Apply twice quickly
- **THEN** only one Apply is sent

### Requirement: Animated detail preview
The window SHALL open at most one animated detail preview at the bounded service rate with its own t=0 clock, cancel it on selection change, close, reliable hide or another preview opening, show the static poster when animation cannot start, and never write assignments. Verified by G10 and G6. Source: handover FR-02, §4.4.

#### Scenario: Window hidden
- **WHEN** a reliable signal reports the window hidden
- **THEN** the preview ends and no more frame requests are sent

#### Scenario: Preview unavailable
- **WHEN** the animated_preview capability is false
- **THEN** the static poster shows and no playing indicator appears

### Requirement: Import
Import SHALL offer File or Scene folder through a native local picker, show job progress with cancellation before commit and terminal diagnostics by code, never show an invalid import as a valid entry, and select a successful import without applying it. Verified by G10 and G2. Source: handover FR-02.

#### Scenario: Successful import
- **WHEN** an import succeeds
- **THEN** the new entry is selected and nothing is applied

#### Scenario: Cancel
- **WHEN** the user cancels during validation
- **THEN** the job ends cancelled and no entry appears

### Requirement: Removal
Remove SHALL ask for confirmation naming every affected assignment and the native fallback, remove only the managed copy, and on a conflict because assignments changed after confirmation SHALL refresh and ask again. Verified by G10. Source: handover FR-02.

#### Scenario: Remove an active entry
- **WHEN** the user removes a wallpaper applied to the default and to display B
- **THEN** the confirmation names the default and B and states they will use the COSMIC background

#### Scenario: Conflict after confirmation
- **WHEN** Remove returns `Conflict`
- **THEN** the window refreshes and shows a new confirmation with the current affected assignments

### Requirement: Native and reset actions
Use COSMIC background SHALL send RestoreNative for the selected target, and Reset display overrides SHALL clear all override fields for an individual display and SHALL be disabled for the default target. Verified by G10. Source: handover FR-02.

#### Scenario: Default target
- **WHEN** the target is Default
- **THEN** Reset display overrides is disabled

### Requirement: Settings view
The settings view SHALL offer per-target speed, frame cap and scaling as separate absolute mutations, local diagnostic export, renderer and session capability status, and a list of retained disconnected display profiles with their explicit overrides and a reset or forget action, without silently applying global settings. Verified by G10. Source: handover FR-02.

#### Scenario: Forget a disconnected display
- **WHEN** the user forgets a retained disconnected display
- **THEN** the window sends ClearOverride with all five fields for it

### Requirement: Empty and unavailable states
With an empty library the window SHALL show Import and native fallback actions with no phantom gallery or preview; with the service unavailable it SHALL show Retry and a read-only last confirmed view, allow choosing an import path, and submit only while connected. Verified by G10. Source: handover FR-02.

#### Scenario: Service unavailable
- **WHEN** the service disconnects
- **THEN** the window shows Retry, keeps the last confirmed view read-only and disables Apply, Remove and Import submission

### Requirement: Pending state and keyboard navigation
Pending operations SHALL follow the applet's interaction states, keeping the previous confirmed state until acknowledgement and preventing double submission, and keyboard navigation SHALL cover gallery selection, labelled controls, confirmation dialogs and errors. Verified by G10. Source: handover FR-02.

#### Scenario: Keyboard only
- **WHEN** the user operates the window with the keyboard only
- **THEN** they can select an entry, edit the draft, apply, confirm a removal and read errors
