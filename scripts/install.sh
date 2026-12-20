#!/bin/sh
# Installs the Palette Wallpapers background service for the current user, under ~/.local only:
#   ~/.local/libexec/palette-wallpapers/palette-wallpapers-service
#   ~/.local/share/systemd/user/palette-wallpapers.service
#   ~/.local/share/dbus-1/services/io.github.blackfyre.PaletteWallpapers1.service
# It does not start, stop or replace cosmic-bg or any session process, and it changes no
# wallpaper. The service starts on the first D-Bus call (from the applet).
set -eu

if [ "$(id -u)" -eq 0 ]; then
    echo "install.sh: run as your own user, not as root" >&2
    exit 1
fi

repo=$(cd "$(dirname "$0")/.." && pwd)
data_home=${XDG_DATA_HOME:-$HOME/.local/share}
case "$data_home" in
    "$HOME"/.local/*) ;;
    *) echo "install.sh: XDG_DATA_HOME must be under ~/.local" >&2; exit 1 ;;
esac
libexec="$HOME/.local/libexec/palette-wallpapers"
binary="$libexec/palette-wallpapers-service"
# The path goes unquoted into ExecStart= and Exec= and into a sed replacement: allow only
# characters that need no quoting there.
case "$binary" in
    *[!A-Za-z0-9/._-]*)
        echo "install.sh: the home directory path must contain only letters, digits and / . _ -" >&2
        exit 1 ;;
esac
unit_dir="$data_home/systemd/user"
dbus_dir="$data_home/dbus-1/services"

unset RUSTUP_TOOLCHAIN
(cd "$repo" && cargo build --locked --release -p wallpaper-service)

mkdir -p "$libexec" "$unit_dir" "$dbus_dir"
install -m 0755 "$repo/target/release/palette-wallpapers-service" "$binary.new"
mv -f "$binary.new" "$binary"

render() {
    sed "s|@SERVICE_BINARY@|$binary|g" "$1" > "$2.new"
    chmod 0644 "$2.new"
    mv -f "$2.new" "$2"
}
render "$repo/packaging/systemd/palette-wallpapers.service.in" "$unit_dir/palette-wallpapers.service"
render "$repo/packaging/dbus/io.github.blackfyre.PaletteWallpapers1.service.in" \
    "$dbus_dir/io.github.blackfyre.PaletteWallpapers1.service"

systemctl --user daemon-reload
# A running older instance picks up the new binary on its next start.
if systemctl --user --quiet is-active palette-wallpapers.service; then
    systemctl --user restart palette-wallpapers.service
fi
echo "Installed. The service starts when the applet first calls it."
