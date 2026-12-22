//! The blade shader loader (`docs/sjk-ui.md`, "Blade shader loader"): while some loaded
//! signature blades' shaders were never built on this PC, an SJK pop-up card over the
//! darkened main menu says so once a start, shows how many are loaded ("22/300 loaded")
//! and offers Load and Pause, so they are built here instead of while the player plays.
//!
//! Why: a blade's first build is the driver compiling it, 3.5 to 25 s, and blades not
//! built yet are built when first seen in a match, holding video memory and driver time
//! while the game plays (issue #509: frames stalled, games ended as hung). The loader
//! builds them one at a time with a rest between ([`crate::saber_gpu`]'s background
//! builder), only while the player chose Load and is in the menus: joining a game pauses
//! it. Built once, a shader comes from the pipeline cache the next start (well under
//! 0.1 s), so what is loaded is kept in `cache/blades-loaded.txt`, written when the
//! blades' cache file is saved with them in it; a cache the driver dropped (a driver
//! update, another card) or that was removed forgets it, and the card shows again.
//! Where the client keeps no cache of its own (DX12, GL, Metal: the driver's own) a
//! shader is noted as soon as it is built.

use crate::menu::sjk::{Frame, TextTarget, color, key_hint, key_hint_width, kit, text, wrap};
use crate::menu_widgets::{MenuCanvas, TextFamily};
use sjk_ui::{FontWeight, InputEvent, TextAlign, UiEventKind};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

/// The file in the cache folder naming the blades whose shaders are kept.
pub(crate) const FILE: &str = "blades-loaded.txt";
/// The file's first line.
const HEADER: &str = "# SJK: blade shaders kept in this PC's cache; delete to load them again";

/// The blades whose shaders this PC keeps, and the file they are written to.
struct Marker {
    path: PathBuf,
    /// Kept: in the file.
    kept: BTreeSet<String>,
    /// Built this run, not yet in a saved cache.
    unsaved: BTreeSet<String>,
    /// No cache of the client's own: noted as soon as built.
    direct: bool,
}

static MARKER: Mutex<Option<Marker>> = Mutex::new(None);
/// The player chose Load, and has not paused, closed the game or joined one since.
static LOADING: AtomicBool = AtomicBool::new(false);
/// The player chose Load this start (the card then says when all are loaded).
static STARTED: AtomicBool = AtomicBool::new(false);
/// The card was closed this start: it does not show again until the next.
static CLOSED: AtomicBool = AtomicBool::new(false);

fn marker() -> std::sync::MutexGuard<'static, Option<Marker>> {
    MARKER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The blade ids in the file's `text`.
fn parse(text: &str) -> BTreeSet<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// The file's text for `kept`.
fn render(kept: &BTreeSet<String>) -> String {
    let mut text = String::from(HEADER);
    text.push('\n');
    for id in kept {
        text.push_str(id);
        text.push('\n');
    }
    text
}

impl Marker {
    fn write(&self) {
        if let Err(error) =
            crate::pipeline_cache::write_atomic(&self.path, render(&self.kept).as_bytes())
        {
            crate::log::progress(format_args!(
                "blade shader loader: could not write {}: {error}",
                self.path.display()
            ));
        }
    }
}

/// Open the record in `folder` (the settings' `cache/`). `cache` is whether the blades'
/// pipeline cache kept what it was loaded from: `Some(false)` (empty: new, dropped by
/// the driver, too large) forgets the file, `None` is no cache of the client's own.
pub(crate) fn open(folder: &Path, cache: Option<bool>) {
    let path = folder.join(FILE);
    let kept = if cache == Some(false) {
        let _ = std::fs::remove_file(&path);
        BTreeSet::new()
    } else {
        std::fs::read_to_string(&path)
            .map(|text| parse(&text))
            .unwrap_or_default()
    };
    crate::log::progress(format_args!(
        "blade shader loader: {} blade shaders kept on this PC",
        kept.len()
    ));
    *marker() = Some(Marker {
        path,
        kept,
        unsaved: BTreeSet::new(),
        direct: cache.is_none(),
    });
}

