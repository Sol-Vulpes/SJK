//! The effects gallery (`docs/sjk-ui.md`, "Effects"): `ui_effectsGallery` shows the SJK
//! UI's flourishes ([`crate::menu::sjk::effects`]) side by side over the darkened screen,
//! each in its own numbered area laid out by hand, so Sol can pick the ones the real
//! menus get ("1, 4 and 6"). Two pages of eight: 1 to 8 here, 9 to 16 ([`page_two`]);
//! Tab, Q and E or the page buttons switch. No real menu uses them yet. Space holds them
//! all still, as `ui_effects 0` would, to compare; Escape (or Close) ends it.
//!
//! The pointer drives the ones that answer it; only the off-screen shots, which have no
//! pointer, move a made-up one over them ([`Card::hover`]).

use crate::menu::sjk::effects;
use crate::menu::sjk::{Frame, TextTarget, color, key_hint, key_hint_width, kit, text};
use crate::menu_widgets::{MenuCanvas, TextFamily};
use crate::tile_shine::{Hover, HoverEase};
use sjk_ui::{DrawCommand, FontWeight, InputEvent, TextAlign, UiEventKind};
use std::time::Instant;
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

/// Console command that opens the gallery.
pub(crate) const COMMAND: &str = "ui_effectsGallery";
/// [`COMMAND`] as the console matches it: commands reach the client lowercased.
pub(crate) const COMMAND_MATCH: &str = "ui_effectsgallery";
pub(crate) const HELP: &str =
    "Show the SJK UI's effects side by side, numbered, to pick the ones menus get";

const CLOSE_TOKEN: u16 = 1;
/// The page buttons' tokens: this one for the first page, the next for the second.
const PAGE_TOKEN: u16 = 2;
/// The page buttons, left of Close: their width and gap.
const PAGE_WIDTH: f32 = 120.0;
const PAGE_GAP: f32 = 12.0;

mod page_two;

/// Which eight the gallery shows.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Page {
    /// 1 to 8, the first round.
    #[default]
    One,
    /// 9 to 16, the second.
    Two,
}

impl Page {
    const ALL: [Page; 2] = [Page::One, Page::Two];

    fn label(self) -> &'static str {
        match self {
            Page::One => "1 to 8",
            Page::Two => "9 to 16",
        }
    }

    fn other(self) -> Self {
        match self {
            Page::One => Page::Two,
            Page::Two => Page::One,
        }
    }
}

/// The areas: four across, two down, each this size, from (`LEFT`, `TOP`).
const LEFT: f32 = 100.0;
const TOP: f32 = 170.0;
const AREA_WIDTH: f32 = 400.0;
const AREA_HEIGHT: f32 = 380.0;
const GAP: f32 = 40.0;
const AREA_RADIUS: f32 = 14.0;
/// Inside an area: the margin, the label's line and the description's.
const INSET: f32 = 20.0;
const LABEL_HEIGHT: f32 = 40.0;
const NOTE_HEIGHT: f32 = 44.0;
/// The close button and the keys' line, as on the other screens.
const CLOSE_WIDTH: f32 = 150.0;
const BUTTON_HEIGHT: f32 = 46.0;
const KEYS_Y: f32 = 992.0;
const KEYS_RIGHT: f32 = 1824.0;
/// The text reveal replays every this many milliseconds here, so it can be watched.
const REVEAL_LOOP_MS: u64 = 4_000;

/// One area of the gallery: its number, name and what it shows.
struct Entry {
    number: &'static str,
    name: &'static str,
    note: &'static str,
}

