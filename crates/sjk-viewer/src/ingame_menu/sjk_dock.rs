//! The SJK UI's in-game main page beyond its list (`docs/sjk-ui.md`, In-game menu):
//! the tools in the top strip, the server and clock at its right over a player's card,
//! and the right column's controls (the side's two buttons in the match part, the vote
//! part). The model, the order and the keys are [`super::super::sjk_focus`]'s.
//!
//! Positions are pixels of the SJK UI's 16:9 frame ([`Frame`]).

use super::*;
use crate::hud::{VOTE_NO_KEY as NO_KEY, VOTE_YES_KEY as YES_KEY};
use crate::menu::sjk::{key_hint_width, wrap_coloured};
use sjk_client::LegacyTeamChoice;

/// The tools in the top strip (Sol, 03/12/2026: "put them all on top"): the first's
/// left edge, their top and height (centred in the strip), the gap between tools and
/// the room a group's dividing line takes, and how far right they may reach (the
/// server and clock take the rest). Each tool is its picture and its name.
const BAR_X: f32 = 24.0;
const TOOL: f32 = 40.0;
const BAR_TOP: f32 = (TOP_STRIP - TOOL) * 0.5;
const BAR_RIGHT: f32 = 1240.0;
const TOOL_GAP: f32 = 6.0;
const GROUP_GAP: f32 = 22.0;
const TOOL_PICTURE: f32 = 30.0;
/// The tools' name size; Rajdhani at 19 is about 7.6 pixels a character.
const TOOL_TEXT: f32 = 19.0;
/// The server and clock's line: where it may start, and the clock's room at its end.
const CLOCK_LEFT: f32 = BAR_RIGHT + 20.0;
const CLOCK_WIDTH: f32 = 90.0;
/// Pointer token of icon `i` of [`Icon::ALL`].
pub(crate) const ICON_TOKEN: u16 = 800;
/// Pointer token of the card's control `i` this frame.
pub(crate) const CONTROL_TOKEN: u16 = 820;

/// The vote part's lines, in frame pixels: the question's top under the caption, the
/// line naming who asked a poll, the bar and the buttons (at the part's foot), and
/// where "No vote is running" stands. The question takes the largest size that fits
/// in at most [`QUESTION_LINES`] lines ([`vote_question`]); it never moves the parts.
const QUESTION_TOP: f32 = VOTE_PART + PART_PAD_Y + 30.0;
const ASKER_LINE: f32 = 26.0;
const VOTE_BUTTONS: f32 = CHAT_PART - PART_PAD_Y - BUTTON;
const VOTE_BAR: f32 = VOTE_BUTTONS - 18.0;
const VOTE_IDLE: f32 = VOTE_PART + PART_PAD_Y + 46.0;
const QUESTION_SIZES: [f32; 4] = [27.0, 23.0, 20.0, 18.0];
const QUESTION_LINES: usize = 4;
/// The side's two buttons, at the match part's foot.
const SIDE_TOP: f32 = VOTE_PART - PART_PAD_Y - BUTTON;
/// The column's buttons: their height and gap.
const BUTTON: f32 = 40.0;
const BUTTON_GAP: f32 = 12.0;

/// The token the canvas focuses: the list's chosen row, an icon, a card control or the
/// docked chat's field.
pub(super) fn focus_token(row: usize, extras: &Extras<'_>) -> u16 {
    match extras.focus {
        Focus::List => row as u16,
        Focus::Row(icon) => icon_token(icon),
        Focus::Card(control) => extras
            .controls
            .as_slice()
            .iter()
            .position(|placed| placed.control == control)
            .map_or(row as u16, |index| CONTROL_TOKEN + index as u16),
        Focus::Chat => CHAT_TOKENS.field,
    }
}

/// The pointer token of `icon`.
pub(crate) fn icon_token(icon: Icon) -> u16 {
    let index = Icon::ALL.iter().position(|each| *each == icon).unwrap_or(0);
    ICON_TOKEN + index as u16
}

/// The icon a pointer token names.
pub(crate) fn icon_of(token: u16) -> Option<Icon> {
    token
        .checked_sub(ICON_TOKEN)
        .and_then(|index| Icon::ALL.get(usize::from(index)))
        .copied()
}

