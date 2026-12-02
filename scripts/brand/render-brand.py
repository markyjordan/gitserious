#!/usr/bin/env python3
"""Render the README brand assets from the TUI Home wordmark.

Usage: render-brand.py [--check]

Writes assets/brand/wordmark.svg and assets/brand/logo.svg from WORDMARK in
crates/gitserious-tui/src/home/mod.rs. With --check, writes nothing and exits
nonzero if a committed asset differs from what it would write.
"""
import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "crates/gitserious-tui/src/home/mod.rs"
BRAND = ROOT / "assets/brand"

BACKGROUND = "#161b22"
FOREGROUND = "#F0F6FC"
# Pixels per unit, so every cell edge lands on a whole device pixel.
SCALE = 8
PADDING = 4

# A terminal cell is about twice as tall as wide, so each cell becomes a top
# and a bottom square pixel.
GLYPHS = {
    "█": (True, True),
    "▀": (True, False),
    "▄": (False, True),
    " ": (False, False),
}
WORDMARK = re.compile(r"const WORDMARK: \[&str; (\d+)\] = \[(.*?)\];", re.DOTALL)
LITERAL = re.compile(r'\s*"([^"\\]*)"\s*,?')


def fail(message):
    raise SystemExit(f"render-brand: {message}")


def wordmark_rows(source):
    match = WORDMARK.search(source)
    if match is None:
        fail(f"no WORDMARK constant in {SOURCE.relative_to(ROOT)}")
    declared, body = int(match.group(1)), match.group(2)
    rows = []
    position = 0
    while position < len(body.rstrip()):
        literal = LITERAL.match(body, position)
        if literal is None:
            fail(f"WORDMARK holds more than plain string literals: {body[position:]!r}")
        rows.append(literal.group(1))
        position = literal.end()
    if not rows or len(rows) != declared:
        fail(f"WORDMARK declares {declared} rows but holds {len(rows)}")
    if len({len(row) for row in rows}) != 1:
        fail(f"WORDMARK rows are ragged: widths {[len(row) for row in rows]}")
    return rows


def pixel_grid(rows):
    grid = []
    for y, row in enumerate(rows):
        halves = []
        for x, cell in enumerate(row):
            if cell not in GLYPHS:
                fail(f"WORDMARK row {y + 1} column {x + 1} is {cell!r}, not a block")
            halves.append(GLYPHS[cell])
        grid.append([top for top, _ in halves])
        grid.append([bottom for _, bottom in halves])
    return grid


def first_letter(grid):
    for x in range(len(grid[0])):
        if not any(row[x] for row in grid):
            return [row[:x] for row in grid]
    fail("WORDMARK has no blank column after its first letter")


def number(value):
    return f"{value:g}"


def runs(row):
    start = None
    for x, filled in enumerate(row + [False]):
        if filled and start is None:
            start = x
        elif not filled and start is not None:
            yield start, x - start
            start = None


def svg(grid, width, height, left, top):
    path = "".join(
        f"M{number(left + x)} {number(top + y)}h{run}v1h-{run}z"
        for y, row in enumerate(grid)
        for x, run in runs(row)
    )
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" '
        f'width="{width * SCALE}" height="{height * SCALE}" role="img">\n'
        "<title>gitserious</title>\n"
        f'<rect width="{width}" height="{height}" fill="{BACKGROUND}"/>\n'
        f'<path fill="{FOREGROUND}" shape-rendering="crispEdges" d="{path}"/>\n'
        "</svg>\n"
    )


def wordmark_svg(grid):
    width = len(grid[0]) + 2 * PADDING
    height = len(grid) + 2 * PADDING
    return svg(grid, width, height, PADDING, PADDING)


def logo_svg(grid):
    # The tile matches the wordmark's height, so the letter keeps the same
    # size and vertical padding it has there.
    letter = first_letter(grid)
    side = len(letter) + 2 * PADDING
    left = (side - len(letter[0])) / 2
    return svg(letter, side, side, left, PADDING)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--check",
        action="store_true",
        help="fail if a committed asset differs from what would be written",
    )
    arguments = parser.parse_args()

    grid = pixel_grid(wordmark_rows(SOURCE.read_text(encoding="utf-8")))
    assets = {
        BRAND / "wordmark.svg": wordmark_svg(grid),
        BRAND / "logo.svg": logo_svg(grid),
    }

    if arguments.check:
        stale = [
            path
            for path, content in assets.items()
            if not path.is_file() or path.read_text(encoding="utf-8") != content
        ]
        for path in stale:
            print(
                f"render-brand: {path.relative_to(ROOT)} is stale; "
                "run scripts/brand/render-brand.py",
                file=sys.stderr,
            )
        return 1 if stale else 0

    BRAND.mkdir(parents=True, exist_ok=True)
    for path, content in assets.items():
        path.write_text(content, encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