/// The areas in order, left to right then down; the eighth shows some together.
const ENTRIES: [Entry; 8] = [
    Entry {
        number: "1",
        name: "Lamp",
        note: "A bright line and a cone of light over a title",
    },
    Entry {
        number: "2",
        name: "Meteors",
        note: "Thin streaks crossing an area, faint stars",
    },
    Entry {
        number: "3",
        name: "Spotlight",
        note: "A soft light under the pointer, the edge lit",
    },
    Entry {
        number: "4",
        name: "Moving border",
        note: "A light running round the focused button",
    },
    Entry {
        number: "5",
        name: "Text reveal",
        note: "A title fading in word by word (replays)",
    },
    Entry {
        number: "6",
        name: "Sparkles",
        note: "Small stars twinkling in and out",
    },
    Entry {
        number: "7",
        name: "Tilt",
        note: "A tile leaning to the pointer in perspective",
    },
    Entry {
        number: "1+4+5+6",
        name: "Together",
        note: "A title spot with several at once",
    },
];

/// What the player chose in the gallery.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Choice {
    Close,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) card: Card,
    /// The gallery opened the game menu, which goes with it.
    opened_menu: bool,
}

pub(crate) struct Card {
    wanted: bool,
    /// Shown this frame.
    open: bool,
    /// When it opened, the effects' clock.
    opened: Option<Instant>,
    /// Seconds to show instead of the clock's, for shots.
    clock: Option<f32>,
    /// The pointer, window pixels, while over the window.
    pointer: Option<[f32; 2]>,
    /// The pointer-driven tiles' hovers, keyed by their numbers.
    hovers: HoverEase,
    /// The page on show.
    page: Page,
    /// The last press: where (window pixels) and when (the effects' clock).
    press: Option<([f32; 2], f32)>,
    /// Page two's shimmer button's sweep.
    shimmer: crate::menu::sjk::effects::elements::Shimmer,
    ui: MenuCanvas,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            wanted: false,
            open: false,
            opened: None,
            clock: None,
            pointer: None,
            hovers: HoverEase::default(),
            page: Page::One,
            press: None,
            shimmer: Default::default(),
            ui: {
                // Each flourish shows alone here, by the gallery's own hand.
                let mut ui = MenuCanvas::with_capacities(96, 64, 256);
                ui.flourish.keep_kit_still();
                ui
            },
        }
    }
}

/// Frame rectangle of area `index` (0 to 7).
fn area(index: usize) -> [f32; 4] {
    let column = (index % 4) as f32;
    let row = (index / 4) as f32;
    [
        LEFT + column * (AREA_WIDTH + GAP),
        TOP + row * (AREA_HEIGHT + GAP),
        AREA_WIDTH,
        AREA_HEIGHT,
    ]
}

/// The part of area `index` its effect shows in, under the label and over the note.
fn stage(index: usize) -> [f32; 4] {
    let [x, y, width, height] = area(index);
    [
        x + INSET,
        y + LABEL_HEIGHT + 8.0,
        width - INSET * 2.0,
        height - LABEL_HEIGHT - NOTE_HEIGHT - 8.0,
    ]
}

/// A made-up pointer drifting over a tile (-1 to 1 each way), for the off-screen shots.
fn drifting(seconds: f32) -> [f32; 2] {
    [(seconds * 0.8).sin() * 0.7, (seconds * 1.1).cos() * 0.55]
}

impl Card {
    pub(crate) fn show(&mut self) {
        self.wanted = true;
        self.opened = Some(Instant::now());
    }

    /// Whether the gallery has something to show.
    pub(crate) fn wants(&self) -> bool {
        self.wanted
    }

    pub(crate) fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Show the effects at `seconds` after opening, for a shot.
    #[cfg(test)]
    pub(crate) fn set_clock_for_shot(&mut self, seconds: f32) {
        self.clock = Some(seconds);
    }

    /// Show `page`, for a shot.
    #[cfg(test)]
    pub(crate) fn set_page(&mut self, page: Page) {
        self.page = page;
    }

    /// Whether this is an off-screen shot, which has no pointer and a set clock.
    fn shot(&self) -> bool {
        self.clock.is_some()
    }