/// A tool's width in the bar: its picture and, unless `compact`, its name and F8 for
/// Camera control.
fn tool_width(icon: Icon, compact: bool, s: f32) -> f32 {
    if compact {
        return TOOL;
    }
    let k = crate::text::style::current().scale.max(0.5);
    let name = 7.6 * k * icon.label().chars().count() as f32;
    let key = icon
        .key()
        .map_or(0.0, |key| key_hint_width(&[key], "", s) / s + 10.0);
    (TOOL - TOOL_PICTURE) * 0.5 + TOOL_PICTURE + 10.0 + name + key + 14.0
}

/// The tools as laid out: each shown tool's place (frame pixels), the dividing lines'
/// x between its groups, and whether the names were left out to fit before
/// [`BAR_RIGHT`] (a large text scale, many tools): then only the pictures show, and the
/// one lit says its name under the strip.
pub(super) struct Bar {
    pub(super) tools: Vec<(Icon, [f32; 4])>,
    dividers: Vec<f32>,
    compact: bool,
}

/// Lay the bar out for `icons`, named when they fit before [`BAR_RIGHT`].
pub(super) fn bar(icons: &[Icon], s: f32) -> Bar {
    let lay = |compact: bool| {
        let mut x = BAR_X;
        let mut tools = Vec::new();
        let mut dividers = Vec::new();
        let mut group = None;
        for icon in icons {
            if group.is_some_and(|group| group != icon.group()) {
                dividers.push(x - TOOL_GAP + GROUP_GAP * 0.5);
                x += GROUP_GAP - TOOL_GAP;
            }
            group = Some(icon.group());
            let width = tool_width(*icon, compact, s);
            tools.push((*icon, [x, BAR_TOP, width, TOOL]));
            x += width + TOOL_GAP;
        }
        (
            Bar {
                tools,
                dividers,
                compact,
            },
            x - TOOL_GAP,
        )
    };
    let (named, right) = lay(false);
    if right <= BAR_RIGHT {
        named
    } else {
        lay(true).0
    }
}

/// The tools in the top strip: each its picture and name, lit gold while hovered or
/// focused (its edge bright gold when focused), the staff keys' quieter, a thin line
/// between groups. What the one lit opens is said under it, at the strip's foot.
pub(super) fn tool_bar(canvas: &mut MenuCanvas, frame: &Frame, extras: &Extras<'_>, bar: &Bar) {
    let s = frame.s;
    let mut named = None;
    for &(icon, [x, y, width, height]) in &bar.tools {
        let token = icon_token(icon);
        let focused = extras.focus == Focus::Row(icon);
        let lit = focused || canvas.token_hovered(token);
        if lit && (named.is_none() || focused) {
            named = Some((icon, x));
        }
        let rect = frame.rect(x, y, width, height);
        let alpha = match (lit, icon.staff_only()) {
            (true, _) => 1.0,
            (false, true) => 0.6,
            (false, false) => 0.9,
        };
        if lit {
            let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
                rect,
                radius: rect.height * 0.5,
                color: color::alpha(color::gold(), 0.16),
            });
            let _ = canvas.draw_list_mut().push(DrawCommand::Border {
                rect,
                radius: rect.height * 0.5,
                width: if focused { 2.0 * s } else { 1.0 * s },
                color: if focused {
                    color::gold_bright()
                } else {
                    color::alpha(color::gold(), 0.7)
                },
            });
        }
        // The picture's disc sits concentric with the pill's round end.
        let inset = (height - TOOL_PICTURE) * 0.5;
        let picture_x = x + inset;
        if let Some(picture) = crate::settings_icons::picture(icon.picture()) {
            let mut quad =
                picture.quad(frame.rect(picture_x, y + inset, TOOL_PICTURE, TOOL_PICTURE));
            if let DrawCommand::TexturedQuadUv { color, .. } = &mut quad {
                color.a = alpha;
            }
            let _ = canvas.draw_list_mut().push(quad);
        }
        if !bar.compact {
            let name_x = picture_x + TOOL_PICTURE + 10.0;
            text(
                canvas,
                TextFamily::Display,
                format_args!("{}", icon.label()),
                frame.rect(name_x, y, width - (name_x - x), height),
                TOOL_TEXT * s,
                if lit {
                    color::gold_bright()
                } else {
                    color::alpha(color::text(), alpha)
                },
                FontWeight::Semibold,
                TextAlign::Start,
            );
            if let Some(key) = icon.key() {
                let caps = key_hint_width(&[key], "", s) / s;
                let [left, top] = frame.point(x + width - 14.0 - caps, y + (height - 24.0) * 0.5);
                key_hint(canvas, &[key], "", left, top, s);
            }
        }
        canvas.hit_region(token, rect);
    }
    for divider in &bar.dividers {
        let _ = canvas.draw_list_mut().push(DrawCommand::SolidRect {
            rect: frame.rect(*divider, BAR_TOP + 6.0, 1.0, TOOL - 12.0),
            color: color::alpha(color::holo(), 0.35),
        });
    }
    // What the lit tool opens, under the bar from the tool's place (its name first
    // when the bar shows pictures only).
    let Some((icon, x)) = named else {
        return;
    };
    let words = crate::terms::say(icon.hint());
    let line = if bar.compact {
        format!("{}: {words}", icon.label())
    } else {
        words.to_string()
    };
    let k = crate::text::style::current().scale.max(0.5);
    let width = kit::BODY_LETTER * 17.0 * k * line.chars().count() as f32;
    let x = x.min(BAR_RIGHT - width).max(BAR_X);
    text(
        canvas,
        TextFamily::Body,
        format_args!("{line}"),
        frame.rect(x + 10.0, TOP_STRIP + 4.0, width + 40.0, 24.0),
        17.0 * s,
        color::muted(),
        FontWeight::Regular,
        TextAlign::Start,
    );
}

