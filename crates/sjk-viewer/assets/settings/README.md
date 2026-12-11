# Settings icons

The settings menu's icons ([settings_icons.rs](../../src/settings_icons.rs)), in the
quick wheel's look ([assets/wheel](../wheel/README.md)), one for
every Settings category, every sub-heading of a category
([section_icons.rs](../../src/settings/section_icons.rs)), the key bindings' groups
and a few other screens (the in-game menu, the news).

Since 10/12/2026 they are **gold and glow** (Sol's pick of four colour proposals, B;
pictures of the four in `S:\Git\SJK-wt\shots\colour-icons`): a dark glass disc
lit from above like the menus' lamp effect, a thin dark-gold edge, a glowing ring in
the icon's family's colour, and the symbol in gold, white-hot at its top edge, with a
soft gold glow under it. The families (the script's `FAMILIES`): Display, graphics and
weather cyan; Sound violet; Controls and keys blue; Gameplay, emotes and leaving red;
HUD, interface and readouts green; Chat pink; online and system steel; SJK's own
screens gold. The ring is what tells the families apart at the Settings rail's size
(about 40 pixels at 1080p), so it is wider than a hairline, and wider still on the
64x64 `small/` ones, drawn about 32 pixels. The symbol is 0.88 of its grey-disc size,
clear of the ring.

From 21/11/2026 to 10/12/2026 they were grey metal discs, drawn by
[settings_icons_draw.py](../../../../scripts/settings_icons_draw.py) as now, which
still draws them (`--style grey`, pixel for pixel as they were):

- the disc (a bright bevelled rim, a dark channel, a thin inner ring, a darker face
  engraved with sixteen faint spokes, lit from the top left) is computed;
- the symbol is a glyph of the [Phosphor Icons](https://phosphoricons.com) "fill"
  font, by the Phosphor Icons authors, under the MIT License
  ([Phosphor-LICENSE.txt](Phosphor-LICENSE.txt)), laid on the disc as a raised white
  plate with a soft shadow; the crossed lightsabers are drawn by the script itself,
  and since 10/12/2026 Key bindings' single key (`keycap`: one rounded key seen from the
  front and a little above, a K on its top, its sides in dimmer gold; Sol: "show a
  single key instead" of Phosphor's keyboard).
- since 03/12/2026 each symbol is centred on its visible shape, its ink box, not on the
  font's box (which left some up to 8 pixels off at 128: the eye, the camera, the play
  triangle); the lopsided ones (play, the sign-in and sign-out arrows, the thumbs, the
  megaphone, the speakers, the speech bubbles; `OPTICAL_GLYPHS`) also move half way
  towards their centre of mass, at most 5 pixels, so they look centred.

There are two sizes and two places. The 33 in this folder are 128x128, the UI atlas cell: the
categories', the key bindings' groups' and the ones other screens draw large. The 32
in [small/](small) are 64x64: the pictures only Settings' sub-headings wear, drawn
small there. The client packs those four to an atlas cell at start
(`settings_icons::small_cells`) and draws each from its quarter, because the atlas is
full: it is as tall as a device is asked to allow, so 32 more whole cells do not fit.
`low_fps_night` (a moon, Low FPS Night's tab and heading) is the 33rd whole icon; its
cell came from the quick wheel's spare ones too.

The 33 in [sheet/](sheet), drawn on 03/12/2026, are whole 128x128 icons past the
atlas: the Esc menu's entries (Resume, Profile, Collection, Players as `everyone`,
Settings keeps its own, Servers, Leave), its tools (What's new as `news`, Report a bug
as `bug`, Map editor, Staff tools), the match card's buttons (Join, Spectate as
`watch`, the wheel having a `spectate`, Class and side, Call a vote, Yes, No) and the
Settings sub-headings that had worn another heading's picture (Preset, Materials,
Light shafts, Rain looks, Chat sounds, Duel lines, Translation, Privacy and blocks,
the plugin options, Sith cloud, Map tools, Experimental, Camera and aim, Force shells,
Best match, More, Over the game). The client puts them in a texture of their own at
start, an 8 x 8 grid of atlas cells
(`ui_renderer::icon_sheet`, 1024 x 1024, 4 MB), so 31 more fit there.
All are on transparency with an anti-aliased round edge. The font is not in the
repository: only the pictures drawn from it are.

Until then the icons were cut from an icon board Sol generated on 07/10/2026
(`scripts/settings_icons.py`, removed with it; gold-on-navy and holocron-face sets
replaced them on 13/10/2026 and Sol brought the grey discs back on 15/10/2026). The
board had 32 discs and no way to add one in the same hand. The quick wheel's icons
came from their own boards until 10/12/2026; the script draws them too now.

## Regenerating, or adding an icon

With Python 3, Pillow and numpy (`pip install pillow numpy`), from the repository
root:

```sh
curl -sL https://registry.npmjs.org/@phosphor-icons/web/-/web-2.1.1.tgz | tar -xz
python scripts/settings_icons_draw.py package crates/sjk-viewer/assets/settings \
    crates/sjk-viewer/assets/wheel
```

The wheel's folder is optional (without it only the settings icons are drawn).
`--sheet board.png` also writes a labelled contact sheet of the whole set.
`--style grey` draws the grey metal discs again; `enamel`, `tile` and `kyber` are the
proposals Sol did not pick. Each icon takes its family's colour from `FAMILIES`; the
script stops if an icon has none.

`--style enamel|lamp|tile|kyber` draws the whole set in one of the colour proposals of
10/12/2026 (Sol has not picked one; the pictures here are still `grey`, the default):
each icon takes its family's colour from the script's `FAMILIES` (Display and graphics
cyan, Sound violet, Controls blue, Gameplay red, HUD and interface green, Chat pink,
online and system steel, SJK's own gold). The script stops if an icon has no family.

To add one: a line in the script's `SHEET` (its file name and a Phosphor glyph's name,
as on phosphoricons.com), its name in one of `FAMILIES`, the same name in `settings_icons.rs`'s `SHEET`, and run the
script (it draws every icon again, the same pixels for the ones already there). The
atlas keeps 41 cells for `ICONS` and `SMALL` (`ui_renderer::icons`,
`SETTINGS_ICON_CELLS`, nine of them taken from the quick wheel's spare ones), all in
use, so new icons go on the sheet; a test checks the counts, the sizes and that no name
is in two places.