    /// Tile `key`'s hover at `rect` (window pixels): the pointer's, eased; in a shot, the
    /// made-up pointer `script` (-1 to 1 each way over the tile) held fully.
    fn hover(
        &mut self,
        key: usize,
        rect: sjk_ui::Rect,
        seconds: f32,
        script: [f32; 2],
    ) -> Option<Hover> {
        if self.shot() {
            return Some(Hover {
                at: script,
                hold: 1.0,
            });
        }
        self.hovers.update(key, rect, self.pointer, seconds)
    }

    /// Escape, Enter or Backspace close; Space holds the effects still or lets them move
    /// again; every other key is swallowed while it shows.
    pub(crate) fn handle_key(&mut self, event: &KeyEvent) -> Option<Choice> {
        if event.state != ElementState::Pressed || event.repeat {
            return None;
        }
        let PhysicalKey::Code(code) = event.physical_key else {
            return None;
        };
        self.key(code)
    }

    fn key(&mut self, code: KeyCode) -> Option<Choice> {
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape | KeyCode::Backspace => {
                Some(self.close())
            }
            KeyCode::Tab => {
                self.page = self.page.other();
                None
            }
            KeyCode::KeyQ | KeyCode::PageUp => {
                self.page = Page::One;
                None
            }
            KeyCode::KeyE | KeyCode::PageDown => {
                self.page = Page::Two;
                None
            }
            KeyCode::Space => {
                effects::hold_still(effects::enabled());
                None
            }
            _ => None,
        }
    }

    pub(crate) fn handle_pointer(&mut self, event: InputEvent) -> Option<Choice> {
        match event {
            InputEvent::PointerPress { position: at, .. } => {
                self.pointer = Some([at.x, at.y]);
                self.press = Some(([at.x, at.y], self.seconds()));
            }
            InputEvent::PointerMove(at) | InputEvent::PointerRelease { position: at, .. } => {
                self.pointer = Some([at.x, at.y])
            }
            InputEvent::PointerLeave => self.pointer = None,
            _ => {}
        }
        let event = self.ui.pointer(event)?;
        if event.kind != UiEventKind::Activate {
            return None;
        }
        match event.token {
            Some(CLOSE_TOKEN) => Some(self.close()),
            Some(token) => {
                if let Some(page) = token
                    .checked_sub(PAGE_TOKEN)
                    .and_then(|index| Page::ALL.get(usize::from(index)))
                {
                    self.page = *page;
                }
                None
            }
            None => None,
        }
    }

    fn close(&mut self) -> Choice {
        self.wanted = false;
        effects::hold_still(false);
        Choice::Close
    }

    pub(crate) fn draw_list(&self) -> &sjk_ui::DrawList {
        self.ui.draw_list()
    }

    fn seconds(&self) -> f32 {
        self.clock.unwrap_or_else(|| {
            self.opened
                .map_or(0.0, |opened| opened.elapsed().as_secs_f32())
        })
    }

    /// Draw the gallery over the whole frame.
    pub(crate) fn append(&mut self, target: TextTarget<'_>, viewport: [f32; 2]) {
        let frame = Frame::new(viewport);
        let s = frame.s;
        let seconds = self.seconds();
        let millis = (seconds * 1_000.0) as u64;
        let ui = &mut self.ui;
        ui.begin_transparent(viewport);
        kit::scrim(ui, viewport);
        text(
            ui,
            TextFamily::Display,
            format_args!("UI EFFECTS"),
            frame.rect(LEFT, 40.0, 900.0, 30.0),
            22.0 * s,
            color::gold_bright(),
            FontWeight::Semibold,
            TextAlign::Start,
        );
        text(
            ui,
            TextFamily::Display,
            format_args!("Effects gallery"),
            frame.rect(LEFT, 72.0, 900.0, 48.0),
            36.0 * s,
            color::text(),
            FontWeight::Semibold,
            TextAlign::Start,
        );
        let state = if !effects::setting_on() {
            "off (ui_effects 0): each area shows its still fallback"
        } else if effects::enabled() {
            "on"
        } else {
            "held still (Space): each area shows its still fallback"
        };
        text(
            ui,
            TextFamily::Body,
            format_args!("Pick by number. None is in a real menu yet. Effects {state}."),
            frame.rect(LEFT, 122.0, 1400.0, 28.0),
            18.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Start,
        );
        match self.page {
            Page::One => self.page_one(&frame, seconds, millis),
            Page::Two => self.page_two(&frame, seconds, millis),
        }
        let ui = &mut self.ui;
        // The foot: close, and the keys.
        let right = LEFT + 4.0 * AREA_WIDTH + 3.0 * GAP;
        kit::button(
            ui,
            &frame,
            [right - CLOSE_WIDTH, 40.0, CLOSE_WIDTH, BUTTON_HEIGHT],
            "Close",
            true,
            true,
            false,
            CLOSE_TOKEN,
        );
        for (index, page) in Page::ALL.into_iter().enumerate() {
            let x = right
                - CLOSE_WIDTH
                - 28.0
                - (Page::ALL.len() - index) as f32 * (PAGE_WIDTH + PAGE_GAP)
                + PAGE_GAP;
            let look = if page == self.page {
                kit::Look::Current
            } else {
                kit::Look::Plain
            };
            kit::look_button(
                ui,
                &frame,
                [x, 40.0, PAGE_WIDTH, BUTTON_HEIGHT],
                page.label(),
                None,
                look,
                false,
                PAGE_TOKEN + index as u16,
            );
        }
        let [right, keys_y] = frame.point(KEYS_RIGHT, KEYS_Y);
        let gap = 18.0 * s;
        let page = key_hint_width(&["Tab"], "page", s);
        let still = key_hint_width(&["Space"], "hold still", s);
        let close = key_hint_width(&["Esc"], "close", s);
        let x = right - page - still - close - gap * 2.0;
        let x = key_hint(ui, &["Tab"], "page", x, keys_y, s);
        let x = key_hint(ui, &["Space"], "hold still", x + gap, keys_y, s);
        key_hint(ui, &["Esc"], "close", x + gap, keys_y, s);
        ui.finish(CLOSE_TOKEN);
        target.append(&self.ui, viewport);
    }
}

