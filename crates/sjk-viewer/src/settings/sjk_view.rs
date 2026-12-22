//! The settings rows as the SJK UI draws them (`docs/sjk-ui.md`, Settings):
//! the categories down a lit rail on the left, the open category's rows in the
//! middle under their sub-headings, the focused setting explained in a column
//! on the right, the search at the top. The rows are a classic+ panel's
//! ([`super::ClassicRows`]), so search, lists, defaults and typed numbers work
//! as they do there; only the drawing and the frame differ.
//!
//! Positions are pixels of the SJK UI's 16:9 frame ([`Frame`]).

use super::classic_view::{
    CLASSIC_SCROLL_TOKEN, CLASSIC_SCROLLBAR_TOKEN, DROPDOWN_BASE, MAX_SEGMENTS, RowControl,
    choice_label, group_icon, segment_choices, switch_text_on,
};
use super::help;
use super::*;
use crate::menu::classic::panel::{CHROME_BASE, SEARCH_TOKEN};
use crate::menu::sjk::{
    Frame, SEARCH_PILL, SearchPill, TextTarget, color, fade_across, key_hint, key_hint_width, kit,
    text, wrap,
};
use crate::menu_widgets::{MenuCanvas, TextFamily};
use crate::sjk_chat_look::Measure;
use crate::text::TextFace;
use sjk_ui::{Color, DrawCommand, FontWeight, TextAlign};
use std::time::Instant;

/// The categories down the rail, as the menu lists them: each one's name and
/// settings icon (`settings_icons`), and the one on show (none while a search
/// shows its results).
pub(crate) struct Rail<'a> {
    pub(crate) categories: &'a [(&'a str, &'a str)],
    pub(crate) current: Option<usize>,
    /// Where the way back leads: "Main menu", or "Game menu" over a match.
    pub(crate) back: &'a str,
    /// The mode shown, whose segment the top bar lights.
    pub(crate) mode: super::mode::SettingsMode,
    /// The category that is Key bindings and how many of them the search typed
    /// matches, shown as a gold count after its name; `None` when none match.
    pub(crate) keys_found: Option<(usize, usize)>,
}

/// The back key's target, as the settings form's back cap.
const BACK_TOKEN: u16 = 900;
/// The top bar's Changed chip, and the line under an empty search offering the
/// key bindings it found: clear of the panel's own tokens (500 to 915; First setup's
/// pop-up, which draws neither, has 914 and 920 on).
pub(super) const CHANGED_TOKEN: u16 = 916;
pub(super) const FIND_KEYS_TOKEN: u16 = 917;
/// The gap between the Changed chip and the Simple and Advanced segments.
const CHIP_GAP: f32 = 16.0;

/// The search pill (`menu::sjk::top_bar`'s).
const SEARCH: [f32; 4] = SEARCH_PILL;
/// Where the Simple and Advanced segments end, left of the search.
const MODES_RIGHT: f32 = SEARCH[0] - 28.0;
/// The rail's line, its first category's top and the step between them.
const RAIL_X: f32 = 96.0;
const RAIL_TOP: f32 = 210.0;
const CATEGORY_STEP: f32 = 60.0;
const CATEGORY_HEIGHT: f32 = 52.0;
const CATEGORY_WIDTH: f32 = 330.0;
/// The rows' column, the top of its first line, a line's height (a row or a
/// sub-heading) and how many lines show before it scrolls.
pub(crate) const ROWS_X: f32 = 470.0;
pub(crate) const ROWS_WIDTH: f32 = 800.0;
pub(crate) const ROWS_TOP: f32 = 176.0;
pub(crate) const LINE: f32 = 56.0;
pub(crate) const VISIBLE: usize = 14;
/// A row's name starts here; its control ends at [`CONTROL_RIGHT`] and starts
/// no further left than [`CONTROL_LEFT`]; the reset arrow is centred after it.
pub(crate) const LABEL_X: f32 = ROWS_X + 22.0;
pub(crate) const CONTROL_RIGHT: f32 = ROWS_X + ROWS_WIDTH - 44.0;
pub(super) const CONTROL_LEFT: f32 = CONTROL_RIGHT - 330.0;
/// How wide a row's name may run, clear of its control.
const NAME_COLUMN: f32 = CONTROL_LEFT - LABEL_X - 30.0;
const RESET_X: f32 = ROWS_X + ROWS_WIDTH - 22.0;
/// A field's width, a slider's track and its number.
const FIELD_WIDTH: f32 = 230.0;
/// A chat kind's preview button (`chat_sounds.rs`): under half a field, a word wide.
const PREVIEW_WIDTH: f32 = 120.0;
const TRACK_WIDTH: f32 = 212.0;
/// Room for a number and its unit ("100%", "19:30", "-180\u{b0}", "25 ms").
const NUMBER_WIDTH: f32 = 64.0;
const TRACK_X: f32 = CONTROL_RIGHT - NUMBER_WIDTH - 18.0 - TRACK_WIDTH;
/// A colour row's swatch, centred left of its slider's track.
const SWATCH_X: f32 = TRACK_X - 28.0;
/// An open list's rows, and the lowest it reaches.
const LIST_ROW: f32 = 40.0;
const LIST_BOTTOM: f32 = KEYS_Y - 16.0;
/// The detail column.
pub(crate) const DETAIL_X: f32 = 1360.0;
pub(crate) const DETAIL_TOP: f32 = 190.0;
pub(crate) const DETAIL_WIDTH: f32 = 464.0;
/// The keys' line at the bottom.
pub(crate) const KEYS_Y: f32 = 992.0;

/// A row's name: its size, and the room between its last letter and the
/// changed dot.
/// How much of a control shows while its setting has no effect ([`super::requires`]).
const IDLE_OPACITY: f32 = 0.4;
/// A sub-heading's picture, across.
const HEADING_ICON: f32 = 32.0;
/// Milliseconds between two headings of a page starting to appear.
const HEADING_STAGGER_MS: u64 = 140;
const NAME_SIZE: f32 = 19.0;
/// A search's result: how far its name rises to make room for where it lives
/// under it, and that line's size.
const PLACE_RISE: f32 = 9.0;
const PLACE_SIZE: f32 = 14.0;
/// How many characters of a sentence under a row fit a line of the rows' column.
const NOTE_CHARS: usize = 104;
const DOT_GAP: f32 = 8.0;

/// Where the changed dot's centre goes after a row's name, `label`, drawn from
/// `x` in a column `column` wide (frame pixels): [`DOT_GAP`] after its last
/// letter as `measure` finds it drawn (the player's text size and spacing, at
/// `frame`'s scale), or after the column's end when the name fills it, as the
/// renderer then cuts it short there.
pub(crate) fn changed_dot_x(
    frame: &Frame,
    measure: &Measure<'_>,
    label: &str,
    x: f32,
    column: f32,
) -> f32 {
    let s = frame.s.max(f32::EPSILON);
    let ink = measure.ink_width(label, NAME_SIZE * s, TextFace::Regular) / s;
    x + ink.min(column) + DOT_GAP + kit::CHANGED_DOT_RADIUS
}

