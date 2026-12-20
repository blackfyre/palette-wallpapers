#!/usr/bin/env bash
# Collect and summarise G1 evidence for one session.
#
#   g1-collect.sh start <session-id>   record the session start (run first)
#   g1-collect.sh end <session-id>     collect everything since that start
#   g1-collect.sh since <session-id> <unix-ms>   collect since a given time
#
# Output: docs/g1/evidence/<session-id>/ in this repository:
#   env-start.txt / env-end.txt  version set (test plan R8)
#   *.jsonl                      probe, candidate and run-script logs
#   journal.txt                  user-journal lines from cosmic-bg, launch-pad,
#                                cosmic-session and the G1 binaries
#   summary.md                   per-process summary (g1-summarise.py)
#
# The start marker lives in ~/.local/state/palette-wallpapers-g1/, so it survives
# logouts and compositor restarts. Home paths and the host name are replaced.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
state=${XDG_STATE_HOME:-$HOME/.local/state}/palette-wallpapers-g1
mkdir -p "$state"

cmd=${1:-}
id=${2:-}
[[ "$id" =~ ^[A-Za-z0-9._-]+$ ]] || { echo "usage: $0 start|end|since <session-id> [unix-ms]" >&2; exit 64; }
marker="$state/session-$id.start"
out="$repo/docs/g1/evidence/$id"

sanitise() {
  sed -e "s|$HOME|~|g" -e "s|$(hostname)|host|g" -e "s|\b$USER\b|user|g" \
      -e 's|"path_env":"[^"]*"|"path_env":"(removed)"|g'
}

case "$cmd" in
  start)
    date +%s%3N > "$marker"
    mkdir -p "$out"
    "$here/g1-env.sh" | sanitise > "$out/env-start.txt"
    echo "session $id started at $(cat "$marker") ms; evidence goes to docs/g1/evidence/$id/"
    exit 0
    ;;
  end)
    [ -f "$marker" ] || { echo "no start marker for $id: run '$0 start $id' first" >&2; exit 65; }
    since=$(cat "$marker")
    ;;
  since)
    since=${3:?unix-ms required}
    [[ "$since" =~ ^[0-9]+$ ]] || { echo "unix-ms must be a number" >&2; exit 64; }
    ;;
  *)
    echo "usage: $0 start|end|since <session-id> [unix-ms]" >&2; exit 64
    ;;
esac

mkdir -p "$out"
"$here/g1-env.sh" | sanitise > "$out/env-end.txt"

# Logs whose file name timestamp (unix ms) is at or after the start, plus logs
# that were still being written after it.
copied=0
for f in "$state"/*.jsonl; do
  [ -e "$f" ] || continue
  base=$(basename "$f")
  ts=$(echo "$base" | grep -oE -- '-[0-9]{13}-' | head -1 | tr -d -- '-' || true)
  mtime=$(( $(stat -c %Y "$f") * 1000 ))
  if { [ -n "$ts" ] && [ "$ts" -ge "$since" ]; } || [ "$mtime" -ge "$since" ]; then
    sanitise < "$f" > "$out/$base"
    copied=$((copied + 1))
  fi
done
for f in "$state"/*.log "$state"/g1-env-*.txt; do
  [ -e "$f" ] || continue
  [ $(( $(stat -c %Y "$f") * 1000 )) -ge "$since" ] && sanitise < "$f" > "$out/$(basename "$f")"
done

# A component of the live session was observed (2026-12-20) to log
# "Protocol error 2 on object wl_shm_pool@19" tens of thousands of times per
# minute. Count those lines instead of copying them.
noise='Protocol error [0-9]+ on object wl_shm_pool@'
journalctl --user --since "@$((since / 1000))" --no-pager -o short-iso 2>/dev/null \
  | grep -E 'cosmic-bg|launch_pad|launch-pad|cosmic-session|g1-layer-probe|G1 \{' \
  > "$out/.journal.raw" || true
{
  echo "# lines matching /$noise/ omitted: $(grep -cE "$noise" "$out/.journal.raw" || true)"
  # grep -v exits 1 when every line is noise; with pipefail that ended the
  # script here in S1 and S2, before the summary was written.
  { grep -vE "$noise" "$out/.journal.raw" || true; } | tail -n 20000
} | sanitise > "$out/journal.txt"
rm -f "$out/.journal.raw"

python3 -I "$here/g1-summarise.py" --since-ms "$since" "$out"/*.jsonl > "$out/summary.md" 2>/dev/null \
  || echo "summary failed" > "$out/summary.md"

echo "collected $copied log files into docs/g1/evidence/$id/"
grep -E '^## |^- (Exit|Adapter|Frames|Error)' "$out/summary.md" || true
