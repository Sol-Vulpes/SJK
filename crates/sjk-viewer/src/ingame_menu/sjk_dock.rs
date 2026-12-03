//! The SJK UI's in-game main page beyond its list (`docs/sjk-ui.md`, In-game menu):
//! the bar of tools along the top, and the match card's controls (the vote on
//! in a card of its own over the match card, the player's side and Call a vote under
//! its numbers). The model, the order and the keys are [`super::super::sjk_focus`]'s.
//!
//! Positions are pixels of the SJK UI's 16:9 frame ([`Frame`]).

use super::*;
use crate::hud::{VOTE_NO_KEY as NO_KEY, VOTE_YES_KEY as YES_KEY};
use crate::menu::sjk::{key_hint_width, wrap_coloured};
use sjk_client::LegacyTeamChoice;

/// The bar of tools along the top (Sol, 03/12/2026: "put them all on top"): its left
/// edge and top, its height and inner margin, a tool's height, the gap between tools
/// and the room a group's dividing line takes, and how far right the bar may reach
/// (short of the vote's card and the match card's column). Each tool is its picture
/// and its name.
const BAR_X: f32 = 40.0;
const BAR_TOP: f32 = 24.0;
const BAR_HEIGHT: f32 = 60.0;
const BAR_PAD: f32 = 10.0;
const BAR_RIGHT: f32 = CARD_X - 60.0;
const TOOL: f32 = BAR_HEIGHT - BAR_PAD * 2.0;
const TOOL_GAP: f32 = 6.0;
const GROUP_GAP: f32 = 22.0;
const TOOL_PICTURE: f32 = 30.0;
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
const VOTE_BOTTOM: f32 = CARD_TOP - CARD_PAD - PANEL_GAP;
const VOTE_PAD: f32 = CARD_PAD;
/// Its margin above and below, a little tighter than at its sides.
const VOTE_EDGE: f32 = 16.0;
const VOTE_TOP: f32 = 10.0;
const QUESTION_SIZES: [f32; 3] = [26.0, 22.0, 19.0];
const ASKER_LINE: f32 = 22.0;
/// The vote's Yes and No: wide enough for their picture and word.
const VOTE_BUTTON: f32 = 128.0;
/// The side's line under the card's numbers.
const SIDE_TOP: f32 = 600.0;
/// The card's buttons: their height and gap.
const BUTTON: f32 = 40.0;
/// The bottom of the side's buttons, where the match card's panel ends.
pub(super) const SIDE_BOTTOM: f32 = SIDE_TOP + 40.0 + BUTTON;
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
    10.0 + TOOL_PICTURE + 10.0 + name + key + 14.0
}

/// The bar as laid out: each shown tool's place (frame pixels), the dividing lines'
/// x between its groups, the bar's own rectangle, and whether the names were left out
/// to fit (a large text scale, many tools): then only the pictures show, and the one
/// lit says its name under the bar.
pub(super) struct Bar {
    pub(super) tools: Vec<(Icon, [f32; 4])>,
    dividers: Vec<f32>,
    pub(super) rect: [f32; 4],
    compact: bool,
}

/// Lay the bar out for `icons`, named when they fit before [`BAR_RIGHT`].
pub(super) fn bar(icons: &[Icon], s: f32) -> Bar {
    let lay = |compact: bool| {
        let mut x = BAR_X + BAR_PAD;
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
            tools.push((*icon, [x, BAR_TOP + BAR_PAD, width, TOOL]));
            x += width + TOOL_GAP;
        }
        let right = x - TOOL_GAP + BAR_PAD;
        Bar {
            tools,
            dividers,
            rect: [BAR_X, BAR_TOP, right - BAR_X, BAR_HEIGHT],
            compact,
        }
    };
    let named = lay(false);
    if named.rect[0] + named.rect[2] <= BAR_RIGHT {
        named
    } else {
        lay(true)
    }
}