/// A row's name, `label`, from `x` on the line whose middle is `middle`, cut
/// short past `column` (frame pixels), white when `focused`; when `changed`,
/// the gold dot after it ([`changed_dot_x`]), level with its letters' middle
/// as [`text`] centres them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn row_name(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    measure: &Measure<'_>,
    label: &str,
    x: f32,
    middle: f32,
    column: f32,
    focused: bool,
    changed: bool,
) {
    text(
        canvas,
        TextFamily::Body,
        format_args!("{label}"),
        frame.rect(x, middle - 14.0, column, 28.0),
        NAME_SIZE * frame.s,
        if focused {
            Color::new(1.0, 1.0, 1.0, 1.0)
        } else {
            color::alpha(color::text(), 0.88)
        },
        FontWeight::Regular,
        TextAlign::Start,
    );
    if changed {
        let dot = changed_dot_x(frame, measure, label, x, column);
        kit::changed_dot(canvas, frame, dot, middle);
    }
}

impl SettingsMenu {
    /// Draw the open panel rows as the SJK UI's Settings screen, with `rail`'s
    /// categories, at `reveal` opacity.
    pub(crate) fn append_sjk(
        &mut self,
        target: TextTarget<'_>,
        viewport: [f32; 2],
        reveal: f32,
        rail: &Rail<'_>,
    ) {
        let frame = Frame::new(viewport);
        if self.wheel.is_open() {
            self.sjk_controls = None;
            self.append_wheel_sjk(target, viewport, reveal, rail);
            return;
        }
        // A held slider over a match: the rest of the screen fades away
        // (`slider_peek`), its row stays.
        let peek = self.peek_world.then(|| self.peek.show(Instant::now()));
        self.peek_draw = peek
            .flatten()
            .filter(|(row, _)| *row < self.rows().len() && self.shows(*row));
        let rest = self.peek_draw.map_or(1.0, |(_, faded)| 1.0 - faded);
        self.ui.begin_transparent(viewport);
        self.ui.push_opacity(reveal);
        self.ui.push_opacity(rest);
        backdrop(&mut self.ui, viewport);
        self.top_bar(&frame, rail.back, rail.mode);
        draw_rail(&mut self.ui, &frame, rail);
        self.ui.pop_opacity();
        let measure = target.body_measure();
        let slots = self.sjk_rows(&frame, &measure, VISIBLE, LIST_BOTTOM);
        self.ui.push_opacity(rest);
        self.sjk_detail(&frame, rail);
        self.sjk_keys(&frame);
        self.sjk_dropdown(&frame, &slots, VISIBLE, LIST_BOTTOM);
        self.ui.pop_opacity();
        self.ui.pop_opacity();
        self.peek_draw = None;
        self.ui.finish(self.selected as u16);
        target.append(&self.ui, viewport);
        self.sjk_controls = Some(frame.point(CONTROL_LEFT, 0.0)[0]);
    }

    /// The way back (to `back`), the screen's name, the modes (`mode` lit)
    /// and the search.
    fn top_bar(&mut self, frame: &Frame, back: &str, mode: super::mode::SettingsMode) {
        let found = (!self.search.trim().is_empty()).then(|| {
            self.classic
                .as_ref()
                .map_or(0, |classic| classic.rows().count())
        });
        top_bar(
            &mut self.ui,
            frame,
            back,
            &self.search,
            self.searching,
            "Find a setting",
            found,
            mode,
        );
        // The Changed chip, left of the modes: every setting moved from its
        // default, lit while that list shows; none when nothing changed.
        let showing = search::asks_changed(&self.search);
        if self.changed > 0 || showing {
            let modes = super::mode::SettingsMode::ALL.map(super::mode::SettingsMode::label);
            let label = format!("Changed {}", self.changed);
            kit::segments(
                &mut self.ui,
                frame,
                MODES_RIGHT - kit::segments_width(&modes) - CHIP_GAP,
                SEARCH[1] + SEARCH[3] * 0.5,
                &[label.as_str()],
                if showing { 0 } else { usize::MAX },
                false,
                CHANGED_TOKEN,
            );
        }
    }

