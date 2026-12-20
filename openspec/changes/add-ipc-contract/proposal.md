# Proposal

## Why

The applet, the library window and the background service must share one typed, versioned contract with stable DTOs and an error taxonomy, and UI code must not duplicate validation (handover §4.1, §4.4). Defining it as its own crate before the service and UI lets both sides test against the same types.

The handover groups the contract with the service in build step 4. This change splits it out because it is a genuine crate boundary in handover §4.1 and both later stages depend on it.

## What Changes

- Logical wire contract v1: value types, closed enums, ordered DTO structs, Optional as zero-or-one arrays, no variants or untyped maps (handover §4.4).
- Concrete D-Bus signatures generated and tested from that contract.
- Result envelope with exactly one success or error, a namespaced transport error for connection failure, and the error taxonomy.
- Optimistic concurrency with `Revision` (epoch plus number) on durable mutations.
- Versioning: API major and minor, major mismatch rejected before mutation, additive minor changes only.
- Shared request and response invariant tests.

## Capabilities

### New Capabilities

- `ipc-contract`: the v1 D-Bus contract: value types, methods, signals, envelope, error taxonomy, revision and versioning rules.

### Modified Capabilities

None.

## Impact

- New workspace member: IPC contract crate with zbus types only, no service logic (handover §4.2).
- The bus name and object path use an owner-controlled reverse-domain application ID with interface suffix 1. The actual name is a release decision and stays open (handover §4.4, §6.1). The contract uses a placeholder constant until it is decided.
- Gate: G7 (type, enum and error contracts).
- ADR 0029 (Proposed): adopted as a project choice per handover §8. Topic guidance "API Contract Design" and "Frontend Boundary Patterns" (handover §8) inspected and adapted.
