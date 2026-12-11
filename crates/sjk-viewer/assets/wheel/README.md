# Quick wheel icons

The quick wheel's icons ([catalog.rs](../../src/quick_wheel/catalog.rs)), also worn by
the status bar's toys, the Collection's toys, the wheel editor and Settings' Quick
wheel category (`quick_wheel.png`, a ring of discs). Each is 128x128, the UI atlas
cell, on transparency with an anti-aliased round edge.

Since 10/12/2026 they are drawn by
[settings_icons_draw.py](../../../../scripts/settings_icons_draw.py), its `WHEEL`
table, in the settings icons' gold and glow look ([assets/settings](../settings/README.md)):
a Phosphor Icons glyph (MIT) in gold on a dark glass disc, ringed in its family's
colour (the weather, day and night and the camera cyan; the readouts green; play,
emotes, the saber and recording red; SJK's own screens gold; the console, reconnect
and custom commands steel; the wheel's own blue). The lightsabers (duel, saber on/off,
saber style, flourish) and the ring of discs are drawn by the script.

```sh
python scripts/settings_icons_draw.py package crates/sjk-viewer/assets/settings \
    crates/sjk-viewer/assets/wheel
```

The toys' pictures the wheel also shows (`illuminate`, the holocron; `ragdoll`,
`drone`, `boombox`, `monitor`, `box_hunt`, `quests`, `tag`) are objects drawn by their
own scripts, in their own folders, not discs. The atlas gives the wheel 56 cells
(`ui_renderer::WHEEL_ICON_CELLS`; eight of its spare ones went to the settings icons on
21/11/2026), so three more icons fit.

Until 10/12/2026 these were grey metal discs cut from two icon boards Sol generated
(07/10 and 08/10/2026, kept outside the repository) by `scripts/wheel_icons.py`,
removed then (it is in git history); `--style grey` draws grey discs in the settings
icons' hand, not those boards.