    /// The rows on show, at most `visible` lines of them, and their controls,
    /// those under the open list (which ends above `list_bottom`) left out;
    /// returns each shown row's line top. `measure` measures their names.
    pub(super) fn sjk_rows(
        &mut self,
        frame: &Frame,
        measure: &Measure<'_>,
        visible: usize,
        list_bottom: f32,
    ) -> Vec<(usize, f32)> {
        let s = frame.s;
        let lines: Vec<Line> = match &mut self.classic {
            Some(classic) => {
                classic.visible = visible;
                classic.first = classic.first.min(classic.max_first());
                // Where the track lies across a row, for the pointer.
                classic.slider_span = ((TRACK_X - ROWS_X) / ROWS_WIDTH, TRACK_WIDTH / ROWS_WIDTH);
                classic.lines.clone()
            }
            None => Vec::new(),
        };
        let first = self.classic.as_ref().map_or(0, |classic| classic.first);
        let shown = first..lines.len().min(first + visible);
        // A page newly shown: its headings appear one after another (not while a
        // search is typed, whose lines change with every key).
        let page = (
            lines.len(),
            lines.iter().find_map(|line| match line {
                Line::Heading(heading) => Some(heading.as_ptr() as usize),
                _ => None,
            }),
        );
        let now = crate::menu::sjk::effects::live::millis();
        let since_page = match self.headings_shown {
            Some((shown_page, at)) if shown_page == page || !self.search.trim().is_empty() => {
                now.saturating_sub(at)
            }
            _ => {
                self.headings_shown = Some((page, now));
                0
            }
        };
        let mut headings_drawn = 0_u64;
        if lines.len() > visible {
            self.ui.scroll_region(
                CLASSIC_SCROLL_TOKEN,
                frame.rect(ROWS_X, ROWS_TOP, ROWS_WIDTH, visible as f32 * LINE),
            );
        }
        if lines.is_empty() && search::asks_changed(&self.search) {
            text(
                &mut self.ui,
                TextFamily::Body,
                format_args!("Every setting is at its default."),
                frame.rect(LABEL_X, ROWS_TOP + 14.0, ROWS_WIDTH - 44.0, 28.0),
                19.0 * s,
                color::muted(),
                FontWeight::Regular,
                TextAlign::Start,
            );
        } else if lines.is_empty() && !self.search.trim().is_empty() {
            text(
                &mut self.ui,
                TextFamily::Body,
                format_args!("No setting matches \u{201c}{}\u{201d}.", self.search.trim()),
                frame.rect(LABEL_X, ROWS_TOP + 14.0, ROWS_WIDTH - 44.0, 28.0),
                19.0 * s,
                color::muted(),
                FontWeight::Regular,
                TextAlign::Start,
            );
            // Players look for keys here ("bind", "lowjump", an action's name): say
            // where they are, and when some match, show them on Enter or a click.
            let keys = match self.elsewhere {
                0 => "Looking for a key? Keys are set in Key bindings, on the left.".to_owned(),
                1 => "1 key binding matches: Enter or click to see it in Key bindings.".to_owned(),
                count => {
                    format!(
                        "{count} key bindings match: Enter or click to see them in Key bindings."
                    )
                }
            };
            text(
                &mut self.ui,
                TextFamily::Body,
                format_args!("{keys}"),
                frame.rect(LABEL_X, ROWS_TOP + 50.0, ROWS_WIDTH - 44.0, 28.0),
                17.0 * s,
                if self.elsewhere > 0 {
                    color::gold_bright()
                } else {
                    color::alpha(color::muted(), 0.8)
                },
                FontWeight::Regular,
                TextAlign::Start,
            );
            if self.elsewhere > 0 {
                self.ui.hit_region(
                    FIND_KEYS_TOKEN,
                    frame.rect(ROWS_X, ROWS_TOP + 40.0, ROWS_WIDTH, 48.0),
                );
            }
        }
        // An open list hides the controls of the rows under it: text draws
        // over every shape, so the list could not.
        let covered = self.list_rect(&lines[shown.clone()], list_bottom);
        let mut slots = Vec::with_capacity(visible);
        // The heading over the first line shown, scrolled out of view or not: a
        // search's results under "Best matches" name their whole place.
        let mut heading = lines[..shown.start]
            .iter()
            .rev()
            .find_map(|line| match line {
                Line::Heading(heading) => Some(*heading),
                _ => None,
            });
        // The row under the pointer sits on the hover backdrop, sliding from row to row.
        let mut backdrop = kit::Backdrop::begin(&self.ui, ROWS_BACKDROP, 10.0);
        for (index, line) in lines[shown.clone()].iter().enumerate() {
            if let Line::Heading(name) = *line {
                heading = Some(name);
            }
            let top = ROWS_TOP + index as f32 * LINE;
            if let Line::Row(row) = *line {
                backdrop.item_chosen(
                    &self.ui,
                    [ROWS_X, top, ROWS_WIDTH, LINE],
                    row as u16,
                    row == self.selected,
                );
            }
            // While a slider peeks, every line but its row fades.
            let faded = self
                .peek_draw
                .filter(|(peeking, _)| *line != Line::Row(*peeking))
                .map(|(_, faded)| 1.0 - faded);
            if let Some(opacity) = faded {
                self.ui.push_opacity(opacity);
            }
            match *line {
                Line::Heading(heading) => {
                    // Its picture first ([`super::section_icons`]), then its name.
                    let picture =
                        super::section_icons::of(heading).and_then(crate::settings_icons::picture);
                    let indent = if picture.is_some() {
                        HEADING_ICON + 10.0
                    } else {
                        0.0
                    };
                    if let Some(picture) = picture {
                        let _ = self.ui.draw_list_mut().push(picture.quad(frame.rect(
                            ROWS_X,
                            top + 36.0 - HEADING_ICON * 0.5,
                            HEADING_ICON,
                            HEADING_ICON,
                        )));
                    }
                    kit::heading_revealed(
                        &mut self.ui,
                        frame,
                        ROWS_X + indent,
                        top + 36.0,
                        ROWS_WIDTH - indent,
                        heading,
                        since_page.saturating_sub(headings_drawn * HEADING_STAGGER_MS),
                    );
                    headings_drawn += 1;
                }
                Line::Note(note) => {
                    // What the row above does, in up to two lines under its name.
                    for (index, words) in wrap(note, NOTE_CHARS).take(2).enumerate() {
                        text(
                            &mut self.ui,
                            TextFamily::Body,
                            format_args!("{words}"),
                            frame.rect(LABEL_X, top + index as f32 * 22.0, ROWS_WIDTH - 44.0, 22.0),
                            15.0 * s,
                            color::muted(),
                            FontWeight::Regular,
                            TextAlign::Start,
                        );
                    }
                }
                Line::Row(row) => {
                    slots.push((row, top));
                    let open = self.dropdown.as_ref().is_some_and(|open| open.row == row);
                    let under_list = covered.is_some_and(|list| list_covers(list, top, open));
                    let place = self.place_line(row, heading == Some(search::BEST));
                    self.sjk_row(frame, measure, row, top, under_list, place.as_deref());
                }
            }
            if faded.is_some() {
                self.ui.pop_opacity();
            }
        }
        backdrop.finish(&mut self.ui, frame);
        if let Some((_, faded)) = self.peek_draw {
            self.ui.push_opacity(1.0 - faded);
        }
        if lines.len() > visible {
            self.ui.sjk_scrollbar(
                CLASSIC_SCROLLBAR_TOKEN,
                frame.rect(
                    ROWS_X + ROWS_WIDTH + 14.0,
                    ROWS_TOP,
                    4.0,
                    visible as f32 * LINE,
                ),
                first,
                visible,
                lines.len(),
            );
        }
        if self.peek_draw.is_some() {
            self.ui.pop_opacity();
        }
        slots
    }

    /// Where a search's result `row` lives, for the small line under its name
    /// ([`search::place`]): its category and section when it is listed under
    /// `best` matches, else its section alone (its category heads it), and nothing
    /// outside a search or for a row whose category says it all.
    fn place_line(&self, row: usize, best: bool) -> Option<String> {
        if self.section != Section::Search {
            return None;
        }
        match search::place(row)? {
            (group, Some(section)) if best => Some(format!("{group} \u{203a} {section}")),
            (group, None) if best => Some(group.to_owned()),
            (_, section) => section.map(str::to_owned),
        }
    }

    /// Row `row` on the line whose top is `top`: its band when focused, its
    /// name (with `place` under it, small, for a search's result), the changed
    /// dot, its control (left out `under_list`) and the reset arrow.
    fn sjk_row(
        &mut self,
        frame: &Frame,
        measure: &Measure<'_>,
        row: usize,
        top: f32,
        under_list: bool,
        place: Option<&str>,
    ) {
        let Some(setting) = self.rows().get(row).copied() else {
            return;
        };
        let focused = row == self.selected;
        let middle = top + LINE * 0.5;
        // The chosen row's band, eased in and out (the one under the pointer sits on the
        // hover backdrop, `sjk_rows`).
        kit::band_eased(
            &mut self.ui,
            frame,
            [ROWS_X, top, ROWS_WIDTH, LINE],
            row as u16,
            focused,
        );
        let (label, _) = help::classic_label(setting.cvar, crate::terms::say_static(setting.label));
        let changed = self
            .defaults
            .get(row)
            .is_some_and(|default| default.changed);
        // A search's result: its name a little higher, where it lives under it.
        let name_middle = if place.is_some() {
            middle - PLACE_RISE
        } else {
            middle
        };
        row_name(
            &mut self.ui,
            frame,
            measure,
            label,
            LABEL_X,
            name_middle,
            NAME_COLUMN,
            focused,
            changed,
        );
        if let Some(place) = place {
            text(
                &mut self.ui,
                TextFamily::Body,
                format_args!("{place}"),
                frame.rect(LABEL_X, name_middle + 10.0, NAME_COLUMN, 20.0),
                PLACE_SIZE * frame.s,
                color::alpha(color::holo(), if focused { 0.95 } else { 0.7 }),
                FontWeight::Regular,
                TextAlign::Start,
            );
        }
        self.ui
            .hit_region(row as u16, frame.rect(ROWS_X, top, ROWS_WIDTH, LINE));
        if !under_list {
            // A setting with no effect right now is dimmed; it still works.
            let idle = self.idle.get(row).is_some_and(Option::is_some);
            if idle {
                self.ui.push_opacity(IDLE_OPACITY);
            }
            self.sjk_control(frame, row, setting, middle, focused);
            if idle {
                self.ui.pop_opacity();
            }
        }
        if focused && changed {
            kit::reset(
                &mut self.ui,
                frame,
                RESET_X,
                middle,
                RowControl::Reset(row).token(),
            );
        }
    }

