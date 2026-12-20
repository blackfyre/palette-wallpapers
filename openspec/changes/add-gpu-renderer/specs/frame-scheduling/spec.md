# Spec Delta

## Purpose

Defines how often each output is redrawn: bounded, cap-limited scheduling driven by due content changes, with zero animation redraws when idle and isolation between outputs.

## ADDED Requirements

### Requirement: Frame cap values
Each output SHALL have a frame cap of 5, 10, 15, 30 or 60 FPS with a default of 30 FPS, and SHALL never present more often than its cap or output readiness allows. Verified by G6. Source: handover FR-03, §4.3.

#### Scenario: Smooth cycle at 15 FPS cap
- **WHEN** a smooth-interpolated cycle runs with a 15 FPS cap on a 60 Hz output
- **THEN** at most 15 frames per second are presented

### Requirement: Present only on change
The scheduler SHALL send a fresh frame only when content or the output changes, schedule by due content changes rather than repeated identical frames, and skip obsolete presentations while maintaining APNG state. Verified by G6. Source: handover §4.3, §7.

#### Scenario: Stepped palette slower than cap
- **WHEN** the only animation is a step cycle with step_ms 400 and the cap is 30 FPS
- **THEN** the output presents about 2.5 frames per second

### Requirement: Bounded queue
The scheduler SHALL never queue unbounded frames. Verified by G6. Source: handover §4.3.

#### Scenario: Compositor stalls
- **WHEN** the compositor stops sending frame callbacks for 10 seconds
- **THEN** no more than a fixed small number of frames is pending and no backlog is replayed afterwards

### Requirement: Zero redraws when idle
Paused, static, disconnected, locked, sleeping, suspended or temporarily unmapped outputs SHALL have zero scheduled animation redraws, and a configuration change MAY cause one fresh frame. Verified by G6. Source: handover FR-03, §4.3.

#### Scenario: Paused output
- **WHEN** an output is paused for 60 seconds
- **THEN** its scheduled redraw counter does not increase

#### Scenario: Unmapped output
- **WHEN** an output is temporarily unmapped
- **THEN** it produces no frames

### Requirement: Visibility and reduced-motion signals
Reliable occlusion signals MAY suspend playback; when occlusion or reduced-motion signals are unsupported the capability state SHALL be published, and when reliable reduced motion is enabled a static t=0 poster SHALL show while the requested mode and frozen phase are preserved and resumed when the preference is disabled. Verified by G5 and G6. Source: handover FR-03.

#### Scenario: Reduced motion enabled
- **WHEN** a reliable reduced-motion signal turns on while a scene plays at 4,000 ms
- **THEN** the output shows the t=0 poster and the playback mode stays playing

#### Scenario: Reduced motion disabled
- **WHEN** the signal turns off again
- **THEN** animation resumes from 4,000 ms

### Requirement: Output independence
Scheduling for unrelated outputs SHALL be isolated, and hotplug, mode or scale changes and reconnects SHALL NOT restart unrelated outputs; two outputs with the same source SHALL have independent clocks. Verified by G5. Source: handover FR-03, §4.3.

#### Scenario: Second display hotplugged
- **WHEN** a second display connects while the first animates
- **THEN** the first display's effective time continues without a reset

#### Scenario: Same source on two outputs
- **WHEN** both outputs show the same scene, assigned at different times
- **THEN** each output's phase depends only on its own clock
