#!/usr/bin/env bash
# Per-login ownership check for sessions S3 and S4 (test plan R1.2, R1.3).
# Run it right after logging in. It records the cosmic-bg processes now and
# again 60 seconds after the session started, and appends both to
# ~/.local/state/palette-wallpapers-g1/login-checks-<label>.log.
#
# Usage: g1-login-check.sh <label>     for example: g1-login-check.sh S3-managed-03
set -euo pipefail
label=${1:?label required}
[[ "$label" =~ ^[A-Za-z0-9._-]+$ ]] || { echo "label: letters, digits, . _ - only" >&2; exit 64; }
state=${XDG_STATE_HOME:-$HOME/.local/state}/palette-wallpapers-g1
mkdir -p "$state"
out="$state/login-checks-$label.log"

snapshot() { # snapshot <when>
  local n exe pids
  pids=$(pgrep -u "$USER" -x cosmic-bg || true)
  n=$(echo "$pids" | grep -c . || true)
  exe=$(for p in $pids; do readlink "/proc/$p/exe" 2>/dev/null; done | sed "s|$HOME|~|" | paste -sd, -)
  echo "$(date +%s%3N) $label $1 processes=$n exe=$exe pids=$(echo "$pids" | paste -sd, -)" | tee -a "$out"
}

snapshot now
sess=$(pgrep -u "$USER" -x cosmic-session | head -1)
age=$(ps -o etimes= -p "$sess" | tr -d ' ')
wait_s=$(( 60 - age ))
if [ "$wait_s" -gt 0 ]; then
  echo "waiting $wait_s s until 60 s after login; look at DP-1 meanwhile"
  sleep "$wait_s"
fi
snapshot at-60s
echo "expected: processes=1 exe=~/.local/bin/cosmic-bg"
