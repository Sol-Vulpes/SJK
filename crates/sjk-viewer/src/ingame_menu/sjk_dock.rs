//! The SJK UI's in-game main page beyond its list (`docs/sjk-ui.md`, In-game menu):
//! the named row of tools under the dial, and the match card's controls (the vote on
//! in a card of its own over the match card, the player's side and Call a vote under
//! its numbers). The model, the order and the keys are [`super::super::sjk_focus`]'s.
//!
//! Positions are pixels of the SJK UI's 16:9 frame ([`Frame`]).

use super::*;
use crate::hud::{VOTE_NO_KEY as NO_KEY, VOTE_YES_KEY as YES_KEY};
use crate::menu::sjk::{key_hint_width, wrap_coloured};
use sjk_client::LegacyTeamChoice;

/// The row of tools under the dial: its left edge, top, a tool's height, the gap
/// between tools and between lines, and how far right a line may reach (short of the
/// keys' line and the match card's column). Each tool is its picture and its name.
const ROW_X: f32 = 96.0;
const ROW_TOP: f32 = 842.0;
const ROW_RIGHT: f32 = 1300.0;
const TOOL: f32 = 38.0;
const TOOL_GAP: f32 = 10.0;
const TOOL_PICTURE: f32 = 26.0;
/// The tools' name size; Rajdhani at 19 is about 7.6 pixels a character.
const TOOL_TEXT: f32 = 19.0;
/// Pointer token of icon `i` of [`Icon::ALL`].
pub(crate) const ICON_TOKEN: u16 = 800;
/// Pointer token of the card's control `i` this frame.
pub(crate) const CONTROL_TOKEN: u16 = 820;

/// The vote's card over the match card: its bottom (before the card slides down for
/// it), inner margin, the highest its top goes, and its question's sizes, largest
/// first (a long question takes a smaller size before the match card slides down for
/// it); the line naming who asked a poll.
const VOTE_BOTTOM: f32 = CARD_TOP - 10.0;
const VOTE_PAD: f32 = 16.0;
const VOTE_TOP: f32 = 20.0;
const QUESTION_SIZES: [f32; 3] = [26.0, 22.0, 19.0];
const ASKER_LINE: f32 = 24.0;
/// The side's line under the card's numbers.
const SIDE_TOP: f32 = 600.0;
/// The card's buttons: their height and gap.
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

/// A tool's width in the row: its picture, its name, F8 for Camera control.
fn tool_width(icon: Icon, s: f32) -> f32 {
    let k = crate::text::style::current().scale.max(0.5);
    let name = 7.6 * k * icon.label().chars().count() as f32;
    let key = icon
        .key()
        .map_or(0.0, |key| key_hint_width(&[key], "", s) / s);
    14.0 + TOOL_PICTURE + 10.0 + name + key + 18.0
}

/// Where each shown tool sits (frame pixels): along the row from its left edge, a
/// tool that would pass [`ROW_RIGHT`] starting a new line under it.
pub(super) fn tool_places(icons: &[Icon], s: f32) -> impl Iterator<Item = (Icon, [f32; 4])> + '_ {
    let mut x = ROW_X;
    let mut y = ROW_TOP;
    icons.iter().map(move |icon| {
        let width = tool_width(*icon, s);
        if x > ROW_X && x + width > ROW_RIGHT {
            x = ROW_X;
            y += TOOL + 8.0;
        }
        let place = [x, y, width, TOOL];
        x += width + TOOL_GAP;
        (*icon, place)
    })
}