/// The server, map and mode in one line at the right of the top strip, and the
/// clock (time left of the time limit, or played) after them, large: where a player's
/// card stands in the match part's place (the Players pages). Over the match part it
/// said the same twice (Kushina, 10/12/2026).
pub(super) fn clock_line(canvas: &mut MenuCanvas, frame: &Frame, card: &Card) {
    let s = frame.s;
    let k = crate::text::style::current().scale.max(0.5);
    let right = CARD_X + CARD_WIDTH;
    let clock_left = right - CLOCK_WIDTH;
    text(
        canvas,
        TextFamily::Display,
        format_args!("{}", Clock(card.clock_ms)),
        frame.rect(clock_left, BAR_TOP, CLOCK_WIDTH, TOOL),
        29.0 * s,
        color::text(),
        FontWeight::Semibold,
        TextAlign::End,
    );
    let name = if card.hostname.is_empty() {
        "This server"
    } else {
        card.hostname.as_str()
    };
    let whole = format!("{name}^7 \u{b7} {} \u{b7} {}", card.map, card.mode);
    let room = clock_left - 18.0 - CLOCK_LEFT;
    let chars = (room / (kit::DISPLAY_LETTER * 20.0 * k)).floor() as usize;
    let line = fit_lines(&whole, chars, 1).pop().unwrap_or_default();
    text(
        canvas,
        TextFamily::Display,
        format_args!("{line}"),
        frame.rect(CLOCK_LEFT, BAR_TOP, room, TOOL),
        20.0 * s,
        color::muted(),
        FontWeight::Semibold,
        TextAlign::End,
    );
}

/// Letters of `text` a reader sees: its colour codes (`^1`) left out.
fn visible(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut count = 0;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'^' && bytes.get(at + 1).is_some_and(u8::is_ascii_digit) {
            at += 2;
            continue;
        }
        count += 1;
        at += text[at..].chars().next().map_or(1, char::len_utf8);
    }
    count
}

/// `text` wrapped with its colours in lines of `chars` letters, at most `most` of them:
/// a text that needs more ends its last line with an ellipsis.
fn fit_lines(text: &str, chars: usize, most: usize) -> Vec<String> {
    let mut lines = wrap_coloured(text, chars);
    if lines.len() > most {
        lines.truncate(most.max(1));
        if let Some(last) = lines.last_mut() {
            while visible(last) + 3 > chars {
                match last.rsplit_once(' ') {
                    Some((kept, _)) => *last = kept.to_owned(),
                    None => break,
                }
            }
            last.push_str("^7...");
        }
    }
    lines
}

