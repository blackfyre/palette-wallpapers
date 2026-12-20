# Spec Delta

## Purpose

Defines the constraints any COSMIC background integration must meet and the real-session evidence (gate G1) required before a deployment design is selected or desktop activation work proceeds.

## ADDED Requirements

### Requirement: Single effective wallpaper surface owner per output
Each output SHALL have exactly one effective wallpaper surface owner, and the integration SHALL NOT rely on a second layer-shell background client appearing above cosmic-bg. Verified by G1. Source: handover §6.

#### Scenario: Competing daemon rejected
- **WHEN** a candidate mechanism places an independent `Layer::Background` surface beside cosmic-bg's surface on the same output
- **THEN** the G1 evaluation records it as failing

#### Scenario: Ownership is deterministic
- **WHEN** the session goes through login, panel restart, compositor or session reconfiguration and renderer failure
- **THEN** the same component owns the background on each output every time
- **AND** the check runs on a single output and again with two outputs connected

#### Scenario: Ownership with two outputs
- **WHEN** two outputs are connected, one in native mode and one with a managed scene, and the session goes through the same events
- **THEN** each output has exactly one owner after every event, and both outputs show their expected content

### Requirement: No destructive platform workarounds
The integration SHALL NOT disable shell supervision by repeatedly killing cosmic-bg, and SHALL NOT replace distribution-owned executables, alter the system session or publish a fork without a separate product or packaging decision. Verified by G1 and G8. Source: handover §6, §6.1.

#### Scenario: Kill loop
- **WHEN** a candidate mechanism depends on terminating cosmic-bg so that its own surface wins
- **THEN** the candidate is rejected

#### Scenario: Spike needs a session change
- **WHEN** a spike experiment requires an installation or production change to the desktop
- **THEN** the experiment waits for the boss's explicit permission before it runs

### Requirement: Native and managed mode switching
The integration SHALL switch between native static wallpaper and animated scenes and restore the original configuration and ownership, and SHALL support simultaneous native and managed outputs. Verified by G1. Source: handover §2.4, §6.

#### Scenario: Restore native
- **WHEN** a managed scene is active and the user restores native mode
- **THEN** COSMIC's current native settings, including colour, gradient and light/dark mode, govern that output again

#### Scenario: Mixed outputs
- **WHEN** one output uses native and another uses a managed scene
- **THEN** both display correctly at the same time
- **AND** if the backend cannot do this, G1 fails
- **AND** the evidence comes from a run with two connected outputs whose scale and refresh rate differ; a single-output run does not satisfy this scenario

### Requirement: Surface does not interfere with input or layout
The wallpaper surface SHALL NOT intercept input, take keyboard focus or reserve workspace space, and SHALL handle output hotplug, scaling and orientation. Verified by G1. Source: handover §6.

#### Scenario: Click on desktop background
- **WHEN** the user clicks or types while the managed surface is visible
- **THEN** the surface receives no keyboard focus and reserves no exclusive zone

#### Scenario: Rotated output
- **WHEN** an output is rotated or its scale changes
- **THEN** the surface follows the new transform without restarting other outputs
- **AND** the check runs with a single output and again with two outputs connected, where the second run shows that the unchanged output keeps its surface

#### Scenario: Second output hotplugged
- **WHEN** a second output is connected or disconnected while the first output shows a managed scene
- **THEN** the first output's surface continues without a restart, and the second output gets or releases its own surface

### Requirement: Lock screen and suspend safety
The renderer SHALL never expose an animated or custom wallpaper over the session lock or capture lock input, the lock screen SHALL remain functional and static, and suspend and resume SHALL not create an animation backlog. Verified by G1. Source: handover §6.

#### Scenario: Session locks
- **WHEN** the session locks while a scene animates
- **THEN** the native lock screen shows, the renderer draws nothing over it and no lock input reaches the renderer

#### Scenario: Resume from suspend
- **WHEN** the system resumes from suspend
- **THEN** animation continues from the frozen phase without replaying missed frames

### Requirement: GPU presentation path proven on a layer surface
Before activation work, a prototype SHALL demonstrate correct wgpu presentation on a configured layer surface, including surface lifetime, viewport and fractional scaling, output removal and compositor-compatible adapter selection. Verified by G1. Source: handover §4.2, §6.1.

#### Scenario: Output removed during presentation
- **WHEN** an output is unplugged while its surface presents frames
- **THEN** the prototype releases that surface without a crash or a protocol error, and other outputs continue
- **AND** the evidence comes from a run with two connected outputs; unplugging the only output proves the release without a crash, but not that other outputs continue

#### Scenario: Distinct scale and refresh
- **WHEN** the prototype presents on two outputs whose scale and refresh rate differ
- **THEN** each output's buffer size, scale and presentation rate match that output's configuration

#### Scenario: Adapter selection on the workstation
- **WHEN** the prototype runs on the Intel Arc Pro B50 workstation
- **THEN** the report records the selected adapter, same-device presentation result and any multi-adapter behaviour

### Requirement: Clean install and uninstall
The candidate integration SHALL install and uninstall cleanly without leaving a persistent competing wallpaper layer. Verified by G1 and G8. Source: handover §6.

#### Scenario: Uninstall
- **WHEN** the backend is uninstalled
- **THEN** native COSMIC background behaviour returns and no extra wallpaper surface remains

### Requirement: Recorded compatibility matrix and decision
The G1 result SHALL record exact COSMIC, cosmic-session, cosmic-bg, compositor and Wayland protocol, kernel, Mesa and GPU driver versions, and support SHALL be declared only for verified combinations. Verified by G1. Source: handover §6.1, §7.

#### Scenario: Unverified release
- **WHEN** a COSMIC release not in the matrix is considered
- **THEN** it is not declared supported

#### Scenario: Second-display checks not yet run
- **WHEN** the single-display checks have passed but a check that needs a second display has not run
- **THEN** the decision record states G1 as incomplete, not passed
- **AND** activation-dependent tasks in later changes remain blocked

### Requirement: Stop rule when G1 fails
If no supported ownership mechanism or acceptable compatible-service design is verified, desktop activation work SHALL stop and only the standalone preview and scene core SHALL be retained. Verified by G1. Source: handover §6.

#### Scenario: No viable mechanism
- **WHEN** every candidate fails at least one G1 item
- **THEN** the decision record states G1 failed and activation-dependent tasks in later changes remain blocked
