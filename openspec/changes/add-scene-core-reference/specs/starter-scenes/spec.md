# Spec Delta

## Purpose

Defines the starter scene packages the product ships as real, executable examples and test fixtures, with their licences, provenance and golden expectations.

## ADDED Requirements

### Requirement: Three starter packages
The project SHALL deliver at least three original or redistributable, genuinely executable scene packages with licence and provenance: palette-only water or light, APNG-only transparent moving object, and a hybrid multi-layer scene. Verified by G11. Source: handover §3.4.

#### Scenario: Packages validate
- **WHEN** the validator command runs on each starter package
- **THEN** each exits 0

#### Scenario: Provenance present
- **WHEN** a starter package is inspected
- **THEN** its manifest or an adjacent file states its licence and origin

#### Scenario: Mockup art excluded
- **WHEN** the starter set is reviewed
- **THEN** none of them is the illustrative handover mockup art presented as an indexed package

### Requirement: Golden expectations in CI
Each starter package SHALL have an expected t=0 poster and selected deterministic timing checkpoints, including cycle wrap, finite APNG end and transparency, and CI SHALL render them with the CPU reference and compare. Verified by G11, G3 and G4. Source: handover §3.4.

#### Scenario: Cycle wrap checkpoint
- **WHEN** the palette-only package is rendered at one full cycle period
- **THEN** the frame equals the t=0 poster

#### Scenario: Regression detected
- **WHEN** a code change alters a checkpoint render beyond its tolerance
- **THEN** CI fails
