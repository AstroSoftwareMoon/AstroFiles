"""Makes the icon fonts, with only the glyphs that the program uses.

    pip install fonttools
    python tools/glyphs.py path/to/egui-phosphor

The argument is the source of the crate egui-phosphor, which has the fonts and
a list of the icons' names.

The glyphs move to U+F0000 and up. In their usual place they clash with glyphs
that Inter and Segoe UI have there. See https://phosphoricons.com for the icons.
"""

import pathlib
import re
import sys

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
FILLED = ["WARNING_CIRCLE", "CHECK_CIRCLE"]
OUT = ROOT / "src/ui/glyphs.rs"

CRATE = pathlib.Path(sys.argv[1])
CODES = {name: int(code, 16) for name, code in re.findall(
    r'pub const (\w+): &str = "\\u\{(\w+)\}"', (CRATE / "src/variants/codepoints.rs").read_text())}

sources = "".join(f.read_text(encoding="utf-8") for f in (ROOT / "src/ui").glob("*.rs") if f != OUT)
used = sorted(set(re.findall(r"\bi::([A-Z][A-Z0-9_]*)", sources)))


def build(path, names, target):
    font = TTFont(path)
    codes = [CODES[name] for name in names]
    options = subset.Options()
    options.layout_features = []
    options.name_IDs = [0, 1, 2, 13, 14]
    options.hinting = False
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=codes)
    subsetter.subset(font)
    glyphs = font.getBestCmap()
    table = next(t for t in font["cmap"].tables if t.isUnicode())
    table = type(table).newSubtable(12)
    table.platformID, table.platEncID, table.language = 3, 10, 0
    table.format, table.reserved, table.length, table.nGroups = 12, 0, 0, 0
    table.cmap = {0xF0000 + n: glyphs[code] for n, code in enumerate(codes)}
    font["cmap"].tables = [table]
    font.save(ROOT / "assets/fonts" / target)


build(CRATE / "res/Phosphor.ttf", used, "Icons.ttf")
build(CRATE / "res/Phosphor-Fill.ttf", FILLED, "Icons-Fill.ttf")

lines = ["//! Made by `tools/glyphs.py`. The icons are from Phosphor Icons (MIT).", ""]
lines += [f'pub const {name}: &str = "\\u{{{0xF0000 + n:X}}}";' for n, name in enumerate(used)]
lines += ["", "/// In the font with filled icons.", "pub mod fill {"]
lines += [f'    pub const {name}: &str = "\\u{{{0xF0000 + n:X}}}";' for n, name in enumerate(FILLED)]
OUT.write_text("\n".join(lines + ["}"]) + "\n", encoding="utf-8")
print(len(used), "icons")
