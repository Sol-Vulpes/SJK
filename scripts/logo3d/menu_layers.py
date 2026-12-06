"""The menu emblem's pictures from build_logo3d.py's `layers` renders.

The renders (2048 square unless said):
  layer_body.png   the star and the dish without what turns, transparent
  layer_top.png    the sword and the band's brackets, transparent
  layer_cyan.png   the sword's lights, as light (opaque on black)
  layer_glow.png   the bloom of body and top, as light (1024)
  ring_ticks.png, ring_dots.png, ring_neon.png
                   the dish's turning rings, as light, framed on the dish
                   alone (RING_SPAN of the emblem's 2.2 units, 1024)

become, in assets/branding:
  emblem-logo.png, emblem-top.png   1024, shrunk with Lanczos on premultiplied
                   colour, so their transparent surroundings do not darken edges
  emblem-cyan.png  1024
  emblem-glow.png  512, made amber and kept near the core
  emblem-ticks.png, emblem-dots.png, emblem-neon.png   512
Light pictures fade to black before their square's edge, so no square shows
when the menu adds them, turned or not.

`still()` lays the layers together at rest, for branding.py's still pictures.

Usage: python menu_layers.py <render dir> <assets/branding>
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image

EDGE = 1024
SPAN = 2.2              # units across the full renders
RING_SPAN = 0.68        # units across the ring renders
AMBER = np.array([1.0, 0.52, 0.16], np.float32)
CYAN_STEADY = 0.8       # the lights' share in the still pictures
GLOW = 0.35             # the bloom's share in the still pictures (the menu breathes 0.28..0.42)


def load(path, alpha):
    img = Image.open(path).convert("RGBA" if alpha else "RGB")
    return np.asarray(img).astype(np.float32) / 255


def resize(channels, edge):
    return np.stack(
        [np.asarray(Image.fromarray(channels[..., c]).resize((edge, edge), Image.LANCZOS))
         for c in range(channels.shape[2])], -1)


def radius(edge):
    """Distance from the centre of an `edge` square, 1 at its side's middle."""
    y, x = np.mgrid[0:edge, 0:edge]
    return np.hypot(x + 0.5 - edge / 2, y + 0.5 - edge / 2) / (edge / 2)


def smooth(edge0, edge1, x):
    t = np.clip((x - edge0) / (edge1 - edge0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def amber_glow(glow):
    """The bloom made amber and kept near the core: most of its light takes the
    amber of the ring, and it fades out from the steel ring to mid-blade."""
    lum = glow @ np.array([0.30, 0.55, 0.15], np.float32)
    tinted = 0.75 * lum[..., None] * AMBER * 1.6 + 0.25 * glow
    r = radius(glow.shape[0]) * SPAN / 2      # in units
    return tinted * (1.0 - smooth(0.36, 0.72, r))[..., None]


def light_png(light, edge, path):
    small = np.clip(resize(light, edge), 0.0, 1.0)
    small *= (1.0 - smooth(0.94, 1.0, radius(edge)))[..., None]
    level = (small * 255 + 0.5).astype(np.uint8)
    Image.fromarray(np.dstack([level, np.full((edge, edge), 255, np.uint8)])).save(path, optimize=True)


def cutout_png(rgba, path):
    pre = rgba.copy()
    pre[..., :3] *= pre[..., 3:]
    small = np.clip(resize(pre, EDGE), 0.0, 1.0)
    alpha = small[..., 3:]
    rgb = np.where(alpha > 1e-4, small[..., :3] / np.maximum(alpha, 1e-4), 0.0)
    out = np.concatenate([np.clip(rgb, 0.0, 1.0), alpha], -1)
    Image.fromarray((out * 255 + 0.5).astype(np.uint8)).save(path, optimize=True)


def ring(src, name):
    return load(src / f"ring_{name}.png", False)


def still(src):
    """Every layer at rest, premultiplied (rgb, alpha) at the full renders' size."""
    body = load(src / "layer_body.png", True)
    top = load(src / "layer_top.png", True)
    edge = body.shape[0]
    rgb = body[..., :3] * body[..., 3:]
    alpha = body[..., 3].copy()

    def add(light):
        nonlocal rgb, alpha
        rgb = rgb + light
        alpha = np.clip(alpha + light.max(-1) * (1.0 - alpha), 0.0, 1.0)

    inner = int(round(edge * RING_SPAN / SPAN)) // 2 * 2
    lo = (edge - inner) // 2
    for name in ("ticks", "dots", "neon"):
        light = np.zeros_like(rgb)
        light[lo:lo + inner, lo:lo + inner] = np.clip(resize(ring(src, name), inner), 0, 1)
        add(light)
    rgb = top[..., :3] * top[..., 3:] + rgb * (1.0 - top[..., 3:])
    alpha = top[..., 3] + alpha * (1.0 - top[..., 3])
    add(load(src / "layer_cyan.png", False) * CYAN_STEADY)
    add(resize(amber_glow(load(src / "layer_glow.png", False)), edge) * GLOW)
    return np.minimum(rgb, alpha[..., None]), alpha


def main(src, dst):
    cutout_png(load(src / "layer_body.png", True), dst / "emblem-logo.png")
    cutout_png(load(src / "layer_top.png", True), dst / "emblem-top.png")
    light_png(load(src / "layer_cyan.png", False), EDGE, dst / "emblem-cyan.png")
    light_png(amber_glow(load(src / "layer_glow.png", False)), 512, dst / "emblem-glow.png")
    for name in ("ticks", "dots", "neon"):
        light_png(ring(src, name), 512, dst / f"emblem-{name}.png")
    print("wrote the emblem's layers in", dst)


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
