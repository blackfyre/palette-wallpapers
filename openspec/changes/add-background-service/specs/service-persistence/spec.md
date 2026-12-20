# Spec Delta

## Purpose

Defines where and how the service stores durable state, assets and caches, the crash-safe commit contract for every mutation, migrations, and recovery after failures.

## ADDED Requirements

### Requirement: XDG layout and permissions
The service SHALL resolve XDG paths once through one configuration module: data for managed scenes under generated IDs, config for one versioned durable state file, cache for derived posters and the runtime directory for the lock, all with user-only permissions and no arbitrary filesystem discovery. Verified by G7 and G8. Source: handover §4.5. ADR 0005.

#### Scenario: Directory permissions
- **WHEN** the service creates its directories
- **THEN** each is mode 0700 and owned by the user

### Requirement: Durable state content
Durable state SHALL contain schema_version, library entry IDs and validated metadata, default profile, display identity mappings and explicit overrides, recents and bounded import receipts, SHALL be authoritative for library membership, and SHALL NOT store animation phase or the revision epoch. Verified by G7. Source: handover §4.5.

#### Scenario: Orphan directory
- **WHEN** a directory exists under managed data but is not in durable state
- **THEN** it is not a library entry

### Requirement: Atomic state commit
State writes SHALL use an exclusive same-directory temporary file, validate and flush it, rename atomically, sync the directory, and only then acknowledge success; if persistence cannot be established, no success SHALL be acknowledged, and an uncertain outcome SHALL be reloaded and verified rather than written again. Verified by G7. Source: handover §4.5.

#### Scenario: Disk full
- **WHEN** the disk is full during a state write
- **THEN** the mutation returns an error, the previous state stays valid and no success is reported

#### Scenario: Sync fails
- **WHEN** directory sync fails after rename
- **THEN** the service reloads and verifies the state and reports the uncertainty

### Requirement: Import commit sequence
Import SHALL flush staged files and directories, rename the prepared folder to a fresh managed ID, sync the parent, then commit entry and receipt in one state write, so a crash before the state commit leaves only an orphan. Verified by G7. Source: handover §4.5.

#### Scenario: Crash after data rename
- **WHEN** the service crashes after the folder rename but before the state write
- **THEN** after restart the folder is an orphan, not an entry, and orphan recovery is reported visibly

### Requirement: Removal commit sequence
Remove SHALL first commit state without the entry and with references reconciled, then delete the app-owned directory once no active prepared read uses it, keep failed cleanup in a bounded retry list, and report cleanup errors as pending storage cleanup. Verified by G7. Source: handover §4.5.

#### Scenario: Crash after removal commit
- **WHEN** the service crashes after the state commit but before deletion
- **THEN** startup completes the deletion and the entry does not return

#### Scenario: State write fails during removal
- **WHEN** the removal state write fails
- **THEN** the entry stays selectable and its files are intact

### Requirement: Orphan and staging recovery
Recovery SHALL touch only known app-owned staging and orphan directories, quarantine or delete unreferenced incomplete imports, never follow links or touch unknown files, and never delete or overwrite imported artwork automatically. Verified by G7. Source: handover §4.5.

#### Scenario: Unknown file in data directory
- **WHEN** an unknown file exists in the managed data directory
- **THEN** recovery leaves it untouched

### Requirement: State validation, migration and read-only mode
The service SHALL validate format, version and semantics before adopting state, keep one previous validated snapshot, run explicit forward-only migrations that write a separately validated state and keep a backup, and on newer or invalid state SHALL enter recoverable read-only native mode without destroying data. Verified by G7. Source: handover §4.5.

#### Scenario: Newer schema
- **WHEN** the state file has a schema_version newer than supported
- **THEN** the service runs in read-only native mode and the file is unchanged

#### Scenario: Corrupt state
- **WHEN** the state file fails validation
- **THEN** the service runs in read-only native mode and reports the error

### Requirement: Poster cache
Derived posters SHALL use at most 128 MiB on disk with LRU eviction inside the cache root only, SHALL be regenerated when missing, and SHALL never be the only copy of user assets. Verified by G6 and G7. Source: handover §3.1, §4.5.

#### Scenario: Cache deleted
- **WHEN** the cache directory is deleted
- **THEN** posters are regenerated on demand

### Requirement: Restart testing at commit boundaries
The project SHALL test restart after staging, data rename, state rename and removal commit, along with disk-full, interrupted sync and renderer failure, asserting no dangling ID, duplicate receipt, loss of a valid entry or selectable unreferenced source path. Verified by G7. Source: handover §4.5.

#### Scenario: Fault injection suite
- **WHEN** the fault-injection suite runs
- **THEN** every boundary case passes its invariants
