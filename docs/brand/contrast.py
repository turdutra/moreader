#!/usr/bin/env python3
"""WCAG 2.x contrast of every colour pair in docs/brand/tokens.json.

    python docs/brand/contrast.py            # print the table (markdown)
    python docs/brand/contrast.py --check    # also exit 1 if a pair is below its minimum
    python docs/brand/contrast.py --update   # rewrite the generated tables inside BRAND.md

Minimum ratios: 4.5 normal text, 3.0 large text and UI components (borders of inputs, focus ring,
graphics). The reader themes target 7.0 for body text (AAA), because people read for hours.
Standard library only.
"""

import json
import sys
from pathlib import Path

TOKENS = Path(__file__).with_name("tokens.json")
BRAND_MD = Path(__file__).with_name("BRAND.md")

# What each token is for (CSS custom property name without the leading dashes).
ROLES = {
    "bg": "page background",
    "surface": "cards, header, inputs",
    "surface-raised": "menus, popovers, dialogs",
    "text": "body text, headings",
    "muted": "secondary text, hints, placeholders",
    "border": "dividers, card outlines (decorative)",
    "border-strong": "input and control outlines (needed to find the control)",
    "accent": "links, primary buttons, active nav, selected state",
    "accent-hover": "hover and pressed state of accent",
    "accent-text": "text and icons on an accent fill",
    "focus": "keyboard focus ring",
    "ok": "success text and borders",
    "warning": "warning text and borders",
    "danger": "error text, borders, destructive fill",
    "danger-text": "text on a danger fill",
    "info": "information text and borders",
    "star": "rating stars",
    "chart-ebook": "charts: ebooks",
    "chart-audiobook": "charts: audiobooks",
    "chart-other": "charts: everything else",
    "logo": "the raspberry of the logo, for contrast checks of the mark itself",
}


def _lin(c: int) -> float:
    s = c / 255
    return s / 12.92 if s <= 0.03928 else ((s + 0.055) / 1.055) ** 2.4


def luminance(hex_colour: str) -> float:
    h = hex_colour.lstrip("#")
    r, g, b = (int(h[i : i + 2], 16) for i in (0, 2, 4))
    return 0.2126 * _lin(r) + 0.7152 * _lin(g) + 0.0722 * _lin(b)


def ratio(fg: str, bg: str) -> float:
    a, b = luminance(fg), luminance(bg)
    hi, lo = max(a, b), min(a, b)
    return (hi + 0.05) / (lo + 0.05)


def rows(tokens: dict):
    """Yield (group, foreground name, foreground hex, background name, background hex, ratio, minimum)."""
    for theme, colours in tokens["themes"].items():
        for fg, bg, minimum in tokens["pairs"]:
            yield theme, fg, colours[fg], bg, colours[bg], ratio(colours[fg], colours[bg]), minimum
    for name, colours in tokens["reader"].items():
        for fg, bg, minimum in tokens["reader_pairs"]:
            yield (f"reader {name}", fg, colours[fg], bg, colours[bg],
                   ratio(colours[fg], colours[bg]), minimum)


def contrast_markdown(tokens: dict) -> tuple[str, int]:
    out: list[str] = []
    failed = 0
    group = None
    for g, fg, fgx, bg, bgx, r, minimum in rows(tokens):
        if g != group:
            group = g
            out += ["", f"#### {g}", "", "| Foreground | Background | Ratio | Min | |", "| --- | --- | ---: | ---: | --- |"]
        ok = r >= minimum
        failed += not ok
        out.append(f"| `{fg}` {fgx} | `{bg}` {bgx} | {r:.2f} | {minimum:g} | {'pass' if ok else '**FAIL**'} |")
    out += ["", f"{failed} pair(s) below their minimum."]
    return "\n".join(out), failed


def tokens_markdown(tokens: dict) -> str:
    light, dark = tokens["themes"]["light"], tokens["themes"]["dark"]
    out = ["| Token (`--name`) | Light | Dark | Use |", "| --- | --- | --- | --- |"]
    for name in light:
        out.append(f"| `{name}` | `{light[name]}` | `{dark[name]}` | {ROLES[name]} |")
    out += ["", "| Reader theme | Background | Text | Link | Stored as |", "| --- | --- | --- | --- | --- |"]
    stored = {"paper": "light", "sepia": "sepia", "night": "dark"}
    for name, c in tokens["reader"].items():
        out.append(f"| {name} | `{c['background']}` | `{c['text']}` | `{c['link']}` | `{stored[name]}` |")
    return "\n".join(out)


def splice(text: str, marker: str, body: str) -> str:
    start, end = f"<!-- {marker}:start -->", f"<!-- {marker}:end -->"
    a, b = text.index(start) + len(start), text.index(end)
    return text[:a] + "\n" + body + "\n" + text[b:]


def main() -> int:
    tokens = json.loads(TOKENS.read_text())
    table, failed = contrast_markdown(tokens)
    if "--update" in sys.argv:
        text = BRAND_MD.read_text()
        text = splice(text, "tokens", tokens_markdown(tokens))
        text = splice(text, "contrast", table.lstrip("\n"))
        BRAND_MD.write_text(text)
        print(f"{BRAND_MD.name} updated; {failed} pair(s) below their minimum.")
    else:
        print(table)
    return 1 if failed and ("--check" in sys.argv or "--update" in sys.argv) else 0


if __name__ == "__main__":
    sys.exit(main())