/// The named row of tools under the dial: each a pill with its picture and name
/// (Camera control's key after it), lit gold while hovered or focused, the staff
/// keys' quieter; what the one hovered or focused opens is said under the row.
pub(super) fn icon_row(canvas: &mut MenuCanvas, frame: &Frame, extras: &Extras<'_>) {
    let s = frame.s;
    let mut named = None;
    let mut bottom = ROW_TOP;
    for (icon, [x, y, width, height]) in tool_places(extras.icons, s) {
        let token = icon_token(icon);
        let focused = extras.focus == Focus::Row(icon);
        let lit = focused || canvas.token_hovered(token);
        if lit && (named.is_none() || focused) {
            named = Some(icon);
        }
        bottom = y + height;
        let rect = frame.rect(x, y, width, height);
        let alpha = match (lit, icon.staff_only()) {
            (true, _) => 1.0,
            (false, true) => 0.55,
            (false, false) => 0.85,
        };
        let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
            rect,
            radius: rect.height * 0.5,
            color: if lit {
                color::alpha(color::gold(), 0.16)
            } else {
                color::alpha(color::space(), 0.5)
            },
        });
        let _ = canvas.draw_list_mut().push(DrawCommand::Border {
            rect,
            radius: rect.height * 0.5,
            width: if focused { 2.0 * s } else { 1.0 * s },
            color: match (focused, lit) {
                (true, _) => color::gold_bright(),
                (false, true) => color::alpha(color::gold(), 0.7),
                (false, false) => color::alpha(color::gold(), 0.3),
            },
        });
        let inset = (height - TOOL_PICTURE) * 0.5;
        if let Some(texture) = crate::settings_icons::texture(icon.picture()) {
            let _ = canvas.draw_list_mut().push(DrawCommand::TexturedQuad {
                rect: frame.rect(x + 14.0, y + inset, TOOL_PICTURE, TOOL_PICTURE),
                texture,
                color: Color::new(1.0, 1.0, 1.0, alpha),
            });
        }
        let name_x = x + 14.0 + TOOL_PICTURE + 10.0;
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
            let [left, top] =
                frame.point(x + width - 18.0 - caps + 12.0, y + (height - 24.0) * 0.5);
            key_hint(canvas, &[key], "", left, top, s);
        }
        canvas.hit_region(token, rect);
    }
    // What it opens, under the row while there is room above the profile card.
    let Some(icon) = named else {
        return;
    };
    let hint_top = bottom + 8.0;
    if hint_top + 22.0 > crate::profile_card::AREA[1] - 4.0 {
        return;
    }
    text(
        canvas,
        TextFamily::Body,
        format_args!("{}", crate::terms::say(icon.hint())),
        frame.rect(ROW_X + 4.0, hint_top, ROW_RIGHT - ROW_X, 22.0),
        16.0 * s,
        color::muted(),
        FontWeight::Regular,
        TextAlign::Start,
    );
}

