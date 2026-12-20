# Spec Delta

## Purpose

Defines how physical displays map to persistent app-assigned output IDs, how profiles of disconnected displays are retained, and the limits on retained profiles.

## ADDED Requirements

### Requirement: Persistent output identity matching
Each output SHALL have a persistent app-assigned ID mapped to the advertised connector name and available make, model and serial, matched first by a unique nonempty hardware serial with compatible make and model, otherwise by connector name plus compatible metadata when exactly one candidate exists. Verified by G5. Source: handover FR-03.

#### Scenario: Same monitor, different port
- **WHEN** a monitor with a unique serial moves from DP-1 to DP-2
- **THEN** it keeps its output ID and overrides

#### Scenario: No serial, same connector
- **WHEN** a monitor without serial reconnects on the same connector with matching make and model and no other candidate
- **THEN** it keeps its output ID

### Requirement: Ambiguous identity
If matching is ambiguous or conflicting, the output SHALL be treated as new, old profiles SHALL be preserved for inspection and manual recreation, and overrides SHALL NOT be moved or transferred silently. Verified by G5. Source: handover FR-03.

#### Scenario: Two identical monitors without serials
- **WHEN** two monitors of the same make and model without serials swap connectors
- **THEN** both are treated as new outputs and the old profiles remain listed as disconnected

### Requirement: Retained disconnected profiles
The service SHALL retain at most 64 disconnected profiles, let the user forget one via ClearOverride of all fields, clean inactive empty records, and SHALL NOT silently evict nonempty overrides. Verified by G7. Source: handover §4.4.

#### Scenario: Forget a disconnected display
- **WHEN** ClearOverride clears all fields of a disconnected display
- **THEN** that profile is forgotten

### Requirement: Persistence capacity exhausted
When persistence capacity is exhausted, a new output SHALL use the default with an ephemeral session identity and explicit override writes SHALL fail with ResourceLimit until capacity is available. Verified by G7. Source: handover §4.4.

#### Scenario: 65th profile
- **WHEN** 64 nonempty disconnected profiles are retained and a new display connects
- **THEN** it shows the default profile and an override write to it returns `ResourceLimit`

### Requirement: Output metadata handling
Output metadata strings SHALL be bounded to 120 code points, and the hardware serial SHALL NOT be logged or exported. Verified by G7 and G8. Source: handover §4.4, §5.

#### Scenario: Diagnostic export
- **WHEN** a diagnostic export is produced
- **THEN** no hardware serial appears in it