/// The right column's controls: under the match part's numbers the player's side as
/// two buttons; in the vote part the vote on (what is voted, the time it has left, the
/// count with a bar, Yes and No with F1 and F2), or Call a vote.
pub(super) fn card_controls(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    card: &Card,
    extras: &Extras<'_>,
) {
    let placed = extras.controls.as_slice();
    let focused = |control| extras.focus == Focus::Card(control);
    let token = |control| {
        placed
            .iter()
            .position(|each| each.control == control)
            .map_or(CONTROL_TOKEN, |index| CONTROL_TOKEN + index as u16)
    };
    // The side's two buttons; the side the player is on reads as what they are.
    let side: Vec<_> = placed
        .iter()
        .filter(|each| each.line == super::super::sjk_focus::SIDE_LINE)
        .collect();
    let count = side.len().max(1) as f32;
    let width = (CARD_WIDTH - BUTTON_GAP * (count - 1.0)) / count;
    let mut x = CARD_X;
    for each in side {
        let watching = card.you == You::Watching || card.team == 3;
        let (label, look) = match (each.control, each.enabled) {
            (Control::Team(LegacyTeamChoice::Free), false) if !watching => {
                ("Playing", kit::Look::Current)
            }
            (Control::Team(LegacyTeamChoice::Spectator), false) => ("Watching", kit::Look::Current),
            (Control::Teams, _) if watching => ("Join", kit::Look::Plain),
            (control, true) => (control.label(), kit::Look::Plain),
            (control, false) => (control.label(), kit::Look::Off),
        };
        kit::look_button(
            canvas,
            frame,
            [x, SIDE_TOP, width, BUTTON],
            label,
            Some(each.control.picture()),
            look,
            focused(each.control),
            token(each.control),
        );
        x += width + BUTTON_GAP;
    }
    if extras.controls.takes(Control::VoteYes) {
        vote_part(canvas, frame, card, &|control| {
            (focused(control), token(control))
        });
    } else if extras.controls.takes(Control::CallVote) {
        let s = frame.s;
        caption(canvas, frame, "VOTE", "");
        text(
            canvas,
            TextFamily::Body,
            format_args!("No vote is running"),
            frame.rect(CARD_X, VOTE_IDLE, CARD_WIDTH, 24.0),
            17.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Start,
        );
        kit::icon_button(
            canvas,
            frame,
            [CARD_X, VOTE_IDLE + 36.0, CARD_WIDTH, BUTTON],
            Control::CallVote.label(),
            Some(Control::CallVote.picture()),
            false,
            true,
            focused(Control::CallVote),
            token(Control::CallVote),
        );
        text(
            canvas,
            TextFamily::Body,
            format_args!("A new map, game type or limits; kick a player"),
            frame.rect(CARD_X, VOTE_IDLE + 36.0 + BUTTON + 12.0, CARD_WIDTH, 22.0),
            15.0 * s,
            color::quiet(),
            FontWeight::Regular,
            TextAlign::Start,
        );
    }
}

/// A part's caption at its top: `left` in gold, `right` (a count) at its right.
fn caption(canvas: &mut MenuCanvas, frame: &Frame, left: &str, right: &str) {
    let s = frame.s;
    let top = VOTE_PART + PART_PAD_Y;
    text(
        canvas,
        TextFamily::Display,
        format_args!("{left}"),
        frame.rect(CARD_X, top, CARD_WIDTH, 22.0),
        17.0 * s,
        color::gold_bright(),
        FontWeight::Semibold,
        TextAlign::Start,
    );
    text(
        canvas,
        TextFamily::Body,
        format_args!("{right}"),
        frame.rect(CARD_X, top, CARD_WIDTH, 22.0),
        16.0 * s,
        color::muted(),
        FontWeight::Regular,
        TextAlign::End,
    );
}

