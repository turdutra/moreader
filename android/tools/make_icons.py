"""Builds the launcher icon layers from docs/brand/logo-transparent.png.

Run from anywhere: python -I android/tools/make_icons.py
Writes mipmap-*/ic_launcher_foreground.png, ic_launcher_monochrome.png and drawable-nodpi/logo.png
into app/src/main/res.
The background is the Ivory colour resource (ic_launcher_background).

Adaptive icons are a 108 dp canvas of which only the middle 66 dp is guaranteed visible, and launchers
often mask it to a 66 dp circle. The logo is cropped to its content and its longer side fitted into
56 dp, so its corners keep a small margin inside the circle.
"""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
LOGO = ROOT / "docs/brand/logo-transparent.png"
RES = ROOT / "android/app/src/main/res"
DENSITIES = {"mdpi": 1.0, "hdpi": 1.5, "xhdpi": 2.0, "xxhdpi": 3.0, "xxxhdpi": 4.0}
CANVAS_DP, LOGO_DP = 108, 56


def content_box(img: Image.Image) -> tuple[int, int, int, int]:
    # The source has a few stray specks at the edges; only solid pixels count as content.
    alpha = img.getchannel("A").point(lambda a: 255 if a > 160 else 0)
    return alpha.getbbox()


def monochrome(img: Image.Image) -> Image.Image:
    # Themed icons use only the alpha channel. Keep the raspberry shapes opaque and let the ivory
    # and pink page lines through, so the book reads as line art in the system's accent colour.
    r, g, a = img.getchannel("R"), img.getchannel("G"), img.getchannel("A")
    out = Image.new("RGBA", img.size, (0, 0, 0, 0))
    px_r, px_g, px_a, px_o = r.load(), g.load(), a.load(), out.load()
    for y in range(img.height):
        for x in range(img.width):
            redness = min(1.0, max(0.0, (px_r[x, y] - px_g[x, y]) / 190.0))
            px_o[x, y] = (0, 0, 0, int(px_a[x, y] * redness))
    return out


def main() -> None:
    logo = Image.open(LOGO).convert("RGBA")
    box = content_box(logo)
    mono = monochrome(logo)
    for name, factor in DENSITIES.items():
        px, safe = round(CANVAS_DP * factor), round(LOGO_DP * factor)
        out = RES / f"mipmap-{name}"
        out.mkdir(parents=True, exist_ok=True)
        # crop each layer with the colour logo's box so both stay aligned
        for layer, filename in ((logo, "ic_launcher_foreground.png"), (mono, "ic_launcher_monochrome.png")):
            cropped = layer.crop(box)
            scale = safe / max(cropped.size)
            cropped = cropped.resize(
                (round(cropped.width * scale), round(cropped.height * scale)), Image.LANCZOS
            )
            canvas = Image.new("RGBA", (px, px), (0, 0, 0, 0))
            canvas.paste(cropped, ((px - cropped.width) // 2, (px - cropped.height) // 2), cropped)
            canvas.save(out / filename, optimize=True)
    # The logo shown on the loading and welcome screens (not part of the launcher icon).
    cropped = logo.crop(box)
    scale = 480 / max(cropped.size)
    cropped = cropped.resize((round(cropped.width * scale), round(cropped.height * scale)), Image.LANCZOS)
    (RES / "drawable-nodpi").mkdir(parents=True, exist_ok=True)
    cropped.save(RES / "drawable-nodpi/logo.png", optimize=True)
    print("icons written to", RES)


if __name__ == "__main__":
    main()
