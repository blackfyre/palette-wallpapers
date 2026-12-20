#!/bin/sh
# Removes the Palette Wallpapers background service installed by install.sh. Before removing
# it, it puts back every cosmic-bg configuration key the service wrote (native settings edits
# made since are kept). Imported wallpapers and state stay in place; the script prints where.
# It does not start, stop or replace cosmic-bg or any session process.
set -eu

if [ "$(id -u)" -eq 0 ]; then
    echo "uninstall.sh: run as your own user, not as root" >&2
    exit 1
fi

data_home=${XDG_DATA_HOME:-$HOME/.local/share}
config_home=${XDG_CONFIG_HOME:-$HOME/.config}
binary="$HOME/.local/libexec/palette-wallpapers/palette-wallpapers-service"
unit="$data_home/systemd/user/palette-wallpapers.service"
activation="$data_home/dbus-1/services/io.github.blackfyre.PaletteWallpapers1.service"

# Remove activation first so nothing restarts the service while it is being removed.
rm -f "$activation"
if systemctl --user --quiet is-active palette-wallpapers.service; then
    systemctl --user stop palette-wallpapers.service
fi
if [ -x "$binary" ]; then
    "$binary" --restore-native || echo "uninstall.sh: native background could not be fully restored" >&2
fi
rm -f "$unit" "$binary"
rmdir "$HOME/.local/libexec/palette-wallpapers" 2>/dev/null || true
systemctl --user daemon-reload

echo "Removed the service. Your imported wallpapers and settings are kept in:"
echo "  $data_home/palette-wallpapers"
echo "  $config_home/palette-wallpapers"
