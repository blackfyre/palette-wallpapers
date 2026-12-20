#!/usr/bin/env bash
# Session S2 helper (boss runs, at the desk). Runs g1-layer-probe on DP-1 on
# Layer::Bottom (never competes with cosmic-bg) for one test-plan step.
#
#   g1-s2.sh visual    R6.1 visual check and F3: frame-callback pacing, 45 s
#   g1-s2.sh refresh   R6.6: frame-callback pacing across 143.975 Hz and back, 50 s
#   g1-s2.sh replug    R6.8: timer pacing for 120 s while you unplug and replug DP-1
#   g1-s2.sh lock      R5.1: timer pacing, locks the session after 5 s, runs 120 s
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
probe=$here/../target/release/g1-layer-probe
state=${XDG_STATE_HOME:-$HOME/.local/state}/palette-wallpapers-g1
mkdir -p "$state"
run_log="$state/g1-s2-$(date +%s%3N)-$$.jsonl"
mark() {
  printf '{"ts_ms":%s,"component":"g1-s2","event":"step","data":{"step":"%s","detail":%s}}\n' \
    "$(date +%s%3N)" "$1" "${2:-null}" >> "$run_log"
  echo ">> $1"
}
restore_dp1() {
  cosmic-randr mode DP-1 3440 1440 --refresh 59.973 --scale 1 --transform normal >/dev/null 2>&1 || true
}
[ -x "$probe" ] || { echo "build the probe first: (cd spikes/g1 && cargo build --release --locked -p g1-layer-probe)"; exit 66; }

case "${1:-}" in
  visual)
    mark visual-start
    echo "Switch to an empty workspace within 5 seconds and watch DP-1 for 40 seconds."
    "$probe" --output DP-1 --pace callback --duration 45 2>/dev/null && rc=0 || rc=$?
    mark visual-end "{\"code\":$rc}"
    ;;
  refresh)
    trap 'restore_dp1; mark restore null' EXIT
    mark refresh-start
    echo "Switch to an empty workspace within 5 seconds and watch DP-1 for 50 seconds."
    "$probe" --output DP-1 --pace callback --duration 50 2>/dev/null &
    pid=$!
    sleep 15
    cosmic-randr mode DP-1 3440 1440 --refresh 143.975 >/dev/null 2>&1 && mark refresh-143.975 || mark refresh-143.975-failed
    sleep 15
    cosmic-randr mode DP-1 3440 1440 --refresh 59.973 >/dev/null 2>&1 && mark refresh-59.973 || mark refresh-59.973-failed
    wait "$pid" && rc=0 || rc=$?
    mark refresh-end "{\"code\":$rc}"
    ;;
  replug)
    mark replug-start
    echo "Now unplug the DP-1 cable. Wait 10 seconds. Plug it back in. The probe stops after 120 seconds."
    "$probe" --output DP-1 --fps 30 --pace timer --duration 120 2>/dev/null && rc=0 || rc=$?
    mark replug-end "{\"code\":$rc}"
    ;;
  lock)
    mark lock-start
    "$probe" --output DP-1 --fps 30 --pace timer --duration 120 2>/dev/null &
    pid=$!
    sleep 5
    mark lock-session
    loginctl lock-session
    echo "Note what is behind the lock screen, then unlock. The probe stops after 120 seconds."
    wait "$pid" && rc=0 || rc=$?
    mark lock-end "{\"code\":$rc}"
    ;;
  *)
    echo "usage: $0 visual|refresh|replug|lock" >&2
    exit 64
    ;;
esac
