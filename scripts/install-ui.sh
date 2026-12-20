#!/usr/bin/env bash
# Installs the panel applet and the library window for the current user, into ~/.local only.
#
# It builds the release binaries, copies them to ~/.local/bin and installs two desktop
# entries into ~/.local/share/applications. It does not edit the panel configuration, start
# or stop any service, or touch cosmic-bg, cosmic-session or any other executable. Add the
# applet yourself in COSMIC Settings > Desktop > Panel > Applets.
#
# Usage: scripts/install-ui.sh [--no-build]
# PALETTE_WALLPAPERS_PREFIX overrides ~/.local, for testing into a temporary directory.
set -euo pipefail

prefix="${PALETTE_WALLPAPERS_PREFIX:-$HOME/.local}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bins=(palette-wallpapers-applet palette-wallpapers-library)
desktops=(io.github.blackfyre.PaletteWallpapers.Applet.desktop io.github.blackfyre.PaletteWallpapers.desktop)

build=1
for arg in "$@"; do
    case "$arg" in
        --no-build) build=0 ;;
        *) echo "unknown argument: $arg" >&2; exit 2 ;;
    esac
done

if [ "$build" = 1 ]; then
    (cd "$root" && cargo build --locked --release -p palette-wallpapers-ui)
fi

install -d -m 755 "$prefix/bin" "$prefix/share/applications"
for bin in "${bins[@]}"; do
    install -m 755 "$root/target/release/$bin" "$prefix/bin/$bin"
done
for desktop in "${desktops[@]}"; do
    # The panel may not have ~/.local/bin on PATH, so Exec gets the absolute path.
    sed -E "s|^Exec=(palette-wallpapers-[a-z]+)$|Exec=$prefix/bin/\\1|" \
        "$root/crates/ui/data/$desktop" > "$prefix/share/applications/$desktop.tmp"
    chmod 644 "$prefix/share/applications/$desktop.tmp"
    mv "$prefix/share/applications/$desktop.tmp" "$prefix/share/applications/$desktop"
done
if command -v update-desktop-database > /dev/null; then
    update-desktop-database "$prefix/share/applications" 2> /dev/null || true
fi

echo "Installed ${bins[*]} into $prefix/bin and the desktop entries into $prefix/share/applications."
echo "Add the applet in COSMIC Settings > Desktop > Panel > Applets. This script changed no panel setting."
