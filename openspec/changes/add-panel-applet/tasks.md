# Tasks

## 1. Applet shell

- [ ] 1.1 Create the applet crate from the official COSMIC applet template with a pinned libcosmic revision, and verify it builds with `--locked`
- [ ] 1.2 Add the symbolic icon and popup toggle, and verify on COSMIC in horizontal and vertical panels

## 2. State and IPC

- [ ] 2.1 Implement the confirmed-snapshot model from GetStatus and StateChanged with epoch invalidation and major-version check, and verify unit tests with a mock service
- [ ] 2.2 Implement the per-target pending flag, Conflict refresh and error mapping by code, and verify mock tests for success, failure and Conflict

## 3. Popup content (G9)

- [ ] 3.1 Build the popup in wireframe reading order with native widgets, and verify a keyboard traversal test
- [ ] 3.2 Implement the target selector with hotplug refresh and default fallback, and verify mock tests for display removal
- [ ] 3.3 Implement the settled speed slider and frame-limit dropdown, and verify a test that a drag sends one call
- [ ] 3.4 Implement recents with explicit apply and labels naming wallpaper and target, and verify accessibility-label tests
- [ ] 3.5 Implement native-source presentation and static, paused and playing states, and verify mock tests

## 4. States and accessibility (G9)

- [ ] 4.1 Implement loading, empty, unavailable with Retry and pending states, and verify mock tests for each
- [ ] 4.2 Add accessible names and tooltips to every icon-only action and reduced-motion handling, and verify with the screen reader on COSMIC
- [ ] 4.3 Implement navigation to the library window and settings view with the selected target, and verify on COSMIC

## 5. G9 verification

- [ ] 5.1 Run the G9 checklist on real COSMIC (theme, horizontal and vertical placement, fractional scale, focus order, default and display actions, recents, failed IPC, missing asset, empty, unavailable, reconnect, popup close and panel restart), and record results in `docs/g9/`
