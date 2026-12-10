//! The effects gallery's second page, 9 to 16: whole elements that answer the pointer or
//! move with a purpose ([`crate::menu::sjk::effects::elements`]), after Sol's picks from
//! the first (10/12/2026: the lamp, spotlight, moving border, reveal and tilt yes, the
//! meteors and sparkles no). Same areas as the first page.

use super::{AREA_RADIUS, Card, Entry, area_frame, caption, stage, tile_plate, title};
use crate::menu::sjk::effects::{self, elements};
use crate::menu::sjk::{Frame, color, kit};
use elements::{DockIcon, Ticker};
use sjk_ui::{DrawCommand, SHIMMER_SWEEP};

/// The areas in order, left to right then down.
pub(super) const ENTRIES: [Entry; 8] = [
    Entry {
        number: "9",
        name: "Glowing edge",
        note: "A tile's edge lit where the pointer is nearest",
    },
    Entry {
        number: "10",
        name: "Shimmer",
        note: "A light sweeping across the button under the pointer",
    },
    Entry {
        number: "11",
        name: "Decrypt",
        note: "A title resolving out of changing glyphs (replays)",
    },
    Entry {
        number: "12",
        name: "Number ticker",
        note: "A value counting up to its new total",
    },
    Entry {
        number: "13",
        name: "Flip words",
        note: "One word of a line rolling to the next",
    },
    Entry {
        number: "14",
        name: "Focus cards",
        note: "The tiles the pointer is not on dimming",
    },
    Entry {
        number: "15",
        name: "Dock",
        note: "Icons growing near the pointer, a label over one",
    },
    Entry {
        number: "16",
        name: "Press",
        note: "Click: the button sinks, springs back and ripples",
    },
];

/// The decrypt replays every this many milliseconds.
const DECRYPT_LOOP_MS: u64 = 4_000;
/// The ticker: its first value, what each gain adds and how often one comes.
const TICKER_BASE: i64 = 12_480;
const TICKER_GAIN: i64 = 1_375;
const TICKER_EVERY_MS: u64 = 3_000;
/// The flip's line.
const FLIP_LEAD: &str = "Ready to";
const FLIP_WORDS: [&str; 4] = ["duel", "spar", "train", "explore"];
/// The focus cards' tiles: names and pictures (settings icons).
const FOCUS_TILES: [(&str, &str); 3] = [
    ("Sabers", "weapons"),
    ("Medals", "credits"),
    ("Kyber", "lighting"),
];
const FOCUS_WIDTH: f32 = 108.0;
const FOCUS_GAP: f32 = 18.0;
const FOCUS_LIFT: f32 = 0.04;
/// The dock's icons.
const DOCK: [DockIcon; 6] = [
    DockIcon {
        picture: "settings",
        label: "Settings",
    },
    DockIcon {
        picture: "camera",
        label: "Camera",
    },
    DockIcon {
        picture: "scoreboard",
        label: "Scores",
    },
    DockIcon {
        picture: "identity",
        label: "Identity",
    },
    DockIcon {
        picture: "sound",
        label: "Sound",
    },
    DockIcon {
        picture: "changelog",
        label: "News",
    },
];
/// The press's demo in a shot: a click this often, this far across the button.
const PRESS_EVERY: f32 = 1.3;
/// How far round the glowing edge's tile the pointer is still felt, frame pixels.
const GLOW_NEAR: f32 = 40.0;
/// Hover keys of this page's tiles, apart from the first page's.
const GLOW_KEY: usize = 9;
const FOCUS_KEY: usize = 14;
const DOCK_KEY: usize = 15;
/// Pointer tokens of this page's buttons (drawn, never chosen).
const SHIMMER_TOKEN: u16 = u16::MAX - 2;
const PRESS_TOKEN: u16 = u16::MAX - 3;

/// The glowing edge's tile, in area 9.
pub(super) fn glow_tile() -> [f32; 4] {
    let [x, y, width, height] = stage(0);
    [x + 20.0, y + 16.0, width - 40.0, height - 32.0]
}

/// A button of `width` by 56 in the middle of area `index`'s stage.
fn middle_button(index: usize, width: f32) -> [f32; 4] {
    let [x, y, w, h] = stage(index);
    [x + (w - width) * 0.5, y + h * 0.5 - 28.0, width, 56.0]
}

/// Focus card `index`'s tile, in area 14.
pub(super) fn focus_tile(index: usize) -> [f32; 4] {
    let [x, y, width, height] = stage(5);
    let row = FOCUS_TILES.len() as f32 * FOCUS_WIDTH + (FOCUS_TILES.len() - 1) as f32 * FOCUS_GAP;
    [
        x + (width - row) * 0.5 + index as f32 * (FOCUS_WIDTH + FOCUS_GAP),
        y + 34.0,
        FOCUS_WIDTH,
        height - 68.0,
    ]
}

