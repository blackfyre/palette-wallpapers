# Proposal

## Why

The release must install, activate, upgrade, roll back and uninstall cleanly on Fedora 44 without competing wallpaper surfaces, and it is blocked until G1 and the release decisions are settled (handover §6.1, §7). This is the last step of the build order.

## What Changes

- A native Fedora package with user-session integration and an independently enabled panel applet (recommended direction in handover §6.1). The final package ownership and service method stay conditional on G1 and on authorisation.
- Signed packages. No custom installer that modifies distribution binaries, no unsupervised process-kill workaround, no Flatpak host escape and no custom auto-updater.
- User documentation: installation, opt-in activation, restoring native per default and per output, disabling or removing the applet, disabling animation, uninstalling the backend, upgrade compatibility and rollback.
- A local diagnostics and status command (or equivalent UI entry).
- Supervision behaviour: no restart loops, fail to native static with a recorded reason.
- The MASVS 2.1.0-derived desktop verification profile assessment (ADR 0062).
- A release checklist that blocks release until every gate has executed evidence and the open decisions are settled.

## Capabilities

### New Capabilities

- `release-packaging`: package delivery, install and uninstall behaviour, supervision, documentation and release blocking conditions.
- `security-assessment`: the desktop verification profile assessment and release evidence rules.

### Modified Capabilities

None.

## Impact

- New packaging files (RPM spec or equivalent) and docs under `docs/`.
- Depends on every earlier change and on `docs/g1/decision.md`.
- Gates: G8 (primary), G1 (install and uninstall without a competing layer), all gates for the release checklist.
- Decided: licence MIT (boss decision, 20 December 2026). Files derived from cosmic-bg, if any, keep MPL-2.0 per file.
- Open, not decided by this change: product name, application ID, distribution channel, cosmic-bg fork versus upstream support, final package ownership and service method (handover §6, §6.1, §8).
- ADRs: 0062 (Accepted), 0061 (Proposed, adopted as a project choice), 0044 (Accepted).
