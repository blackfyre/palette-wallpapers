# Tasks

## 1. Applet shell

- [x] 1.1 Create the applet crate from the official COSMIC applet template with a pinned libcosmic revision, and verify it builds with `--locked`
  - Package `palette-wallpapers-ui` (`crates/ui`), binary `palette-wallpapers-applet`, built with `cosmic::applet` as in `cosmic-applets`. `Cargo.lock` pins libcosmic `be7937d5…`, the commit that `cosmic-applets` `epoch-1.12.0` locks. The state model is in `crates/ui-state`, shared with the library window.
- [ ] 1.2 Add the symbolic icon and popup toggle, and verify on COSMIC in horizontal and vertical panels
  - Not done: the icon and popup toggle work in a nested `cosmic-comp` without a panel (`docs/screenshots/ui/applet-popup.png`). Horizontal and vertical panels need real COSMIC; the boss decides when the applet is added to the panel.

## 2. State and IPC

- [x] 2.1 Implement the confirmed-snapshot model from GetStatus and StateChanged with epoch invalidation and major-version check, and verify unit tests with a mock service
- [ ] 2.2 Implement the per-target pending flag, Conflict refresh and error mapping by code, and verify mock tests for success, failure and Conflict
  - Not done: the pending flag and error mapping have unit tests (`pending`, `errors`, `popup::pending_target_blocks_conflicting_actions_only_there`). The Conflict refresh (fetch GetStatus again) is in the GUI and has no test against a mock service.

## 3. Popup content (G9)

- [ ] 3.1 Build the popup in wireframe reading order with native widgets, and verify a keyboard traversal test
  - Not done: the popup follows the FR-01 order with native widgets. No keyboard traversal test exists, because libcosmic has no headless focus test harness; check it in G9.
- [x] 3.2 Implement the target selector with hotplug refresh and default fallback, and verify mock tests for display removal
- [x] 3.3 Implement the settled speed slider and frame-limit dropdown, and verify a test that a drag sends one call
  - `settle::drag_across_ten_positions_sends_one_value`.
- [x] 3.4 Implement recents with explicit apply and labels naming wallpaper and target, and verify accessibility-label tests
- [x] 3.5 Implement native-source presentation and static, paused and playing states, and verify mock tests

## 4. States and accessibility (G9)

- [x] 4.1 Implement loading, empty, unavailable with Retry and pending states, and verify mock tests for each
- [ ] 4.2 Add accessible names and tooltips to every icon-only action and reduced-motion handling, and verify with the screen reader on COSMIC
  - Not done: every icon-only action has `.name()` and a tooltip, and the reduced-motion note is shown. The screen reader check needs real COSMIC.
- [ ] 4.3 Implement navigation to the library window and settings view with the selected target, and verify on COSMIC
  - Not done: "Manage wallpapers" and the settings icon start `palette-wallpapers-library` with `--target` and `--settings` (`launch` tests). Not checked on real COSMIC.

## 5. G9 verification

- [ ] 5.1 Run the G9 checklist on real COSMIC (theme, horizontal and vertical placement, fractional scale, focus order, default and display actions, recents, failed IPC, missing asset, empty, unavailable, reconnect, popup close and panel restart), and record results in `docs/g9/`
  - Not done: needs real COSMIC (G1 not passed).