impl Card {
    /// The second page: 9 to 16.
    pub(super) fn page_two(&mut self, frame: &Frame, seconds: f32, millis: u64) {
        let on = effects::enabled();
        for (index, entry) in ENTRIES.iter().enumerate() {
            area_frame(&mut self.ui, frame, index, entry);
        }
        // The pointer's answers first, then the drawing.
        let glow = glow_tile();
        let near = frame.rect(
            glow[0] - GLOW_NEAR,
            glow[1] - GLOW_NEAR,
            glow[2] + GLOW_NEAR * 2.0,
            glow[3] + GLOW_NEAR * 2.0,
        );
        let circling = [(seconds * 1.3).cos() * 0.9, (seconds * 1.3).sin() * 0.9];
        let glow_hover = self.hover(GLOW_KEY, near, seconds, circling);
        let shimmer = middle_button(1, 240.0);
        let shimmer_window = frame.rect(shimmer[0], shimmer[1], shimmer[2], shimmer[3]);
        let sweep = if self.shot() {
            Some(seconds % elements::SHIMMER_PERIOD)
        } else {
            let over = self
                .pointer
                .is_some_and(|[px, py]| shimmer_window.contains(sjk_ui::Vec2::new(px, py)));
            self.shimmer.update(over, seconds)
        };
        let mut holds = [0.0_f32; FOCUS_TILES.len()];
        for (index, hold) in holds.iter_mut().enumerate() {
            *hold = if self.shot() {
                let shown = (seconds * 0.9) as usize % FOCUS_TILES.len();
                if index == shown { 1.0 } else { 0.0 }
            } else {
                let [x, y, width, height] = focus_tile(index);
                let window = frame.rect(x, y, width, height);
                self.hovers
                    .update(FOCUS_KEY * 10 + index, window, self.pointer, seconds)
                    .map_or(0.0, |hover| hover.hold)
            };
        }
        let dock_stage = stage(6);
        let [dx, dy, dw, dh] = dock_stage;
        let dock_window = frame.rect(dx, dy, dw, dh);
        let dock_script = [(seconds * 0.9).sin() * 0.8, 0.5];
        let dock_pointer = self
            .hover(DOCK_KEY, dock_window, seconds, dock_script)
            .map(|hover| (dx + (hover.at[0] * 0.5 + 0.5) * dw, hover.hold));
        let press = middle_button(7, 220.0);
        let press_window = frame.rect(press[0], press[1], press[2], press[3]);
        let pressed = if self.shot() {
            Some((
                [
                    press_window.x + press_window.width * 0.3,
                    press_window.y + press_window.height * 0.6,
                ],
                (seconds % PRESS_EVERY) * 1_000.0,
            ))
        } else {
            self.press
                .filter(|(at, _)| press_window.contains(sjk_ui::Vec2::new(at[0], at[1])))
                .map(|(at, when)| (at, (seconds - when) * 1_000.0))
        };

        let ui = &mut self.ui;
        // 9: the glowing edge round a tile.
        tile_plate(ui, frame, glow, "Archive", "Bring the pointer near");
        if let Some(hover) = glow_hover {
            let [across, down] = hover.light();
            elements::glow_edge(
                ui,
                frame,
                glow,
                AREA_RADIUS,
                [near.x + across * near.width, near.y + down * near.height],
                hover.hold,
            );
        }
        // 10: the shimmer over the main button.
        kit::button(ui, frame, shimmer, "Play", true, true, false, SHIMMER_TOKEN);
        if let Some(into) = sweep.filter(|into| *into < SHIMMER_SWEEP) {
            elements::shimmer(ui, frame, shimmer, 28.0, into);
        }
        caption(
            ui,
            frame,
            [
                shimmer[0] - 40.0,
                shimmer[1] + 76.0,
                shimmer[2] + 80.0,
                24.0,
            ],
            "Rest the pointer on it",
        );
        // 11: the decrypt, replaying.
        let [x, y, width, height] = stage(2);
        elements::decrypt(
            ui,
            frame,
            "HOLOCRON DECODED",
            [x, y + height * 0.5 - 40.0, width, 50.0],
            34.0,
            color::text(),
            millis % DECRYPT_LOOP_MS,
        );
        caption(
            ui,
            frame,
            [x, y + height * 0.5 + 16.0, width, 24.0],
            "Season 2, twelve cards",
        );
        // 12: the ticker, a gain every few seconds.
        let [x, y, width, height] = stage(3);
        let step = millis / TICKER_EVERY_MS;
        let ticker = Ticker {
            from: TICKER_BASE + (step as i64 - 1) * TICKER_GAIN,
            to: TICKER_BASE + step as i64 * TICKER_GAIN,
            start: step * TICKER_EVERY_MS,
        };
        caption(
            ui,
            frame,
            [x, y + height * 0.5 - 70.0, width, 24.0],
            "CREDITS",
        );
        elements::ticker(
            ui,
            frame,
            &ticker,
            [x, y + height * 0.5 - 38.0, width, 64.0],
            52.0,
            millis,
        );
        // 13: flip words.
        let [x, y, width, height] = stage(4);
        elements::flip_words(
            ui,
            frame,
            FLIP_LEAD,
            &FLIP_WORDS,
            [x, y + height * 0.5 - 25.0, width, 50.0],
            34.0,
            millis,
        );
        // 14: focus cards.
        for (index, (name, picture)) in FOCUS_TILES.iter().enumerate() {
            let rect = focus_tile(index);
            let [x, y, width, height] = rect;
            let window = frame.rect(x, y, width, height);
            let (dim, lift) = if on {
                (
                    elements::focus_dim(index, &holds),
                    1.0 + FOCUS_LIFT * holds[index],
                )
            } else {
                (1.0, 1.0)
            };
            ui.push_opacity(dim);
            let pushed = elements::push_press(ui, window, lift);
            focus_card(
                ui,
                frame,
                rect,
                name,
                picture,
                if on { holds[index] } else { 0.0 },
            );
            effects::pop_tilt(ui, pushed);
            ui.pop_opacity();
        }
        // 15: the dock.
        caption(ui, frame, [dx, dy + 6.0, dw, 24.0], "Move along the row");
        let base = dy + dh * 0.5 + 64.0;
        let pill = [
            dx + 2.0,
            base - elements::DOCK_ICON - 12.0,
            dw - 4.0,
            elements::DOCK_ICON + 24.0,
        ];
        let list = ui.draw_list_mut();
        let _ = list.push(DrawCommand::RoundedRect {
            rect: frame.rect(pill[0], pill[1], pill[2], pill[3]),
            radius: 20.0 * frame.s,
            color: color::alpha(color::space(), 0.6),
        });
        let _ = list.push(DrawCommand::Border {
            rect: frame.rect(pill[0], pill[1], pill[2], pill[3]),
            radius: 20.0 * frame.s,
            width: frame.s,
            color: color::alpha(color::holo(), 0.3),
        });
        elements::dock(ui, frame, &DOCK, dx + dw * 0.5, base, dock_pointer);
        // 16: the press and its ripple.
        let scale = if on {
            elements::press_scale(pressed.map(|(_, since)| since))
        } else {
            1.0
        };
        let pushed = elements::push_press(ui, press_window, scale);
        kit::button(ui, frame, press, "Join", false, true, true, PRESS_TOKEN);
        effects::pop_tilt(ui, pushed);
        if let Some((at, since)) = pressed {
            elements::ripple(ui, frame, press, 28.0, at, since);
        }
        caption(
            ui,
            frame,
            [press[0] - 40.0, press[1] + 76.0, press[2] + 80.0, 24.0],
            "Click it",
        );
    }
}

