# SJK branding

SJK's emblem is the gold starburst, SJK's first logo, as a 3D model
(02/12/2026): eight-fold gold and copper blades round a spun-copper dish with a
glowing ring, and a gunmetal sword through it whose rails and arms hide a J and
a K. [scripts/logo3d](../../scripts/logo3d) builds it in Blender and renders it
straight on; two small scripts turn the renders into every SJK picture below,
so none of them is edited by hand. (From 16/11 to 02/12/2026 the emblem was
Sol's steel monogram before a burning sun, drawn by `scripts/sjk_emblem.py`;
both are in git history.)

| File | Size | Used by |
| --- | --- | --- |
| `sjk-logo.png` | 1024, transparent | The emblem's layers at rest, with a share of its lights and bloom, for anything large |
| `sjk-logo-512.png` | 512, transparent | README and release notes, and the dark screen of a long start (`window_start/words.rs`) |
| `emblem-logo.png` | 1024, transparent | The menu emblem's body ([emblem.rs](../../crates/sjk-viewer/src/menu/emblem.rs)): the 3D starburst straight on, without what turns, the sword or bloom |
| `emblem-ticks.png`, `emblem-dots.png`, `emblem-neon.png` | 512, additive | The dish's three turning rings as light, framed on the dish alone (0.68 of the emblem's 2.2 units): ticks, dots, and the four neon arcs with their glints |
| `emblem-top.png` | 1024, transparent | The sword and the band's brackets, drawn over the rings |
| `emblem-cyan.png` | 1024, additive | The sword's cyan lights, held dim and pulsed from tip to top |
| `emblem-glow.png` | 512, additive | The bloom alone, made amber and kept near the core, added over everything and breathing |
| `emblem-chat.png` | 128, transparent | SJK's emblem before SJK chat lines ([ui_renderer.rs](../../crates/sjk-viewer/src/ui_renderer.rs)): the emblem, sharpened a little |
| `icon-32.png`, `icon-64.png` | 32, 64 | The client's window icons ([window_icon.rs](../../crates/sjk-viewer/src/window_icon.rs)) |
| `sjk.ico` | 16 to 256 | Windows icon of `sjk.exe` and `sjk-server.exe` (the crates' `build.rs`) |
| `jof-emblem.png` | 128, full colour | The JoF clan's emblem beside tagged names ([jof_tag.rs](../../crates/sjk-viewer/src/jof_tag.rs)); the clan's green J o F logo (80x93, supplied by Sol, not kept here) enlarged by `python scripts/clan_emblem.py <logo.png> <out.png>` (not SJK's emblem) |
| `jofa-emblem.png` | 128, full colour | JoF Academy's emblem beside JoFA-tagged names ([jof_tag.rs](../../crates/sjk-viewer/src/jof_tag.rs)); the academy's HD logo (1295x1214, supplied by the clan, not kept here) shrunk by `python scripts/clan_emblem.py <logo.png> <out.png>` (not SJK's emblem) |
| `jawa-emblem.png` | 128, full colour | The JAWA clan's emblem beside JAWA-tagged names ([jof_tag.rs](../../crates/sjk-viewer/src/jof_tag.rs)); the clan's forum icon, a Jawa's hood (60x60, supplied by Sol, not kept here), enlarged by `python scripts/clan_emblem.py <icon.png> <out.png>` (not SJK's emblem) |
| `s-emblem.png` | 128, full colour | The {{S}} clan's emblem beside `{{S}}`-tagged names ([jof_tag.rs](../../crates/sjk-viewer/src/jof_tag.rs)); the clan's red Sith emblem (178x93 with margins, supplied by Sol, not kept here) by `python scripts/clan_emblem.py <logo.png> <out.png>` (not SJK's emblem) |
| `jof-ejk-icon.png` | 64, full colour | JoF EternalJK's icon, which an SJK chat message sent from that client starts with in place of SJK's emblem ([sjk_line.rs](../../crates/sjk-viewer/src/chat/view/sjk_line.rs)); supplied by JoF as is (not SJK's emblem) |
| `sjk-launcher-icon.png` | 64, full colour | The SJK Launcher's icon, which an SJK chat message sent from the launcher's chat window starts with in place of SJK's emblem ([client_icons.rs](../../crates/sjk-viewer/src/chat/client_icons.rs)); SJK's emblem with the launcher's gold Play badge, made by `python scripts/launcher_icon.py <SJK repository> <out dir>` in Sol-Vulpes/SJK-launcher (09/12/2026; before, a gold play mark on navy) |
| `site/assets/sjk-logo-512.png` | 512 | The site's hero, and Discord's rich presence picture |
| `site/assets/favicon.ico`, `favicon-32.png` | 16 to 48 | The site's favicon and navigation mark |
| `site/assets/apple-touch-icon.png` | 180 | Home-screen icon |
| `site/assets/social-preview.jpg` | 1200x630 | Open Graph and Twitter card |

`moon-tick.png` (128x128) is not part of the emblem: it is the moon tick skin of
[identity.md](../../docs/identity.md#ticks), drawn in place of a person's tick, cut from a picture Kushina made with Google
Gemini (10/12/2026), its tick and stars enlarged to read at 16 pixels. Its clear pixels
keep the colour beside them, as the icon atlas filters straight colour without mips.

## Regenerating

With Python 3 (Pillow, numpy) and Blender 5.3 (Cycles; about two minutes on an
RTX 5080), from the repository root:

```sh
python scripts/logo3d/make_engraving.py <work dir>
blender -b --factory-startup --python scripts/logo3d/build_logo3d.py -- <work dir> render cycles res=2048 layers
python scripts/logo3d/menu_layers.py <work dir> assets/branding
python scripts/logo3d/branding.py <work dir> .
```

`branding.py <work dir> . <folder>` writes quick looks to `<folder>` instead:
every icon size magnified on a dark and a light background, the home-screen
icon and the social card. Without `layers`, the Blender build renders its
showcase shots instead (`shot=front,hero,...` picks some); it always saves the
`.blend` in the work dir.

## Choices

- **One render, in layers.** The model is rendered straight on at 2048 in
  passes (`layers`): the body without its turning rings (transparent), the
  sword on top (transparent), the cyan lights and the bloom as light on black,
  and each ring alone, framed on the dish. The rings are rendered with the
  Standard view, since AgX turns their bright orange pink. The menu turns the
  rings at their own speeds, holds the lights dim with a pulse running up the
  sword, and breathes the bloom (`menu/art/motion.rs`); `menu_layers.still()`
  lays everything together at rest for the still pictures, 0.8 of the lights and
  0.35 of the bloom, faded out before the square's edge so no square shows on a
  light background.
- **Light.** Even, soft light from the front (a wide softbox and four smaller
  ones round it, a weak key and rim) at -0.6 exposure, so the blades read dark
  bronze and gold as in the painting, and the dish's neon is the brightest thing.
- **Texture cost.** The menu keeps about 22 MB of video memory for the emblem
  with its mips (three 1024 pictures and four 512 ones; the Sunburst, Godrays
  and Ring light pictures come on top), about twice the earlier two pictures.
- **Sizes.** Each is shrunk from 2048 with an area filter on premultiplied
  colour, so the blades' bright edges average instead of aliasing; 48 pixels
  and under are sharpened a little after. At 16 to 24 pixels the emblem reads
  as a gold star split by the dark sword.
- **Formats.** PNG keeps the transparency (straight colour); the menu's bloom
  is opaque, black adding nothing. The social card is a JPEG. Every `.ico`
  frame is PNG-compressed (Windows Vista and later).
