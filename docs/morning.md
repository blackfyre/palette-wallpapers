# Morning notes (21 December 2026)

Palette Wallpapers is installed for your user from `main` at `aec8bb4`, under `~/.local` only. Nothing on the desktop has changed yet: the wallpaper is still your COSMIC background, and the panel configuration was not edited.

## Add the applet to the panel

1. Log out and log in again. The session bus then reads the service's D-Bus activation file, and the applet can start the service on its own. Until then the service runs because it was started once with `systemctl --user start palette-wallpapers.service`.
2. Open COSMIC Settings.
3. Go to Desktop > Panel > Applets.
4. Select "Add applet".
5. Choose "Palette Wallpapers".

Its icon is the wallpaper symbol. "Manage wallpapers" in its popup opens the library window, which is also in the application launcher as "Wallpaper Library".

## What works

- **Library.** Import a PNG, JPEG or APNG file, or a scene folder (such as `scenes/starter/` in the repository). The gallery shows posters. Select an entry to see its details and, for animated scenes, a live preview in the window.
- **Still wallpapers.** Applying a still image to all displays or to one display writes the stock cosmic-bg configuration, for both the dark and the light theme. cosmic-bg shows it as usual.
- **Restore.** "Use COSMIC background" puts back the cosmic-bg configuration that was there before the service first changed it.
- **Applet.** It shows the current wallpaper, the display selector, up to three recent wallpapers and the capability note.

## What is unavailable, and why

- **Animated wallpapers on the desktop.** Gate G1 (platform feasibility on real COSMIC) has not passed, so the service reports `gpu_animation` as false. The library disables Apply for animated scenes and explains why. They still animate in the library preview.
- **Speed and frame limit for a still.** A still has nothing to animate, so these controls show as not available.
- **Theme switching.** The theme bundle is not synchronised, so switching the COSMIC theme may show the bundle's background (issue #34).
- **Diagnostics export** from the service is not implemented yet.

## Uninstall

1. Remove the applet from the panel, if you added it.
2. In the repository, run `scripts/uninstall.sh` from the graphical session.

The script stops the service, restores any cosmic-bg keys the service wrote, and removes the installed files. It keeps imported wallpapers and state, and prints where they are.

## Backup

Before the installation, the cosmic-bg configuration (`~/.config/cosmic/com.system76.CosmicBackground*`) was saved to `~/.local/state/palette-wallpapers-backup/cosmic-background-20261220-235141.tar.gz`. Its SHA-256 is `53b506c5c06ec5600ee77adb8438367a28ea12405f481d971f190e0fc296e86c`.

To restore it by hand, run:

```sh
tar -xzf ~/.local/state/palette-wallpapers-backup/cosmic-background-20261220-235141.tar.gz -C ~/.config/cosmic
```

After the installation and one start of the library window, the configuration was still byte-identical to this backup.