/// A focus card at `rect` (frame pixels): its picture and name, its edge in gold as far
/// as the pointer holds it.
fn focus_card(
    ui: &mut crate::menu_widgets::MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    name: &str,
    picture: &str,
    hold: f32,
) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let window = frame.rect(x, y, width, height);
    let list = ui.draw_list_mut();
    let _ = list.push(DrawCommand::RoundedRect {
        rect: window,
        radius: 12.0 * s,
        color: color::glass(),
    });
    let _ = list.push(DrawCommand::Border {
        rect: window,
        radius: 12.0 * s,
        width: s,
        color: mix(
            color::alpha(color::holo(), 0.4),
            color::gold_bright(),
            hold.clamp(0.0, 1.0),
        ),
    });
    if let Some(picture) = crate::settings_icons::picture(picture) {
        let side = 52.0;
        let _ = list.push(picture.quad(frame.rect(
            x + (width - side) * 0.5,
            y + height * 0.5 - side - 4.0,
            side,
            side,
        )));
    }
    title(
        ui,
        frame,
        [x, y + height * 0.5 + 10.0, width, 34.0],
        name,
        22.0,
    );
}

/// `a` towards `b` by `t`, alpha too.
fn mix(a: sjk_ui::Color, b: sjk_ui::Color, t: f32) -> sjk_ui::Color {
    sjk_ui::Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}
