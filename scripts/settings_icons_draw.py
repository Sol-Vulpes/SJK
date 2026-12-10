"""Draw the settings menu's icons: grey metal discs, each with one embossed symbol.

Every icon comes out of this script, so the whole set has one look and a new icon is
one line in ICONS: the disc (a bright bevelled rim, a dark channel, a thin inner ring,
a darker face engraved with faint spokes, lit from the top left) is computed, and the
symbol is a glyph of the Phosphor Icons "fill" font (MIT, https://phosphoricons.com),
laid on it as a raised white plate with a soft shadow. A few symbols Phosphor has no
glyph for (the crossed lightsabers) are drawn here. ICONS are whole atlas cells
(128x128); SMALL, the sub-headings' own, are 64x64; SHEET, drawn since 03/12/2026, are
whole cells kept in `sheet/`, which the client packs into a texture of their own (the
UI atlas is full).

    python scripts/settings_icons_draw.py <phosphor> crates/sjk-viewer/assets/settings

<phosphor> is the unpacked npm package @phosphor-icons/web (2.1.1 was used):

    curl -sL https://registry.npmjs.org/@phosphor-icons/web/-/web-2.1.1.tgz | tar -xz
    python scripts/settings_icons_draw.py package crates/sjk-viewer/assets/settings

Add `--sheet board.png` for a labelled contact sheet of the set. The font is not kept
in the repository; only the pictures drawn from it are. Needs Pillow and numpy.

`--style <name>` draws the set in one of the colour proposals of 10/12/2026 instead of
the grey discs (the default, `grey`, draws the pictures in the repository, pixel for
pixel). Each colour style gives an icon its family's colour (`FAMILIES`: Display and
graphics cyan, Sound violet, Controls blue, Gameplay red, HUD and interface green, Chat
pink, online and system steel, SJK's own gold):

- `enamel`: a glossy enamel disc in the family's colour inside a gold bevelled rim,
  the white raised symbol;
- `lamp`: a dark glass disc lit from above as the menus' lamp, a thin ring in the
  family's colour, the symbol in gold with a soft glow;
- `tile`: a rounded-square tile in a two-tone gradient of the family's colours, a
  white symbol;
- `kyber`: a faceted gem (an octagonal brilliant cut, foil-tinted) in the family's
  colour on a dark disc with a gold rim, the white symbol glowing on its table.

    python scripts/settings_icons_draw.py package out --style lamp --sheet board.png
"""

import json
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

# The UI atlas cell, and how many times larger the icon is drawn before it is scaled
# down to it.
CELL = 128
SS = 4
N = CELL * SS


def sabers(draw):
    """Two crossed lightsabers, hilts down: the Gameplay symbol."""
    for sign in (-1, 1):
        layer = Image.new("L", (N, N), 0)
        pen = ImageDraw.Draw(layer)
        cx = N / 2
        # Blade, emitter collar, grip with two bands, pommel.
        pen.rounded_rectangle([cx - 0.034 * N, 0.14 * N, cx + 0.034 * N, 0.58 * N], 0.034 * N, fill=255)
        pen.rectangle([cx - 0.066 * N, 0.585 * N, cx + 0.066 * N, 0.63 * N], fill=255)
        pen.rounded_rectangle([cx - 0.048 * N, 0.645 * N, cx + 0.048 * N, 0.82 * N], 0.014 * N, fill=255)
        for y in (0.69, 0.75):
            pen.rectangle([cx - 0.048 * N, y * N, cx + 0.048 * N, (y + 0.02) * N], fill=0)
        pen.rounded_rectangle([cx - 0.060 * N, 0.83 * N, cx + 0.060 * N, 0.875 * N], 0.012 * N, fill=255)
        draw.paste(255, mask=layer.rotate(sign * 40, resample=Image.BICUBIC, center=(N / 2, N * 0.50)))