/// Blade `id`'s shaders were built (or failed to: they never will).
pub(crate) fn built(id: &str) {
    let mut marker = marker();
    let Some(marker) = marker.as_mut() else {
        return;
    };
    if marker.kept.contains(id) {
        return;
    }
    if marker.direct {
        marker.kept.insert(id.to_owned());
        marker.write();
    } else {
        marker.unsaved.insert(id.to_owned());
    }
}

/// The blades built and not yet saved, taken before the blades' cache's data is read for
/// a save: what is built after is not in that data.
pub(crate) fn take_unsaved() -> BTreeSet<String> {
    marker()
        .as_mut()
        .map(|marker| std::mem::take(&mut marker.unsaved))
        .unwrap_or_default()
}

/// The blades' cache was saved with `ids` in it (`Some`), or could not be (`None`: they
/// wait for the next save).
pub(crate) fn saved(ids: BTreeSet<String>, ok: bool) {
    let mut marker = marker();
    let Some(marker) = marker.as_mut() else {
        return;
    };
    if !ok {
        marker.unsaved.extend(ids);
        return;
    }
    let before = marker.kept.len();
    marker.kept.extend(ids);
    if marker.kept.len() != before {
        marker.write();
    }
}

/// The blades' cache file was removed (over its size limit): nothing is kept.
pub(crate) fn cache_lost() {
    if let Some(marker) = marker().as_mut() {
        marker.kept.clear();
        let _ = std::fs::remove_file(&marker.path);
    }
}

/// How many of `ids` this PC keeps.
pub(crate) fn kept_of<'a>(ids: impl Iterator<Item = &'a str>) -> usize {
    match marker().as_ref() {
        Some(marker) => ids.filter(|id| marker.kept.contains(*id)).count(),
        None => 0,
    }
}

/// Whether this PC keeps blade `id`'s shaders.
pub(crate) fn kept(id: &str) -> bool {
    marker()
        .as_ref()
        .is_some_and(|marker| marker.kept.contains(id))
}

/// Whether the client keeps the record at all (not in tests or world shots).
fn active() -> bool {
    marker().is_some()
}

/// Whether the player chose Load and it runs.
pub(crate) fn loading() -> bool {
    LOADING.load(Ordering::Relaxed)
}

/// Joining a game pauses the loading ([`crate::saber_gpu::Runtime::leave_menu_builds`]).
pub(crate) fn pause() {
    LOADING.store(false, Ordering::Relaxed);
}

/// Load, Pause and Close.
const LOAD_TOKEN: u16 = 1;
const CLOSE_TOKEN: u16 = 2;

/// The card's left edge, top and width; it is as tall as what it holds.
const CARD_X: f32 = 560.0;
const CARD_TOP: f32 = 300.0;
const CARD_WIDTH: f32 = 800.0;
const MARGIN: f32 = 44.0;
const TEXT_X: f32 = CARD_X + MARGIN;
const TEXT_WIDTH: f32 = CARD_WIDTH - MARGIN * 2.0;
/// The progress bar under the headline.
const BAR_TOP: f32 = CARD_TOP + 126.0;
const BAR_HEIGHT: f32 = 10.0;
/// The explanation's first line, its step and most lines, and characters a line.
const BODY_TOP: f32 = BAR_TOP + 34.0;
const LINE: f32 = 28.0;
const LINES: usize = 7;
const LINE_CHARS: usize = 88;
/// The buttons along the card's foot, this far under the explanation.
const BUTTONS_GAP: f32 = 30.0;
const BUTTON_HEIGHT: f32 = 46.0;
/// The card's height, fixed as every SJK menu area is: room for the explanation's
/// [`LINES`], a gap and the status line, then the buttons.
const CARD_HEIGHT: f32 =
    BODY_TOP - CARD_TOP + (LINES + 2) as f32 * LINE + BUTTONS_GAP + BUTTON_HEIGHT + MARGIN;
const BUTTON_GAP: f32 = 14.0;
const LOAD_WIDTH: f32 = 170.0;
const CLOSE_WIDTH: f32 = 150.0;
/// The keys' line, as on the other screens.
const KEYS_Y: f32 = 992.0;
const KEYS_RIGHT: f32 = 1824.0;