    /// Row `row`'s control, centred on `middle`.
    fn sjk_control(
        &mut self,
        frame: &Frame,
        row: usize,
        setting: Setting,
        middle: f32,
        focused: bool,
    ) {
        let value = self.values.get(row).cloned().unwrap_or_default();
        let field = [
            CONTROL_RIGHT - FIELD_WIDTH,
            middle - kit::CONTROL_HEIGHT * 0.5,
            FIELD_WIDTH,
            kit::CONTROL_HEIGHT,
        ];
        match setting.kind() {
            ValueKind::Bool => {
                kit::switch_for(
                    &mut self.ui,
                    frame,
                    CONTROL_RIGHT,
                    middle,
                    switch_text_on(&value),
                    focused,
                    Some(row as u16),
                );
            }
            ValueKind::Integer { .. } | ValueKind::Float { .. } => {
                // The track as the setting lays its range out, the default marked
                // on it, and the number in the setting's unit ([`super::present`]).
                let ratio = super::present::track(&setting, &value);
                let default = self
                    .defaults
                    .get(row)
                    .and_then(|default| default.text.as_deref())
                    .filter(|default| default.trim().parse::<f64>().is_ok())
                    .map(|default| super::present::track(&setting, default));
                let shown = super::present::number(setting.cvar, &value);
                self.sjk_slider(frame, row, middle, ratio, default, &shown, focused);
                // A row whose value is a colour shows it by its slider.
                if let Some(colour) = crate::menu::sjk::theme::row_swatch(setting.cvar, &value) {
                    kit::swatch(&mut self.ui, frame, SWATCH_X, middle, colour);
                }
            }
            // A number with named stops: a field that opens their list, or the
            // number being typed ("Custom...", or a digit typed on the row).
            ValueKind::Stops { .. } => {
                if self.numeric.as_ref().is_some_and(|edit| edit.row == row) {
                    self.sjk_typed_number(frame, row, middle, "", focused);
                } else {
                    let open = self.dropdown.as_ref().is_some_and(|open| open.row == row);
                    kit::field(
                        &mut self.ui,
                        frame,
                        field,
                        format_args!("{}", super::present::value(&setting, &value)),
                        focused || open,
                        true,
                    );
                }
            }
            kind if segment_choices(kind).is_some() => {
                let values = segment_choices(kind).unwrap_or_default();
                let current = values
                    .iter()
                    .position(|candidate| candidate.eq_ignore_ascii_case(&value))
                    .unwrap_or(0);
                let labels: [&str; MAX_SEGMENTS] = std::array::from_fn(|index| {
                    values
                        .get(index)
                        .map_or("", |v| choice_label(setting.cvar, v))
                });
                kit::segments(
                    &mut self.ui,
                    frame,
                    CONTROL_RIGHT,
                    middle,
                    &labels[..values.len()],
                    current,
                    focused,
                    RowControl::Segment { row, index: 0 }.token(),
                );
            }
            // A chat kind's preview: a button that plays its chosen sound.
            ValueKind::SoundPreview => kit::button(
                &mut self.ui,
                frame,
                [
                    CONTROL_RIGHT - PREVIEW_WIDTH,
                    middle - kit::CONTROL_HEIGHT * 0.5,
                    PREVIEW_WIDTH,
                    kit::CONTROL_HEIGHT,
                ],
                &value,
                false,
                true,
                focused,
                row as u16,
            ),
            // It opens a page: no list drops from it.
            ValueKind::IdentityPage
            | ValueKind::ImportPage
            | ValueKind::AssetBrowser
            | ValueKind::ContentCard
            | ValueKind::HudEdit
            | ValueKind::Run
            | ValueKind::GameplayFps => kit::field(
                &mut self.ui,
                frame,
                field,
                format_args!("{}", shown_value(&value)),
                focused,
                false,
            ),
            ValueKind::Choice(_)
            | ValueKind::Live(_)
            | ValueKind::Resolution
            | ValueKind::DisplayMode
            | ValueKind::HudPicker
            | ValueKind::WheelPages
            | ValueKind::Quality => {
                let open = self.dropdown.as_ref().is_some_and(|open| open.row == row);
                kit::field(
                    &mut self.ui,
                    frame,
                    field,
                    format_args!(
                        "{}",
                        crate::menu::classic::view::Sentence(&shown_value(choice_label(
                            setting.cvar,
                            &value
                        )))
                    ),
                    focused || open,
                    true,
                );
            }
            ValueKind::Text => match self
                .editing
                .as_ref()
                .filter(|draft| draft.row == row)
                .map(|draft| draft.text.as_str())
            {
                Some(buffer) => {
                    kit::field(
                        &mut self.ui,
                        frame,
                        field,
                        format_args!("{buffer}_"),
                        true,
                        false,
                    );
                }
                None => {
                    kit::field(
                        &mut self.ui,
                        frame,
                        field,
                        format_args!("{value}"),
                        focused,
                        false,
                    );
                }
            },
        }
    }

    /// A slider's track, the mark of its default at `default` along it, its knob
    /// and its number as shown, `value` (or the number being typed).
    #[allow(clippy::too_many_arguments)]
    fn sjk_slider(
        &mut self,
        frame: &Frame,
        row: usize,
        middle: f32,
        ratio: f32,
        default: Option<f32>,
        value: &str,
        focused: bool,
    ) {
        if let Some(default) = default {
            kit::slider_mark(&mut self.ui, frame, TRACK_X, middle, TRACK_WIDTH, default);
        }
        kit::slider(
            &mut self.ui,
            frame,
            TRACK_X,
            middle,
            TRACK_WIDTH,
            ratio,
            focused,
        );
        self.sjk_typed_number(frame, row, middle, value, focused);
    }

