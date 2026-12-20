#!/usr/bin/env python3
"""Regenerate docs/brand/index.html (the brand page) from tokens.json.

    python docs/brand/make_page.py

The page is for people, not part of the app: open it in a browser. It uses the logo and the fonts
from this repository by relative path, so it works from a checkout without a server.
"""

import html
import json
from pathlib import Path

HERE = Path(__file__).parent
t = json.loads((HERE / "tokens.json").read_text())

import importlib.util

spec = importlib.util.spec_from_file_location("contrast", HERE / "contrast.py")
contrast = importlib.util.module_from_spec(spec)
spec.loader.exec_module(contrast)


def swatch(name: str, hex_: str, on: str | None = None) -> str:
    fg = "#FFFFFF" if contrast.ratio("#FFFFFF", hex_) >= contrast.ratio("#211817", hex_) else "#211817"
    return (
        f'<div class="sw" style="background:{hex_};color:{fg}">'
        f"<b>{html.escape(name)}</b><span>{hex_}</span></div>"
    )


def theme_block(name: str) -> str:
    c = t["themes"][name]
    cells = "".join(swatch(k, v) for k, v in c.items() if not k.startswith("chart") and k != "logo")
    return f'<section class="theme" data-theme-demo="{name}"><h3>{name}</h3><div class="grid">{cells}</div></section>'


def reader_block() -> str:
    out = []
    for name, c in t["reader"].items():
        r = contrast.ratio(c["text"], c["background"])
        out.append(
            f'<div class="reader" style="background:{c["background"]};color:{c["text"]}">'
            f"<b>{name}</b><p>It was a bright cold day in April, and the clocks were striking thirteen. "
            f'<a style="color:{c["link"]}" href="#">A link</a>.</p><small>text on background {r:.1f}:1</small></div>'
        )
    return "".join(out)


palette = "".join(swatch(k, v) for k, v in t["palette"].items())
page = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>moreader brand</title>
<style>
@font-face {{ font-family: 'Young Serif'; font-weight: 400; font-display: swap;
  src: url('../../web/static/fonts/young-serif-latin-400-normal.woff2') format('woff2'); }}
@font-face {{ font-family: 'Atkinson Hyperlegible Next'; font-weight: 400; font-display: swap;
  src: url('../../web/static/fonts/atkinson-hyperlegible-next-latin-400-normal.woff2') format('woff2'); }}
@font-face {{ font-family: 'Atkinson Hyperlegible Next'; font-weight: 700; font-display: swap;
  src: url('../../web/static/fonts/atkinson-hyperlegible-next-latin-700-normal.woff2') format('woff2'); }}
:root {{ color-scheme: light dark; --bg:{t['themes']['light']['bg']}; --text:{t['themes']['light']['text']};
  --muted:{t['themes']['light']['muted']}; --accent:{t['themes']['light']['accent']}; }}
@media (prefers-color-scheme: dark) {{ :root {{ --bg:{t['themes']['dark']['bg']}; --text:{t['themes']['dark']['text']};
  --muted:{t['themes']['dark']['muted']}; --accent:{t['themes']['dark']['accent']}; }} }}
body {{ margin:0; background:var(--bg); color:var(--text); font:16px/1.55 'Atkinson Hyperlegible Next', system-ui, sans-serif; }}
main {{ max-width:60rem; margin:0 auto; padding:2rem 1rem 4rem; }}
h1,h2 {{ font-family:'Young Serif', Georgia, serif; font-weight:400; line-height:1.2; }}
h1 {{ font-size:2.25rem; margin:.5rem 0; }} h2 {{ font-size:1.5rem; margin:2.5rem 0 .75rem; }} h3 {{ margin:1.25rem 0 .5rem; }}
header {{ display:flex; align-items:center; gap:1.25rem; flex-wrap:wrap; }}
header img {{ height:96px; width:auto; }}
.lead {{ color:var(--muted); margin:0; }}
.grid {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(9.5rem,1fr)); gap:.5rem; }}
.sw {{ border-radius:12px; padding:.6rem .7rem; min-height:4.2rem; display:grid; align-content:space-between; font-size:.8125rem; border:1px solid rgb(0 0 0 / .12); }}
.sw span {{ font-family:ui-monospace, monospace; opacity:.9; }}
.reader {{ border-radius:12px; padding:1rem; flex:1 1 15rem; }} .readers {{ display:flex; gap:.75rem; flex-wrap:wrap; }}
.reader p {{ font-family:Georgia, serif; font-size:1.05rem; margin:.5rem 0; }}
.logos {{ display:flex; gap:1rem; flex-wrap:wrap; }}
.logos div {{ border-radius:12px; padding:1.25rem; display:grid; place-items:center; flex:1 1 12rem; gap:.5rem; font-size:.8125rem; }}
.logos img {{ height:96px; }}
table {{ border-collapse:collapse; }} td,th {{ text-align:left; padding:.25rem 1rem .25rem 0; }}
.specimen-serif {{ font-family:'Young Serif', Georgia, serif; font-size:2.25rem; line-height:1.2; }}
</style>
</head>
<body>
<main>
<header>
  <img src="logo-transparent.png" alt="moreader logo">
  <div><h1>moreader</h1><p class="lead">Warm, bookish, friendly. Raspberry cover, ivory pages.</p></div>
</header>

<h2>Logo</h2>
<div class="logos">
  <div style="background:{t['themes']['light']['bg']};color:{t['themes']['light']['text']}"><img src="logo-transparent.png" alt=""><span>on ivory</span></div>
  <div style="background:{t['themes']['light']['surface']};color:{t['themes']['light']['text']}"><img src="logo-transparent.png" alt=""><span>on a light surface</span></div>
  <div style="background:{t['themes']['dark']['bg']};color:{t['themes']['dark']['text']}"><img src="logo-transparent.png" alt=""><span>on dark</span></div>
  <div style="background:{t['themes']['dark']['surface-raised']};color:{t['themes']['dark']['text']}"><img src="logo-square.png" alt="" style="border-radius:22%"><span>raised dark: use the plate</span></div>
</div>
<p class="lead">Clear space: a quarter of the logo's height on every side. Smallest size in the interface: 24 px.
Full rules in <a href="BRAND.md">BRAND.md</a>.</p>

<h2>Palette</h2>
<div class="grid">{palette}</div>

<h2>Themes</h2>
{theme_block('light')}
{theme_block('dark')}

<h2>Reader themes</h2>
<div class="readers">{reader_block()}</div>

<h2>Type</h2>
<p class="specimen-serif">Young Serif for headings and the wordmark</p>
<p><b>Atkinson Hyperlegible Next</b> for the interface and body text: Il1 O0 rn m. The quick brown fox jumps over the lazy dog.</p>
<p class="lead">Both SIL Open Font License 1.1, self-hosted from web/static/fonts.</p>
</main>
</body>
</html>
"""
(HERE / "index.html").write_text(page)
print("wrote", HERE / "index.html")
