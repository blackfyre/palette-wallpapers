# Background service

`palette-wallpapers-service` (crate `wallpaper-service`) owns the wallpaper library, imports, assignments and persistence for one user session. The applet and the library window talk to it over the v1 D-Bus contract (`docs/ipc.md`).

## What it does today

- **Library.** Imports a single PNG, JPEG or APNG, or a scene folder, into `~/.local/share/palette-wallpapers/library/`. One import runs at a time with a 120-second deadline. Limits: 1000 entries, 2 GiB.
- **Posters and previews.** Posters are the t=0 frame from the scene-core reference renderer. Previews render the animated scene at up to 15 frames per second into a 640 × 360 box, at most one per client and two in total, and expire after 30 seconds without a request.
- **Assignments.** A default profile and per-display overrides, field by field, with revisions, recents and output identity.
- **Still wallpapers on the desktop.** A wallpaper that is one still image is shown natively by cosmic-bg: the service writes cosmic-bg's own configuration for the theme mode on screen, for all displays or one display (issue #34). "Restore native" puts back the previous configuration.
- **Animated wallpapers on the desktop** are not available: `gpu_animation` is false and Apply with an animated wallpaper returns `Unavailable`. This waits for G1.

## Files

| Path | Content |
|---|---|
| `~/.local/share/palette-wallpapers/library/<id>/` | Managed copies of imported wallpapers. |
| `~/.local/share/palette-wallpapers/orphans/` | Unknown directories found in the library at start-up. They are moved here, never deleted. |
| `~/.local/share/palette-wallpapers/writer.lock` | Cooperative writer lock (`docs/security.md`). |
| `~/.config/palette-wallpapers/state.json` | Versioned state with a previous snapshot beside it. A newer or invalid file makes the service run read-only and leaves the file untouched. |

## Install and remove

`scripts/install.sh` builds the service and installs it under `~/.local` only: the binary in `~/.local/libexec/palette-wallpapers/`, the systemd user unit in `~/.local/share/systemd/user/` and the D-Bus activation file in `~/.local/share/dbus-1/services/`. The service then starts on the first D-Bus call. Neither script touches cosmic-bg, cosmic-session or any session process.

`scripts/uninstall.sh` stops the service, restores the native background configuration with `palette-wallpapers-service --restore-native`, and removes the installed files. It keeps the library and the state.

## Logs

The service writes one structured line per event to standard error, which the systemd unit sends to the journal: `journalctl --user -u palette-wallpapers.service`.

## Known limitations

- The theme bundle is not synchronised, so switching the COSMIC theme may show the background of the theme's bundle instead (issue #34).
- Displays are discovered from DRM connectors in sysfs, polled every 5 seconds. cosmic-comp names Wayland outputs after the same connectors.
- `centre` and `integer-fit` are shown as `fit` by cosmic-bg, which has no such modes.
- No diagnostic export exists yet (task 7.2), and logs go to the journal rather than rotated files.