# Each icon: its file name, then its symbol: a Phosphor glyph's name, or
# (glyph, size) where the glyph reads better larger or smaller than the usual 0.70
# of the disc, or a function drawing it. Grouped as the menus use them.
ICONS = {
    # The Settings screen and its categories.
    "settings": "gear",
    "first_setup": "compass-rose",
    "video": "frame-corners",
    "graphics": "desktop",
    "sound": "speaker-high",
    "mouse_joystick": "mouse",
    "key_bindings": "keyboard",
    "gameplay": sabers,
    "game_options": "cube",
    "interface": "browsers",
    "hud": "scan",
    "text": "chat-circle-dots",
    "options": "puzzle-piece",
    "network": "broadcast",
    # The key bindings' groups.
    "movement": "person-simple-run",
    "interaction": "hand-tap",
    "weapons": "crosshair-simple",
    "force_powers": "hand-waving",
    "other_controls": "wrench",
    # Graphics' parts.
    "image": "aperture",
    "lighting": "lightbulb",
    "shadows": "circle-half",
    "weather": "cloud-rain",
    "low_fps_night": "moon",
    # The HUD's parts and the other screens.
    "scoreboard": "ranking",
    "camera": "video-camera",
    "crosshair": "crosshair",
    "nameplates": "identification-badge",
    "identity": "fingerprint",
    "changelog": "scroll",
    "credits": "medal",
    "update": "arrows-clockwise",
    "import": "tray-arrow-down",
}

# The pictures only the Settings sub-headings wear (`settings/section_icons.rs`). They
# are drawn small there, so each is kept at half the cell, 64x64, in `small/`, and the
# client packs four to an atlas cell: the atlas is full (8192 texels tall, the most a
# device is asked for), and 32 more whole cells do not fit.
SMALL = {
    "frame_rate": "gauge",
    "view": "eye",
    "quality": "faders",
    "textures": "wall",
    "effects": "sparkle",
    "sunlight": "sun",
    "time": "clock",
    "game_sounds": "waveform",
    "headphones": "headphones",
    "emotes": "mask-happy",
    "toys": "robot",
    "notifications": "bell",
    "players": "users",
    "duels": "sword",
    "maps": "map-trifold",
    "prediction": "activity",
    "away": "moon-stars",
    "theme": "palette",
    "console": "terminal-window",
    "cards": "identification-card",
    "playstyle": "heart",
    "readouts": "chart-bar",
    "match": "flag-banner",
    "status_bar": "rows",
    "dnd": "bell-slash",
    "chat_look": "text-aa",
    "chat_tabs": "tabs",
    "sjk_chat": "chats",
    "packs": "package",
    "server_mods": "plug",
    "jof": "cloud-arrow-down",
    "online": "globe-hemisphere-west",
}
SMALL_SIZE = CELL // 2

# Whole-cell pictures past the atlas (`sheet/`, `ui_renderer/icon_sheet.rs`): the Esc
# menu's entries, tools and buttons, and the Settings sub-headings that wore another
# heading's picture.
SHEET = {
    # The Esc menu's entries.
    "resume": "play",
    "profile": "user-circle",
    "collection": "trophy",
    "everyone": "users-three",
    "servers": "hard-drives",
    "leave": "sign-out",
    # Its tools and the match card's buttons.
    "news": "newspaper-clipping",
    "bug": "bug",
    "map_editor": "map-pin-area",
    "staff_tools": "shield-star",
    "join": "sign-in",
    "watch": "eye",
    "siege_class": "shield-chevron",
    "call_vote": "megaphone",
    "ballot_yes": "thumbs-up",
    "ballot_no": "thumbs-down",
    # Settings' sub-headings that had a stand-in.
    "preset": "sliders-horizontal",
    "materials": "paint-bucket",
    "light_shafts": "sun-horizon",
    "rain_looks": "drop",
    "chat_sounds": "speaker-simple-high",
    "duel_lines": "chat-centered-text",
    "translation": "translate",
    "privacy": "lock-key",
    "plugin_options": "plugs-connected",
    "sith_cloud": "cloud",
    "map_tools": "compass-tool",
    "experimental": "flask",
    "camera_aim": "target",
    "force_shells": "shield",
    "best_match": "star",
    "more": "dots-three-circle",
    "over_game": "stack",
}


