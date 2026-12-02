"""SJK's icons, chat mark and site pictures from the 3D starburst's renders.

Reads build_logo3d.py's `layers` renders (layer_base.png: the emblem straight
on, transparent, no bloom; layer_glow.png: its bloom alone on black, both 2048
square) and writes every picture assets/branding/README.md lists except the
menu's two (menu_layers.py):

- the emblem with a share of its bloom, cropped to the blades' tips, as the
  large transparent logos, the window icons, the .ico frames and the chat mark;
- the site's favicon, home-screen icon and social card.

Each size is shrunk from the 2048 render with an area filter on premultiplied
colour, so the blades' thin bright edges average instead of aliasing; 48
pixels and under are sharpened a little after, or the gold turns to mush.

Usage: python branding.py <render dir> <repository root> [preview dir]
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

GLOW = 0.35            # the bloom's share in the still pictures (the menu breathes 0.28..0.42)
CROP = 1.03 / 1.1      # the renders span 2.2 units, the blades' tips 2.0: keep a little margin
ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
SPACE = (6, 10, 20)    # the site's deep-space gradient, bottom
SPACE_2 = (11, 20, 48)  # and top


def emblem(src):
    """The 2048 emblem with its bloom, premultiplied (rgb, alpha), cropped."""
    base = np.asarray(Image.open(src / "layer_base.png").convert("RGBA")).astype(np.float32) / 255
    glow = np.asarray(Image.open(src / "layer_glow.png").convert("RGB")).astype(np.float32) / 255
    alpha = base[..., 3]
    # The bloom fades out before the crop's edge, so no square shows on a
    # light background.
    edge = alpha.shape[0]
    yy, xx = np.mgrid[0:edge, 0:edge]
    r = np.hypot(xx + 0.5 - edge / 2, yy + 0.5 - edge / 2) / (edge / 2 * CROP)
    t = np.clip((1.0 - r) / 0.15, 0.0, 1.0)
    light = glow * GLOW * (t * t * (3.0 - 2.0 * t))[..., None]
    rgb = base[..., :3] * alpha[..., None] + light
    alpha = np.clip(alpha + light.max(-1) * (1.0 - alpha), 0.0, 1.0)
    rgb = np.minimum(rgb, alpha[..., None])
    keep = int(round(edge * CROP)) // 2 * 2
    lo = (edge - keep) // 2
    return rgb[lo:lo + keep, lo:lo + keep], alpha[lo:lo + keep, lo:lo + keep]


def shrink(rgb, alpha, size):
    """Premultiplied arrays at `size`, area-filtered; sharpened when small."""
    channels = np.dstack([rgb, alpha])
    out = np.stack(
        [np.asarray(Image.fromarray(channels[..., c]).resize((size, size), Image.BOX))
         for c in range(4)], -1)
    if size <= 48:
        straight = to_rgba(out[..., :3], out[..., 3])
        amount = 90 if size <= 24 else 60
        sharp = straight.filter(ImageFilter.UnsharpMask(radius=0.8, percent=amount, threshold=0))
        s = np.asarray(sharp).astype(np.float32) / 255
        a = s[..., 3]
        return s[..., :3] * a[..., None], a
    return np.clip(out[..., :3], 0, 1), np.clip(out[..., 3], 0, 1)


def to_rgba(rgb, alpha):
    """A PIL image from premultiplied arrays, with straight colour."""
    safe = np.maximum(alpha, 1e-4)[..., None]
    straight = np.where(alpha[..., None] > 1e-4, np.clip(rgb / safe, 0.0, 1.0), 0.0)
    rgba = np.dstack([straight, alpha])
    return Image.fromarray((rgba * 255 + 0.5).astype(np.uint8), "RGBA")


def backdrop(width, height):
    t = (np.mgrid[0:height, 0:width][0].astype(np.float32) / max(height - 1, 1))[..., None]
    base = np.array(SPACE_2, np.float32) * (1.0 - t) + np.array(SPACE, np.float32) * t
    return base / 255.0


def over(base, rgb, alpha, left, top):
    """Premultiplied `rgb`/`alpha` over the float RGB `base` at (left, top)."""
    h, w = alpha.shape
    region = base[top:top + h, left:left + w]
    base[top:top + h, left:left + w] = rgb + region * (1 - alpha[..., None])


def opaque(base):
    return Image.fromarray((np.clip(base, 0, 1) * 255 + 0.5).astype(np.uint8), "RGB")


def touch_icon(full, size=180):
    base = backdrop(size, size)
    over(base, *shrink(*full, size), 0, 0)
    return opaque(base)


def social_preview(full, font_dir):
    """1200x630 Open Graph card: the emblem left, the name and line right."""
    from PIL import ImageDraw, ImageFont

    width, height = 1200, 630
    base = backdrop(width, height)
    logo = 580
    over(base, *shrink(*full, logo), 40, (height - logo) // 2)
    image = opaque(base)
    draw = ImageDraw.Draw(image)
    semibold = ImageFont.truetype(str(font_dir / "Inter-SemiBold.ttf"), 112)
    regular = ImageFont.truetype(str(font_dir / "Inter-Regular.ttf"), 34)
    small = ImageFont.truetype(str(font_dir / "Inter-SemiBold.ttf"), 24)
    left = 64 + 520 + 48
    draw.text((left, 186), "STAR WARS JEDI KNIGHT: JEDI ACADEMY", font=small, fill=(168, 207, 255))
    draw.text((left - 4, 222), "Sun JK", font=semibold, fill=(255, 217, 122))
    lines = ("Native Rust client and server", "for Jedi Academy multiplayer,", "classic at heart.")
    for row, line in enumerate(lines):
        draw.text((left, 372 + row * 46), line, font=regular, fill=(226, 233, 246))
    return image


def save_png(image, path):
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path, optimize=True)
    print(f"{path}: {image.size[0]}x{image.size[1]}, {path.stat().st_size} bytes")


def save_ico(frames, path):
    frames[-1].save(path, format="ICO", sizes=[f.size for f in frames], append_images=frames[:-1])
    print(f"{path}: {', '.join(str(f.size[0]) for f in frames)}, {path.stat().st_size} bytes")


def icon_sheet(icons, path):
    """Every icon size at 1:1 and magnified 4x, on dark and on light."""
    sizes = [s for s in ICO_SIZES if s <= 64] + [128]
    width = sum(s * 4 + 16 for s in sizes) + 16
    sheet = Image.new("RGB", (width, 2 * (128 * 4 + 32) + 16), (20, 22, 28))
    light = Image.new("RGB", (width, 128 * 4 + 32), (232, 232, 228))
    sheet.paste(light, (0, 128 * 4 + 48))
    for row in range(2):
        x = 16
        for s in sizes:
            big = icons[s].resize((s * 4, s * 4), Image.NEAREST)
            y = 16 + row * (128 * 4 + 48)
            sheet.paste(big, (x, y), big)
            sheet.paste(icons[s], (x, y + s * 4 + 4), icons[s])
            x += s * 4 + 16
    sheet.save(path)
    print(path)


def main(src, root, preview=None):
    branding = root / "assets" / "branding"
    site = root / "site" / "assets"
    fonts = root / "crates" / "sjk-viewer" / "assets" / "fonts"
    full = emblem(src)
    icons = {s: to_rgba(*shrink(*full, s)) for s in sorted(set(ICO_SIZES) | {512, 1024})}
    if preview:
        icon_sheet(icons, Path(preview) / "icons.png")
        touch_icon(full).save(Path(preview) / "apple-touch-icon.png")
        social_preview(full, fonts).save(Path(preview) / "social-preview.jpg", quality=90)
        return
    save_png(icons[1024], branding / "sjk-logo.png")
    save_png(icons[512], branding / "sjk-logo-512.png")
    save_png(icons[32], branding / "icon-32.png")
    save_png(icons[64], branding / "icon-64.png")
    save_png(icons[128], branding / "emblem-chat.png")
    save_ico([icons[s] for s in ICO_SIZES], branding / "sjk.ico")
    save_png(icons[512], site / "sjk-logo-512.png")
    save_png(icons[32], site / "favicon-32.png")
    save_ico([icons[s] for s in (16, 32, 48)], site / "favicon.ico")
    save_png(touch_icon(full), site / "apple-touch-icon.png")
    path = site / "social-preview.jpg"
    social_preview(full, fonts).save(path, quality=90, optimize=True, progressive=True)
    print(f"{path}: 1200x630, {path.stat().st_size} bytes")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), *sys.argv[3:4])
