# Spec Delta

## Purpose

Defines how the service manages the local wallpaper library: bounded all-or-nothing imports with durable receipts, removal with reference reconciliation, paginated listing, posters and availability.

## ADDED Requirements

### Requirement: Import sources
StartImport SHALL accept a local picker path of at most 4096 UTF-8 bytes naming a scene folder with a §3 manifest or a single supported PNG, JPEG or APNG, copy accepted bytes into managed storage without modifying originals, and perform no automatic scanning or directory watching. Verified by G2. Source: handover FR-02, §4.4.

#### Scenario: Single PNG import
- **WHEN** a single PNG is imported
- **THEN** a one-layer manifest is generated per handover §3.4 and the original file is unchanged

### Requirement: One bounded import job
At most one import job SHALL execute at a time with no unbounded queue, StartImport SHALL return Busy while one executes, and each job SHALL have a 120-second default processing deadline including staging and validation, bounded decoder work and cancellation. Verified by G2 and G7. Source: handover §3.1, §4.4.

#### Scenario: Second import while busy
- **WHEN** StartImport is called while a job executes
- **THEN** it returns `Busy`

#### Scenario: Deadline
- **WHEN** an import exceeds 120 seconds
- **THEN** it fails with `Timeout` and staging is cleaned

### Requirement: Staged all-or-nothing import
Import SHALL copy referenced regular files into private same-filesystem staging through race-safe handles, close the originals, validate the staged bytes, and only after a durable state commit make the entry selectable; an invalid import SHALL never appear as a valid entry. Verified by G2 and G7. Source: handover FR-02, §4.5, §5.

#### Scenario: Source swapped after validation
- **WHEN** an attacker replaces the original file after it was copied
- **THEN** the service uses only the staged copy and never reopens the original

#### Scenario: Invalid manifest
- **WHEN** an imported folder fails validation
- **THEN** the job ends failed with a diagnostic and no library entry exists

### Requirement: Import cancellation
CancelImport SHALL be idempotent until committing, SHALL clean staging, and SHALL return Conflict once too late. Verified by G2 and G7. Source: handover §4.4.

#### Scenario: Cancel during validation
- **WHEN** CancelImport is called while the job is validating
- **THEN** the job ends cancelled and no partial entry or staging directory remains

#### Scenario: Cancel during commit
- **WHEN** CancelImport is called while the job is committing
- **THEN** it returns `Conflict`

### Requirement: Import request idempotency and receipts
A StartImport with an identical active or completed request ID and same input SHALL return the existing job or receipt, a different input SHALL return Conflict, and receipts SHALL be kept durably for 7 days with at most 256 records, keyed by a SHA-256 fingerprint of kind and exact submitted path without storing the path. Verified by G7. Source: handover §4.4, §4.5.

#### Scenario: Lost response
- **WHEN** a client repeats StartImport with the same request ID and input after a lost reply
- **THEN** it receives the original job

#### Scenario: Reused request ID
- **WHEN** the same request ID arrives with a different path
- **THEN** the call returns `Conflict`

### Requirement: Import job status polling
GetImportJob SHALL return status only, callers SHALL poll at most 4 Hz, ImportJobChanged SHALL signal meaningful progress, and no progress tick SHALL change the global revision. Verified by G7. Source: handover §4.4.

#### Scenario: Poll after success
- **WHEN** GetImportJob is called for a finished job
- **THEN** it returns state succeeded with the new wallpaper ID

### Requirement: Interrupted and failed jobs are terminal
Jobs active at restart SHALL become failed or interrupted with staging cleaned and no automatic reopening of external files, invalid input SHALL not be retried automatically, and transient I/O failure SHALL be terminal with an explicit user retry using a new request ID. Verified by G7. Source: handover §4.4, §4.5.

#### Scenario: Restart during import
- **WHEN** the service restarts while a job is staging
- **THEN** the job is reported as failed or interrupted and never resumes by itself

### Requirement: Library limits
The imported library SHALL hold at most 2 GiB encoded total and 1000 entries, import SHALL preflight free disk space and reserve staging capacity, and user artwork SHALL never be deleted automatically. Verified by G2 and G7. Source: handover §3.1.

#### Scenario: Library full
- **WHEN** the library has 1000 entries and another import starts
- **THEN** it fails with `ResourceLimit` before staging

### Requirement: Removal
Remove SHALL delete the managed copy only, reset every explicit source reference to that ID to native in the same durable transaction as membership and recents, preserve unrelated settings, never guess a previous assignment from recents, and return NotFound if absent. Verified by G7 and G10. Source: handover FR-02, §2.4, §4.4.

#### Scenario: Remove the default's wallpaper
- **WHEN** the default source is W and W is removed
- **THEN** the default source becomes native, inheriting displays show native, and W leaves recents

#### Scenario: Remove a display override's wallpaper
- **WHEN** display B has an explicit source override W and W is removed
- **THEN** B's source override becomes explicit native and its other overrides remain

### Requirement: Paginated listing
ListWallpapers SHALL return 1–100 entries per page sorted by title in Unicode code-point lexicographic order then stable ID, with descending order reversing the title only, stable within a revision, and SHALL reject a stale revision so the client restarts pagination. Verified by G7 and G10. Source: handover §4.4.

#### Scenario: Title tie
- **WHEN** two wallpapers have the same title
- **THEN** they are ordered by ID in both ascending and descending title sorts

#### Scenario: Library changes during paging
- **WHEN** a page is requested with a revision older than the current one
- **THEN** the call returns `Conflict`

### Requirement: Availability
Each entry SHALL report availability available, missing, invalid or resource-unavailable, managed asset bytes SHALL be verified again before use if integrity or metadata differs, and missing or corrupt entries SHALL be unavailable and not applicable until reimported or removed. Verified by G7 and G10. Source: handover FR-02, §4.4, §4.5.

#### Scenario: Corrupt managed file
- **WHEN** a managed asset's bytes no longer validate
- **THEN** the entry reports `invalid` and Apply with it fails

### Requirement: Posters
GetPoster SHALL return a t=0 poster fitted without distortion into a box of 1–640 by 1–360, from a cached or derived source, without changing any assignment. Verified by G7 and G4. Source: handover §4.4.

#### Scenario: Poster request
- **WHEN** GetPoster is called with a 320 × 180 box for a 640 × 360 scene
- **THEN** a 320 × 180 Frame with sequence 0 is returned
