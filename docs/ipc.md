# IPC contract v1

The background service, the panel applet and the library window share one typed D-Bus contract. The crate `crates/ipc-contract` defines it (OpenSpec change `add-ipc-contract`, handover §4.4). This document records the bus identity, the encoding rules and the versioning rules.

## Bus identity (placeholder)

| Item | Value |
|---|---|
| Bus | D-Bus user session bus only. No TCP or HTTP listener. |
| Well-known name | `io.github.blackfyre.PaletteWallpapers1` |
| Interface | `io.github.blackfyre.PaletteWallpapers1` |
| Object path | `/io/github/blackfyre/PaletteWallpapers1` |
| Transport error prefix | `io.github.blackfyre.PaletteWallpapers1.Error` |

**These names are placeholders.** The application ID is an open release decision (handover §4.4, §6.1, GitHub issue #17). The values live in one module, `ipc_contract::bus`. The zbus `interface` and `proxy` attributes need string literals, so they repeat the values, and the test `bus_constants_match_macro_literals` checks that they agree. `add-release-packaging` blocks a release until the application ID is decided.

## Encoding rules

- Primitives: string `s`, bool `b`, u32 `u`, u64 `t`, bytes `ay`.
- DTOs are ordered structs. Lists are typed arrays. There are no variants and no dictionaries.
- **Optional** is an array of zero or one element. A decoder rejects two or more elements with `InvalidArgument`.
- **Closed enums** travel as strings. Unknown values, including a different letter case, are rejected with `InvalidArgument`.
- **IDs** are UUID strings in canonical lowercase hyphenated form (`8-4-4-4-12`). Each kind has its own Rust wrapper. Uppercase or braced forms are rejected, so one UUID has exactly one spelling.
- **Envelope.** Every method returns one struct `(ok: a<T>, err: a<Error>)` with exactly one part present. A client treats both-present or neither-present as a contract violation. Methods that return `()` in the handover carry `ok: [true]`, because D-Bus has no empty struct.
- **Transport errors.** A connection failure, a missing service or a namespaced `…Error.ServiceUnavailable` reply is a transport error. It is never mapped to a domain error. The UI shows the service as unavailable.

The exact method and signal signatures are in `crates/ipc-contract/tests/signatures.snapshot`. The test `signatures_match_snapshot` introspects the served interface over a private peer-to-peer connection and compares it with that file.

## Errors

`Error = (code, field: a<s>, reference: s, retryable: b, current_revision: a<Revision>)`.

- `code` is one of the sixteen codes in handover §4.4.
- `field` is a safe path built from contract field names and indices, such as `target.output_id` or `fields[1]`: 1–128 bytes of `a–z 0–9 _ . [ ]`.
- `reference` is a UUID that matches a local diagnostics record.
- There is no message field. The UI localises by code. A raw internal path, provider payload or hostile manifest text therefore cannot reach a client. `Error::io_failure` reads only the I/O error kind.

Settled ambiguities that the contract implements:

| Issue | Decision |
|---|---|
| #3 | An interrupted job reports `failed` with a diagnostics reference. The state enum has no `interrupted` value. |
| #4 | `queued` covers the interval between acceptance and staging. |
| #5 | Revision increments on output and capability changes too, so a hotplug invalidates library pagination. Clients restart pagination on `Conflict`. |
| #6 | StartImport and CancelImport take no expected revision, as in the method table. |
| #7 | A third service-wide preview returns `Busy`. Another peer's preview ID returns `NotFound`. |

## Validation

The binding (`ipc_contract::dbus::Server`) validates every argument with `ipc_contract::requests` before the service sees it. An invalid argument returns `InvalidArgument` with the failing field, and nothing changes. `ipc_contract::dbus::Client` validates every response, including the Frame size and sequence rules, page offsets and at most three distinct recents. UI code uses the same types, so it does not duplicate validation.

## Versioning

- `Status` carries `api_major` and `api_minor`. This contract is **1.0** (`API_MAJOR`, `API_MINOR`).
- A client rejects a major mismatch before it invokes any mutation. `Client` fetches `GetStatus` before its first mutation and returns `IncompatibleVersion` without calling the service when the major differs.
- A compatible addition increments the minor version. It must not change an existing method signature or struct shape. New capabilities may be exposed through added methods.
- Any change to `signatures.snapshot` for an existing method or signal is a shape change. It needs a major version and a new interface suffix.

## Revisions and signals

- `Revision = (epoch, number)`. The service creates a new epoch on every process start. The number increments on every committed library or profile change and on every material output or capability change. It never increments for animation frames or import progress ticks.
- Durable mutations take an expected revision. A mismatch returns `Conflict` with `current_revision` and changes nothing. A client refreshes on `Conflict` and never overwrites another client's change automatically.
- `StateChanged(revision)` and `ImportJobChanged(job_id)` are hints. Clients do not assume exactly-once delivery. On reconnect a client calls `GetStatus`, discards data from an old epoch and restarts pagination.