/// What the player chose on the card.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Choice {
    /// Load, or Pause while loading.
    Toggle,
    Close,
}

/// What the card shows: `loaded` of `total` blades.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Progress {
    pub(crate) loaded: usize,
    pub(crate) total: usize,
}

impl Progress {
    fn done(self) -> bool {
        self.loaded >= self.total
    }
}

pub(crate) struct Card {
    /// Shown this frame.
    open: bool,
    /// The count it shows.
    progress: Progress,
    ui: MenuCanvas,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            open: false,
            progress: Progress::default(),
            ui: MenuCanvas::with_capacities(20, 240, 64),
        }
    }
}

/// Whether the card has something to show for `progress`: blades not loaded, or all
/// loaded after the player chose Load this start; never once closed this start.
fn wants(progress: Progress) -> bool {
    progress.total > 0
        && !CLOSED.load(Ordering::Relaxed)
        && (!progress.done() || STARTED.load(Ordering::Relaxed))
}

fn key(code: KeyCode) -> Option<Choice> {
    match code {
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => Some(Choice::Toggle),
        KeyCode::Escape | KeyCode::Backspace => Some(Choice::Close),
        _ => None,
    }
}

/// The headline, the explanation and the status line for `progress`, `loading` or not.
fn words(progress: Progress, loading: bool) -> (String, String, &'static str) {
    let Progress { loaded, total } = progress;
    if progress.done() {
        return (
            format!("All blade shaders loaded: {total}/{total}"),
            "They are kept on this PC, so they come in at once from now on, and this card \
             does not show again. If you set cg_stockBlades to 1 while they loaded, set it \
             back to 0 to see every player's blade."
                .to_owned(),
            "",
        );
    }
    (
        format!("Blade shaders: {loaded}/{total} loaded"),
        "Blade shaders not loaded yet are built while you play, the first time each blade \
         is seen, which can hold the game up for a moment then. You can load them here \
         in the main menu instead: it takes a few minutes the first time, and you can \
         pause at any time. Until all are loaded, use \
         cg_stockBlades 1 to draw other players' blades stock in games, then set it back \
         to 0."
            .to_owned(),
        if loading {
            "Loading, one at a time. The menu may stutter a little meanwhile."
        } else if loaded > 0 {
            "Paused. Joining a game pauses it too."
        } else {
            ""
        },
    )
}

impl Card {
    pub(crate) fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Enter or Space load or pause, Escape or Backspace close; every other key is
    /// swallowed while the card shows.
    pub(crate) fn handle_key(&mut self, event: &KeyEvent) -> Option<Choice> {
        if event.state != ElementState::Pressed || event.repeat {
            return None;
        }
        let PhysicalKey::Code(code) = event.physical_key else {
            return None;
        };
        key(code).filter(|choice| *choice == Choice::Close || !self.progress.done())
    }

    pub(crate) fn handle_pointer(&mut self, event: InputEvent) -> Option<Choice> {
        let event = self.ui.pointer(event)?;
        if event.kind != UiEventKind::Activate {
            return None;
        }
        match event.token {
            Some(LOAD_TOKEN) if !self.progress.done() => Some(Choice::Toggle),
            Some(CLOSE_TOKEN) => Some(Choice::Close),
            _ => None,
        }
    }

    pub(crate) fn draw_list(&self) -> &sjk_ui::DrawList {
        self.ui.draw_list()
    }

