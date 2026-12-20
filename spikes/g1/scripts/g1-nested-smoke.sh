#!/usr/bin/env bash
# Smoke-test a cosmic-bg candidate inside a nested cosmic-comp window.
# Isolation: private D-Bus session, temporary XDG config/state/data/cache
# directories, no Xwayland. The live session's cosmic-bg, configuration and
# state files are not touched. Only the nested compositor started here is
# stopped, by its own PID.
#
# This is not G1 evidence for ownership (the nested compositor runs no
# cosmic-session); it only checks that a candidate starts, manages and
# releases outputs, and handles the fault injections, before the boss runs it.
#
# Usage: g1-nested-smoke.sh <candidate-binary> <label>
set -euo pipefail
LIVE_WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-}
bin=$(readlink -f "$1")
label=$2
tmp=$(mktemp -d /tmp/g1-nested.XXXXXX)
mkdir -p "$tmp"/{config,state,data,cache}
export XDG_CONFIG_HOME=$tmp/config XDG_STATE_HOME=$tmp/state XDG_DATA_HOME=$tmp/data XDG_CACHE_HOME=$tmp/cache
ctl=$XDG_CONFIG_HOME/palette-wallpapers-g1
mkdir -p "$ctl"
real_state=${REAL_STATE:-$HOME/.local/state}/palette-wallpapers-g1
mkdir -p "$real_state"
log="$tmp/smoke.log"
say() { echo "$(date +%s%3N) $*" | tee -a "$log"; }

touch "$tmp/marker"
sleep 0.1
dbus-run-session -- cosmic-comp --no-xwayland >"$tmp/comp.log" 2>&1 &
comp=$!
cleanup() {
  [ -n "${cand:-}" ] && kill "$cand" 2>/dev/null || true
  # Stop only the nested compositor's process tree started above.
  pkill -TERM -P "$comp" 2>/dev/null || true
  kill "$comp" 2>/dev/null || true
  wait 2>/dev/null || true
  cp "$XDG_STATE_HOME"/palette-wallpapers-g1/*.jsonl "$real_state"/ 2>/dev/null || true
  for f in "$XDG_STATE_HOME"/palette-wallpapers-g1/*.jsonl; do
    [ -e "$f" ] && say "evidence: ${real_state/#$HOME/\~}/$(basename "$f")"
  done
  cp "$log" "$real_state/g1-nested-smoke-$label-$(date +%s%3N).log"
  # Remove only the nested compositor's own socket, never the live session's.
  if [ -n "${nested:-}" ] && [ "$nested" != "${LIVE_WAYLAND_DISPLAY}" ]; then
    rm -f "$XDG_RUNTIME_DIR/$nested" "$XDG_RUNTIME_DIR/$nested.lock"
  fi
}
trap cleanup EXIT

nested=
for _ in $(seq 50); do
  sleep 0.2
  nested=$(find "$XDG_RUNTIME_DIR" -maxdepth 1 -type s -name 'wayland-[0-9]*' -newer "$tmp/marker" -printf '%f\n' | head -1)
  [ -n "$nested" ] && break
done
[ -n "$nested" ] || { say "nested compositor socket not found"; exit 1; }
say "nested compositor $nested pid $comp"
export WAYLAND_DISPLAY=$nested

start_candidate() {
  "$bin" >>"$tmp/cand.log" 2>&1 &
  cand=$!
  say "candidate started pid $cand"
}
expect_exit() { # expect_exit <what>
  local rc=0
  for _ in $(seq 50); do kill -0 "$cand" 2>/dev/null || break; sleep 0.2; done
  if kill -0 "$cand" 2>/dev/null; then say "$1: still running (unexpected)"; return; fi
  wait "$cand" || rc=$?
  say "$1: exit code $rc"
  cand=
}

start_candidate
sleep 4
say "managed all"; echo all > "$ctl/managed"; sleep 5
say "inject device-lost"; echo device-lost > "$ctl/inject"; sleep 9
say "managed none (native)"; : > "$ctl/managed"; sleep 3
say "managed all"; echo all > "$ctl/managed"; sleep 3
say "inject exit0"; echo exit0 > "$ctl/inject"; expect_exit exit0
start_candidate
sleep 4
say "inject panic"; echo panic > "$ctl/inject"; expect_exit panic
say "done"
