#!/usr/bin/env bash
# Removes what scripts/install-ui.sh installed, and nothing else. It does not stop the
# wallpaper service or change any wallpaper; remove the applet from the panel first if it
# was added there.
#
# PALETTE_WALLPAPERS_PREFIX overrides ~/.local, for testing into a temporary directory.
set -euo pipefail

prefix="${PALETTE_WALLPAPERS_PREFIX:-$HOME/.local}"
for f in \
    "$prefix/bin/palette-wallpapers-applet" \
    "$prefix/bin/palette-wallpapers-library" \
    "$prefix/share/applications/io.github.blackfyre.PaletteWallpapers.Applet.desktop" \
    "$prefix/share/applications/io.github.blackfyre.PaletteWallpapers.desktop"; do
    if [ -e "$f" ]; then
        rm -f -- "$f"
        echo "removed $f"
    fi
done
if command -v update-desktop-database > /dev/null; then
    update-desktop-database "$prefix/share/applications" 2> /dev/null || true
fi