impl Card {
    /// The first page: 1 to 8.
    fn page_one(&mut self, frame: &Frame, seconds: f32, millis: u64) {
        for (index, entry) in ENTRIES.iter().enumerate() {
            area_frame(&mut self.ui, frame, index, entry);
        }
        // 3 and 7 answer the pointer: their hovers first.
        let tile = spot_tile();
        let spot_window = frame.rect(tile[0], tile[1], tile[2], tile[3]);
        let spot = self.hover(0, spot_window, seconds, drifting(seconds));
        let tilt = tilt_tile();
        let tilt_window = frame.rect(tilt[0], tilt[1], tilt[2], tilt[3]);
        let lean = self.hover(1, tilt_window, seconds, drifting(seconds * 0.8));
        let ui = &mut self.ui;
        // 1: the lamp over a title.
        let [x, y, width, height] = stage(0);
        effects::lamp(ui, frame, [x, y, width, height], 58.0, 130.0, seconds);
        title(ui, frame, [x, y + 80.0, width, 50.0], "Sun JK", 40.0);
        caption(
            ui,
            frame,
            [x, y + 132.0, width, 26.0],
            "Play     Servers     Settings",
        );
        // 2: meteors over an area, a word in it.
        let [x, y, width, height] = stage(1);
        effects::meteors(ui, frame, [x, y, width, height], seconds);
        title(
            ui,
            frame,
            [x, y + height * 0.5 - 25.0, width, 50.0],
            "Servers",
            34.0,
        );
        // 3: the spotlight over a tile.
        tile_plate(ui, frame, tile, "Collection", "Hover me");
        if let Some(held) = spot {
            let [across, down] = held.light();
            effects::spotlight(
                ui,
                frame,
                tile,
                AREA_RADIUS,
                [
                    spot_window.x + across * spot_window.width,
                    spot_window.y + down * spot_window.height,
                ],
                held.hold,
                seconds,
            );
        }
        // 4: the moving border round a button.
        let [x, y, width, height] = stage(3);
        let button = [
            x + (width - 240.0) * 0.5,
            y + height * 0.5 - 28.0,
            240.0,
            56.0,
        ];
        kit::button(ui, frame, button, "Play", false, true, true, u16::MAX);
        effects::moving_border(ui, frame, button, 28.0, seconds);
        // 5: the text reveal, replaying.
        let [x, y, width, height] = stage(4);
        effects::reveal(
            ui,
            frame,
            "Welcome back to the Sun",
            [x, y + height * 0.5 - 25.0, width, 50.0],
            32.0,
            color::text(),
            millis % REVEAL_LOOP_MS,
        );
        // 6: sparkles over an area, a word in it.
        let [x, y, width, height] = stage(5);
        effects::sparkles(ui, frame, [x, y, width, height], seconds);
        title(
            ui,
            frame,
            [x, y + height * 0.5 - 25.0, width, 50.0],
            "Mythical",
            34.0,
        );
        // 7: the tilt of a tile.
        let pushed = effects::push_tilt(ui, tilt_window, lean);
        tile_plate(ui, frame, tilt, "Kyber", "Leans to the pointer");
        effects::pop_tilt(ui, pushed);
        // 8: together, a title spot: the lamp, sparkles, the reveal and a button.
        let [x, y, width, height] = stage(7);
        effects::sparkles(ui, frame, [x, y, width, 150.0], seconds);
        effects::lamp(ui, frame, [x, y, width, height], 40.0, 120.0, seconds);
        effects::reveal(
            ui,
            frame,
            "Sun JK",
            [x, y + 62.0, width, 50.0],
            40.0,
            color::text(),
            millis % REVEAL_LOOP_MS,
        );
        let button = [x + (width - 200.0) * 0.5, y + height - 70.0, 200.0, 50.0];
        kit::button(ui, frame, button, "Play", false, true, true, u16::MAX - 1);
        effects::moving_border(ui, frame, button, 25.0, seconds);
    }
}