    /// A number row's number at the right of its control, `value` as shown, or the
    /// number being typed in its place; a click on it opens the entry.
    fn sjk_typed_number(
        &mut self,
        frame: &Frame,
        row: usize,
        middle: f32,
        value: &str,
        focused: bool,
    ) {
        let s = frame.s;
        let number = frame.rect(
            CONTROL_RIGHT - NUMBER_WIDTH - 6.0,
            middle - 15.0,
            NUMBER_WIDTH + 6.0,
            30.0,
        );
        let edit = self.numeric.as_ref().filter(|edit| edit.row == row);
        self.ui.hit_region(
            crate::menu_widgets::numeric::VALUE_BASE + row as u16,
            edit.map_or(number, |edit| edit.sjk_field(number, s)),
        );
        match edit {
            Some(edit) => edit.draw_sjk(&mut self.ui, number, s),
            None => text(
                &mut self.ui,
                TextFamily::Display,
                format_args!("{}", shown_value(value)),
                number,
                21.0 * s,
                if focused {
                    color::text()
                } else {
                    color::alpha(color::text(), 0.9)
                },
                FontWeight::Regular,
                TextAlign::End,
            ),
        }
    }

    /// How much wider than its field the graphics preset list is (frame pixels).
    const PRESET_LIST_EXTRA: f32 = 150.0;

    /// Where the open list lies (frame pixels), when its row is among the
    /// lines shown, `lines`: under the row's field, or over it when it would
    /// pass `bottom` first.
    fn list_rect(&self, lines: &[Line], bottom: f32) -> Option<[f32; 4]> {
        let dropdown = self.dropdown.as_ref()?;
        let index = lines
            .iter()
            .position(|line| *line == Line::Row(dropdown.row))?;
        let middle = ROWS_TOP + index as f32 * LINE + LINE * 0.5;
        let height = 16.0 + dropdown.shown().len() as f32 * LIST_ROW;
        let below = middle + kit::CONTROL_HEIGHT * 0.5 + 6.0;
        let y = if below + height <= bottom {
            below
        } else {
            (middle - kit::CONTROL_HEIGHT * 0.5 - 6.0 - height).max(ROWS_TOP)
        };
        // The graphics presets' names are long ("Solar Renderer: Medium (recommended)"):
        // their list reaches further left than the field.
        let width = match self.rows().get(dropdown.row).map(|row| row.kind()) {
            Some(ValueKind::Quality) => FIELD_WIDTH + Self::PRESET_LIST_EXTRA,
            _ => FIELD_WIDTH,
        };
        Some([CONTROL_RIGHT - width, y, width, height])
    }

    /// The open list, last so it takes the pointer over the rows, above
    /// `bottom`; a list whose row scrolled away (`slots` are the rows shown of
    /// at most `visible` lines) closes.
    pub(super) fn sjk_dropdown(
        &mut self,
        frame: &Frame,
        slots: &[(usize, f32)],
        visible: usize,
        bottom: f32,
    ) {
        let Some(dropdown) = &self.dropdown else {
            return;
        };
        if !slots.iter().any(|(row, _)| *row == dropdown.row) {
            self.dropdown = None;
            return;
        }
        let Some(classic) = &self.classic else {
            return;
        };
        let shown = &classic.lines[classic.first..classic.lines.len().min(classic.first + visible)];
        let Some(rect) = self.list_rect(shown, bottom) else {
            return;
        };
        let cvar = self.rows().get(dropdown.row).map_or("", |row| row.cvar);
        let shown = dropdown.shown();
        let labels: Vec<&str> = dropdown.picks[shown.clone()]
            .iter()
            .map(|pick| Self::pick_label(cvar, *pick))
            .collect();
        let marks: Vec<_> = dropdown.picks[shown.clone()]
            .iter()
            .map(|pick| Self::pick_mark(*pick))
            .collect();
        let highlighted = dropdown.highlighted.wrapping_sub(shown.start);
        let current = dropdown.current.wrapping_sub(shown.start);
        let scroll = (shown.start, dropdown.picks.len());
        kit::list_marked(
            &mut self.ui,
            frame,
            rect,
            LIST_ROW,
            &labels,
            &marks,
            highlighted,
            current,
            DROPDOWN_BASE,
            scroll,
            super::classic_view::DROPDOWN_BAR_TOKEN,
        );
    }

