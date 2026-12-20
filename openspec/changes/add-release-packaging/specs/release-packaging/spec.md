# Spec Delta

## Purpose

Defines how the product is delivered and removed on Fedora 44 / COSMIC: packaging constraints, opt-in activation, supervision, user documentation and the conditions that block a release.

## ADDED Requirements

### Requirement: Native Fedora packages
The release SHALL be delivered as signed native Fedora packages with user-session integration and an independently enabled panel applet, and SHALL NOT use a custom installer that modifies distribution binaries, an unsupervised process-kill workaround, a Flatpak host escape or a custom auto-updater. Verified by G8. Source: handover §5, §6.1.

#### Scenario: Package signature
- **WHEN** a release package is inspected
- **THEN** it carries a valid signature

#### Scenario: Applet removed
- **WHEN** the applet package is removed while a scene plays
- **THEN** playback continues

### Requirement: Clean lifecycle
Install, upgrade, rollback and uninstall SHALL preserve native settings, and uninstalling the backend SHALL leave no competing wallpaper surface. Verified by G8 and G1. Source: handover §6, §6.1.

#### Scenario: Uninstall backend
- **WHEN** the backend package is uninstalled
- **THEN** native COSMIC background behaviour is restored with the user's current native settings

#### Scenario: Rollback
- **WHEN** the package is downgraded to the previous release
- **THEN** the service starts, or enters read-only native mode if the state is newer, without destroying user data

### Requirement: Opt-in activation
Installing the packages SHALL NOT change the active wallpaper, and managed wallpapers SHALL become active only after an explicit user action. Verified by G8. Source: handover §6.1.

#### Scenario: Fresh install
- **WHEN** the packages are installed
- **THEN** every output still shows the native background

### Requirement: Supervised recovery without loops
The backend SHALL run under COSMIC session supervision, SHALL avoid restart loops, and when it cannot safely recover SHALL fall back to native static mode and record the reason. Verified by G8 and G1. Source: handover §6.1.

#### Scenario: Repeated crash
- **WHEN** the backend crashes repeatedly at start-up
- **THEN** supervision stops restarting it after a bounded number of attempts and outputs show native static with a recorded reason

### Requirement: User documentation
The project SHALL document installation, opt-in activation, restoring native per default and per output, disabling or removing the applet, disabling animation, uninstalling the backend without competing surfaces, upgrade compatibility and rollback. Verified by G8. Source: handover §6.1.

#### Scenario: Documentation review
- **WHEN** the release checklist is completed
- **THEN** each listed topic has a documented, tested procedure

### Requirement: Diagnostics command
The release SHALL offer a local diagnostics and status command or equivalent UI entry showing backend and adapter capability, requested versus actual presentation, current error references and memory and queue counters, without personal paths or serial numbers. Verified by G8. Source: handover §6.1.

#### Scenario: Run diagnostics
- **WHEN** the user runs the diagnostics command
- **THEN** it prints the listed fields and no home-directory path or serial number

### Requirement: Supported platform declaration
The release SHALL declare support only for the version combinations verified in the compatibility matrix and SHALL NOT claim support for other Wayland desktops or other COSMIC releases. Verified by G1 and G8. Source: handover §6.1.

#### Scenario: Release notes
- **WHEN** release notes are written
- **THEN** they list only the verified combinations

### Requirement: Release blocking conditions
A release SHALL be blocked until ownership and recovery are verified on real COSMIC, every gate G1–G11 has executed evidence, and the product name, application ID and distribution channel are decided; the licence is MIT, with any cosmic-bg-derived file keeping MPL-2.0 per file. Verified by G1 and G8. Source: handover §6.1, §7, §8; licence by boss decision of 20 December 2026.

#### Scenario: Application ID undecided
- **WHEN** the application ID is still a placeholder
- **THEN** the release checklist blocks the release

#### Scenario: Unexecuted gate
- **WHEN** any gate lacks executed evidence
- **THEN** no conformance or release claim is made