/// The card's controls: while a vote is on, its own card over the match card (what is
/// voted, the time it has left, the count with a bar, Yes and No with F1 and F2);
/// under the card's numbers the player's side, its buttons and Call a vote.
pub(super) fn card_controls(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    card: &Card,
    view: &View<'_>,
    extras: &Extras<'_>,
    vote: Option<&VotePlace>,
) {
    let placed = extras.controls.as_slice();
    let focused = |control| extras.focus == Focus::Card(control);
    let token = |control| {
        placed
            .iter()
            .position(|each| each.control == control)
            .map_or(CONTROL_TOKEN, |index| CONTROL_TOKEN + index as u16)
    };
    if let Some(vote) = vote {
        vote_card(canvas, frame, card, vote, &|control| {
            (focused(control), token(control))
        });
    }
    // The card's own controls slide down with it under a long question.
    let frame = &frame.shifted(0.0, vote.map_or(0.0, |vote| vote.shift));
    let s = frame.s;
    // The player's side.
    let (side, colour) = match (view.team_game, card.team, card.you) {
        (_, 3, _) | (_, _, You::Watching) => ("Watching", color::muted()),
        (true, 1, _) => ("Red team", team_colour(1)),
        (true, 2, _) => ("Blue team", team_colour(2)),
        _ => ("Playing", color::text()),
    };
    text(
        canvas,
        TextFamily::Body,
        format_args!("Your side"),
        frame.rect(CARD_X, SIDE_TOP, 110.0, 30.0),
        16.0 * s,
        color::muted(),
        FontWeight::Regular,
        TextAlign::Start,
    );
    text(
        canvas,
        TextFamily::Display,
        format_args!("{side}"),
        frame.rect(CARD_X + 100.0, SIDE_TOP, CARD_WIDTH - 100.0, 30.0),
        26.0 * s,
        colour,
        FontWeight::Regular,
        TextAlign::Start,
    );
    // The side's buttons and Call a vote share the line.
    let line: Vec<_> = placed
        .iter()
        .filter(|each| each.line == super::super::sjk_focus::SIDE_LINE)
        .collect();
    let count = line.len().max(1) as f32;
    let width = (CARD_WIDTH - BUTTON_GAP * (count - 1.0)) / count;
    let mut x = CARD_X;
    let top = SIDE_TOP + 40.0;
    for each in line {
        kit::button(
            canvas,
            frame,
            [x, top, width, BUTTON],
            each.control.label(),
            false,
            each.enabled,
            focused(each.control),
            token(each.control),
        );
        if let Control::Team(team @ (LegacyTeamChoice::Red | LegacyTeamChoice::Blue)) = each.control
        {
            // The side's colour as a mark at the button's left, over its pill.
            let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
                rect: frame.rect(x + 12.0, top + 13.0, 4.0, 14.0),
                radius: 2.0 * s,
                color: color::alpha(
                    team_colour(if team == LegacyTeamChoice::Red { 1 } else { 2 }),
                    if each.enabled { 1.0 } else { 0.4 },
                ),
            });
        }
        x += width + BUTTON_GAP;
    }
}

/// Where the vote's card goes this frame and how it reads ([`vote_place`]).
pub(super) struct VotePlace {
    /// Its top and height, in frame pixels.
    pub(super) top: f32,
    pub(super) height: f32,
    /// How far the match card and its controls slide down under it.
    pub(super) shift: f32,
    /// The question (or what is voted), wrapped with its colours, and its size.
    lines: Vec<String>,
    size: f32,
}

/// The height of a vote card with `lines` lines of question at `size`, and the line
/// naming who asked (`asker`).
fn vote_height(lines: usize, size: f32, asker: bool) -> f32 {
    let asker = if asker { ASKER_LINE } else { 0.0 };
    VOTE_PAD * 2.0 + 22.0 + 8.0 + asker + (size + 4.0) * lines as f32 + 10.0 + 6.0 + 14.0 + BUTTON
}

/// Where the vote's card goes: over the match card, the whole question shown, as
/// large as fits. Over the card there is room for two lines; a longer question first
/// takes a smaller size, then the match card and its controls slide down for it, as
/// far as the docked chat (`chat`) or the keys leave room.
pub(super) fn vote_place(card: &Card, chat: bool) -> VotePlace {
    let k = crate::text::style::current().scale.max(0.5);
    let question = if card.vote.is_empty() {
        "Cast your vote"
    } else {
        card.vote.as_str()
    };
    let asker = !card.vote_asker.is_empty();
    let above = VOTE_BOTTOM - VOTE_TOP;
    let floor = if chat { CHAT_TOP - 14.0 } else { KEYS_Y - 40.0 };
    let slide = (floor - (SIDE_TOP + 40.0 + BUTTON)).max(0.0);
    let mut fitted = (Vec::new(), QUESTION_SIZES[0], 0.0);
    for size in QUESTION_SIZES {
        let chars = (CARD_WIDTH / (kit::DISPLAY_LETTER * size * k)).floor() as usize;
        let lines = wrap_coloured(question, chars);
        let height = vote_height(lines.len(), size, asker);
        fitted = (lines, size, height);
        if height <= above + slide {
            break;
        }
    }
    let (lines, size, height) = fitted;
    let shift = (height - above).clamp(0.0, slide);
    VotePlace {
        top: VOTE_BOTTOM + shift - height,
        height,
        shift,
        lines,
        size,
    }
}