    /// The focused setting explained: its group's icon and name, what it does,
    /// then its default, range or choices, when a change applies, where a
    /// search found it and its console name.
    fn sjk_detail(&mut self, frame: &Frame, rail: &Rail<'_>) {
        let s = frame.s;
        let Some(setting) = self
            .shows(self.selected)
            .then(|| self.rows().get(self.selected).copied())
            .flatten()
        else {
            return;
        };
        let found_in = (self.section == Section::Search)
            .then(|| search::group(self.selected))
            .flatten();
        let icon = match found_in {
            Some(group) => group_icon(group),
            None => rail
                .current
                .and_then(|index| rail.categories.get(index))
                .map(|(_, icon)| *icon),
        };
        let (title, timing) = help::timing(crate::terms::say_static(setting.label));
        let title_x = DETAIL_X + if icon.is_some() { 58.0 } else { 0.0 };
        let title_lines: Vec<&str> = wrap(title, 24).take(2).collect();
        let title_height = title_lines.len().max(1) as f32 * 38.0;
        if let Some(texture) = icon.and_then(crate::settings_icons::texture) {
            let _ = self.ui.draw_list_mut().push(DrawCommand::TexturedQuad {
                rect: frame.rect(
                    DETAIL_X,
                    DETAIL_TOP + (title_height - 44.0) * 0.5,
                    44.0,
                    44.0,
                ),
                texture,
                color: Color::new(1.0, 1.0, 1.0, 1.0),
            });
        }
        for (index, line) in title_lines.iter().enumerate() {
            text(
                &mut self.ui,
                TextFamily::Display,
                format_args!("{line}"),
                frame.rect(
                    title_x,
                    DETAIL_TOP + index as f32 * 38.0,
                    DETAIL_X + DETAIL_WIDTH - title_x,
                    40.0,
                ),
                32.0 * s,
                color::text(),
                FontWeight::Regular,
                TextAlign::Start,
            );
        }
        let mut y = DETAIL_TOP + title_height + 22.0;
        if let Some(help) = help::help(setting.cvar) {
            for line in wrap(help, 44).take(9) {
                text(
                    &mut self.ui,
                    TextFamily::Body,
                    format_args!("{line}"),
                    frame.rect(DETAIL_X, y, DETAIL_WIDTH, 30.0),
                    19.0 * s,
                    color::alpha(color::text(), 0.86),
                    FontWeight::Regular,
                    TextAlign::Start,
                );
                y += 30.0;
            }
            y += 22.0;
        }
        if [
            crate::graphics_quality::ROW_NAME,
            crate::graphics_quality::RECOMMEND_COMMAND,
        ]
        .contains(&setting.cvar)
        {
            // What this PC's card is and runs, in the recommended preset's colour.
            let pick = crate::graphics_quality::recommended();
            let colour = pick.rating(crate::graphics_quality::card_mib()).color();
            for line in wrap(&crate::graphics_quality::card_words(), 44).take(5) {
                text(
                    &mut self.ui,
                    TextFamily::Body,
                    format_args!("{line}"),
                    frame.rect(DETAIL_X, y, DETAIL_WIDTH, 28.0),
                    17.0 * s,
                    colour,
                    FontWeight::Regular,
                    TextAlign::Start,
                );
                y += 28.0;
            }
            y += 18.0;
        }
        // What the setting needs before it does anything, in gold as a warning is.
        if let Some(rule) = self.idle.get(self.selected).copied().flatten() {
            let needs = format!(
                "Does nothing right now: it needs {}.",
                super::requires::wants(rule)
            );
            for line in wrap(&needs, 44).take(4) {
                text(
                    &mut self.ui,
                    TextFamily::Body,
                    format_args!("{line}"),
                    frame.rect(DETAIL_X, y, DETAIL_WIDTH, 28.0),
                    17.0 * s,
                    color::gold_bright(),
                    FontWeight::Regular,
                    TextAlign::Start,
                );
                y += 28.0;
            }
            y += 18.0;
        }
        if self.alpha && renderer_setting(setting.cvar) {
            for line in wrap(help::ALPHA_WARNING, 44).take(5) {
                text(
                    &mut self.ui,
                    TextFamily::Body,
                    format_args!("{line}"),
                    frame.rect(DETAIL_X, y, DETAIL_WIDTH, 28.0),
                    17.0 * s,
                    color::gold_bright(),
                    FontWeight::Regular,
                    TextAlign::Start,
                );
                y += 28.0;
            }
            y += 18.0;
        }
        let default = self
            .defaults
            .get(self.selected)
            .and_then(|default| default.text.clone());
        if let Some(default) = default {
            self.fact(
                frame,
                &mut y,
                "Default",
                format_args!(
                    "{}",
                    crate::menu::classic::view::Sentence(&shown_value(&super::present::value(
                        &setting,
                        choice_label(setting.cvar, &default)
                    )))
                ),
                color::text(),
            );
        }
        match setting.kind() {
            ValueKind::Integer { .. } | ValueKind::Float { .. } | ValueKind::Stops { .. } => {
                if let Some(range) = super::present::range(&setting) {
                    self.fact(
                        frame,
                        &mut y,
                        "Range",
                        format_args!("{range}"),
                        color::text(),
                    );
                }
            }
            ValueKind::Choice(choices) => {
                self.fact(
                    frame,
                    &mut y,
                    "Choices",
                    format_args!("{}", Choices(setting.cvar, choices)),
                    color::text(),
                );
            }
            _ => {}
        }
        if let Some(note) = timing.note() {
            let when = note.strip_prefix("applies ").unwrap_or(note);
            self.fact(
                frame,
                &mut y,
                "Applies",
                format_args!("{when}"),
                color::gold_bright(),
            );
        }
        if found_in.is_some()
            && let Some((group, section)) = search::place(self.selected)
        {
            match section {
                Some(section) => self.fact(
                    frame,
                    &mut y,
                    "In",
                    format_args!("{group} \u{203a} {section}"),
                    color::text(),
                ),
                None => self.fact(frame, &mut y, "In", format_args!("{group}"), color::text()),
            }
        }
        let source = match setting.kind() {
            ValueKind::WheelPages => "File",
            _ => "Console",
        };
        self.fact(
            frame,
            &mut y,
            source,
            format_args!("{}", setting.cvar),
            color::holo(),
        );
        if self.section == Section::Group(Group::Quick) {
            y += 18.0;
            for line in wrap(
                "Drop another client's .cfg file on the window to import its name, model, FOV and keys.",
                44,
            ) {
                text(
                    &mut self.ui,
                    TextFamily::Body,
                    format_args!("{line}"),
                    frame.rect(DETAIL_X, y, DETAIL_WIDTH, 26.0),
                    16.0 * s,
                    color::muted(),
                    FontWeight::Regular,
                    TextAlign::Start,
                );
                y += 26.0;
            }
        }
    }

    /// One fact of the detail column: `name` then `value`, at `y`, which moves
    /// on to the next line.
    fn fact(
        &mut self,
        frame: &Frame,
        y: &mut f32,
        name: &str,
        value: std::fmt::Arguments<'_>,
        colour: Color,
    ) {
        let s = frame.s;
        text(
            &mut self.ui,
            TextFamily::Body,
            format_args!("{name}"),
            frame.rect(DETAIL_X, *y, 110.0, 28.0),
            17.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Start,
        );
        text(
            &mut self.ui,
            TextFamily::Body,
            value,
            frame.rect(DETAIL_X + 110.0, *y, DETAIL_WIDTH - 110.0, 28.0),
            17.0 * s,
            colour,
            FontWeight::Regular,
            TextAlign::Start,
        );
        *y += 32.0;
    }

    /// The keys of what has the keyboard, right-aligned at the bottom.
    pub(super) fn sjk_keys(&mut self, frame: &Frame) {
        let s = frame.s;
        let mut keys: Vec<(&[&str], &str)> = Vec::with_capacity(5);
        if self.numeric.is_some() || self.editing.is_some() {
            keys.extend([(&["Enter"][..], "set"), (&["Esc"][..], "cancel")]);
        } else if self.dropdown.is_some() {
            keys.extend([
                (&["Up", "Down"][..], "choose"),
                (&["Enter"][..], "apply"),
                (&["Esc"][..], "keep"),
            ]);
        } else if self.searching {
            let enter = if self.keys_instead() {
                "key bindings"
            } else {
                "results"
            };
            keys.extend([(&["Enter"][..], enter), (&["Esc"][..], "clear")]);
        } else if self.keys_instead() {
            keys.extend([
                (&["Enter"][..], "key bindings"),
                (&["Esc"][..], "clear the search"),
            ]);
        } else {
            // First setup's pop-up with the keyboard in its field, or on a picture
            // button.
            if self.popup_on_field() {
                keys.push((&["Enter"][..], "next step"));
                keys.push((&["Down"][..], "choices"));
            } else if let Some(used) = self.popup_on_button() {
                keys.push((&["Left", "Right"][..], "choose"));
                keys.push((&["Enter"][..], if used { "next step" } else { "use" }));
            } else if let Some(setting) = self
                .rows()
                .get(self.selected)
                .filter(|_| self.shows(self.selected))
            {
                keys.push(match setting.kind() {
                    ValueKind::Bool => (&["Enter"][..], "switch"),
                    ValueKind::Choice(_)
                    | ValueKind::DisplayMode
                    | ValueKind::Quality
                    | ValueKind::Stops { .. }
                        if segment_choices(setting.kind()).is_none() =>
                    {
                        (&["Enter"][..], "choices")
                    }
                    ValueKind::Resolution => (&["Enter"][..], "sizes"),
                    ValueKind::HudPicker => (&["Enter"][..], "pictures"),
                    ValueKind::WheelPages => (&["Enter"][..], "edit"),
                    ValueKind::IdentityPage => (&["Enter"][..], "open"),
                    ValueKind::ImportPage => (&["Enter"][..], "choose"),
                    ValueKind::GameplayFps => (&["Enter"][..], "explain"),
                    ValueKind::AssetBrowser | ValueKind::ContentCard => (&["Enter"][..], "browse"),
                    ValueKind::HudEdit => (&["Enter"][..], "edit"),
                    ValueKind::Run => (&["Enter"][..], "do it"),
                    ValueKind::SoundPreview => (&["Enter"][..], "play"),
                    ValueKind::Text => (&["Enter"][..], "type"),
                    _ => (&["Left", "Right"][..], "change"),
                });
            }
            if self
                .defaults
                .get(self.selected)
                .is_some_and(|default| default.changed)
            {
                keys.push((&["Backspace"][..], "default"));
            }
            if self.popup() {
                keys.push((&["PgUp", "PgDn"][..], "step"));
                keys.push((&["F2"][..], "all settings"));
                keys.push((&["Esc"][..], "close"));
            } else if self.section == Section::Search {
                keys.push((&["Esc"][..], "clear the search"));
            } else {
                keys.push((&["Tab"][..], "next group"));
            }
            if let Some(mode) = self.screen.filter(|_| !self.popup()) {
                keys.push((&["F2"][..], mode.other().hint()));
            }
        }
        let gap = 30.0 * s;
        let width: f32 = keys
            .iter()
            .map(|(caps, action)| key_hint_width(caps, action, s))
            .sum::<f32>()
            + gap * keys.len().saturating_sub(1) as f32;
        let [right, y] = frame.point(1824.0, KEYS_Y);
        let mut x = right - width;
        for (caps, action) in keys {
            x = key_hint(&mut self.ui, caps, action, x, y, s) + gap;
        }
    }
}

