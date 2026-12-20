# Spec Delta

## Purpose

Provides the authoring surface for scene creators: the shipped JSON Schema, a local validator command with stable diagnostics, and documentation for preparing indexed palette artwork.

## ADDED Requirements

### Requirement: Shipped schema file
The project SHALL ship the Appendix A schema as `scene-v1.schema.json`, and tests SHALL check that the schema and the runtime validator agree on structural acceptance for every fixture. Verified by G2 and G11. Source: handover §3.4, Appendix A.

#### Scenario: Schema and runtime agree
- **WHEN** the fixture suite runs
- **THEN** every fixture that the schema rejects structurally is also rejected by the runtime validator, and the reverse

### Requirement: Local validator command
The project SHALL provide a local command that validates a scene folder, exits 0 on success and nonzero on validation failure, prints stable field and code diagnostics, and modifies no files. Verified by G2 and G11. Source: handover §3.4.

#### Scenario: Valid folder
- **WHEN** the command runs on a valid scene folder
- **THEN** it exits 0

#### Scenario: Invalid folder
- **WHEN** the command runs on a folder whose cycle range exceeds the palette
- **THEN** it exits nonzero and prints the code and the field path of that cycle

#### Scenario: Same diagnostics as the service
- **WHEN** the same invalid folder is validated by the command and by the service import
- **THEN** both report the same code and field path

#### Scenario: No network or file writes
- **WHEN** the command runs
- **THEN** it opens no network connection and writes no file

### Requirement: Indexed palette authoring guide
The project SHALL document how to make an indexed PNG in an ordinary pixel-art editor: preserve palette order, assign dedicated contiguous opaque ranges, inspect each range, declare exact zero-based indices, step duration and direction, and use normal transparent APNG for moving geometry. Verified by G11. Source: handover §3.4.

#### Scenario: Guide followed
- **WHEN** an author follows the guide to create a palette-only scene
- **THEN** the validator command accepts the result

#### Scenario: No automatic quantisation
- **WHEN** an author reads the guide
- **THEN** it states that the product does not auto-quantise or repalettise artwork
