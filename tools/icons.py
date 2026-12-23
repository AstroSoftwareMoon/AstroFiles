"""Draws the file icons and the logo as SVG, and renders them to PNG.

    pip install fonttools pillow
    python tools/icons.py path/to/Phosphor-Fill.ttf

Needs `rsvg-convert`. The glyphs on the icons come from Phosphor Icons (MIT).
"""

import io
import pathlib
import subprocess
import sys

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont
from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent.parent / "assets"
FONT = TTFont(sys.argv[1])
GLYPHS, CMAP = FONT.getGlyphSet(), FONT.getBestCmap()
EM, ASCENT = FONT["head"].unitsPerEm, FONT["hhea"].ascent

# The order is that of `Icon` in src/ui/icons.rs. Each has a glyph and two colors.
FOLDERS = [
    ("folder", None), ("desktop", 0xE560), ("downloads", 0xE20C), ("documents", 0xE23A),
    ("pictures", 0xE2CA), ("music", 0xE340), ("videos", 0xE792), ("home", 0xE2C6),
]
FILES = [
    ("image", 0xE2CA, "#34d399", "#059669"), ("video", 0xE792, "#fb7185", "#e11d48"),
    ("audio", 0xE340, "#f472b6", "#c026d3"), ("document", 0xE23A, "#60a5fa", "#2563eb"),
    ("sheet", 0xE476, "#4ade80", "#15803d"), ("slides", 0xE654, "#fdba74", "#ea580c"),
    ("pdf", 0xE702, "#f87171", "#dc2626"), ("code", 0xE1BC, "#a78bfa", "#6d28d9"),
    ("text", 0xE0A8, "#94a3b8", "#475569"), ("archive", 0xE390, "#fcd34d", "#d97706"),
    ("app", 0xE5DA, "#22d3ee", "#0891b2"), ("font", 0xE6EE, "#c4b5fd", "#7c3aed"),
    ("disk", 0xE564, "#5eead4", "#0f766e"), ("other", None, "#a1a1aa", "#52525b"),
]


def glyph(code, cx, cy, size, fill):
    pen = SVGPathPen(GLYPHS)
    GLYPHS[CMAP[code]].draw(pen)
    s = size / EM
    # Phosphor's glyphs fill the square from the descent to the ascent.
    return (f'<g transform="translate({cx - size / 2} {cy - size / 2 + ASCENT * s}) scale({s} {-s})">'
            f'<path d="{pen.getCommands()}" fill="{fill}"/></g>')


def folder(code):
    mark = glyph(code, 128, 154, 74, "#a86a00") if code else ""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><defs>
<linearGradient id="b" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#f2b93b"/><stop offset="1" stop-color="#dc9a1c"/></linearGradient>
<linearGradient id="f" x1="0" y1="0" x2=".5" y2="1"><stop stop-color="#ffe08a"/><stop offset="1" stop-color="#fcc33c"/></linearGradient>
</defs><path d="M22 66a22 22 0 0 1 22-22h48c7 0 13 3 17 8l12 14h91a22 22 0 0 1 22 22v104H22z" fill="url(#b)"/>
<rect x="38" y="78" width="180" height="70" rx="10" fill="#ffffff" opacity=".9"/>
<rect x="18" y="92" width="220" height="124" rx="22" fill="url(#f)"/>
<path d="M40 93.500h176a20 20 0 0 1 20 18" fill="none" stroke="#fff" stroke-opacity=".55" stroke-width="3" stroke-linecap="round"/>
<g opacity=".95">{mark}</g></svg>"""


def file(code, light, dark):
    mark = glyph(code, 128, 156, 96, dark) if code else ""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><defs>
<linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#ffffff"/><stop offset="1" stop-color="#eef0f3"/></linearGradient>
</defs><path d="M46 38a18 18 0 0 1 18-18h88l58 58v140a18 18 0 0 1-18 18H64a18 18 0 0 1-18-18z" fill="url(#g)" stroke="#b9bec7" stroke-width="5"/>
<path d="M152 22l56 56h-44a12 12 0 0 1-12-12z" fill="#d4d8df" stroke="#b9bec7" stroke-width="4" stroke-linejoin="round"/>
{mark}</svg>"""


DRIVE = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><defs>
<linearGradient id="a" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#cbd5e1"/><stop offset="1" stop-color="#94a3b8"/></linearGradient>
<linearGradient id="b" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#64748b"/><stop offset="1" stop-color="#334155"/></linearGradient>
</defs><path d="M58 62a20 20 0 0 1 19-14h102a20 20 0 0 1 19 14l36 88H22z" fill="url(#a)"/>
<rect x="18" y="138" width="220" height="70" rx="20" fill="url(#b)"/>
<circle cx="200" cy="173" r="10" fill="#4ade80"/><rect x="46" y="167" width="88" height="12" rx="6" fill="#fff" opacity=".35"/></svg>"""

LOGO = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><defs>
<linearGradient id="back" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#1f7fd6"/><stop offset="1" stop-color="#0a56a6"/></linearGradient>
<linearGradient id="front" x1="0" y1="0" x2=".4" y2="1"><stop stop-color="#7fd4ff"/><stop offset="1" stop-color="#2b95ee"/></linearGradient>
</defs><path d="M36 134a44 44 0 0 1 44-44h98c14 0 27 6 36 16l26 30h192a44 44 0 0 1 44 44v210H36z" fill="url(#back)"/>
<rect x="24" y="186" width="464" height="246" rx="44" fill="url(#front)"/>
<path d="M256 226l22 61 61 22-61 22-22 61-22-61-61-22 61-22z" fill="#fff"/></svg>"""


def render(svg, size):
    png = subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size)],
                         input=svg.encode(), capture_output=True, check=True).stdout
    return Image.open(io.BytesIO(png)).convert("RGBA")


icons = [folder(code) for _, code in FOLDERS] + [file(*f[1:]) for f in FILES] + [DRIVE]
for cell in (64, 256):
    columns, inner = 8, cell - cell // 16
    atlas = Image.new("RGBA", (columns * cell, -(-len(icons) // columns) * cell))
    for i, svg in enumerate(icons):
        # An empty border keeps neighbors from bleeding in when scaled.
        at = (i % columns * cell + cell // 32, i // columns * cell + cell // 32)
        atlas.paste(render(svg, inner), at)
    atlas.save(ROOT / f"icons-{cell}.png", optimize=True)

(ROOT / "logo.svg").write_text(LOGO + "\n")
render(LOGO, 256).save(ROOT / "logo.png", optimize=True)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
frames = [render(LOGO, s) for s in sizes]
frames[-1].save(ROOT / "logo.ico", sizes=[(s, s) for s in sizes], append_images=frames[:-1])
