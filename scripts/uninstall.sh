#!/bin/sh
# Removes what install.sh installed: the panel applet, the library window and the background
# service. Before removing the service, it puts back every cosmic-bg configuration key the service wrote (native settings edits
# made since are kept). Imported wallpapers and state stay in place; the script prints where.
# It does not start, stop or replace cosmic-bg or any session process. Remove the applet
# from the panel first if you added it there.
set -eu

if [ "$(id -u)" -eq 0 ]; then
    echo "uninstall.sh: run as your own user, not as root" >&2
    exit 1
fi

data_home=${XDG_DATA_HOME:-$HOME/.local/share}
case "$data_home" in
    "$HOME"/.local/*) ;;
    *) echo "uninstall.sh: XDG_DATA_HOME must be under ~/.local, as for install.sh" >&2; exit 1 ;;
esac
config_home=${XDG_CONFIG_HOME:-$HOME/.config}
binary="$HOME/.local/libexec/palette-wallpapers/palette-wallpapers-service"
unit="$data_home/systemd/user/palette-wallpapers.service"
activation="$data_home/dbus-1/services/io.github.blackfyre.PaletteWallpapers1.service"
apps_dir="$data_home/applications"

# 1. Remove the applet, the library window and their desktop entries.
rm -f "$HOME/.local/bin/palette-wallpapers-applet" "$HOME/.local/bin/palette-wallpapers-library" \
    "$apps_dir/io.github.blackfyre.PaletteWallpapers.Applet.desktop" \
    "$apps_dir/io.github.blackfyre.PaletteWallpapers.desktop"
if command -v update-desktop-database > /dev/null; then
    update-desktop-database "$apps_dir" 2> /dev/null || true
fi

# 2. Remove activation and the unit, and reload, so that no D-Bus call can start the service
#    again; then stop the running instance.
rm -f "$activation" "$unit"
systemctl --user daemon-reload
if systemctl --user --quiet is-active palette-wallpapers.service; then
    systemctl --user stop palette-wallpapers.service
fi

# 3. Restore the native background. The binary is the only tool that can, so it stays when the
#    restore fails.
if [ -x "$binary" ]; then
    if ! "$binary" --restore-native; then
        echo "uninstall.sh: the native background could not be restored; the service binary is kept." >&2
        echo "uninstall.sh: retry with: \"$binary\" --restore-native, then run this script again." >&2
        exit 1
    fi
fi

# 4. Remove the service binary.
rm -f "$binary"
rmdir "$HOME/.local/libexec/palette-wallpapers" 2>/dev/null || true

echo "Removed the applet, the library window and the service. Your imported wallpapers and settings are kept in:"
echo "  $data_home/palette-wallpapers"
echo "  $config_home/palette-wallpapers"