/// The spotlight's tile, in area 3.
fn spot_tile() -> [f32; 4] {
    let [x, y, width, height] = stage(2);
    [x + 20.0, y + 16.0, width - 40.0, height - 32.0]
}

/// The tilt's tile, in area 7.
fn tilt_tile() -> [f32; 4] {
    let [x, y, width, height] = stage(6);
    [x + 50.0, y + 26.0, width - 100.0, height - 52.0]
}

/// Area `index`'s ground, edge, number, name and note.
fn area_frame(ui: &mut MenuCanvas, frame: &Frame, index: usize, entry: &Entry) {
    let [x, y, width, height] = area(index);
    let s = frame.s;
    let list = ui.draw_list_mut();
    let _ = list.push(DrawCommand::RoundedRect {
        rect: frame.rect(x, y, width, height),
        radius: AREA_RADIUS * s,
        color: color::alpha(color::space(), 0.72),
    });
    let _ = list.push(DrawCommand::Border {
        rect: frame.rect(x, y, width, height),
        radius: AREA_RADIUS * s,
        width: s,
        color: color::alpha(color::holo(), 0.28),
    });
    let number_width = crate::text::display_width(entry.number, 22.0) + 14.0;
    text(
        ui,
        TextFamily::Display,
        format_args!("{}", entry.number),
        frame.rect(x + INSET, y + 12.0, number_width + 10.0, 28.0),
        22.0 * s,
        color::gold_bright(),
        FontWeight::Semibold,
        TextAlign::Start,
    );
    text(
        ui,
        TextFamily::Display,
        format_args!("{}", entry.name),
        frame.rect(
            x + INSET + number_width,
            y + 12.0,
            width - INSET * 2.0 - number_width,
            28.0,
        ),
        22.0 * s,
        color::text(),
        FontWeight::Semibold,
        TextAlign::Start,
    );
    text(
        ui,
        TextFamily::Body,
        format_args!("{}", entry.note),
        frame.rect(
            x + INSET,
            y + height - NOTE_HEIGHT + 6.0,
            width - INSET * 2.0,
            26.0,
        ),
        15.0 * s,
        color::muted(),
        FontWeight::Regular,
        TextAlign::Start,
    );
}

