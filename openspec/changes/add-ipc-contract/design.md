# Design

## Context

Handover §4.4 gives a normative logical wire contract and requires concrete D-Bus signatures to be generated and tested before implementation. zbus is the chosen IPC library (handover §4.2).

## Goals / Non-Goals

**Goals:**
- One Rust crate that both service and UI depend on, holding DTOs, enums, the error type, method and signal definitions, and their D-Bus signatures.
- Tests that pin signatures, so accidental shape changes fail CI.

**Non-Goals:**
- Method behaviour (`add-background-service`).
- Choosing the final bus name or application ID (open release decision).

## Decisions

- **Typed wrappers for IDs.** `WallpaperId`, `OutputId`, `RequestId`, `JobId`, `PreviewId` wrap a validated UUID string. They are distinct types internally and `s` on the wire.
- **Optional as `a<T>` with length 0 or 1.** Decoding rejects length greater than 1. This follows handover §4.4 instead of D-Bus variants.
- **Enums as strings.** Closed value sets travel as `s` and are parsed with rejection of unknown values. This keeps the wire readable and matches "value-set strings are closed enums".
- **Envelope.** Each method returns a struct `(ok: a<T>, err: a<Error>)` with exactly one present. Connection failures surface as a namespaced D-Bus error and are never mapped to a domain error.
- **Signature snapshot tests.** A test lists every method, argument and return signature string and compares it with a committed snapshot. Changing it requires a deliberate snapshot update and a version decision.
- **Placeholder bus identity.** A single constant holds the bus name and object path, with a clearly marked placeholder until the application ID is decided.

## Risks / Trade-offs

- [Envelope inside D-Bus replies duplicates D-Bus error mechanics] → Required by handover §4.4 for a typed Result. Transport errors stay native D-Bus errors.
- [Placeholder name leaks into a release] → `add-release-packaging` blocks release until the application ID is decided.

## Open Questions

- Final bus name and application ID: open release decision (handover §4.4, §6.1, §8).