/// The bar of tools along the top: each tool its picture and name, lit gold while
/// hovered or focused (its edge bright gold when focused), the staff keys' quieter, a
/// thin line between groups. What the one lit opens is said under the bar, on a slim
/// panel of its own; its rectangle is returned for the page's panels.
pub(super) fn tool_bar(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    extras: &Extras<'_>,
    bar: &Bar,
) -> Option<[f32; 4]> {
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
        let inset = (height - TOOL_PICTURE) * 0.5;
        let picture_x = if bar.compact { x + inset } else { x + 10.0 };
        if let Some(picture) = crate::settings_icons::picture(icon.picture()) {
            let mut quad =
                picture.quad(frame.rect(picture_x, y + inset, TOOL_PICTURE, TOOL_PICTURE));
            if let DrawCommand::TexturedQuadUv { color, .. } = &mut quad {
                color.a = alpha;
            }
            let _ = canvas.draw_list_mut().push(quad);
        }
        if !bar.compact {
            let name_x = x + 10.0 + TOOL_PICTURE + 10.0;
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
            rect: frame.rect(*divider, BAR_TOP + 16.0, 1.0, BAR_HEIGHT - 32.0),
            color: color::alpha(color::holo(), 0.35),
        });
    }
    // What the lit tool opens, under the bar from the tool's place (its name first
    // when the bar shows pictures only).
    let (icon, x) = named?;
    let words = crate::terms::say(icon.hint());
    let line = if bar.compact {
        format!("{}: {words}", icon.label())
    } else {
        words.to_string()
    };
    let k = crate::text::style::current().scale.max(0.5);
    let width = kit::BODY_LETTER * 17.0 * k * line.chars().count() as f32;
    let top = BAR_TOP + BAR_HEIGHT + 10.0;
    let x = x.min(BAR_RIGHT - width - 32.0).max(BAR_X);
    text(
        canvas,
        TextFamily::Body,
        format_args!("{line}"),
        frame.rect(x + 16.0, top + 6.0, width + 40.0, 24.0),
        17.0 * s,
        color::muted(),
        FontWeight::Regular,
        TextAlign::Start,
    );
    Some([x, top, width + 32.0, 36.0])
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
        kit::icon_button(
            canvas,
            frame,
            [x, top, width, BUTTON],
            each.control.label(),
            Some(each.control.picture()),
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

impl VotePlace {
    /// Its panel's rectangle, in frame pixels.
    pub(super) fn panel(&self) -> [f32; 4] {
        [
            CARD_X - VOTE_PAD,
            self.top,
            CARD_WIDTH + VOTE_PAD * 2.0,
            self.height,
        ]
    }
}

/// The height of a vote card with `lines` lines of question at `size`, and the line
/// naming who asked (`asker`).
fn vote_height(lines: usize, size: f32, asker: bool) -> f32 {
    let asker = if asker { ASKER_LINE } else { 0.0 };
    VOTE_EDGE * 2.0 + 22.0 + 6.0 + asker + (size + 3.0) * lines as f32 + 8.0 + 6.0 + 12.0 + BUTTON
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
    // The card's panel keeps clear of the chat's.
    let floor = if chat {
        CHAT_TOP - CHAT_PAD - PANEL_GAP - CARD_PAD
    } else {
        KEYS_Y - 40.0
    };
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
        // The longest question JA+ lets through fits at the smallest size; a larger
        // text scale may still reach the top.
        top: (VOTE_BOTTOM + shift - height).max(4.0),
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
    // Its panel, gold-edged as it asks for an answer, is the page's ([`VotePlace::panel`]).
    let mut y = top + VOTE_EDGE;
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
    y += 28.0;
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
    let pitch = place.size + 3.0;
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
    y += 8.0;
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
    y += 6.0 + 12.0;
    let mut bx = CARD_X;
    for each in [Control::VoteYes, Control::VoteNo] {
        let (focused, token) = control(each);
        kit::icon_button(
            canvas,
            frame,
            [bx, y, VOTE_BUTTON, BUTTON],
            each.label(),
            Some(each.picture()),
            true,
            true,
            focused,
            token,
        );
        bx += VOTE_BUTTON + BUTTON_GAP;
    }
    let [left, top] = frame.point(bx + 8.0, y + (BUTTON - 24.0) * 0.5);
    let after = key_hint(canvas, &[YES_KEY], "yes", left, top, s);
    key_hint(canvas, &[NO_KEY], "no", after + 14.0 * s, top, s);
}
