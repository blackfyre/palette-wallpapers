# Spec Delta

## Purpose

Defines the security and privacy evidence needed before release: the MASVS 2.1.0-derived desktop verification profile assessment, offline verification and honest recording of results.

## ADDED Requirements

### Requirement: Desktop verification profile assessment
The project SHALL assess a desktop verification profile derived from MASVS 2.1.0 (MAS-L2, and MAS-P where personal artwork or data is in scope), recording non-applicable controls and limitations, and SHALL NOT claim conformance before verification. Verified by G8. Source: handover §5. ADR 0062.

#### Scenario: Assessment recorded
- **WHEN** the assessment is complete
- **THEN** each control has a result, applicability and limitation recorded in `docs/security/masvs-desktop-profile.md`

#### Scenario: Before assessment
- **WHEN** the assessment is incomplete
- **THEN** no document or release note claims MASVS conformance

### Requirement: Offline and privacy evidence
The release evidence SHALL show offline operation with no outbound network requests, no network listener, no arbitrary path or untrusted code execution, and no unrequested network traffic. Verified by G8. Source: handover §5, §7.

#### Scenario: Network capture during a full test session
- **WHEN** traffic is captured during install, activation, import, playback and uninstall
- **THEN** no packet originates from the product

### Requirement: Evidence recording
Every gate run SHALL record hardware, software versions, environment, measured results, remaining limitations and any approved exceptions. Verified by G8. Source: handover §7.

#### Scenario: G6 run recorded
- **WHEN** the G6 measurements finish
- **THEN** the record includes all listed fields