/// The vote on, in a card of its own over the match card ([`vote_place`]): "Vote",
/// "Team vote" or "Poll" with the seconds it has left and the count, who asked a poll
/// when the server says, the question or what is voted in full with its colours, a bar
/// of the yes share, then Yes and No with the keys that vote while the menu shows.
/// `control` gives a control's focus and pointer token.
fn vote_card(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    card: &Card,
    place: &VotePlace,
    control: &dyn Fn(Control) -> (bool, u16),
) {
    let s = frame.s;
    let top = place.top;
    // The column's scrim is behind it; the gold edge says it asks for an answer.
    let panel = frame.rect(
        CARD_X - VOTE_PAD,
        top,
        CARD_WIDTH + VOTE_PAD * 2.0,
        place.height,
    );
    let _ = canvas.draw_list_mut().push(DrawCommand::Border {
        rect: panel,
        radius: 14.0 * s,
        width: 1.5 * s,
        color: color::alpha(color::gold(), 0.45),
    });
    let mut y = top + VOTE_PAD;
    // Rounded down, as the HUD's vote card counts.
    let seconds = card.vote_ms.max(0) / 1_000;
    text(
        canvas,
        TextFamily::Display,
        format_args!(
            "{}  \u{b7}  {seconds} s left",
            match (card.vote_poll, card.vote_team) {
                (true, _) => "POLL",
                (false, true) => "TEAM VOTE",
                (false, false) => "VOTE",
            }
        ),
        frame.rect(CARD_X, y, CARD_WIDTH, 22.0),
        17.0 * s,
        color::gold_bright(),
        FontWeight::Semibold,
        TextAlign::Start,
    );
    text(
        canvas,
        TextFamily::Body,
        format_args!("{} yes, {} no", card.vote_yes, card.vote_no),
        frame.rect(CARD_X, y, CARD_WIDTH, 22.0),
        16.0 * s,
        color::muted(),
        FontWeight::Regular,
        TextAlign::End,
    );
    y += 30.0;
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
    let pitch = place.size + 4.0;
    for line in &place.lines {
        text(
            canvas,
            TextFamily::Display,
            format_args!("{line}"),
            frame.rect(CARD_X, y, CARD_WIDTH + VOTE_PAD * 0.5, pitch),
            place.size * s,
            color::text(),
            FontWeight::Regular,
            TextAlign::Start,
        );
        y += pitch;
    }
    y += 10.0;
    // The yes share of the votes cast.
    let cast = (card.vote_yes + card.vote_no).max(0);
    let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
        rect: frame.rect(CARD_X, y, CARD_WIDTH, 6.0),
        radius: 3.0 * s,
        color: color::alpha(color::text(), 0.14),
    });
    if cast > 0 && card.vote_yes > 0 {
        let share = card.vote_yes.max(0) as f32 / cast as f32;
        let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
            rect: frame.rect(CARD_X, y, CARD_WIDTH * share.min(1.0), 6.0),
            radius: 3.0 * s,
            color: color::gold(),
        });
    }
    y += 6.0 + 14.0;
    let mut bx = CARD_X;
    for each in [Control::VoteYes, Control::VoteNo] {
        let (focused, token) = control(each);
        kit::button(
            canvas,
            frame,
            [bx, y, 120.0, BUTTON],
            each.label(),
            true,
            true,
            focused,
            token,
        );
        bx += 120.0 + BUTTON_GAP;
    }
    let [left, top] = frame.point(bx + 8.0, y + (BUTTON - 24.0) * 0.5);
    let after = key_hint(canvas, &[YES_KEY], "yes", left, top, s);
    key_hint(canvas, &[NO_KEY], "no", after + 14.0 * s, top, s);
}
