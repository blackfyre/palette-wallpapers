# Spec Delta

## Purpose

Defines effective scene time for one output and how palette cycles and APNG frames are evaluated against it, so animation is deterministic, phase-continuous and safe over long runtimes.

## ADDED Requirements

### Requirement: Playback modes and speed values
Playback SHALL have three distinct modes, playing, paused and static, and speed SHALL be 0.25× to 4× in 0.25× increments with default 1×. Verified by G3. Source: handover FR-03.

#### Scenario: Invalid speed
- **WHEN** a speed of 1.1× is requested
- **THEN** it is rejected

#### Scenario: Default speed
- **WHEN** no speed is set
- **THEN** effective speed is 1×

### Requirement: Monotonic effective scene time
In playing mode, effective scene time SHALL advance from a monotonic clock multiplied by the current speed, and a speed change SHALL preserve the phase at the change instant and alter only the subsequent rate. Verified by G3. Source: handover FR-03.

#### Scenario: Speed change continuity
- **WHEN** speed changes from 1× to 2× at effective time 10,000 ms
- **THEN** effective time is 10,000 ms immediately after the change and then advances 2 ms per elapsed millisecond

#### Scenario: Wall-clock jump
- **WHEN** the system wall clock is set back one hour
- **THEN** effective time does not move backwards

### Requirement: Pause and resume
Pause SHALL freeze the last presented animation time, and resume SHALL re-anchor the clock at that value without a jump. Verified by G3. Source: handover FR-03.

#### Scenario: Resume after a long pause
- **WHEN** a scene is paused at 5,000 ms for 10 minutes and then resumed
- **THEN** the first presented time after resume is 5,000 ms

### Requirement: Static mode
Static mode SHALL display the poster at t=0 and SHALL not advance, returning from static to playing SHALL start at t=0, paused-to-static SHALL reset to the poster, and choosing the identical source and settings SHALL be idempotent and SHALL NOT reset a clock. Verified by G3. Source: handover FR-03.

#### Scenario: Static to playing
- **WHEN** a scene in static mode switches to playing
- **THEN** effective time starts at 0

#### Scenario: Identical reselection
- **WHEN** the same source and settings are applied again while playing at 7,000 ms
- **THEN** effective time continues from 7,000 ms

### Requirement: Clock start and suspension rules
A genuinely different source SHALL start at t=0, reconnect or service restart SHALL start at t=0, a persisted paused mode SHALL display t=0 until resumed, and suspend, sleep, lock or reliable visibility pause SHALL freeze time without accumulating it while leaving the user playback mode unchanged. Verified by G3. Source: handover FR-03.

#### Scenario: Suspend
- **WHEN** a playing scene at 3,000 ms is suspended for one hour and then resumed
- **THEN** animation continues from 3,000 ms and the playback mode is still playing

#### Scenario: Restart while paused
- **WHEN** the service restarts with a persisted paused mode
- **THEN** the output shows t=0 until the user resumes

### Requirement: Colour cycle evaluation from the source palette
Each palette SHALL be evaluated from its original immutable entries at effective time t, with n = last − first + 1, q = t / step_ms, k = floor(q), f = q − k, forward source index first + ((i − first − k) mod n), reverse first + ((i − first + k) mod n), Euclidean modulo, and k reduced modulo n before indexing. Verified by G3. Source: handover §3.2.

#### Scenario: Forward fixture
- **WHEN** the palette is [red, green, blue], one forward cycle covers 0..2, and t equals one step
- **THEN** the evaluated palette is [blue, red, green]

#### Scenario: Reverse fixture
- **WHEN** the same palette has a reverse cycle and t equals one step
- **THEN** the evaluated palette is [green, blue, red]

#### Scenario: Full wrap
- **WHEN** t equals three steps in either direction
- **THEN** the evaluated palette equals the source ordering

#### Scenario: Long runtime
- **WHEN** t is 10^12 ms
- **THEN** evaluation completes without overflow and matches the result for t mod (n × step_ms)

### Requirement: Cycle interpolation
Step interpolation SHALL use the source colour at k, smooth interpolation SHALL blend it toward the source for k+1 by f in linear-light RGB with sRGB conversion, and alpha SHALL remain unchanged. Verified by G3. Source: handover §3.2.

#### Scenario: Smooth half step
- **WHEN** a smooth cycle is evaluated at f = 0.5 between sRGB black and sRGB white
- **THEN** the result is the linear-light midpoint converted to sRGB (about 188 per channel), not 128, within the fixture tolerance

### Requirement: Independent cycles and untouched entries
Entries outside all declared ranges SHALL NOT change, cycles and layers on one output SHALL share scene time with independent step durations, all SHALL start at phase zero with no phase offset, and phase zero SHALL equal the source palette. Verified by G3. Source: handover §3.2.

#### Scenario: Two cycles, different steps
- **WHEN** cycle A has step_ms 125 and cycle B has step_ms 400, at t = 400 ms
- **THEN** cycle A has advanced 3 steps (k = 3, f = 0.2) and cycle B 1 step

#### Scenario: Non-cycling index
- **WHEN** index 10 lies in no cycle
- **THEN** its colour equals the source entry at every t

#### Scenario: Duplicate palette colours
- **WHEN** indices 32 and 33 hold the same colour and both lie in a cycle
- **THEN** each is moved as a separate entry

### Requirement: APNG frame timing
APNG playback SHALL normalise a zero delay numerator to 10 ms and a zero denominator to 100, accumulate positive durations with sufficient precision rather than per-frame integer rounding, honour finite play counts (0 = infinite) by holding the last displayed frame before disposal, and use its own durations against the shared scene time. Verified by G4. Source: handover §3.1, §3.3.

#### Scenario: Fractional delays
- **WHEN** 300 frames each have delay 1/30 s
- **THEN** one playthrough lasts exactly 10 s and frame 299 starts at 299/30 s

#### Scenario: Finite loop ends
- **WHEN** an APNG with play count 2 finishes its second playthrough
- **THEN** the last displayed frame is held and the palette continues cycling

#### Scenario: Zero delay
- **WHEN** a frame has delay numerator 0
- **THEN** its duration is 10 ms
