# Background service

`palette-wallpapers-service` (crate `wallpaper-service`) owns the wallpaper library, imports, assignments and persistence for one user session. The applet and the library window talk to it over the v1 D-Bus contract (`docs/ipc.md`).

## What it does today

- **Library.** Imports a single PNG, JPEG or APNG, or a scene folder, into `~/.local/share/palette-wallpapers/library/`. One import runs at a time with a 120-second deadline. Limits: 1000 entries, 2 GiB.
- **Posters and previews.** Posters are the t=0 frame from the scene-core reference renderer. Previews render the animated scene at up to 15 frames per second into a 640 × 360 box, at most one per client and two in total, and expire after 30 seconds without a request.
- **Assignments.** A default profile and per-display overrides, field by field, with revisions, recents and output identity.
- **Still wallpapers on the desktop.** A wallpaper that is one still image is shown natively by cosmic-bg: the service writes cosmic-bg's own configuration for both theme modes (dark and light), for all displays or one display (issue #34). "Restore native" puts back the previous configuration and file mode. A configuration key that is a symbolic link (for example from a dotfile manager) is never written: the output reports `degraded` instead.
- **Animated wallpapers on the desktop** are not available: `gpu_animation` is false and Apply with an animated wallpaper returns `Unavailable`. This waits for G1.

## Files

| Path | Content |
|---|---|
| `~/.local/share/palette-wallpapers/library/<id>/` | Managed copies of imported wallpapers. |
| `~/.local/share/palette-wallpapers/orphans/` | Directories named like a wallpaper ID that are in the library but not in the state, found at start-up. They are moved here, never deleted. Other files and directories in the library are left untouched. |
| `$XDG_RUNTIME_DIR/palette-wallpapers/writer.lock` | Cooperative writer lock (`docs/security.md`). |
| `~/.config/palette-wallpapers/state.json` | Versioned state with a previous snapshot beside it. A newer or invalid file makes the service run read-only in native mode: it restores the native background and leaves the file untouched. |
| `~/.config/palette-wallpapers/native-snapshot.json` | The cosmic-bg key contents and modes before the service first wrote them. It is separate from the state, so a restore never depends on the state file. |

## Install and remove

`scripts/install.sh` builds the service, the panel applet and the library window, and installs them under `~/.local` only. The service binary goes in `~/.local/libexec/palette-wallpapers/`, the systemd user unit in `~/.local/share/systemd/user/` and the D-Bus activation file in `~/.local/share/dbus-1/services/`. The applet and the library window go in `~/.local/bin/`, with their desktop entries in `~/.local/share/applications/`. `--no-build` installs the existing release build. The service then starts on the first D-Bus call. The script edits no panel setting: add the applet in COSMIC Settings. Neither script touches cosmic-bg, cosmic-session or any session process.

`scripts/uninstall.sh` removes the applet, the library window and their desktop entries, stops the service, restores the native background configuration with `palette-wallpapers-service --restore-native`, and removes the installed files. It first removes the unit and the activation file and reloads systemd, so no D-Bus call can start the service during removal. If the restore fails, it keeps the binary and exits with an error. It keeps the library and the state. The restore needs `XDG_RUNTIME_DIR` (for the lock), so run it from the graphical session.

## Logs

The service writes one structured line per event to standard error, which the systemd unit sends to the journal: `journalctl --user -u palette-wallpapers.service`. `event=start` is logged once the service is on the bus and ready. `event=stop` gives the reason: `signal` (SIGTERM or Ctrl+C) or `bus` (the session bus connection closed). In both cases the service releases the writer lock before it exits (issue #42).

## Known limitations

- The theme bundle is not synchronised, so switching the COSMIC theme may show the background of the theme's bundle instead (issue #34).
- Keys are recorded as read back after each write. If COSMIC Settings writes the same key in that instant, its content counts as the service's, and a later restore replaces it.
- Displays are discovered from DRM connectors in sysfs, polled every 5 seconds. cosmic-comp names Wayland outputs after the same connectors.
- `centre` and `integer-fit` are shown as `fit` by cosmic-bg, which has no such modes.
- No diagnostic export exists yet (task 7.2), and logs go to the journal rather than rotated files.
