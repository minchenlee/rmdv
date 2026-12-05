#!/usr/bin/env python3
"""Median of each metric per app and document, from mdbench's results.jsonl."""
import json
import statistics
import sys
from collections import defaultdict

METRICS = [
    ("startup_window_ms", "Window on screen (ms)", "lower"),
    ("startup_settled_ms", "Content settled (ms, upper bound)", "lower"),
    ("mem_idle_mb", "Memory after open (MB)", "lower"),
    ("mem_after_scroll_mb", "Memory after scrolling (MB)", "lower"),
    ("scroll_fps", "Scroll: frames shown per second", "higher"),
    ("scroll_frame_ms_p95", "Scroll: frame gap p95 (ms)", "lower"),
    ("scroll_frame_ms_max", "Scroll: worst frame gap (ms)", "lower"),
    ("scroll_hitches", "Scroll: hitches (gap > 2.5 refreshes)", "lower"),
    ("scroll_cpu_pct", "Scroll: CPU (% of one core)", "lower"),
    ("type_latency_ms_p50", "Typing latency p50 (ms)", "lower"),
    ("type_latency_ms_p95", "Typing latency p95 (ms)", "lower"),
    ("backspace_latency_ms_p50", "Backspace latency p50 (ms)", "lower"),
    ("type_cpu_ms_per_key", "CPU per keystroke (ms)", "lower"),
    ("mem_after_typing_mb", "Memory after typing (MB)", "lower"),
]


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else "results.jsonl"
    rows = [json.loads(l) for l in open(path, encoding="utf-8") if l.strip()]
    if not rows:
        print("no results yet")
        return
    by = defaultdict(lambda: defaultdict(list))
    labels, files, hz = [], [], set()
    for r in rows:
        if r["label"] not in labels:
            labels.append(r["label"])
        if r["file"] not in files:
            files.append(r["file"])
        hz.add(r.get("refresh_hz"))
        for k, *_ in METRICS:
            v = r.get(k)
            if isinstance(v, (int, float)):
                by[(r["label"], r["file"])][k].append(v)
        for w in ("scroll_warning",):
            if r.get(w):
                print(f"warning: {r['label']} {r['file']}: {r[w]}", file=sys.stderr)

    order = {"doc-10k.md": 0, "doc-100k.md": 1, "doc-1m.md": 2}
    files.sort(key=lambda f: order.get(f, 9))
    print(f"Display refresh: {', '.join(str(h) for h in sorted(x for x in hz if x))} Hz. Medians; n = runs.\n")
    for f in files:
        present = [k for k in METRICS if any(by[(l, f)][k[0]] for l in labels)]
        if not present:
            continue
        print(f"### {f}\n")
        print("| Metric | " + " | ".join(labels) + " |")
        print("| --- | " + " | ".join("---:" for _ in labels) + " |")
        for k, name, better in present:
            cells = []
            meds = {}
            for l in labels:
                xs = by[(l, f)][k]
                if xs:
                    meds[l] = statistics.median(xs)
                    cells.append(f"{meds[l]:.1f} (n={len(xs)})")
                else:
                    cells.append("–")
            if len(meds) == len(labels) and len(set(meds.values())) > 1:
                pick = (min if better == "lower" else max)(meds, key=meds.get)
                cells[labels.index(pick)] = f"**{cells[labels.index(pick)]}**"
            print(f"| {name} | " + " | ".join(cells) + " |")
        print()


if __name__ == "__main__":
    main()
