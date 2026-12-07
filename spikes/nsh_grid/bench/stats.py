#!/usr/bin/env python3
"""Percentiles of the `--trace` output of bench/frames.steps.js.

usage: nsh test bench_a.test.tsx --release --trace 2>&1 | grep -aE '^(perf|MARK|WALL|✓|✗|error)' > run.txt; python3 bench/stats.py < run.txt

turn      = one commit of the engine thread (JS + core: layout, diffing), what
            `perf turn:` prints; the per-frame cost of the engine side.
sum turns = all the turns one press caused (a leap or a page re-binds many
            cells, in several commits).
"""
import json, re, sys

phase = None
turn, commit, listjs, evjs, wall, steps = {}, {}, {}, {}, {}, {}
cur = None
for line in sys.stdin:
    line = line.rstrip("\n")
    m = re.match(r"MARK (\S+)", line)
    if m:
        phase = m.group(1)
        continue
    m = re.match(r"WALL (\S+) (\[.*\])", line)
    if m:
        wall[m.group(1)] = json.loads(m.group(2))
        continue
    if phase is None:
        continue
    if line.startswith("perf event Press"):
        cur = steps.setdefault(phase, [])
        cur.append(0.0)
    m = re.match(r"perf turn: (\d+)µs", line)
    if m:
        turn.setdefault(phase, []).append(int(m.group(1)) / 1000)
        if cur is not None and cur:
            cur[-1] += int(m.group(1)) / 1000
    m = re.match(r"perf commit: .*?, (\d+)µs \(list js (\d+)µs\)", line)
    if m:
        commit.setdefault(phase, []).append(int(m.group(1)) / 1000)
        listjs.setdefault(phase, []).append(int(m.group(2)) / 1000)
    m = re.match(r"perf event js: (\d+)µs", line)
    if m:
        evjs.setdefault(phase, []).append(int(m.group(1)) / 1000)


def pct(xs, p):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(round(p / 100 * (len(xs) - 1))))]


def row(name, xs):
    if not xs:
        return f"  {name:<14} (none)"
    return f"  {name:<14} n={len(xs):<4} p50={pct(xs,50):8.3f} p95={pct(xs,95):8.3f} p99={pct(xs,99):8.3f} max={max(xs):8.3f} ms"


for ph in ["pagedown", "jump", "pagedown_terms", "jump_terms", "noop"]:
    print(ph)
    print(row("turn", turn.get(ph, [])))
    print(row("commit", commit.get(ph, [])))
    print(row("list js", listjs.get(ph, [])))
    print(row("event js", evjs.get(ph, [])))
    print(row("sum turns/step", steps.get(ph, [])))
    print(row("wall(step)", wall.get(ph, [])))
