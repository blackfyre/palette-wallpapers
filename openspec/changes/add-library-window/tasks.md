# Tasks

## 1. Window shell

- [ ] 1.1 Create the library window crate with libcosmic, library and settings views and responsive two-column or stacked layout, and verify layout at narrow and wide sizes
- [ ] 1.2 Reuse the applet's confirmed-snapshot and pending model and accept an initial target argument, and verify mock tests

## 2. Gallery and detail (G10)

- [ ] 2.1 Implement paginated gallery with sort, stable tie-break, Conflict restart and applied marker, and verify mock tests with ties and a revision change mid-paging
- [ ] 2.2 Implement the detail pane with metadata, availability and disabled Apply for unavailable entries, and verify mock tests
- [ ] 2.3 Implement the per-target draft, one-call Apply, dirty-draft confirmation and double-submission guard, and verify mock tests for each scenario

## 3. Preview (G10, G6)

- [ ] 3.1 Implement the preview loop (one preview, ≤15 FPS, visible-only polling, stale discard, end on selection change, close, hide or new preview, poster fallback), and verify mock tests and a manual check on COSMIC

## 4. Import and removal (G10)

- [ ] 4.1 Implement import via the native picker with progress, cancel and coded diagnostics, and verify mock tests for success, failure and cancel
- [ ] 4.2 Implement removal confirmation naming affected assignments, with Conflict re-confirmation, and verify mock tests

## 5. Native, reset and settings (G10)

- [ ] 5.1 Implement Use COSMIC background and Reset display overrides with the default-target rule, and verify mock tests
- [ ] 5.2 Implement the settings view (per-target absolute mutations, diagnostic export, capability status, retained display profiles with forget), and verify mock tests

## 6. States and accessibility (G10)

- [ ] 6.1 Implement empty and unavailable states, and verify mock tests
- [ ] 6.2 Verify keyboard-only operation and screen reader labels on COSMIC

## 7. G10 verification

- [ ] 7.1 Run the G10 checklist on real COSMIC and record results in `docs/g10/`
