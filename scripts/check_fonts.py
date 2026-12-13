#!/usr/bin/env python3
"""Find fonts written into the UI by hand instead of through `kit`.

log_nsh's text is set through `kit::MONO` / `kit::SANS` (families, built in by
`fonts.rs`) and `kit::font` / `kit::font::weight` (sizes and weights). This
lists what goes around them:

  family   `.font_family(...)` given anything but MONO or SANS
  name     a string literal naming a font (Menlo, Consolas, monospace, ...)
  size     `.text_size(...)` / `.line_height(...)` with a number in it
  weight   `FontWeight(<number>)` or `FontWeight::<CONST>`

`kit.rs` and `fonts.rs` are where the tokens live, so they are skipped, and so
is a `#[cfg(test)]` module at the end of a file.

Usage:  scripts/check_fonts.py [PATH ...]      (default: crates/log_nsh/src)
        scripts/check_fonts.py --only family,name
Exits 1 when it finds something, 0 when the UI is clean.
"""

import argparse
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEFAULT = [ROOT / "crates/log_nsh/src"]
SKIP = {"kit.rs", "fonts.rs"}

FONT_NAMES = (
    r"IBM Plex|Menlo|Monaco|Consolas|Courier|SF Mono|SF Pro|San Francisco|"
    r"\.AppleSystemUI|Helvetica|Arial|Segoe|Cascadia|JetBrains|Fira (?:Code|Mono|Sans)|"
    r"DejaVu|Liberation|Ubuntu Mono|Noto Sans|Roboto|Inter\b|Lilex|Zed Mono|"
    r"PingFang|system-ui|ui-monospace|ui-sans-serif|sans-serif|monospace"
)

CHECKS = ("family", "name", "size", "weight")

STRING = re.compile(r'"(?:[^"\\\n]|\\.)*"')
NAME = re.compile(FONT_NAMES)
CALL = re.compile(r"\.(font_family|text_size|line_height)\(")
WEIGHT = re.compile(r"FontWeight\(\s*\d+\s*\)|FontWeight::[A-Z_]+")
NUMBER = re.compile(r"(?<![\w.:])\d+(?:\.\d+)?(?![\w])")


def arg_of(line: str, open_at: int) -> str:
    """The text inside the parentheses that open at `open_at` (to the line's end if unclosed)."""
    depth = 0
    for i in range(open_at, len(line)):
        if line[i] == "(":
            depth += 1
        elif line[i] == ")":
            depth -= 1
            if depth == 0:
                return line[open_at + 1 : i]
    return line[open_at + 1 :]


def hits(line: str):
    """(kind, text) for each hard-coded font use on one line of code."""
    for m in STRING.finditer(line):
        if NAME.search(m.group(0)):
            yield "name", m.group(0)
    for m in CALL.finditer(line):
        arg = arg_of(line, m.end() - 1)
        if m.group(1) == "font_family":
            # MONO / SANS, or an expression choosing between them, is fine.
            if STRING.search(arg) or not re.search(r"\b(?:MONO|SANS)\b", arg):
                yield "family", m.group(0) + arg + ")"
        elif NUMBER.search(re.sub(r"[\w:]*::\w+", "", arg)):
            yield "size", m.group(0) + arg + ")"
    for m in WEIGHT.finditer(line):
        yield "weight", m.group(0)


def strip_tests(text: str) -> str:
    """Cuts a trailing `#[cfg(test)] mod ... {` and what follows it."""
    m = re.search(r"^#\[cfg\(test\)\]\s*\n\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{", text, re.M)
    return text[: m.start()] if m else text


def is_comment(line: str) -> bool:
    s = line.lstrip()
    return s.startswith("//") or s.startswith("*") or s.startswith("/*")


def scan(path: pathlib.Path, only: set[str]):
    text = strip_tests(path.read_text(encoding="utf-8", errors="replace"))
    for no, line in enumerate(text.splitlines(), 1):
        if is_comment(line):
            continue
        # Drop a trailing `// ...`, found with the strings blanked out (same length).
        blanked = STRING.sub(lambda m: '"' + " " * (len(m.group(0)) - 2) + '"', line)
        cut = blanked.find("//")
        for kind, hit in hits(line if cut < 0 else line[:cut]):
            if kind in only:
                yield no, kind, hit[:100]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("paths", nargs="*", type=pathlib.Path)
    ap.add_argument("--only", default=",".join(CHECKS), help="comma list of: " + ", ".join(CHECKS))
    args = ap.parse_args()
    only = {k.strip() for k in args.only.split(",") if k.strip()}
    if unknown := only - set(CHECKS):
        ap.error(f"unknown check: {', '.join(sorted(unknown))}")

    files = []
    for p in args.paths or DEFAULT:
        p = p.resolve()
        files += sorted(p.rglob("*.rs")) if p.is_dir() else [p]

    counts = {k: 0 for k in CHECKS}
    for f in files:
        if f.name in SKIP:
            continue
        for no, kind, hit in scan(f, only):
            counts[kind] += 1
            try:
                shown = f.relative_to(ROOT)
            except ValueError:
                shown = f
            print(f"{shown}:{no}: [{kind}] {hit}")

    total = sum(counts.values())
    summary = ", ".join(f"{k} {counts[k]}" for k in CHECKS if k in only)
    print(f"\n{total} hard-coded font use(s): {summary}" if total else "No hard-coded fonts found.")
    return 1 if total else 0


if __name__ == "__main__":
    sys.exit(main())
