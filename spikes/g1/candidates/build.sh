#!/usr/bin/env bash
# Build the two G1 cosmic-bg candidates from upstream cosmic-bg 1.12.0.
#
#   candidate 1: isolated adapter, GPU pattern on a subsurface above cosmic-bg's layer
#   candidate 2: compatible replacement shape, GPU pattern on cosmic-bg's layer itself
#
# Output: spikes/g1/target/candidates/cosmic-bg-candidate{1,2}
# Network: clones pop-os/cosmic-bg and fetches crates (development time only).
# Licence: the patched cosmic-bg files and g1_adapter.rs are MPL-2.0 (per file).
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
spike=$(cd "$here/.." && pwd)
src=$spike/target/cosmic-bg-src
out=$spike/target/candidates
commit=54c39c4f387b1bdc3aecd75071342026b7d8aef3   # tag epoch-1.12.0, as built by Fedora 44
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.100.1}

if [ ! -d "$src/.git" ]; then
  git clone --quiet https://github.com/pop-os/cosmic-bg "$src"
fi
git -C "$src" fetch --quiet origin "$commit" 2>/dev/null || true
git -C "$src" checkout --quiet --force "$commit"
git -C "$src" clean --quiet -fdx -e target
git -C "$src" apply "$here/cosmic-bg-1.12.0-g1.patch"
cp "$here/g1_adapter.rs" "$src/src/g1_adapter.rs"

# MPL-2.0 notices: every patched or added source file must keep its header, and
# the upstream licence file must be present in the build tree.
for f in src/main.rs src/wallpaper.rs src/g1_adapter.rs; do
  head -1 "$src/$f" | grep -qx '// SPDX-License-Identifier: MPL-2.0' \
    || { echo "missing MPL-2.0 header in $f" >&2; exit 1; }
done
[ -f "$src/LICENSE.md" ] || { echo "upstream LICENSE.md missing" >&2; exit 1; }

build_commit=$(git -C "$spike" rev-parse --short HEAD 2>/dev/null || echo unknown)
dirty=$(git -C "$spike" status --porcelain -- . 2>/dev/null | grep -q . && echo "-dirty" || true)
export G1_BUILD_COMMIT="$build_commit$dirty"

mkdir -p "$out"
(cd "$src" && cargo build --release --locked)
install -m 0755 "$src/target/release/cosmic-bg" "$out/cosmic-bg-candidate1"
(cd "$src" && cargo build --release --locked --features g1-candidate2)
install -m 0755 "$src/target/release/cosmic-bg" "$out/cosmic-bg-candidate2"

sha256sum "$out"/cosmic-bg-candidate1 "$out"/cosmic-bg-candidate2 | sed "s|$out/||"