/// A title centred over `rect` (frame pixels).
fn title(
    ui: &mut MenuCanvas,
    frame: &Frame,
    [x, y, width, height]: [f32; 4],
    words: &str,
    size: f32,
) {
    text(
        ui,
        TextFamily::Display,
        format_args!("{words}"),
        frame.rect(x, y, width, height),
        size * frame.s,
        color::text(),
        FontWeight::Semibold,
        TextAlign::Center,
    );
}

/// A muted line centred over `rect` (frame pixels).
fn caption(ui: &mut MenuCanvas, frame: &Frame, [x, y, width, height]: [f32; 4], words: &str) {
    text(
        ui,
        TextFamily::Body,
        format_args!("{words}"),
        frame.rect(x, y, width, height),
        16.0 * frame.s,
        color::muted(),
        FontWeight::Regular,
        TextAlign::Center,
    );
}

/// A tile at `rect` (frame pixels): glass, an amber edge, a title and a line under it.
fn tile_plate(ui: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], name: &str, line: &str) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let list = ui.draw_list_mut();
    let _ = list.push(DrawCommand::RoundedRect {
        rect: frame.rect(x, y, width, height),
        radius: AREA_RADIUS * s,
        color: color::glass(),
    });
    let _ = list.push(DrawCommand::Border {
        rect: frame.rect(x, y, width, height),
        radius: AREA_RADIUS * s,
        width: s,
        color: color::alpha(color::holo(), 0.4),
    });
    title(
        ui,
        frame,
        [x, y + height * 0.5 - 34.0, width, 44.0],
        name,
        30.0,
    );
    caption(ui, frame, [x, y + height * 0.5 + 12.0, width, 24.0], line);
}

impl crate::GpuState {
    /// `ui_effectsGallery`: show the gallery, over the game menu when on a map.
    pub(crate) fn ui_effects_gallery_command(&mut self) -> Result<Vec<String>, String> {
        if let Some(console) = &mut self.console {
            console.set_open(false);
        }
        let menu_visible = self
            .client_menu
            .as_ref()
            .is_some_and(crate::menu::ClientMenu::is_visible);
        if !menu_visible && self.live_session.is_some() && !self.game_menu {
            self.release_pointer();
            self.game_menu = true;
            self.game_menu_page = crate::ingame_menu::Page::Main;
            self.game_menu_row = 0;
            self.ui_effects_gallery.opened_menu = true;
        }
        self.ui_effects_gallery.card.show();
        self.sync_cursor_policy();
        Ok(Vec::new())
    }

    /// Whether the gallery shows this frame: asked for, and the player on a menu or the
    /// game menu with nothing else over it. `covered` is another card or the console.
    pub(crate) fn prepare_ui_effects_gallery(&mut self, covered: bool) -> bool {
        let menu_visible = self
            .client_menu
            .as_ref()
            .is_some_and(crate::menu::ClientMenu::is_visible);
        let console_open = self
            .console
            .as_ref()
            .is_some_and(crate::console::ViewerConsole::is_open);
        let open = self.ui_effects_gallery.card.wants()
            && (menu_visible || self.game_menu)
            && !covered
            && !console_open
            && !self.text_dialog.is_open()
            && self.world_load_task.is_none()
            && self.world_install_task.is_none()
            && !self.pending_map_reload;
        self.ui_effects_gallery.card.set_open(open);
        open
    }

