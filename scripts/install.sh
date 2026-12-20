#!/bin/sh
# Installs Palette Wallpapers for the current user, under ~/.local only:
#   ~/.local/libexec/palette-wallpapers/palette-wallpapers-service
#   ~/.local/share/systemd/user/palette-wallpapers.service
#   ~/.local/share/dbus-1/services/io.github.blackfyre.PaletteWallpapers1.service
#   ~/.local/bin/palette-wallpapers-applet and ~/.local/bin/palette-wallpapers-library
#   ~/.local/share/applications/io.github.blackfyre.PaletteWallpapers.Applet.desktop
#   ~/.local/share/applications/io.github.blackfyre.PaletteWallpapers.desktop
# It does not start, stop or replace cosmic-bg or any session process, edits no panel
# setting and changes no wallpaper. The service starts on the first D-Bus call (from the
# applet). Add the applet yourself in COSMIC Settings > Desktop > Panel > Applets.
#
# Usage: scripts/install.sh [--no-build]
set -eu

build=1
for arg in "$@"; do
    case "$arg" in
        --no-build) build=0 ;;
        *) echo "install.sh: unknown argument: $arg" >&2; exit 2 ;;
    esac
done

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
bin_dir="$HOME/.local/bin"
# The paths go unquoted into ExecStart= and Exec= and into a sed replacement: allow only
# characters that need no quoting there.
case "$binary$bin_dir" in
    *[!A-Za-z0-9/._-]*)
        echo "install.sh: the home directory path must contain only letters, digits and / . _ -" >&2
        exit 1 ;;
esac
unit_dir="$data_home/systemd/user"
dbus_dir="$data_home/dbus-1/services"
apps_dir="$data_home/applications"

if [ "$build" = 1 ]; then
    unset RUSTUP_TOOLCHAIN
    (cd "$repo" && cargo build --locked --release -p wallpaper-service -p palette-wallpapers-ui)
fi

mkdir -p "$libexec" "$unit_dir" "$dbus_dir" "$bin_dir" "$apps_dir"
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

for ui_binary in palette-wallpapers-applet palette-wallpapers-library; do
    install -m 0755 "$repo/target/release/$ui_binary" "$bin_dir/$ui_binary.new"
    mv -f "$bin_dir/$ui_binary.new" "$bin_dir/$ui_binary"
done
for desktop in io.github.blackfyre.PaletteWallpapers.Applet.desktop \
    io.github.blackfyre.PaletteWallpapers.desktop; do
    # The panel may not have ~/.local/bin on PATH, so Exec gets the absolute path.
    sed -E "s|^Exec=(palette-wallpapers-[a-z]+)$|Exec=$bin_dir/\\1|" \
        "$repo/crates/ui/data/$desktop" > "$apps_dir/$desktop.new"
    chmod 0644 "$apps_dir/$desktop.new"
    mv -f "$apps_dir/$desktop.new" "$apps_dir/$desktop"
done
if command -v update-desktop-database > /dev/null; then
    update-desktop-database "$apps_dir" 2> /dev/null || true
fi

systemctl --user daemon-reload
# A running older instance picks up the new binary on its next start.
if systemctl --user --quiet is-active palette-wallpapers.service; then
    systemctl --user restart palette-wallpapers.service
fi
echo "Installed. The service starts when the applet first calls it."
echo "Add the applet in COSMIC Settings > Desktop > Panel > Applets. This script changed no panel setting."
