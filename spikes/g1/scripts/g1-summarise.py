#!/usr/bin/env python3
"""Summarise G1 evidence logs (JSON lines) as Markdown.

Usage: g1-summarise.py [--since-ms N] [--until-ms N] FILE.jsonl...

Reads the logs written by g1-layer-probe, the cosmic-bg candidates and the
run scripts. Treats every line as untrusted data: malformed lines are counted
and skipped, and only known fields are printed.
"""
import json
import statistics
import sys
from collections import defaultdict

INTERESTING = {
    "start", "globals", "output_added", "output_removed", "output_updated",
    "surface_created", "surface_released", "layer_closed", "configure",
    "preferred_scale", "integer_scale", "preferred_transform",
    "swapchain_configured", "swapchain_outdated", "gpu_adapter_selected",
    "gpu_init_failed", "gpu_target_failed", "gpu_lost", "wayland_error",
    "signal", "duration_elapsed", "exit", "inject_read", "managed_changed",
    "show_on_lock", "fallback_native", "gpu_retry", "fatal", "layer_created",
    "candidate_mode", "frame_skipped", "step", "panic",
}
ERRORISH = ("error", "failed", "lost", "panic", "fatal", "outdated", "skipped")


def load(paths, since, until):
    records, bad = [], 0
    for p in paths:
        try:
            fh = open(p, encoding="utf-8", errors="replace")
        except OSError:
            continue
        with fh:
            for line in fh:
                line = line.strip()
                if not line:
                    continue
                try:
                    r = json.loads(line)
                except ValueError:
                    bad += 1
                    continue
                if not isinstance(r, dict):
                    bad += 1
                    continue
                ts = r.get("ts_ms")
                if not isinstance(ts, int):
                    bad += 1
                    continue
                if since is not None and ts < since:
                    continue
                if until is not None and ts > until:
                    continue
                r["_file"] = p.rsplit("/", 1)[-1]
                records.append(r)
    records.sort(key=lambda r: r["ts_ms"])
    return records, bad


def short(data, limit=220):
    s = json.dumps(data, sort_keys=True, separators=(",", ":"))
    return s if len(s) <= limit else s[: limit - 3] + "..."


def fps_stats(recs):
    by_out = defaultdict(list)
    for r in recs:
        d = r.get("data") or {}
        if r.get("event") == "fps" and isinstance(d.get("frames_last_second"), int):
            by_out[str(d.get("output"))].append(d["frames_last_second"])
    out = {}
    for name, xs in by_out.items():
        core = xs[1:-1] if len(xs) > 2 else xs
        out[name] = {
            "samples": len(xs),
            "min": min(core),
            "median": statistics.median(core),
            "max": max(core),
            "total_frames": sum(xs),
        }
    return out


def main(argv):
    since = until = None
    paths = []
    it = iter(argv)
    for a in it:
        if a == "--since-ms":
            since = int(next(it))
        elif a == "--until-ms":
            until = int(next(it))
        else:
            paths.append(a)
    recs, bad = load(paths, since, until)
    print("# G1 evidence summary\n")
    print(f"- Records: {len(recs)} from {len(paths)} files. Malformed lines skipped: {bad}.")
    if recs:
        print(f"- Time span (unix ms): {recs[0]['ts_ms']} to {recs[-1]['ts_ms']}.")
    print()

    by_proc = defaultdict(list)
    for r in recs:
        by_proc[(r.get("component"), r.get("pid"), r["_file"])].append(r)

    for (comp, pid, fname), rs in sorted(by_proc.items(), key=lambda kv: kv[1][0]["ts_ms"]):
        print(f"## {comp} (pid {pid})\n")
        print(f"- Log: `{fname}`")
        start = next((r for r in rs if r.get("event") == "start"), None)
        if start:
            d = start.get("data") or {}
            print(f"- Started: {start['ts_ms']} ms, args {short(d.get('args'))}, kernel `{d.get('kernel')}`, build `{d.get('build_commit')}`")
        ex = next((r for r in rs if r.get("event") == "exit"), None)
        if ex:
            print(f"- Exit: {short(ex.get('data'))}")
        elif comp != "g1-agent-phase1":
            print("- Exit: no exit record (still running, killed, crashed or log cut)")
        sel = next((r for r in rs if r.get("event") == "gpu_adapter_selected"), None)
        if sel:
            d = sel.get("data") or {}
            a = d.get("adapter") or {}
            print(f"- Adapter: `{a.get('name')}` ({a.get('device_type')}, {a.get('driver_info')}), preference {d.get('preference')}, present modes {d.get('present_modes')}, formats {d.get('surface_formats')}")
        for name, st in fps_stats(rs).items():
            print(f"- Frames per second on {name}: median {st['median']}, min {st['min']}, max {st['max']} over {st['samples']} samples; {st['total_frames']} frames in total")
        errs = [r for r in rs if any(k in str(r.get("event")) for k in ERRORISH)]
        print(f"- Error-like events: {len(errs)}")
        print()
        print("| ms since start | event | data |")
        print("|---|---|---|")
        t0 = rs[0]["ts_ms"]
        for r in rs:
            ev = r.get("event")
            if ev in INTERESTING or any(k in str(ev) for k in ERRORISH):
                print(f"| {r['ts_ms'] - t0} | {ev} | `{short(r.get('data'))}` |")
        print()


if __name__ == "__main__":
    main(sys.argv[1:])
