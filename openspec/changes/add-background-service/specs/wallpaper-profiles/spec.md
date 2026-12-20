# Spec Delta

## Purpose

Defines the profile model the service owns: a default profile, field-level display overrides, the exact effect of each mutation, native mode, recents and behaviour when a managed source is unavailable.

## ADDED Requirements

### Requirement: Default profile and initial values
The default profile SHALL contain source, playback mode, speed, frame cap and scaling, with initial values native, playing (inactive while native), 1×, 30 FPS and fill. Verified by G5 and G7. Source: handover §2.4.

#### Scenario: First start
- **WHEN** the service starts with no state
- **THEN** GetStatus shows a default profile of native, playing, 1000 speed_milli, 30 FPS and fill

### Requirement: Field-level inheritance
A display override SHALL store only explicitly set fields, each effective field SHALL resolve to the explicit display value or else the default value, and a missing override SHALL be distinct from an explicit value equal to the default. Verified by G5. Source: handover §2.4.

#### Scenario: Explicit value equal to default
- **WHEN** a display sets fps 30 explicitly and the default later changes to 60
- **THEN** that display stays at 30

#### Scenario: Inherited value
- **WHEN** a display has no fps override and the default changes to 60
- **THEN** that display's effective fps becomes 60

### Requirement: Source semantics
Source SHALL be native or managed(wallpaper_id), playback mode SHALL control only managed sources, settings SHALL be retained in native mode without scheduling, and selecting a source SHALL NOT silently alter speed, frame cap, scaling or playback mode. Verified by G5. Source: handover §2.4.

#### Scenario: Assign keeps speed
- **WHEN** a display at 2× speed is assigned a new wallpaper without a patch
- **THEN** its speed stays 2×

### Requirement: Mutation effects
The service SHALL apply each action exactly as in handover §2.4: assign to default changes only inheriting displays, assign to display sets only its source override, editing a default field affects only inheriting displays, and editing a display field sets an explicit override even when equal to the default. Verified by G5. Source: handover §2.4.

#### Scenario: Assign to default
- **WHEN** the default source changes while display B has a source override
- **THEN** only displays inheriting source change wallpaper and B keeps its other overrides

#### Scenario: Default pause is not global
- **WHEN** the default mode is set to paused and display B has an explicit mode playing
- **THEN** B keeps playing

### Requirement: Restore native and clear override
RestoreNative(default) SHALL make the default source native while managed display source overrides remain; RestoreNative(display) SHALL explicitly override that display's source to native and preserve other fields; ClearOverride SHALL remove only listed fields, recompute the effective profile at once, and treat all five fields as reset. Verified by G5 and G7. Source: handover §2.4, §4.4.

#### Scenario: Restore native on default
- **WHEN** RestoreNative(default) runs and display B has a managed source override
- **THEN** B keeps its managed wallpaper

#### Scenario: Clear absent field
- **WHEN** ClearOverride lists `scaling` for a display without a scaling override
- **THEN** the call succeeds as a no-op for that field

### Requirement: Apply transaction
Apply SHALL be one durable conditional mutation of source plus explicitly supplied non-source fields, SHALL validate availability, resource capacity and the complete resolved profile first, and a no-change Apply SHALL be idempotent without reset, recents reorder or revision change. Verified by G7. Source: handover FR-02, §4.4, §4.5.

#### Scenario: Patch with assignment
- **WHEN** Apply sets wallpaper W with patch scaling `fit` on display B
- **THEN** B's source and scaling overrides are written in one commit and other fields still inherit

#### Scenario: Repeat Apply
- **WHEN** the same Apply is sent twice
- **THEN** the second returns the same revision and does not reset the clock

#### Scenario: Resource limit
- **WHEN** preparing W for an affected output exceeds the budget
- **THEN** Apply returns `ResourceLimit` and every previous profile stays in force

### Requirement: Playback and scaling mutations
SetPlayback SHALL set only present fields, all-or-nothing, with explicit display values overriding defaults, and SetScaling SHALL set the scaling field independently. Verified by G7. Source: handover §4.4.

#### Scenario: Partial playback update
- **WHEN** SetPlayback sends only fps 60 for display B
- **THEN** only B's fps override changes

### Requirement: Prepare before commit, present after commit
Apply SHALL prepare the effective profiles of affected connected outputs without displacing current resources, keep every previous profile if any preparation fails, persist the change and recents atomically before exposing the new requested state, then present, reporting post-commit failure as degraded without overwriting the durable selection. Verified by G7 and G6. Source: handover §4.5.

#### Scenario: Presentation fails after commit
- **WHEN** the GPU device is lost after commit
- **THEN** the output reports degraded with the last valid poster or native fallback and the durable selection is unchanged

### Requirement: Disconnected targets
Applying to a disconnected display SHALL return UnsupportedOutput, while clearing or resetting a known disconnected display SHALL be allowed. Verified by G7. Source: handover §4.4.

#### Scenario: Apply to disconnected display
- **WHEN** Apply targets a known but disconnected display
- **THEN** it returns `UnsupportedOutput`

### Requirement: Recents
Recents SHALL hold at most three distinct wallpaper IDs, newest successful changed assignment first, excluding selection and preview, and removal SHALL delete missing entries; the applet's transient target selection SHALL NOT be persisted. Verified by G7 and G9. Source: handover §4.4.

#### Scenario: Fourth wallpaper
- **WHEN** a fourth distinct wallpaper is assigned
- **THEN** recents hold the three newest, newest first

#### Scenario: Reassign an existing recent
- **WHEN** the second recent is assigned again to a different target
- **THEN** it moves to the front without duplication

### Requirement: Native settings stay authoritative
When native mode is active, COSMIC's own settings SHALL remain authoritative; while managed, changes in native settings SHALL update the native configuration or fallback without stealing the managed source, and switching back SHALL restore current native settings, not a stale snapshot. Verified by G1 and G5. Source: handover §2.4.

#### Scenario: Native colour changed while managed
- **WHEN** the user changes the COSMIC background colour while a managed scene is active
- **THEN** the managed scene stays and a later RestoreNative shows the new colour

### Requirement: Unavailable managed source
When a managed source is unavailable, the service SHALL preserve the requested source, render its last valid poster if validated and available or else delegate to native, report degraded or unavailable, and retry only on explicit action or relevant resource, output or device recovery, never tightly. Verified by G5 and G6. Source: handover FR-03, §4.4.

#### Scenario: Asset files missing
- **WHEN** an assigned wallpaper's files are missing at start-up
- **THEN** the assignment is kept, the output shows the native fallback or last valid poster, and the state is reported

#### Scenario: RetryTarget
- **WHEN** RetryTarget is called for that target
- **THEN** one bounded re-preparation runs without changing durable settings
