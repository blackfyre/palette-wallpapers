# Spec Delta

## Purpose

Scopes the service to one COSMIC session, guarantees one renderer owner per session, and serialises writes to shared library storage across sessions, within the stated same-UID threat limits.

## ADDED Requirements

### Requirement: Session-scoped identity
The service name and object identity SHALL be scoped to the COSMIC session, session association SHALL be verified at start-up, and exactly one renderer owner SHALL exist per session. Verified by G7 and G1. Source: handover §4.4.

#### Scenario: Second instance in the same session
- **WHEN** a second service instance starts in the same session
- **THEN** it does not take renderer ownership

### Requirement: No cross-session interference
A second session SHALL NOT steal ownership or mutate the first session's output state. Verified by G7. Source: handover §4.4.

#### Scenario: Second login of the same user
- **WHEN** the same user logs in on a second session while the first is active
- **THEN** the first session's outputs and profiles are unchanged

### Requirement: Cooperative library writer lock
Mutations of shared local library storage SHALL be restricted to one cooperative writer lock in the runtime directory, and a session without the lock SHALL expose read-only library browsing and return Busy for mutations. Verified by G7. Source: handover §4.4, §4.5.

#### Scenario: Import from the read-only session
- **WHEN** the session without the lock calls StartImport
- **THEN** it returns `Busy` and the library is unchanged

### Requirement: Privilege and threat boundary
The service SHALL never run privileged, SHALL use local user identities, peer checks and ownership confinement, and the documentation SHALL state that the lock is not a privilege boundary against an adversary running as the same UID. Verified by G7 and G8. Source: handover §4.4, §5.

#### Scenario: Started as root
- **WHEN** the service is started with effective UID 0
- **THEN** it refuses to start