    /// Draw the gallery. It darkens everything, so every font batch appended before it
    /// is dropped (text draws above all shapes).
    pub(crate) fn append_ui_effects_gallery(&mut self, viewport: [f32; 2]) {
        self.text_vertices.clear();
        self.classic_text_vertices.clear();
        self.game_fonts.clear_text();
        let target = crate::ingame_menu::sjk_view::text_target(
            &mut self.game_fonts,
            &mut self.text_vertices,
            &self.ui_font,
        );
        self.ui_effects_gallery.card.append(target, viewport);
    }

    /// Back to play when the gallery opened the game menu for itself.
    pub(crate) fn ui_effects_gallery_choice(&mut self, choice: Option<Choice>) {
        if choice.is_some() && std::mem::take(&mut self.ui_effects_gallery.opened_menu) {
            self.game_menu = false;
            self.sync_cursor_policy();
        }
    }
}

#[cfg(test)]
#[path = "ui_effects_cost_test.rs"]
mod cost_test;

#[cfg(test)]
mod tests {
    #[test]
    fn the_console_finds_the_command_lowercased() {
        assert_eq!(super::COMMAND.to_ascii_lowercase(), super::COMMAND_MATCH);
    }

    use super::*;

    #[test]
    fn the_close_keys_end_the_gallery_and_space_holds_the_effects() {
        let mut card = Card::default();
        card.show();
        assert_eq!(card.key(KeyCode::KeyA), None);
        assert!(card.wants());
        let moving = effects::enabled();
        assert_eq!(card.key(KeyCode::Space), None);
        assert!(!effects::enabled());
        assert_eq!(card.key(KeyCode::Escape), Some(Choice::Close));
        assert!(!card.wants());
        // Closing lets them move again.
        assert_eq!(effects::enabled(), moving);
    }

    #[test]
    fn tab_q_and_e_switch_the_pages() {
        let mut card = Card::default();
        card.show();
        assert_eq!(card.page, Page::One);
        assert_eq!(card.key(KeyCode::Tab), None);
        assert_eq!(card.page, Page::Two);
        assert_eq!(card.key(KeyCode::Tab), None);
        assert_eq!(card.page, Page::One);
        card.key(KeyCode::KeyE);
        assert_eq!(card.page, Page::Two);
        card.key(KeyCode::KeyQ);
        assert_eq!(card.page, Page::One);
        assert!(card.wants());
    }

    /// The second page's tiles stay inside their areas.
    #[test]
    fn the_second_pages_tiles_are_inside_their_areas() {
        let inside = |[x, y, w, h]: [f32; 4], [sx, sy, sw, sh]: [f32; 4]| {
            x >= sx && y >= sy && x + w <= sx + sw && y + h <= sy + sh
        };
        assert!(inside(page_two::glow_tile(), stage(0)));
        for index in 0..3 {
            assert!(inside(page_two::focus_tile(index), stage(5)), "{index}");
        }
        assert!(crate::menu::sjk::effects::elements::dock_width(6) + 20.0 < stage(6)[2]);
    }

    /// The areas are fixed, inside the 16:9 frame, apart, and clear of the keys' line.
    #[test]
    fn the_areas_are_apart_and_on_the_frame() {
        for index in 0..ENTRIES.len() {
            let [x, y, width, height] = area(index);
            assert!(x >= 0.0 && x + width <= 1920.0, "{index}");
            assert!(y >= 150.0 && y + height < KEYS_Y - 10.0, "{index}");
            for other in index + 1..ENTRIES.len() {
                let [ox, oy, ow, oh] = area(other);
                let apart = x + width <= ox || ox + ow <= x || y + height <= oy || oy + oh <= y;
                assert!(apart, "{index} and {other}");
            }
        }
        let [x, y, width, height] = stage(2);
        let [tx, ty, tw, th] = spot_tile();
        assert!(tx >= x && ty >= y && tx + tw <= x + width && ty + th <= y + height);
    }
}