# The colour styles' families: a light and a deep colour (sRGB), and the icons wearing
# them. Gold is kept for SJK's own screens, the sun's colour.
FAMILIES = {
    "sjk": (
        (255, 206, 84), (150, 78, 8),
        "settings first_setup identity changelog credits cards profile collection news "
        "staff_tools best_match",
    ),
    "display": (
        (84, 222, 246), (6, 78, 128),
        "video graphics image lighting shadows weather low_fps_night frame_rate view quality "
        "textures effects sunlight time preset materials light_shafts rain_looks map_editor "
        "map_tools watch",
    ),
    "sound": ((190, 140, 255), (62, 24, 140), "sound game_sounds headphones chat_sounds"),
    "controls": (
        (110, 164, 255), (20, 42, 150),
        "mouse_joystick key_bindings movement interaction weapons force_powers other_controls "
        "camera_aim",
    ),
    "play": (
        (255, 122, 74), (148, 20, 18),
        "gameplay game_options emotes toys duels maps playstyle away leave bug siege_class "
        "ballot_no duel_lines force_shells",
    ),
    "hud": (
        (124, 232, 130), (14, 104, 58),
        "interface hud scoreboard camera crosshair nameplates theme readouts match status_bar "
        "resume join ballot_yes over_game",
    ),
    "chat": (
        (255, 124, 196), (136, 18, 88),
        "text notifications players dnd chat_look chat_tabs sjk_chat everyone call_vote "
        "translation",
    ),
    "online": (
        (170, 190, 214), (44, 56, 76),
        "options network update import prediction console packs server_mods jof online "
        "servers privacy plugin_options sith_cloud experimental more",
    ),
}
FAMILY_OF = {name: family for family, (_, _, names) in FAMILIES.items() for name in names.split()}
STYLES = ("grey", "enamel", "lamp", "tile", "kyber")


def grid():
    """Each texel's offset from the centre (-1 to 1), its distance, its angle and how
    much it faces the light at the top left (0 to 1)."""
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    c = (N - 1) / 2
    dx, dy = (xx - c) / (N / 2), (yy - c) / (N / 2)
    lit = (-(dx + dy) / math.sqrt(2)) * 0.5 + 0.5
    return dx, dy, np.hypot(dx, dy), np.arctan2(dy, dx), lit


def mix(a, b, t):
    """`a` to `b` (colours, 0-255) by `t` (an array), as a float RGB array (0 to 1)."""
    a, b = np.array(a, np.float32) / 255, np.array(b, np.float32) / 255
    return a + (b - a) * np.clip(t, 0, 1)[..., None]


def over(rgb, colour, alpha):
    """`colour` (an RGB array or a 0-255 tuple) laid over `rgb` at `alpha`."""
    if isinstance(colour, tuple):
        colour = np.array(colour, np.float32) / 255
    return rgb + (colour - rgb) * np.clip(alpha, 0, 1)[..., None]


def picture(rgb, alpha):
    """Float RGB and alpha arrays as an RGBA image."""
    out = np.dstack([np.clip(rgb, 0, 1), np.clip(alpha, 0, 1)])
    return Image.fromarray((out * 255 + 0.5).astype(np.uint8), "RGBA")


def gold_metal(value):
    """A bevel's brightness (0 to 1) as polished gold: deep amber, sun gold, pale."""
    low = mix((92, 46, 6), (255, 198, 70), value / 0.7)
    return over(low, (255, 244, 200), np.clip((value - 0.7) / 0.3, 0, 1))


def gold_rim(r, lit, inner, outer):
    """A rounded gold rim between `inner` and `outer`: its colour and where it is."""
    t = np.clip((r - inner) / (outer - inner), 0, 1)
    value = 0.55 + 0.18 * np.sin(t * math.pi) + 0.34 * (lit - 0.5) * 2 * -np.cos(t * math.pi)
    return gold_metal(value), (r > inner) & (r <= outer + 0.02)