/// The Settings screen's top bar, the key bindings' too: the way back to
/// `back` (the back token 900), the screen's name, the Simple and Advanced
/// segments left of the search, `mode` lit (chrome slots from
/// [`MODE_SLOT`](crate::menu::sjk::settings::MODE_SLOT)), and the search pill
/// showing `search` (with its cursor while `searching`), `prompt` when empty
/// and how many were `found` while a search is typed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn top_bar(
    canvas: &mut crate::menu_widgets::MenuCanvas,
    frame: &Frame,
    back: &str,
    search: &str,
    searching: bool,
    prompt: &str,
    found: Option<usize>,
    mode: super::mode::SettingsMode,
) {
    let modes = super::mode::SettingsMode::ALL.map(super::mode::SettingsMode::label);
    let current = super::mode::SettingsMode::ALL
        .iter()
        .position(|shown| *shown == mode)
        .unwrap_or(0);
    kit::segments(
        canvas,
        frame,
        MODES_RIGHT,
        SEARCH[1] + SEARCH[3] * 0.5,
        &modes,
        current,
        false,
        CHROME_BASE + crate::menu::sjk::settings::MODE_SLOT as u16,
    );
    crate::menu::sjk::top_bar(
        canvas,
        frame,
        back,
        BACK_TOKEN,
        "Settings",
        Some(SearchPill {
            query: search,
            active: searching,
            prompt,
            found,
            token: SEARCH_TOKEN,
        }),
    );
}

/// A value as the SJK UI shows it: AUTO (the frame cap's special value) in
/// sentence case like every other.
fn shown_value(value: &str) -> std::borrow::Cow<'_, str> {
    if value == "AUTO" {
        "Auto".into()
    } else {
        value.into()
    }
}

