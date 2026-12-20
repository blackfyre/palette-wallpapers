# Tasks

## 1. Contract crate

- [ ] 1.1 Add the IPC contract workspace member depending on zbus types only, and verify `cargo tree` shows no service or UI dependency
- [ ] 1.2 Define typed ID wrappers with UUID validation, and verify tests reject empty and malformed IDs
- [ ] 1.3 Define every value type and closed enum from handover §4.4 with Optional as zero-or-one arrays, and verify unit tests for each bound and each unknown enum value

## 2. Envelope, errors and revision (G7)

- [ ] 2.1 Define the Result envelope and transport-error mapping, and verify tests for both-present, neither-present and transport-failure cases
- [ ] 2.2 Define the error type with the sixteen codes and redaction rules, and verify a test that a path-bearing internal error serialises without the path
- [ ] 2.3 Define Revision with epoch and number and the Conflict shape, and verify serialisation round-trip tests

## 3. Methods and signals (G7)

- [ ] 3.1 Define all sixteen methods and two signals with argument bounds, and verify request-validation tests for each bound in `specs/ipc-contract/spec.md`
- [ ] 3.2 Generate D-Bus signatures and commit a signature snapshot test, and verify a deliberate field reorder fails it
- [ ] 3.3 Add response-invariant validators (Frame size, sequence rules, recents at most three), and verify tests with malformed responses
- [ ] 3.4 Define api_major 1 and api_minor 0 with a client-side major check helper, and verify a mismatch test
- [ ] 3.5 Put the bus name and object path in one placeholder constant marked as an open release decision, and verify `docs/ipc.md` documents it and the versioning rules
