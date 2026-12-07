#!/usr/bin/env python3
"""Per-second `nsh::fps` lines -> a table. usage: python3 bench/fps.py < run.txt

Fields (nsh-platform-macos/src/fps.rs docs; ms as mean/p50/p95/max):
  frame = main-thread time per shown frame; gap = gap between shown frames;
  js    = the app's own code per commit (for a Rust app: the row-building closures);
  core  = the core's work per commit (apply, render, text, layout, diff).
Idle seconds (0 commits) are skipped.
"""
import re, sys

print(f"{'fps':>8} {'frame m/p50/p95/max':>24} {'js m/p50/p95/max':>22} {'core m/p50/p95/max':>24} commits")
for line in sys.stdin:
    if "nsh::fps" not in line:
        continue
    m = re.search(r"fps (\d+)/(\d+) frame ([\d./]+) gap ([\d./]+) over (\d+)%.*?commits (\d+) js ([\d./]+) core ([\d./]+)", line)
    if not m or m.group(6) == "0":
        continue
    fps, hz, frame, gap, over, commits, js, core = m.groups()
    print(f"{fps+'/'+hz:>8} {frame:>24} {js:>22} {core:>24} {commits:>5}  gap {gap}")