/// A setting's list of choices, as named, in sentence case, separated by commas.
struct Choices(&'static str, &'static [&'static str]);

impl std::fmt::Display for Choices {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (index, choice) in self.1.iter().enumerate() {
            if index > 0 {
                formatter.write_str(", ")?;
            }
            write!(
                formatter,
                "{}",
                crate::menu::classic::view::Sentence(choice_label(self.0, choice))
            )?;
        }
        Ok(())
    }
}

/// Darkness over the map, deepest behind the rail and rows, so every line
/// reads over any part of it.
pub(crate) fn backdrop(canvas: &mut crate::menu_widgets::MenuCanvas, viewport: [f32; 2]) {
    let [width, height] = viewport;
    let space = |alpha| color::alpha(color::space(), alpha);
    let split = width * 0.6;
    fade_across(
        canvas,
        sjk_ui::Rect::new(0.0, 0.0, split, height),
        space(0.95),
        space(0.9),
    );
    fade_across(
        canvas,
        sjk_ui::Rect::new(split, 0.0, width - split, height),
        space(0.9),
        space(0.8),
    );
}

/// The categories down the rail, the one on show lit; category `i` answers to
/// the panel's chrome token `CHROME_BASE + i`.
pub(crate) fn draw_rail(
    canvas: &mut crate::menu_widgets::MenuCanvas,
    frame: &Frame,
    rail: &Rail<'_>,
) {
    let s = frame.s;
    let count = rail.categories.len() as f32;
    let bottom = RAIL_TOP + count * CATEGORY_STEP - (CATEGORY_STEP - CATEGORY_HEIGHT) + 20.0;
    let entry = |index: usize| {
        [
            RAIL_X + 14.0,
            RAIL_TOP + index as f32 * CATEGORY_STEP,
            CATEGORY_WIDTH - 14.0,
            CATEGORY_HEIGHT,
        ]
    };
    kit::rail_lit(
        canvas,
        frame,
        RAIL_X,
        RAIL_TOP - 20.0,
        bottom,
        rail.current.map(entry),
    );
    // The one under the pointer sits on the hover backdrop, which slides from entry to
    // entry; the chosen one keeps its lit band.
    let mut backdrop = kit::Backdrop::begin(canvas, RAIL_BACKDROP, 10.0);
    for (index, (label, icon)) in rail.categories.iter().enumerate() {
        let top = RAIL_TOP + index as f32 * CATEGORY_STEP;
        let token = CHROME_BASE + index as u16;
        let current = rail.current == Some(index);
        let hovered = backdrop.item_chosen(canvas, entry(index), token, current);
        if let Some(texture) = crate::settings_icons::texture(icon) {
            let _ = canvas.draw_list_mut().push(DrawCommand::TexturedQuad {
                rect: frame.rect(
                    RAIL_X + 34.0,
                    top + (CATEGORY_HEIGHT - 38.0) * 0.5,
                    38.0,
                    38.0,
                ),
                texture,
                color: Color::new(1.0, 1.0, 1.0, if current || hovered { 1.0 } else { 0.75 }),
            });
        }
        text(
            canvas,
            TextFamily::Display,
            format_args!("{label}"),
            frame.rect(RAIL_X + 88.0, top + 8.0, CATEGORY_WIDTH - 88.0, 36.0),
            26.0 * s,
            match (current, hovered) {
                (true, _) => color::gold_bright(),
                (false, true) => color::text(),
                (false, false) => color::muted(),
            },
            FontWeight::Regular,
            TextAlign::Start,
        );
        // The key bindings a search on the rows found, counted on their category:
        // a click there shows them, the search with it.
        if let Some((_, count)) = rail.keys_found.filter(|(keys, _)| *keys == index) {
            let label = format!("{count}");
            kit::segments(
                canvas,
                frame,
                RAIL_X + CATEGORY_WIDTH - 8.0,
                top + CATEGORY_HEIGHT * 0.5,
                &[label.as_str()],
                0,
                false,
                token,
            );
        }
        canvas.hit_region(
            token,
            frame.rect(RAIL_X, top, CATEGORY_WIDTH, CATEGORY_HEIGHT),
        );
    }
    backdrop.finish(canvas, frame);
}

/// The hover backdrops' groups on Settings' canvas ([`kit::Backdrop`]).
const RAIL_BACKDROP: u16 = 1;
const ROWS_BACKDROP: u16 = 2;

// Names, controls and the reset arrow in the rows' column, in order.
const _: () = assert!(LABEL_X < CONTROL_LEFT && TRACK_X > CONTROL_LEFT);
// A name filling its column leaves its changed dot short of the controls.
const _: () =
    assert!(LABEL_X + NAME_COLUMN + DOT_GAP + kit::CHANGED_DOT_RADIUS * 2.0 < CONTROL_LEFT);
const _: () = assert!(CONTROL_RIGHT < RESET_X - 16.0 && RESET_X + 16.0 <= ROWS_X + ROWS_WIDTH);
// The rail, the rows' column with its scrollbar and the detail column side by
// side, inside the frame's margins.
const _: () = assert!(RAIL_X + CATEGORY_WIDTH < ROWS_X);
const _: () = assert!(ROWS_X + ROWS_WIDTH + 18.0 < DETAIL_X);
const _: () = assert!(DETAIL_X + DETAIL_WIDTH <= 1824.0);
// Every line shown ends above the keys; the search clears the rows.
const _: () = assert!(ROWS_TOP + VISIBLE as f32 * LINE < KEYS_Y - 20.0);
const _: () = assert!(SEARCH[1] + SEARCH[3] < ROWS_TOP);

/// Whether the open list, `list` (frame pixels), hides the control of the row whose
/// line starts at `top`: a row's whole line, or for the open row itself only its
/// field, which a long list pushed over its own line covers (hub report #101).
fn list_covers([_, y, _, height]: [f32; 4], top: f32, open: bool) -> bool {
    let (from, to) = if open {
        let middle = top + LINE * 0.5;
        (
            middle - kit::CONTROL_HEIGHT * 0.5,
            middle + kit::CONTROL_HEIGHT * 0.5,
        )
    } else {
        (top, top + LINE)
    };
    to > y && from < y + height
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hub report #101 (Rollembones): a list pushed over its own row hides that
    /// row's value; a list under the field leaves it, and covers the rows below.
    #[test]
    fn an_open_list_hides_the_field_it_covers() {
        let top = ROWS_TOP;
        let field_bottom = top + LINE * 0.5 + kit::CONTROL_HEIGHT * 0.5;
        let below = [0.0, field_bottom + 6.0, 300.0, 400.0];
        assert!(!list_covers(below, top, true));
        assert!(list_covers(below, top + LINE, false));
        let over = [0.0, top, 300.0, 1_000.0];
        assert!(list_covers(over, top, true));
    }
    use crate::text::TextStyle;

    #[test]
    fn values_read_in_sentence_case() {
        assert_eq!(shown_value("AUTO"), "Auto");
        assert_eq!(shown_value("1920x1080"), "1920x1080");
        assert_eq!(
            Choices("cg_example", &["off", "sjk", "strong"]).to_string(),
            "Off, SJK, Strong"
        );
        assert_eq!(
            Choices("cg_remaps", &["0", "1", "2"]).to_string(),
            "Never, Not players, Always"
        );
    }

    /// The changed dot sits [`DOT_GAP`] after a row name's last letter as the
    /// renderer draws it, for short and long names, at 1080p and 4K and in the
    /// player's larger, wider-spaced text, level with the letters' middle; a
    /// name cut short at its column puts it after the column's end, never over
    /// the controls.
    #[test]
    fn the_changed_dot_follows_the_name_as_drawn() {
        let mut font = crate::text::load_family(&crate::text::BODY, 1.5, None)
            .expect("Exo 2")
            .font;
        let long = "A setting whose name runs on far past the room its row gives it";
        let labels = ["Saber trail", "Everyone as my model", "Shader remaps", long];
        let styles = [
            ([1920.0, 1080.0], TextStyle::NEUTRAL),
            ([3840.0, 2160.0], TextStyle::NEUTRAL),
            (
                [1920.0, 1080.0],
                TextStyle {
                    scale: crate::text::style::SCALE_RANGE.1,
                    tracking: 0.1,
                },
            ),
        ];
        for (viewport, style) in styles {
            font.set_style(style);
            let measure = Measure::new(&font, style);
            let frame = Frame::new(viewport);
            let s = frame.s;
            for label in labels {
                let mut canvas = MenuCanvas::new();
                canvas.begin_transparent(viewport);
                row_name(
                    &mut canvas,
                    &frame,
                    &measure,
                    label,
                    LABEL_X,
                    500.0,
                    NAME_COLUMN,
                    true,
                    true,
                );
                let dot = canvas
                    .draw_list()
                    .commands()
                    .iter()
                    .find_map(|command| match command {
                        DrawCommand::RoundedRect { rect, .. } => Some(*rect),
                        _ => None,
                    })
                    .expect("the changed dot");
                let mut vertices = Vec::new();
                canvas.append_text(&mut vertices, &font, viewport);
                // The letters' right edge, their shadows (fainter) left out.
                let ink = vertices
                    .iter()
                    .filter(|vertex| vertex.colour()[3] > 0.8)
                    .map(|vertex| vertex.window_position(viewport)[0])
                    .fold(f32::MIN, f32::max);
                // A letter's quad reaches past its ink by its soft edge, where the
                // column's end does not cut it.
                let edge = font.soft_edge(NAME_SIZE * s * style.scale / font.height);
                let gap = dot.x - ink + if label == long { 0.0 } else { edge };
                let column_end = frame.point(LABEL_X + NAME_COLUMN, 0.0)[0];
                let case = format!("{label:?} at {viewport:?} in {style:?}");
                if label == long {
                    assert!(ink <= column_end + 0.01, "{case}: {ink} past {column_end}");
                    assert!(gap >= DOT_GAP * s - 0.01, "{case}: gap {gap}");
                    assert!(
                        (dot.x - column_end - DOT_GAP * s).abs() < 0.01,
                        "{case}: dot at {}",
                        dot.x
                    );
                } else {
                    assert!(ink < column_end, "{case}: cut short");
                    assert!((gap - DOT_GAP * s).abs() < 0.01, "{case}: gap {gap}");
                }
                assert!(dot.right() < frame.point(CONTROL_LEFT, 0.0)[0], "{case}");
                let middle = dot.y + dot.height * 0.5;
                assert!((middle - frame.point(0.0, 500.0)[1]).abs() < 0.01, "{case}");
            }
        }
    }
}
