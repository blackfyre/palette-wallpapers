#!/usr/bin/env bash
# G1 phase 1 follow-up (test plan R6.5): does `cosmic-randr mode --test` change
# the output, and does the probe follow fractional scale changes?
# Permission: boss, 2026-12-20 (DP-1 scale changes, restore afterwards).
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
probe=${1:-$here/../target/release/g1-layer-probe}
state=${XDG_STATE_HOME:-$HOME/.local/state}/palette-wallpapers-g1
mkdir -p "$state"
run_log="$state/g1-agent-randr-check-$(date +%s%3N)-$$.jsonl"

mark() {
  printf '{"ts_ms":%s,"component":"g1-agent-randr-check","event":"step","data":{"step":"%s","detail":%s}}\n' \
    "$(date +%s%3N)" "$1" "${2:-null}" >> "$run_log"
  echo "== $1 ${2:-}"
}
current_scale() {
  cosmic-randr list 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g' \
    | awk '/^[A-Z]+-[A-Z0-9-]+ /{p=($1=="DP-1")} p&&/Scale:/{print $2; exit}'
}
restore_dp1() {
  cosmic-randr mode DP-1 3440 1440 --refresh 59.973 --scale 1 --transform normal >/dev/null 2>&1 || true
}
trap 'restore_dp1; mark restore-on-exit null' EXIT

mark start "{\"scale_before\":\"$(current_scale)\"}"
"$probe" --output DP-1 --fps 30 --pace timer 2>/dev/null &
pid=$!
sleep 3

# 1. Test only: no apply call follows.
cosmic-randr mode DP-1 3440 1440 --refresh 59.973 --scale 1.25 --test >/dev/null 2>&1 \
  && rc=0 || rc=$?
mark test-only-returned "{\"code\":$rc}"
sleep 5
mark test-only-after-5s "{\"scale_now\":\"$(current_scale)\"}"
restore_dp1
sleep 3
mark restored-1 "{\"scale_now\":\"$(current_scale)\"}"

# 2. Applied scale changes with the derived-scale fallback in the probe.
for sc in 1.25 1.5 1; do
  cosmic-randr mode DP-1 3440 1440 --refresh 59.973 --scale "$sc" >/dev/null 2>&1 && rc=0 || rc=$?
  mark "apply-scale-$sc" "{\"code\":$rc,\"scale_now\":\"$(current_scale)\"}"
  sleep 5
done

kill -INT "$pid"; wait "$pid" && rc=0 || rc=$?
mark probe-exit "{\"code\":$rc}"
restore_dp1
trap - EXIT
mark end "{\"scale_now\":\"$(current_scale)\"}"
echo "run log: ${run_log/#$HOME/\~}"
