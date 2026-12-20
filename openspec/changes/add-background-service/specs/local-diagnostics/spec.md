# Spec Delta

## Purpose

Defines local-only, privacy-preserving diagnostics: bounded structured logs, a status view of capabilities and counters, and an explicit, previewable, redacted export.

## ADDED Requirements

### Requirement: Local structured logging
The service SHALL log structured, bounded and rotated events to local logs or the journal only, with event code, service version, reference or job ID and timing, and SHALL NOT log artwork pixels, raw manifest content, private paths or hardware serials. Verified by G8. Source: handover §4.2, §5. ADR 0082 (Proposed, offline carve-out).

#### Scenario: Import error logged
- **WHEN** an import fails with an invalid path
- **THEN** the log entry has the event code and job ID but not the path

### Requirement: No telemetry or outbound traffic
The service SHALL send no telemetry, crash reports or automatic network traffic, and offline operation SHALL be verified. Verified by G8. Source: handover §5.

#### Scenario: Offline run
- **WHEN** the service runs with network monitoring for a full test session
- **THEN** no outbound connection is observed

### Requirement: Diagnostic status and export
The service SHALL provide a diagnostic status with backend and adapter capability, requested versus actual presentation, current error references and memory and queue counters, and an explicit, user-initiated, previewable export under the same redaction rules. Verified by G8. Source: handover §5, §6.1.

#### Scenario: Export preview
- **WHEN** the user requests a diagnostic export
- **THEN** the content is shown for review before it is written, and contains no personal paths or serial numbers