def soft(mask, radius):
    """`mask` blurred by `radius` (a share of the drawing), as floats 0 to 1."""
    return np.asarray(mask.filter(ImageFilter.GaussianBlur(N * radius)), np.float32) / 255


def scaled(mask, share):
    """`mask` shrunk about the centre to `share` of its size."""
    small = mask.resize((int(N * share), int(N * share)), Image.LANCZOS)
    out = Image.new("L", (N, N), 0)
    out.paste(small, ((N - small.width) // 2, (N - small.height) // 2))
    return out


def edge_alpha(distance):
    """Coverage of a shape from its signed distance (in -1..1 units, inside positive)."""
    return np.clip(distance / (1.5 / (N / 2)), 0, 1)


def white_symbol(rgb, mask, shadow_colour, shadow=0.55):
    """A flat white symbol with a soft drop shadow, its top a little brighter."""
    ink = np.asarray(mask, np.float32) / 255
    drop = soft(ImageChops.offset(mask, 0, int(N * 0.022)), 0.016)
    rgb = over(rgb, shadow_colour, drop * shadow)
    shade = np.linspace(1.0, 0.86, N, dtype=np.float32)[:, None] * np.ones((1, N), np.float32)
    return over(rgb, np.stack([shade, shade * 0.99, shade * 0.97], -1), ink)


def enamel(mask, light, deep):
    """Style A: a glossy enamel disc in the family's colour inside a gold rim."""
    dx, dy, r, _, lit = grid()
    face_r, ring_r, out_r = 0.80, 0.84, 0.985
    t = np.hypot(dx + 0.32, dy + 0.40) / 1.45
    rgb = mix(light, deep, t ** 0.85)
    # A faint guilloché of rings under the glaze, darker towards the rim.
    rgb = rgb * (1 - 0.05 * (np.sin(r * 70) * 0.5 + 0.5) * (r > 0.12))[..., None]
    rgb = rgb * (1 - 0.35 * np.clip((r - 0.62) / (face_r - 0.62), 0, 1) ** 2)[..., None]
    # The glaze's shine: a soft oval over the top.
    shine = np.clip(1 - np.hypot(dx / 0.66, (dy + 0.44) / 0.34), 0, 1) ** 1.2
    rgb = over(rgb, (255, 255, 255), 0.42 * shine * (dy < -0.05))
    rgb = picture(rgb, np.ones_like(r))
    rgb = np.asarray(emboss(rgb, mask), np.float32)[..., :3] / 255
    # A dark channel, then the gold rim.
    rgb = over(rgb, (40, 22, 6), ((r > face_r) & (r <= ring_r)).astype(np.float32))
    gold, where = gold_rim(r, lit, ring_r, out_r)
    rgb = np.where(where[..., None], gold, rgb)
    rgb = rgb * (1 - 0.55 * np.clip((r - (out_r - 0.02)) / 0.02, 0, 1))[..., None]
    return picture(rgb, edge_alpha(out_r - r))


def lamp(mask, light, deep):
    """Style B: a dark glass disc lit from above, a family ring, a glowing gold symbol."""
    dx, dy, r, _, lit = grid()
    out_r = 0.985
    rgb = mix((34, 20, 11), (12, 7, 4), r / 0.95)
    # The lamp: a warm cone falling from the top of the face.
    cone = np.clip(1 - np.abs(dx) / (0.25 + 0.55 * np.clip(dy + 0.9, 0, 2)), 0, 1)
    cone = cone * np.clip(1 - (dy + 0.9) / 1.5, 0, 1)
    rgb = over(rgb, (255, 190, 90), 0.26 * cone ** 1.5)
    # The family's ring, glowing a little either side.
    ring = np.exp(-(((r - 0.88) / 0.022) ** 2))
    halo = np.exp(-(((r - 0.88) / 0.07) ** 2))
    rgb = over(rgb, light, np.clip(0.95 * ring + 0.30 * halo, 0, 1))
    # The glow under the symbol, then the symbol in gold, white-hot at the top.
    rgb = rgb + np.array([1.0, 0.70, 0.25]) * (0.55 * soft(mask, 0.05))[..., None]
    drop = soft(ImageChops.offset(mask, 0, int(N * 0.02)), 0.012)
    rgb = over(rgb, (0, 0, 0), 0.55 * drop)
    ink = np.asarray(mask, np.float32) / 255
    height = (np.mgrid[0:N, 0:N][0].astype(np.float32) / N - 0.15) / 0.7
    body = mix((255, 236, 170), (214, 120, 18), height)
    body = over(body, (255, 204, 66), np.clip(1 - np.abs(height - 0.45) * 2.5, 0, 1) * 0.5)
    rgb = over(rgb, body, ink)
    # A bright edge towards the light.
    blurred = mask.filter(ImageFilter.GaussianBlur(N * 0.006))
    step = int(N * 0.010)
    bright = ImageChops.multiply(ImageChops.subtract(blurred, ImageChops.offset(blurred, step, step)), mask)
    rgb = over(rgb, (255, 250, 230), np.asarray(bright, np.float32) / 255 * 0.9)
    # A thin dark-gold edge round the disc.
    gold, where = gold_rim(r, lit, 0.945, out_r)
    rgb = np.where(where[..., None], gold * 0.75, rgb)
    return picture(rgb, edge_alpha(out_r - r))


def tile(mask, light, deep):
    """Style C: a rounded-square app tile in a two-tone gradient, a white symbol."""
    dx, dy, r, _, _ = grid()
    half, n = 0.90, 5.0
    f = (np.abs(dx) ** n + np.abs(dy) ** n) ** (1 / n)
    alpha = edge_alpha(half - f)
    t = (dx + dy) / 2 * 0.5 + 0.5
    rgb = mix(light, deep, t ** 1.1)
    # Light from above: the top half a little brighter, the lower edge shaded.
    rgb = over(rgb, (255, 255, 255), 0.16 * np.clip(-dy, 0, 1) ** 1.5)
    rgb = over(rgb, (0, 0, 0), 0.22 * np.clip((dy - 0.55) / 0.35, 0, 1))
    # A hairline inside the edge, bright at the top, gone at the bottom.
    line = np.clip(1 - np.abs(f - (half - 0.025)) / 0.012, 0, 1)
    rgb = over(rgb, (255, 255, 255), line * 0.45 * np.clip(0.6 - dy, 0, 1))
    rgb = white_symbol(rgb, scaled(mask, 0.90), np.array(deep, np.float32) / 255 * 0.35)
    return picture(rgb, alpha)


def kyber(mask, light, deep):
    """Style D: an octagonal faceted gem in the family's colour on a dark disc."""
    dx, dy, r, angle, lit = grid()
    out_r = 0.985
    rgb = mix((30, 24, 34), (8, 6, 12), r / 0.95)
    # The gem's octagonal "radius": 1 on its girdle's flat sides.
    eighth = math.pi / 4
    p = r * np.cos(np.mod(angle, eighth) - eighth / 2) / math.cos(eighth / 2)
    girdle, table = 0.88, 0.60
    sector = np.floor(np.mod(angle, 2 * math.pi) / (eighth / 2)).astype(int)
    w = np.mod(angle, eighth / 2) / (eighth / 2)
    u = (p - table) / (girdle - table)
    upper = u < np.where(sector % 2 == 0, w, 1 - w)
    facet = sector * 2 + upper
    # Each facet lit by its direction against the light, with a little of its own.
    middle = (sector + 0.5) * (eighth / 2)
    toward = np.cos(middle - (-3 * math.pi / 4))
    jitter = (np.sin(facet * 12.9898) * 43758.5453) % 1
    bright = 0.45 + 0.32 * toward + 0.22 * (jitter - 0.5) + np.where(upper, 0.10, -0.06)
    crown = mix(deep, light, bright)
    crown = over(crown, (255, 255, 255), np.clip(bright - 0.82, 0, 1) * 2.2)
    # Foil: a thin rainbow sheen across the crown.
    sheen = np.stack(
        [np.sin(4.0 * (dx * 1.3 + dy) + k) * 0.5 + 0.5 for k in (0.0, 2.1, 4.2)], -1
    ).astype(np.float32)
    crown = over(crown, sheen, np.full_like(r, 0.16))
    # The table: deeper, lit at its top left, so the white symbol stands out.
    table_rgb = mix(deep, light, 0.25 + 0.35 * np.clip(-(dx + dy) * 0.6, 0, 1))
    gem = np.where((p < table)[..., None], table_rgb, crown)
    # Thin bright lines along the facets' edges.
    ids = np.where(p < table, -1, facet).astype(np.float32)
    lines = (np.abs(np.diff(ids, axis=0, prepend=ids[:1])) + np.abs(np.diff(ids, axis=1, prepend=ids[:, :1]))) > 0
    lines = np.asarray(Image.fromarray((lines * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(N * 0.003)), np.float32) / 255
    gem = over(gem, light, np.clip(lines * 2.0, 0, 1) * 0.7)
    gem = over(gem, (255, 255, 255), np.clip(lines * 2.0, 0, 1) * 0.25)
    rgb = over(rgb, gem, edge_alpha(girdle - p))
    # A faint glow of the gem's colour round it.
    rgb = over(rgb, light, 0.35 * np.clip(1 - (p - girdle) / 0.08, 0, 1) * (p > girdle))
    # The symbol: a coloured glow, then white.
    symbol_mask = scaled(mask, 0.80)
    rgb = over(rgb, light, np.clip(soft(symbol_mask, 0.035) * 1.6, 0, 1) * 0.85)
    rgb = white_symbol(rgb, symbol_mask, np.array(deep, np.float32) / 255 * 0.4, 0.4)
    gold, where = gold_rim(r, lit, 0.935, out_r)
    rgb = np.where(where[..., None], gold, rgb)
    return picture(rgb, edge_alpha(out_r - r))


COLOUR_STYLES = {"enamel": enamel, "lamp": lamp, "tile": tile, "kyber": kyber}


def draw(style, name, mask, base):
    """Icon `name` with symbol `mask` in `style` (`base` is the grey style's disc)."""
    if style == "grey":
        return emboss(base, mask)
    light, deep, _ = FAMILIES[FAMILY_OF[name]]
    return COLOUR_STYLES[style](mask, light, deep)


def glyphs(package):
    """Each Phosphor fill glyph's character, by its name without the "-fill"."""
    data = json.load(open(Path(package) / "src/fill/selection.json", encoding="utf8"))
    found = {}
    for icon in data["icons"]:
        for name in icon["properties"]["name"].split(", "):
            found[name.removesuffix("-fill")] = chr(icon["properties"]["code"])
    return found


def disc():
    """The grey metal disc every icon stands on."""
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    c = (N - 1) / 2
    dx, dy = (xx - c) / (N / 2), (yy - c) / (N / 2)
    r = np.hypot(dx, dy)
    angle = np.arctan2(dy, dx)
    lit = (-(dx + dy) / math.sqrt(2)) * 0.5 + 0.5

    def band(inner, outer):
        return np.clip((r - inner) / (outer - inner), 0, 1)

    out_r, rim_in, ring_out, ring_in = 0.985, 0.905, 0.865, 0.838
    # Rim: rounded, its outer slope catching the light, its inner slope the reverse.
    t = band(rim_in, out_r)
    rim = 0.58 + 0.20 * np.sin(t * math.pi) + 0.30 * (lit - 0.5) * 2 * -np.cos(t * math.pi)
    # Inner ring: a thin raised line.
    u = band(ring_in, ring_out)
    ring = 0.46 + 0.14 * np.sin(u * math.pi) + 0.20 * (lit - 0.5) * 2 * -np.cos(u * math.pi)
    # Face: dark, lighter towards the light, with sixteen engraved spokes and a ring.
    face = 0.31 + 0.05 * (lit - 0.5) * 2 - 0.03 * r
    spoke = np.clip(1 - np.abs(np.sin(angle * 8)) / (0.020 / np.maximum(r, 0.15)), 0, 1)
    face = face + 0.085 * spoke * np.clip((r - 0.10) / 0.08, 0, 1)
    face = face + 0.045 * np.clip(1 - np.abs(r - 0.52) / 0.010, 0, 1)
    channel = 0.15 + 0.04 * lit
    value = np.where(
        r > rim_in, rim, np.where(r > ring_out, channel, np.where(r > ring_in, ring, face))
    )
    # A dark outer edge, and the ring's shadow on the face.
    value = value * (1 - 0.6 * np.clip((r - (out_r - 0.018)) / 0.018, 0, 1))
    value = value * (1 - 0.30 * np.clip(1 - (ring_in - r) / 0.05, 0, 1) * (r < ring_in))
    alpha = np.clip((out_r - r) / (1.5 / (N / 2)), 0, 1)
    grey = np.clip(value, 0, 1)
    rgb = np.stack([grey * 0.975, grey * 0.99, grey], axis=-1)
    return Image.fromarray((np.dstack([rgb, alpha]) * 255).astype(np.uint8), "RGBA")


# Every glyph is centred on its ink box. The lopsided ones (a play triangle, thumbs,
# arrows out of a door, a megaphone, speakers, speech bubbles) look off that way, so
# they also move this share of the way towards their centre of mass, at most this far
# (cell pixels). Not the others: a trophy, a flask or a half-filled circle centred by
# their mass would sit too low or off their own outline.
OPTICAL_GLYPHS = {
    "play", "sign-in", "sign-out", "thumbs-up", "thumbs-down", "megaphone",
    "speaker-high", "speaker-simple-high", "chat-circle-dots", "chats",
    "chat-centered-text",
}
OPTICAL = 0.5
OPTICAL_MOST = 5.0


def centred(mask, optical=False):
    """`mask` moved so its visible shape sits on the disc's centre: its ink box centred,
    nudged towards its centre of mass when `optical`."""
    ink = np.asarray(mask, np.float32) / 255
    ys, xs = np.nonzero(ink > 0.5)
    if len(xs) == 0:
        return mask
    yy, xx = np.mgrid[0:N, 0:N]
    weight = ink.sum()
    box = np.array([(xs.min() + xs.max()) / 2, (ys.min() + ys.max()) / 2])
    mass = np.array([(ink * xx).sum() / weight, (ink * yy).sum() / weight])
    most = OPTICAL_MOST * SS
    seen = box + (np.clip(OPTICAL * (mass - box), -most, most) if optical else 0)
    dx, dy = np.round((N - 1) / 2 - seen).astype(int)
    out = Image.new("L", (N, N), 0)
    out.paste(mask, (int(dx), int(dy)))
    return out


def symbol(font_path, found, spec):
    """The symbol's shape, white on black, centred on the disc by its visible shape."""
    mask = Image.new("L", (N, N), 0)
    if callable(spec):
        spec(mask)
        return centred(mask)
    name, size = spec if isinstance(spec, tuple) else (spec, 0.70)
    font = ImageFont.truetype(str(font_path), int(N * size))
    draw = ImageDraw.Draw(mask)
    # Drawn roughly in the middle first: the font's box is not the glyph's ink.
    box = draw.textbbox((0, 0), found[name], font=font)
    draw.text(
        ((N - (box[2] - box[0])) / 2 - box[0], (N - (box[3] - box[1])) / 2 - box[1]),
        found[name],
        font=font,
        fill=255,
    )
    return centred(mask, name in OPTICAL_GLYPHS)


def emboss(base, mask):
    """`mask` on the disc `base` as a raised white plate, lit from the top left."""
    out = base.copy()
    shadow = ImageChops.offset(mask, int(N * 0.018), int(N * 0.026)).filter(
        ImageFilter.GaussianBlur(N * 0.014)
    )
    out = Image.composite(
        Image.new("RGBA", (N, N), (0, 0, 0, 255)), out, shadow.point(lambda v: int(v * 0.62))
    )
    # White at the top to pale grey at the bottom.
    shade = np.linspace(1.06, 0.66, N, dtype=np.float32)[:, None] * np.ones((1, N), np.float32)
    body = np.clip(np.stack([shade * 0.985, shade * 0.99, shade], -1), 0, 1)
    out = Image.composite(
        Image.fromarray((body * 255).astype(np.uint8), "RGB").convert("RGBA"), out, mask
    )
    # A bright edge towards the light, a darker one away from it.
    soft = mask.filter(ImageFilter.GaussianBlur(N * 0.006))
    step = int(N * 0.010)
    bright = ImageChops.multiply(ImageChops.subtract(soft, ImageChops.offset(soft, step, step)), mask)
    dark = ImageChops.multiply(ImageChops.subtract(soft, ImageChops.offset(soft, -step, -step)), mask)
    out = Image.composite(
        Image.new("RGBA", (N, N), (255, 255, 255, 255)), out, bright.point(lambda v: int(v * 0.9))
    )
    out = Image.composite(
        Image.new("RGBA", (N, N), (70, 74, 80, 255)), out, dark.point(lambda v: int(v * 0.55))
    )
    out.putalpha(base.getchannel("A"))
    return out


def main():
    args = [arg for arg in sys.argv[1:] if not arg.startswith("--")]
    options = {}
    for option in ("--sheet", "--style"):
        if option in sys.argv:
            options[option] = sys.argv[sys.argv.index(option) + 1]
            args.remove(options[option])
    package, out = Path(args[0]), Path(args[1])
    sheet_path = Path(options["--sheet"]) if "--sheet" in options else None
    style = options.get("--style", "grey")
    if style not in STYLES:
        sys.exit(f"--style is one of {', '.join(STYLES)}")
    missing = [name for name in (*ICONS, *SMALL, *SHEET) if name not in FAMILY_OF]
    if style != "grey" and missing:
        sys.exit(f"no colour family for {', '.join(missing)} (FAMILIES)")
    found = glyphs(package)
    font = package / "src/fill/Phosphor-Fill.ttf"
    base = disc()
    out.mkdir(parents=True, exist_ok=True)
    drawn = {}
    for name, spec in ICONS.items():
        drawn[name] = draw(style, name, symbol(font, found, spec), base).resize((CELL, CELL), Image.LANCZOS)
        drawn[name].save(out / f"{name}.png", optimize=True)
    (out / "small").mkdir(exist_ok=True)
    for name, spec in SMALL.items():
        picture = draw(style, name, symbol(font, found, spec), base)
        picture.resize((SMALL_SIZE, SMALL_SIZE), Image.LANCZOS).save(
            out / "small" / f"{name}.png", optimize=True
        )
        drawn[name] = picture.resize((CELL, CELL), Image.LANCZOS)
    (out / "sheet").mkdir(exist_ok=True)
    for name, spec in SHEET.items():
        drawn[name] = draw(style, name, symbol(font, found, spec), base).resize((CELL, CELL), Image.LANCZOS)
        drawn[name].save(out / "sheet" / f"{name}.png", optimize=True)
    print(f"{len(ICONS)} icons, {len(SMALL)} small ones and {len(SHEET)} on the sheet in {out} ({style})")
    if sheet_path:
        columns = 8
        rows = (len(drawn) + columns - 1) // columns
        sheet = Image.new("RGBA", (columns * 150, rows * 160), (20, 20, 20, 255))
        pen = ImageDraw.Draw(sheet)
        for index, (name, picture) in enumerate(drawn.items()):
            x, y = (index % columns) * 150 + 11, (index // columns) * 160 + 6
            sheet.paste(picture, (x, y), picture)
            pen.text((x, y + 134), name, fill=(200, 200, 200, 255))
        sheet.save(sheet_path)


if __name__ == "__main__":
    main()
