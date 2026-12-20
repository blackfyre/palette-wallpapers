# Palette Wallpapers

A native COSMIC panel applet, with a background service and renderer, for still and animated wallpapers on Linux/Wayland. True colour cycling of indexed PNG artwork is a first-class feature. "Palette Wallpapers" is a working title, not the product name.

## Licence

The source code is MIT (`LICENSE`). Files derived from cosmic-bg keep MPL-2.0 per file.

The panel applet and the library window (package `palette-wallpapers-ui`) link `cosmic-panel-config` and `xdg-shell-wrapper-config` through the libcosmic `applet` feature. Both crates are GPL-3.0-only. MIT is compatible with GPL-3.0, so the source stays MIT, but a distributed applet or library window binary carries GPL-3.0-only obligations from these two crates. The service, scene core and IPC contract binaries do not link them, and CI checks this. This is an interim decision pending the maintainer (issue #38).
