#!/usr/bin/env bash
# Print the G1 version set (test plan A.1 and R8) as plain text.
# Read-only: no package, setting or session file is changed.
set -u
echo "date_utc: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
echo "kernel: $(uname -r)"
echo "kernel_build: $(uname -v)"
for p in cosmic-session cosmic-bg cosmic-comp cosmic-panel cosmic-greeter cosmic-randr \
         mesa-vulkan-drivers mesa-dri-drivers vulkan-loader libwayland-client \
         intel-gpu-firmware linux-firmware systemd; do
  echo "rpm: $(rpm -q "$p" 2>/dev/null | paste -sd' ' || echo "$p not installed")"
done
echo "cosmic_bg_processes: $(pgrep -c -x cosmic-bg || true)"
for pid in $(pgrep -x cosmic-bg); do
  exe=$(readlink "/proc/$pid/exe" 2>/dev/null || echo unknown)
  echo "cosmic_bg_exe: pid=$pid exe=${exe/#$HOME/\~}"
done
if [ -e "$HOME/.local/bin/cosmic-bg" ]; then
  echo "shadow_binary: ~/.local/bin/cosmic-bg present, sha256 $(sha256sum "$HOME/.local/bin/cosmic-bg" | cut -d' ' -f1)"
else
  echo "shadow_binary: none"
fi
echo "display_dp1:"
cosmic-randr list 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g' \
  | awk '/^[A-Z]+-[A-Z0-9-]+ /{p=($1=="DP-1")} p&&/(Scale:|Transform:|\(current\))/{print "  " $0}'
