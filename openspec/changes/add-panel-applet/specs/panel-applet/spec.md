# Spec Delta

## Purpose

Defines the COSMIC panel applet: its icon, popup content and order, target model, playback controls, recents, interaction states and accessibility, as a controller that never owns playback.

## ADDED Requirements

### Requirement: Panel icon and popup
The panel SHALL show one monochrome, theme-aware symbolic icon, and clicking it SHALL open or close a native anchored COSMIC popup. Verified by G9. Source: handover FR-01.

#### Scenario: Click icon
- **WHEN** the user clicks the panel icon
- **THEN** the native popup opens anchored to the icon

#### Scenario: Theme change
- **WHEN** the system switches between light and dark themes
- **THEN** the icon follows the theme

### Requirement: Popup reading order
The popup SHALL present, in this order, a header with title and settings button, the current wallpaper poster with title and play/pause, the display selector, animation speed, frame limit, up to three recent wallpapers and a full-width Manage wallpapers button. Verified by G9. Source: handover FR-01.

#### Scenario: Keyboard traversal
- **WHEN** the user tabs through the popup
- **THEN** focus reaches each interactive control in that reading order

### Requirement: Playback independent of the applet
Closing the popup, reopening it or restarting the panel SHALL NOT change playback, and closing SHALL release preview UI resources. Verified by G9. Source: handover §1, FR-01.

#### Scenario: Panel restart
- **WHEN** the panel restarts while a scene plays
- **THEN** the scene keeps playing without a reset

### Requirement: Target selector
The display dropdown SHALL list Default (all displays) followed by connected display names, changing it SHALL change only the popup's target and presented state, the default target SHALL show the default profile, and per-display overrides SHALL remain in force when editing the default. Verified by G9. Source: handover FR-01.

#### Scenario: Switch target
- **WHEN** the user selects display B
- **THEN** the popup shows B's effective profile and no assignment changes

### Requirement: Speed and frame limit controls
The speed control SHALL be a native slider from 0.25× to 4× with visible value that updates the service on a settled selection, and the frame limit SHALL be a dropdown of 5, 10, 15, 30 and 60 FPS with visible unit and value. Verified by G9. Source: handover FR-01.

#### Scenario: Slider drag
- **WHEN** the user drags the speed slider across ten positions and releases it
- **THEN** the applet sends one SetPlayback call with the final value

### Requirement: Recent wallpapers
The popup SHALL show up to three distinct, most recently successfully assigned wallpapers, newest first, as buttons that explicitly apply to the selected target, with accessible label and tooltip naming the wallpaper and target. Verified by G9. Source: handover FR-01.

#### Scenario: Apply a recent
- **WHEN** the user activates a recent with display B selected
- **THEN** the applet sends Apply for B and the label read before activation named both the wallpaper and B

### Requirement: Native source presentation
When the source is native, the popup SHALL show the backend-supplied title and poster if any, otherwise "COSMIC background" and a placeholder, and SHALL disable animation controls. Verified by G9. Source: handover FR-01.

#### Scenario: Native default
- **WHEN** the default target's source is native
- **THEN** the popup shows "COSMIC background" and the speed and frame-limit controls are disabled

### Requirement: Loading and pending states
While loading, the popup SHALL show the last confirmed snapshot or a placeholder with dependent controls disabled; while a change is pending, it SHALL prevent conflicting actions for that target, update on acknowledgement, and on failure keep the previous confirmed state with an actionable error. Verified by G9. Source: handover FR-01.

#### Scenario: Failed assignment
- **WHEN** Apply from a recent returns `ResourceLimit`
- **THEN** the previous wallpaper stays shown and an actionable error appears

### Requirement: Playing, paused and static presentation
The play/pause icon and accessible label SHALL reflect the confirmed state, and static mode SHALL show a static label and disable animation-only controls. Verified by G9. Source: handover FR-01.

#### Scenario: Paused
- **WHEN** the confirmed state is paused
- **THEN** the button shows play with the accessible label for resuming

### Requirement: Empty library state
With an empty library, the popup SHALL show the static fallback, poster or a placeholder, omit the recents row and keep Manage wallpapers. Verified by G9. Source: handover FR-01.

#### Scenario: Fresh install
- **WHEN** the library has no entries
- **THEN** no recents row appears and Manage wallpapers is available

### Requirement: Service unavailable state
If the service is unreachable, the popup SHALL show an inline unavailable message with Retry, disable playback and assignment actions, and never claim a change succeeded. Verified by G9. Source: handover FR-01.

#### Scenario: Service stopped
- **WHEN** the service is not on the bus
- **THEN** the popup shows unavailable with Retry and no control reports success

### Requirement: Missing display state
The selector SHALL refresh on hotplug and return to the default target if the selected display disconnects, without modifying its persisted override. Verified by G9. Source: handover FR-01.

#### Scenario: Selected display unplugged
- **WHEN** display B is selected and then unplugged
- **THEN** the selector shows Default and B's overrides stay stored

### Requirement: Layout and accessibility
The popup SHALL use a compact single column starting at about 320–360 logical pixels, adapt to panel orientation, space, fractional scaling and text size, scroll rather than clip, give every icon-only action an accessible name and tooltip, and respect reliable reduced-motion signals. Verified by G9. Source: handover FR-01.

#### Scenario: Vertical panel at 150% text
- **WHEN** the panel is vertical and text size is 150%
- **THEN** all controls stay reachable, scrolling if needed, and none is clipped

#### Scenario: Icon-only settings button
- **WHEN** a screen reader focuses the settings button
- **THEN** it announces an accessible name

### Requirement: Navigation to the library
The settings button SHALL open the management window's settings view and Manage wallpapers SHALL open the library window, passing the popup's selected target. Verified by G9 and G10. Source: handover FR-01, FR-02.

#### Scenario: Manage wallpapers
- **WHEN** the user activates Manage wallpapers with display B selected
- **THEN** the library window opens with B as the initial target
