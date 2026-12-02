"""The menu emblem's two pictures from build_logo3d.py's `layers` renders.

layer_base.png (the emblem straight on, transparent, no bloom) and
layer_glow.png (its bloom alone, opaque on black), both 2048 square, become
emblem-logo.png and emblem-glow.png at 1024: shrunk with Lanczos (the emblem
premultiplied, so its transparent surroundings do not darken its edges), the
glow faded to black before the square's edge so no square shows when the menu
adds it.

Usage: python menu_layers.py <render dir> <assets/branding>
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image

EDGE = 1024


def shrink(channels):
    return np.stack(
        [np.asarray(Image.fromarray(channels[..., c]).resize((EDGE, EDGE), Image.LANCZOS))
         for c in range(channels.shape[2])], -1)


def main(src, dst):
    base = np.asarray(Image.open(src / "layer_base.png").convert("RGBA")).astype(np.float32) / 255
    glow = np.asarray(Image.open(src / "layer_glow.png").convert("RGB")).astype(np.float32) / 255
    base[..., :3] *= base[..., 3:]
    small = np.clip(shrink(base), 0.0, 1.0)
    alpha = small[..., 3:]
    rgb = np.where(alpha > 1e-4, small[..., :3] / np.maximum(alpha, 1e-4), 0.0)
    out = np.concatenate([np.clip(rgb, 0.0, 1.0), alpha], -1)
    Image.fromarray((out * 255 + 0.5).astype(np.uint8)).save(dst / "emblem-logo.png", optimize=True)

    light = np.clip(shrink(glow), 0.0, 1.0)
    y, x = np.mgrid[0:EDGE, 0:EDGE]
    r = np.hypot(x + 0.5 - EDGE / 2, y + 0.5 - EDGE / 2) / (EDGE / 2)
    t = np.clip((1.0 - r) / 0.12, 0.0, 1.0)
    light *= (t * t * (3.0 - 2.0 * t))[..., None]
    level = (light * 255 + 0.5).astype(np.uint8)
    opaque = np.dstack([level, np.full((EDGE, EDGE), 255, np.uint8)])
    Image.fromarray(opaque).save(dst / "emblem-glow.png", optimize=True)
    print("wrote", dst / "emblem-logo.png", dst / "emblem-glow.png")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