    /// Draw the card over the whole frame.
    fn append(&mut self, target: TextTarget<'_>, viewport: [f32; 2]) {
        let frame = Frame::new(viewport);
        let s = frame.s;
        let progress = self.progress;
        let loading = loading();
        let (headline, explanation, status) = words(progress, loading);
        let mut lines: Vec<&str> = wrap(&explanation, LINE_CHARS).take(LINES).collect();
        if !status.is_empty() {
            lines.push("");
            lines.push(status);
        }
        let buttons_y = CARD_TOP + CARD_HEIGHT - MARGIN - BUTTON_HEIGHT;
        let ui = &mut self.ui;
        ui.begin_transparent(viewport);
        kit::scrim(ui, viewport);
        kit::card(ui, &frame, [CARD_X, CARD_TOP, CARD_WIDTH, CARD_HEIGHT]);
        text(
            ui,
            TextFamily::Display,
            format_args!("Blade shaders"),
            frame.rect(TEXT_X, CARD_TOP + 30.0, TEXT_WIDTH, 30.0),
            22.0 * s,
            color::gold_bright(),
            FontWeight::Semibold,
            TextAlign::Start,
        );
        text(
            ui,
            TextFamily::Display,
            format_args!("{headline}"),
            frame.rect(TEXT_X, CARD_TOP + 66.0, TEXT_WIDTH, 48.0),
            36.0 * s,
            color::text(),
            FontWeight::Semibold,
            TextAlign::Start,
        );
        let ratio = if progress.total == 0 {
            0.0
        } else {
            progress.loaded as f32 / progress.total as f32
        };
        kit::progress(ui, &frame, [TEXT_X, BAR_TOP, TEXT_WIDTH, BAR_HEIGHT], ratio);
        let status_line = lines.len() - 1;
        for (index, line) in lines.iter().enumerate() {
            let status_shown = !status.is_empty() && index == status_line;
            text(
                ui,
                TextFamily::Body,
                format_args!("{line}"),
                frame.rect(TEXT_X, BODY_TOP + index as f32 * LINE, TEXT_WIDTH, LINE),
                18.0 * s,
                if status_shown {
                    color::gold_bright()
                } else {
                    color::muted()
                },
                FontWeight::Regular,
                TextAlign::Start,
            );
        }
        let right = CARD_X + CARD_WIDTH - MARGIN;
        let done = progress.done();
        let mut close_right = right;
        if !done {
            kit::button(
                ui,
                &frame,
                [right - LOAD_WIDTH, buttons_y, LOAD_WIDTH, BUTTON_HEIGHT],
                if loading { "Pause" } else { "Load" },
                true,
                true,
                false,
                LOAD_TOKEN,
            );
            close_right = right - LOAD_WIDTH - BUTTON_GAP;
        }
        kit::button(
            ui,
            &frame,
            [
                close_right - CLOSE_WIDTH,
                buttons_y,
                CLOSE_WIDTH,
                BUTTON_HEIGHT,
            ],
            "Close",
            done,
            true,
            false,
            CLOSE_TOKEN,
        );
        let [right, keys_y] = frame.point(KEYS_RIGHT, KEYS_Y);
        let close = key_hint_width(&["Esc"], "close", s);
        if done {
            key_hint(ui, &["Esc"], "close", right - close, keys_y, s);
        } else {
            let toggle_words = if loading { "pause" } else { "load" };
            let toggle = key_hint_width(&["Enter"], toggle_words, s);
            let x = right - close - toggle - 18.0 * s;
            let x = key_hint(ui, &["Enter"], toggle_words, x, keys_y, s);
            key_hint(ui, &["Esc"], "close", x + 18.0 * s, keys_y, s);
        }
        ui.finish(if done { CLOSE_TOKEN } else { LOAD_TOKEN });
        target.append(&self.ui, viewport);
    }
}

impl crate::GpuState {
    /// Ask for the blades' shaders while the player chose Load, and whether the card shows
    /// this frame: blades to load, the player on the main menu with nothing else over it.
    /// `covered` is another card or the console.
    pub(crate) fn prepare_blade_loader_card(&mut self, covered: bool) -> bool {
        if !active() {
            return false;
        }
        // In a game it neither shows nor loads (joining paused it), and once closed with
        // nothing loading there is nothing to count: no work in those frames.
        if self.live_session.is_some() || (CLOSED.load(Ordering::Relaxed) && !loading()) {
            self.blade_loader_card.set_open(false);
            return false;
        }
        if loading() {
            self.saber_gpu.loader_ask();
        }
        let (loaded, total) = self.saber_gpu.loader_count();
        let progress = Progress { loaded, total };
        if loading() && progress.done() {
            LOADING.store(false, Ordering::Relaxed);
            crate::log::progress(format_args!(
                "blade shader loader: all {total} blade shaders loaded"
            ));
        }
        self.blade_loader_card.progress = progress;
        let main_menu = self
            .client_menu
            .as_ref()
            .is_some_and(|menu| menu.is_visible() && menu.on_main_menu());
        let console_open = self
            .console
            .as_ref()
            .is_some_and(crate::console::ViewerConsole::is_open);
        let open = wants(progress)
            && main_menu
            && !covered
            && !console_open
            && !self.text_dialog.is_open()
            && self.world_load_task.is_none()
            && self.world_install_task.is_none();
        self.blade_loader_card.set_open(open);
        open
    }

