# Tasks

## 1. Window shell

- [x] 1.1 Create the library window crate with libcosmic, library and settings views and responsive two-column or stacked layout, and verify layout at narrow and wide sizes
  - Binary `palette-wallpapers-library` in `crates/ui`. Two columns from 760 px, stacked below; below 760 px the header actions become named icon buttons. Checked in a nested `cosmic-comp` (`docs/screenshots/ui/library.png`, `library-narrow.png`).
- [x] 1.2 Reuse the applet's confirmed-snapshot and pending model and accept an initial target argument, and verify mock tests

## 2. Gallery and detail (G10)

- [x] 2.1 Implement paginated gallery with sort, stable tie-break, Conflict restart and applied marker, and verify mock tests with ties and a revision change mid-paging
- [x] 2.2 Implement the detail pane with metadata, availability and disabled Apply for unavailable entries, and verify mock tests
  - `draft::apply_is_offered_only_for_available_entries_when_idle`.
- [x] 2.3 Implement the per-target draft, one-call Apply, dirty-draft confirmation and double-submission guard, and verify mock tests for each scenario

## 3. Preview (G10, G6)

- [ ] 3.1 Implement the preview loop (one preview, ≤15 FPS, visible-only polling, stale discard, end on selection change, close, hide or new preview, poster fallback), and verify mock tests and a manual check on COSMIC
  - Not done: the loop and its rules have unit tests (`preview`). Polling stops while the settings view hides the preview. libcosmic gives no reliable signal for a minimised or covered window, so the preview polls in those cases (the spec cancels only on a reliable hide). The manual check on COSMIC is not done.

## 4. Import and removal (G10)

- [x] 4.1 Implement import via the native picker with progress, cancel and coded diagnostics, and verify mock tests for success, failure and cancel
  - The native picker is the desktop portal file chooser (`xdg-portal`).
- [x] 4.2 Implement removal confirmation naming affected assignments, with Conflict re-confirmation, and verify mock tests

## 5. Native, reset and settings (G10)

- [ ] 5.1 Implement Use COSMIC background and Reset display overrides with the default-target rule, and verify mock tests
  - Not done: both actions are implemented and disabled as the spec requires, but they have no test against a mock service.
- [ ] 5.2 Implement the settings view (per-target absolute mutations, diagnostic export, capability status, retained display profiles with forget), and verify mock tests
  - Not done: all parts are implemented and shown with the example mock service (`docs/screenshots/ui/settings.png`). They have no automated tests.

## 6. States and accessibility (G10)

- [x] 6.1 Implement empty and unavailable states, and verify mock tests
- [ ] 6.2 Verify keyboard-only operation and screen reader labels on COSMIC
  - Not done: needs real COSMIC.

## 7. G10 verification

- [ ] 7.1 Run the G10 checklist on real COSMIC and record results in `docs/g10/`
  - Not done: needs real COSMIC (G1 not passed).