/// How the vote's question reads in the vote part: its lines (wrapped with their
/// colours, at most [`QUESTION_LINES`]) and its size, the largest of
/// [`QUESTION_SIZES`] that fits the room between the caption (and who asked) and the
/// bar; a question that fits at none ends in an ellipsis at the smallest.
pub(super) fn vote_question(card: &Card) -> (Vec<String>, f32) {
    let k = crate::text::style::current().scale.max(0.5);
    let question = if card.vote.is_empty() {
        "Cast your vote"
    } else {
        card.vote.as_str()
    };
    let top = QUESTION_TOP
        + if card.vote_asker.is_empty() {
            0.0
        } else {
            ASKER_LINE
        };
    let room = VOTE_BAR - 10.0 - top;
    for size in QUESTION_SIZES {
        let chars = (CARD_WIDTH / (kit::DISPLAY_LETTER * size * k)).floor() as usize;
        let lines = wrap_coloured(question, chars);
        if lines.len() <= QUESTION_LINES && lines.len() as f32 * (size + 4.0) <= room {
            return (lines, size);
        }
    }
    let size = QUESTION_SIZES[QUESTION_SIZES.len() - 1];
    let chars = (CARD_WIDTH / (kit::DISPLAY_LETTER * size * k)).floor() as usize;
    let most = ((room / (size + 4.0)).floor() as usize).clamp(1, QUESTION_LINES);
    (fit_lines(question, chars, most), size)
}

/// The vote on, in the vote part: "Vote", "Team vote" or "Poll" with the seconds it
/// has left and the count, who asked a poll when the server says, the question or what
/// is voted with its colours ([`vote_question`]), a bar of the yes share, then Yes and
/// No with the keys that vote while the menu shows. `control` gives a control's focus
/// and pointer token.
fn vote_part(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    card: &Card,
    control: &dyn Fn(Control) -> (bool, u16),
) {
    let s = frame.s;
    // Rounded down, as the HUD's vote card counts.
    let seconds = card.vote_ms.max(0) / 1_000;
    let kind = match (card.vote_poll, card.vote_team) {
        (true, _) => "POLL",
        (false, true) => "TEAM VOTE",
        (false, false) => "VOTE",
    };
    caption(
        canvas,
        frame,
        &format!("{kind}  \u{b7}  {seconds} s left"),
        &format!("{} yes, {} no", card.vote_yes, card.vote_no),
    );
    let mut y = QUESTION_TOP;
    if !card.vote_asker.is_empty() {
        text(
            canvas,
            TextFamily::Body,
            format_args!("Asked by {}", card.vote_asker),
            frame.rect(CARD_X, y, CARD_WIDTH, 22.0),
            16.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Start,
        );
        y += ASKER_LINE;
    }
    let (lines, size) = vote_question(card);
    let pitch = size + 4.0;
    for line in &lines {
        text(
            canvas,
            TextFamily::Display,
            format_args!("{line}"),
            frame.rect(CARD_X, y, CARD_WIDTH + PART_PAD_X * 0.5, pitch),
            size * s,
            color::text(),
            FontWeight::Regular,
            TextAlign::Start,
        );
        y += pitch;
    }
    // The yes share of the votes cast.
    let cast = (card.vote_yes + card.vote_no).max(0);
    let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
        rect: frame.rect(CARD_X, VOTE_BAR, CARD_WIDTH, 6.0),
        radius: 3.0 * s,
        color: color::alpha(color::text(), 0.14),
    });
    if cast > 0 && card.vote_yes > 0 {
        let share = card.vote_yes.max(0) as f32 / cast as f32;
        let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
            rect: frame.rect(CARD_X, VOTE_BAR, CARD_WIDTH * share.min(1.0), 6.0),
            radius: 3.0 * s,
            color: color::gold(),
        });
    }
    let width = (CARD_WIDTH - BUTTON_GAP) * 0.5;
    let mut x = CARD_X;
    for (each, key) in [(Control::VoteYes, YES_KEY), (Control::VoteNo, NO_KEY)] {
        let (focused, token) = control(each);
        kit::icon_button(
            canvas,
            frame,
            [x, VOTE_BUTTONS, width - 44.0, BUTTON],
            each.label(),
            Some(each.picture()),
            true,
            true,
            focused,
            token,
        );
        let [left, top] = frame.point(x + width - 38.0, VOTE_BUTTONS + (BUTTON - 24.0) * 0.5);
        key_hint(canvas, &[key], "", left, top, s);
        x += width + BUTTON_GAP;
    }
}