    /// Draw the card. It darkens everything, so every font batch appended before it is
    /// dropped (text draws above all shapes).
    pub(crate) fn append_blade_loader_card(&mut self, viewport: [f32; 2]) {
        self.text_vertices.clear();
        self.classic_text_vertices.clear();
        self.game_fonts.clear_text();
        let target = crate::ingame_menu::sjk_view::text_target(
            &mut self.game_fonts,
            &mut self.text_vertices,
            &self.ui_font,
        );
        self.blade_loader_card.append(target, viewport);
    }

    /// Act on the player's choice on the card.
    pub(crate) fn blade_loader_choice(&mut self, choice: Option<Choice>) {
        match choice {
            Some(Choice::Toggle) if loading() => {
                LOADING.store(false, Ordering::Relaxed);
                self.saber_gpu.loader_pause();
                self.blade_stills.forget_build_asks();
                crate::log::progress(format_args!("blade shader loader: paused"));
            }
            Some(Choice::Toggle) => {
                LOADING.store(true, Ordering::Relaxed);
                STARTED.store(true, Ordering::Relaxed);
                crate::log::progress(format_args!("blade shader loader: loading"));
            }
            // Closed while loading, it goes on in the menus until a game is joined.
            Some(Choice::Close) => CLOSED.store(true, Ordering::Relaxed),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_round_trips_and_skips_its_header() {
        let kept: BTreeSet<String> = ["saber_sun", "saber_moon"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let text = render(&kept);
        assert!(text.starts_with("# SJK"));
        assert_eq!(parse(&text), kept);
        assert_eq!(parse("\n  saber_sun \n#x\n"), parse("saber_sun"));
    }

    #[test]
    fn enter_loads_or_pauses_and_escape_closes() {
        assert_eq!(key(KeyCode::Enter), Some(Choice::Toggle));
        assert_eq!(key(KeyCode::Space), Some(Choice::Toggle));
        assert_eq!(key(KeyCode::Escape), Some(Choice::Close));
        assert_eq!(key(KeyCode::KeyA), None);
    }

    #[test]
    fn the_words_count_the_blades_and_give_the_tip() {
        let (headline, words, status) = words(
            Progress {
                loaded: 22,
                total: 300,
            },
            true,
        );
        assert_eq!(headline, "Blade shaders: 22/300 loaded");
        assert!(words.contains("cg_stockBlades 1"), "{words}");
        assert!(words.contains("main menu"), "{words}");
        assert!(status.starts_with("Loading"));
        let paused = super::words(
            Progress {
                loaded: 22,
                total: 300,
            },
            false,
        );
        assert!(paused.2.starts_with("Paused"));
        let (done, words, status) = super::words(
            Progress {
                loaded: 300,
                total: 300,
            },
            false,
        );
        assert_eq!(done, "All blade shaders loaded: 300/300");
        assert!(words.contains("back to 0"), "{words}");
        assert!(status.is_empty());
        assert!(
            headline.is_ascii() && words.is_ascii(),
            "the menu font draws bytes"
        );
    }

    #[test]
    fn a_card_with_every_blade_kept_does_not_show() {
        assert!(!wants(Progress {
            loaded: 0,
            total: 0
        }));
        assert!(wants(Progress {
            loaded: 3,
            total: 4
        }));
        // All loaded at start: no card (STARTED is only set by Load).
        if !STARTED.load(Ordering::Relaxed) {
            assert!(!wants(Progress {
                loaded: 4,
                total: 4
            }));
        }
    }
}
