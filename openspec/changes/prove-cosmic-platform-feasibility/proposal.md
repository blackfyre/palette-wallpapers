# Proposal

## Why

Handover §6 makes background-surface ownership on COSMIC release-blocking. Upstream cosmic-session starts cosmic-bg directly, cosmic-bg creates `Layer::Background` surfaces, and independent layer-shell surfaces in one layer have undefined ordering. A second background daemon is not a viable production strategy. G1 must be proven on real Fedora 44 / COSMIC before any desktop activation work (handover §7, Build order step 1).

## What Changes

- A time-boxed feasibility spike on real Fedora 44 / COSMIC that produces recorded evidence, not production code.
- A wgpu presentation prototype on a configured layer surface: surface lifetime, viewport and fractional scaling, output removal, adapter selection (handover §4.2).
- Evaluation of candidate ownership mechanisms: an isolated renderer adapter inside the existing background service (upstream-compatible if possible), or an explicitly selected, distribution-packaged compatible replacement that retains native static behaviour (handover §6).
- A compatibility matrix with exact COSMIC, cosmic-session, cosmic-bg, compositor and Wayland protocol, kernel, Mesa and GPU driver versions (handover §6.1).
- A G1 decision record: pass with the selected mechanism, or fail and stop desktop activation work, keeping only the standalone preview and scene core (handover §6).
- No installation or production change to the desktop without the boss's permission (AGENTS.md, handover §7).

## Capabilities

### New Capabilities

- `platform-integration`: the constraints that any COSMIC background integration must satisfy, and the G1 evidence required before a deployment design is selected.

### Modified Capabilities

None.

## Impact

- Spike code lives in a non-shipping Cargo workspace under `spikes/g1/` and is not packaged.
- Outputs: `docs/g1/` evidence reports and the compatibility matrix.
- Decides whether `add-gpu-renderer` surface adapters, `add-background-service` session integration and `add-release-packaging` can proceed. The scene core, the IPC contract and the standalone preview do not depend on this change, but cannot satisfy G1.
- Open decisions stay open: cosmic-bg fork versus upstream support, final package ownership, app ID, name and distribution channel (handover §6, §6.1, §8). The licence is settled as MIT. cosmic-bg-derived files would keep MPL-2.0 per file.
- Gate: G1. Feeds the G5 and G6 hardware set-up.
