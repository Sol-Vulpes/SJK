"""Engraving atlas for the SJK emblem v3: our own Aurebesh-style letters.

Not a copy of any font: every letter is a few straight strokes on a 4x6 grid,
square ends, in the angular look of the Star Wars script. One text line per
horizontal band of the atlas; the build script maps each blade's text strip
onto its band (line index = the object's "text_line" property).

Writes engrave_atlas.png (white letters on black, slightly softened so the bump
reads as a cut with sloped walls) and engrave_lines.json.

Usage: python make_engraving.py [out dir]
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent

# The long blades carry what the Jedi Code ends each line with, and the name;
# the plates spell it out.
LINES = [
    "SOL JEDI KNIGHT",
    "THE FORCE",
    "PEACE",
    "KNOWLEDGE",
    "SERENITY",
    "HARMONY",
    "SOL",
    "JEDI",
    "KNIGHT",
    "SJK",
]

# strokes per letter: polylines on x 0..4, y 0..6 (y up)
G = {
    "A": [[(0, 6), (4, 6), (4, 0)], [(0, 0), (2, 3)]],
    "B": [[(4, 6), (0, 6), (0, 0), (4, 0)], [(0, 3), (3, 3)], [(4, 6), (4, 4)]],
    "C": [[(4, 6), (0, 6), (0, 0), (4, 0)], [(2, 3), (4, 3)]],
    "D": [[(0, 0), (4, 6)], [(0, 6), (2, 6)], [(2, 0), (4, 0)]],
    "E": [[(4, 6), (0, 6), (0, 3), (4, 3)], [(0, 0), (4, 0)]],
    "F": [[(0, 0), (0, 6), (4, 6)], [(2, 3), (4, 0)]],
    "G": [[(0, 6), (4, 6), (4, 0), (0, 0), (0, 3)]],
    "H": [[(0, 6), (0, 0)], [(4, 6), (4, 0)], [(0, 6), (4, 0)]],
    "I": [[(2, 6), (2, 0)], [(0, 0), (4, 0)]],
    "J": [[(0, 6), (4, 6), (4, 2), (2, 0), (0, 0)]],
    "K": [[(0, 6), (0, 0)], [(4, 6), (0, 3), (4, 0)], [(2, 6), (4, 6)]],
    "L": [[(0, 6), (0, 0), (4, 0)], [(2, 6), (4, 4)]],
    "M": [[(0, 0), (0, 6), (2, 3), (4, 6), (4, 0)]],
    "N": [[(0, 0), (0, 6), (4, 6), (4, 3)], [(2, 0), (4, 0)]],
    "O": [[(0, 3), (2, 6), (4, 3), (2, 0), (0, 3)]],
    "P": [[(0, 0), (4, 6)], [(0, 6), (4, 6)], [(0, 3), (2, 3)]],
    "Q": [[(0, 6), (4, 6), (4, 0), (0, 0), (0, 6)], [(2, 3), (4, 0)]],
    "R": [[(0, 0), (0, 6), (4, 6), (0, 3)], [(2, 2), (4, 0)]],
    "S": [[(4, 6), (0, 6), (4, 0), (0, 0)]],
    "T": [[(0, 6), (4, 6)], [(2, 6), (2, 0)], [(0, 0), (2, 0)]],
    "U": [[(0, 6), (0, 0), (4, 0), (4, 6)], [(2, 6), (2, 3)]],
    "V": [[(0, 6), (2, 0), (4, 6)], [(3, 6), (4, 6)]],
    "W": [[(0, 6), (1, 0), (2, 4), (3, 0), (4, 6)]],
    "X": [[(0, 6), (4, 0)], [(0, 0), (4, 6)], [(0, 3), (1, 3)]],
    "Y": [[(0, 6), (2, 3), (4, 6)], [(2, 3), (2, 0), (4, 0)]],
    "Z": [[(0, 6), (4, 6), (0, 0), (4, 0)], [(1, 3), (3, 3)]],
    ".": [[(1.4, 0), (2.6, 0)]],
    ",": [[(2.5, 1.2), (1.5, -0.6)]],
}
ADV, SPACE, STROKE = 5.8, 3.4, 0.8   # grid units
W, NL = 4096, len(LINES)
H = 2048
BH = H / NL                          # band height in px
P = BH * 0.62 / 6.0                  # px per grid unit (letters fill 62 % of the band)


def width_units(text):
    return sum(SPACE if ch == " " else ADV for ch in text) - (ADV - 4.0)


img = Image.new("L", (W, H), 0)
d = ImageDraw.Draw(img)
meta = []
for k, text in enumerate(LINES):
    wu = width_units(text)
    x0 = W / 2 - wu * P / 2
    yb = (k + 0.5) * BH + 3.0 * P          # baseline (image y grows down)
    cx = x0
    for ch in text:
        if ch == " ":
            cx += SPACE * P
            continue
        for poly in G[ch]:
            for (ax, ay), (bx, by) in zip(poly, poly[1:]):
                a = np.array([cx + ax * P, yb - ay * P])
                b = np.array([cx + bx * P, yb - by * P])
                t = (b - a) / max(np.linalg.norm(b - a), 1e-6)
                n = np.array([-t[1], t[0]])
                h = STROKE * P / 2
                a2, b2 = a - t * h, b + t * h        # square caps
                quad = [a2 + n * h, b2 + n * h, b2 - n * h, a2 - n * h]
                d.polygon([tuple(q) for q in quad], fill=255)
        cx += ADV * P
    meta.append({"text": text, "width_units": wu})

assert W / 2 + max(m["width_units"] for m in meta) * P / 2 < W - 8, "line too long"
img = img.filter(ImageFilter.GaussianBlur(1.6))
img.save(out / "engrave_atlas.png")
(out / "engrave_lines.json").write_text(json.dumps(
    {"lines": meta, "atlas_w": W, "atlas_h": H, "band_px": BH, "px_per_unit": P,
     "cap_units": 6.0}, indent=1))
# preview
img.resize((W // 4, H // 4)).save(out / "engrave_preview.png")
print("lines", NL, "px/unit", round(P, 2))
