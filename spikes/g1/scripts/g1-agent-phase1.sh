#!/usr/bin/env bash
# G1 phase 1: the single-display steps an agent may run in the live session.
# Test plan R6.1 to R6.7 and R4.1. Permission: boss, 2026-12-20 (DP-1 scale,
# refresh and rotation with cosmic-randr, --test first, restore afterwards).
#
# The probe runs on Layer::Bottom, so it never competes with cosmic-bg.
# Nothing here kills cosmic-bg, cosmic-comp or cosmic-panel, or edits system files.
#
# Usage: spikes/g1/scripts/g1-agent-phase1.sh [probe-binary]
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
probe=${1:-$here/../target/release/g1-layer-probe}
state=${XDG_STATE_HOME:-$HOME/.local/state}/palette-wallpapers-g1
mkdir -p "$state"
run_log="$state/g1-agent-phase1-$(date +%s%3N)-$$.jsonl"

mark() { # mark <step> <json-data>
  printf '{"ts_ms":%s,"component":"g1-agent-phase1","event":"step","data":{"step":"%s","detail":%s}}\n' \
    "$(date +%s%3N)" "$1" "${2:-null}" >> "$run_log"
  echo "== $1"
}

restore_dp1() {
  # The original DP-1 configuration recorded in docs/g1/compatibility-matrix.md.
  cosmic-randr mode DP-1 3440 1440 --refresh 59.973 --scale 1 --transform normal >/dev/null 2>&1 || true
}

randr() { # randr <step> <args...>: test first, apply only if the test passes
  local step=$1; shift
  if cosmic-randr mode DP-1 3440 1440 "$@" --test >/dev/null 2>&1; then
    mark "$step-test" '"pass"'
  else
    mark "$step-test" '"fail"'
    return 1
  fi
  cosmic-randr mode DP-1 3440 1440 "$@" >/dev/null 2>&1 && mark "$step-apply" "\"$*\"" \
    || { mark "$step-apply" '"fail"'; return 1; }
  sleep 5
}

stop_probe() { # stop_probe <pid> <signal>
  kill "-$2" "$1" 2>/dev/null || true
  local rc=0
  wait "$1" || rc=$?
  mark "probe-exit" "{\"signal\":\"$2\",\"code\":$rc}"
}

trap 'restore_dp1; mark restore-on-exit null' EXIT

mark start "{\"kernel\":\"$(uname -r)\"}"
"$here/g1-env.sh" > "$state/g1-env-$(date +%s%3N).txt"

# R6.1 and R6.3: auto adapter, 60 s, timer pacing at 30 fps.
mark R6.1 '"auto adapter, timer pace, 60 s"'
"$probe" --output DP-1 --adapter auto --fps 30 --pace timer --duration 60 2>/dev/null \
  && mark R6.1-exit '{"code":0}' || mark R6.1-exit "{\"code\":$?}"

# Frame-callback pacing for comparison (rate follows the compositor).
mark R6.1-callback '"auto adapter, frame-callback pace, 10 s"'
"$probe" --output DP-1 --adapter auto --pace callback --duration 10 2>/dev/null \
  && mark R6.1-callback-exit '{"code":0}' || mark R6.1-callback-exit "{\"code\":$?}"

# R6.2: software adapter.
mark R6.2 '"llvmpipe adapter, timer pace, 10 s"'
"$probe" --output DP-1 --adapter llvmpipe --fps 30 --pace timer --duration 10 2>/dev/null \
  && mark R6.2-exit '{"code":0}' || mark R6.2-exit "{\"code\":$?}"

# R6.4: SIGINT and SIGTERM.
for sig in INT TERM; do
  mark "R6.4-$sig" null
  "$probe" --output DP-1 --fps 30 --pace timer 2>/dev/null &
  pid=$!
  sleep 4
  stop_probe "$pid" "$sig"
done

# R6.5 to R6.7 and R4.1: display changes with the probe running.
mark R6.5-R6.7 '"probe running during DP-1 changes"'
"$probe" --output DP-1 --fps 30 --pace timer 2>/dev/null &
pid=$!
sleep 3
randr R6.5-scale-1.25 --refresh 59.973 --scale 1.25 || true
randr R6.5-scale-1.5 --refresh 59.973 --scale 1.5 || true
randr R6.5-scale-1 --refresh 59.973 --scale 1 || true
randr R6.6-refresh-143.975 --refresh 143.975 --scale 1 || true
randr R6.6-refresh-59.973 --refresh 59.973 --scale 1 || true
randr R6.7-rotate90 --refresh 59.973 --scale 1 --transform rotate90 || true
randr R6.7-normal --refresh 59.973 --scale 1 --transform normal || true
stop_probe "$pid" INT

restore_dp1
mark restored "\"$(cosmic-randr list 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g' | grep -c '3440x1440 @  59.973 Hz (current)')\""
"$here/g1-env.sh" > "$state/g1-env-$(date +%s%3N).txt"
trap - EXIT
mark end null
echo "run log: ${run_log/#$HOME/\~}"
