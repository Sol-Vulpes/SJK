//! The SJK UI's in-game menu (`docs/sjk-ui.md`, In-game menu): Escape in a
//! match keeps the match drawing and lays a dark fade over its left side, with
//! the dial on it (Sol's layout A, 02/12/2026: SJK's emblem inside the UI's
//! ring, the entries round it, the chosen one gold and larger with a line under
//! it saying what it opens, a gold mark on the ring at the chosen one that the
//! ring's ticks and the emblem's neon turn with), a card of the match on the
//! right with the player's side and Call a vote on it (a vote on in a card of its
//! own over it), a named row of tools under the dial, the SJK chat docked under the match
//! between them (the main page's dock, `menu::sjk::chat_dock`), the player's profile
//! card bottom left (a click opens the Profile screen) and the keys at the bottom.
//!
//! The pages are the in-game menu's own ([`Page`]): the main one, Team (the J
//! key's, or Siege's classes), Players (a small scoreboard, drawn as a table with
//! the chosen player's card on the right) and its Report page, the call-vote lists
//! and Leave. The main page's row and card controls are `sjk_focus.rs`'s model,
//! drawn by [`dock`]. Their rows
//! are the shared ones where they are the same (Siege's, the call-vote
//! lists') and this module's where they differ ([`prepare`]); what a row does
//! is in `sjk_actions.rs` and, for the shared pages, `game_menu_actions.rs`.
//!
//! Positions are pixels of the SJK UI's 16:9 frame ([`Frame`]).

use super::players::{self, Player};
use super::sjk_focus::{Control, Controls, Focus, Icon};
use super::{Page, View};
use crate::game_font::GameFonts;
use crate::menu::emblem::{self, EmblemLayer};
use crate::menu::sjk::chat_dock::{self, ChatDock, Dock};
use crate::menu::sjk::{
    Frame, TextTarget, color, fade_across, key_hint, key_hint_width, kit, text,
};
use crate::menu_widgets::{MenuCanvas, TextFamily};
use crate::text::{TextVertex, UiFont};
use sjk_identity::Trust;
use sjk_protocol::{GameState, InfoString};
use sjk_ui::{Color, DrawCommand, FontWeight, Rect, TextAlign};
use std::fmt::Write as _;

#[path = "sjk_dock.rs"]
mod dock;
use dock::SIDE_BOTTOM;
pub(crate) use dock::{CONTROL_TOKEN, icon_of};

/// An entry of the main page, in the dial's order. Team and Vote live on the match
/// card, Camera control and SJK's pages in the row of tools under the dial
/// ([`super::sjk_focus`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Entry {
    Resume,
    /// The Profile screen: the character and the SJK profile as tabs
    /// ([`crate::profile_hub`]).
    Profile,
    /// The Collection screen: medals, achievements, shaders, toys and the rest.
    Collection,
    Players,
    Settings,
    Servers,
    Leave,
}

impl Entry {
    /// The main page, top to bottom.
    pub(crate) const MAIN: [Self; 7] = [
        Self::Resume,
        Self::Profile,
        Self::Collection,
        Self::Players,
        Self::Settings,
        Self::Servers,
        Self::Leave,
    ];

    /// Its row on the main page.
    pub(crate) const fn index(self) -> usize {
        self as usize
    }

    /// The entry at row `row` of the main page.
    pub(crate) fn at(row: usize) -> Option<Self> {
        Self::MAIN.get(row).copied()
    }

    fn label(self) -> &'static str {
        match self {
            Self::Resume => "Resume",
            Self::Profile => "Profile",
            Self::Collection => "Collection",
            Self::Players => "Players",
            Self::Settings => "Settings",
            Self::Servers => "Servers",
            Self::Leave => "Leave",
        }
    }

    /// Its picture before its label (`settings_icons::picture`).
    fn picture(self) -> &'static str {
        match self {
            Self::Resume => "resume",
            Self::Profile => "profile",
            Self::Collection => "collection",
            Self::Players => "everyone",
            Self::Settings => "settings",
            Self::Servers => "servers",
            Self::Leave => "leave",
        }
    }

    /// The line under the entry when chosen.
    fn hint(self) -> &'static str {
        match self {
            Self::Resume => "Back to the match",
            Self::Profile => "Character, saber and Force; your SJK profile",
            Self::Collection => "Your medals, achievements, kybers and toys",
            Self::Players => "Everyone here; report a cheater or a troll",
            Self::Settings => "Every option and key, with search",
            Self::Servers => "Find another server; joining leaves this one",
            Self::Leave => "Leave the server, or quit",
        }
    }
}

/// Rows of the Leave page; Stay follows them.
pub(crate) mod leave {
    pub(crate) const SERVER: usize = 0;
    pub(crate) const QUIT: usize = 1;
    pub(crate) const STAY: usize = 2;
}

/// How many rows `page` has where the SJK UI has rows of its own; `None` for
/// the pages it shares (Siege, the call-vote lists).
pub(crate) fn row_count(page: Page, team_game: bool) -> Option<usize> {
    match page {
        Page::Main => Some(Entry::MAIN.len()),
        Page::Team if team_game => Some(5),
        Page::Team => Some(3),
        Page::Leave => Some(3),
        Page::About => Some(1),
        Page::ConfirmLeave | Page::ConfirmQuit => Some(2),
        _ => None,
    }
}

/// The page and row Escape (or a page's Back) returns to from `page`: the
/// entry that opened it (or, for a page the match card opened, the main page
/// with [`return_focus`] on the card). `None` closes the menu.
pub(crate) fn parent(page: Page) -> Option<(Page, usize)> {
    Some(match page {
        Page::Main | Page::Shot | Page::MapEdit | Page::GhostEdit => return None,
        Page::Team | Page::Siege | Page::CallVote => (Page::Main, Entry::Resume.index()),
        Page::Players => (Page::Main, Entry::Players.index()),
        // The chosen player's row: `sjk_back` takes it from the roster.
        Page::ReportPlayer => (Page::Players, 0),
        // Pages of the classic look only.
        Page::Vote | Page::Sjk => (Page::Main, Entry::Resume.index()),
        Page::Leave => (Page::Main, Entry::Leave.index()),
        Page::About => (Page::Main, Entry::Resume.index()),
        Page::ConfirmLeave => (Page::Leave, leave::SERVER),
        Page::ConfirmQuit => (Page::Leave, leave::QUIT),
        list => (
            Page::CallVote,
            super::callvote::opening_row(list).unwrap_or(0),
        ),
    })
}

/// Where the keyboard returns on the main page from `page`: the card control that
/// opened it (the side's buttons for Team and Siege, Call a vote for the call-vote
/// page and its lists), else the list.
pub(crate) fn return_focus(page: Page) -> Focus {
    match page {
        Page::Team => Focus::Card(Control::Team(sjk_client::LegacyTeamChoice::Spectator)),
        Page::Siege => Focus::Card(Control::SiegeClass),
        page if page.is_vote_page() => Focus::Card(Control::CallVote),
        _ => Focus::List,
    }
}

/// Write `label` and `hint` into row `row`.
fn put(rows: &mut [String], hints: &mut [String], row: usize, label: &str, hint: &str) {
    rows[row].push_str(label);
    hints[row].push_str(&crate::terms::say(hint));
}

/// "1 player", "4 players".
pub(super) struct Players(pub(super) usize);

impl std::fmt::Display for Players {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            1 => formatter.write_str("1 player"),
            count => write!(formatter, "{count} players"),
        }
    }
}

/// Fill `rows` and their `hints` for `view`'s page where the SJK UI has rows of
/// its own; `None` leaves the page to the shared rows.
pub(super) fn prepare(view: &View<'_>, rows: &mut [String], hints: &mut [String]) -> Option<usize> {
    match view.page {
        Page::Main => {
            for (row, entry) in Entry::MAIN.iter().enumerate() {
                put(rows, hints, row, entry.label(), entry.hint());
            }
        }
        Page::Team if view.team_game => {
            let (red, blue) = (view.red_players, view.blue_players);
            put(rows, hints, 0, "Auto-join", "");
            let _ = write!(
                hints[0],
                "The side with fewer players: {red} red, {blue} blue"
            );
            for (row, label, players, team) in [(1, "Red team", red, 1), (2, "Blue team", blue, 2)]
            {
                rows[row].push_str(label);
                if view.team == team {
                    let _ = write!(hints[row], "Your team, {}", Players(players));
                } else {
                    let _ = write!(hints[row], "{}", Players(players));
                }
            }
            put(
                rows,
                hints,
                3,
                "Spectate",
                if view.team == 3 {
                    "You are watching"
                } else {
                    "Watch the match"
                },
            );
            put(rows, hints, 4, "Back", "");
        }
        Page::Team => {
            let watching = view.team == 3;
            put(
                rows,
                hints,
                0,
                "Join the game",
                if watching {
                    "Play in this match"
                } else {
                    "You are playing"
                },
            );
            put(
                rows,
                hints,
                1,
                "Spectate",
                if watching {
                    "You are watching"
                } else {
                    "Watch the match"
                },
            );
            put(rows, hints, 2, "Back", "");
        }
        Page::Leave => {
            put(
                rows,
                hints,
                leave::SERVER,
                "Leave the server",
                "Back to the main menu",
            );
            put(
                rows,
                hints,
                leave::QUIT,
                "Quit to desktop",
                "Your settings are saved",
            );
            put(rows, hints, leave::STAY, "Stay", "Back to the game menu");
        }
        Page::About => put(
            rows,
            hints,
            0,
            "Back",
            "The card on the right shows the server",
        ),
        Page::ConfirmLeave | Page::ConfirmQuit => {
            put(rows, hints, 0, "Yes", "");
            put(rows, hints, 1, "No", "");
        }
        _ => return None,
    }
    row_count(view.page, view.team_game)
}

/// Rows of the shared pages written "label  /  detail" (Siege's sides and
/// classes, a client number to kick) keep the label; the detail becomes the hint. A game
/// type's number is left out.
pub(super) fn split_hints(page: Page, rows: &mut [String], hints: &mut [String]) {
    for (row, hint) in rows.iter_mut().zip(hints.iter_mut()) {
        let Some(at) = row.find("  /  ") else {
            continue;
        };
        if page != Page::VoteGameType {
            hint.clear();
            hint.push_str(&row[at + 5..]);
        }
        row.truncate(at);
    }
}

/// The page's name over its first entry; none on the main page.
fn page_title(page: Page, siege: bool) -> Option<&'static str> {
    Some(match page {
        // Leave's rows say what they do; a title over them only repeats it.
        Page::Main | Page::Shot | Page::MapEdit | Page::GhostEdit | Page::Leave => return None,
        Page::Team if siege => "Class",
        Page::Team => "Team",
        // Its step's own title comes with the rows (`Rows::title`).
        Page::Siege => "Choose your team",
        Page::Vote => "Vote",
        Page::CallVote => "Call a vote",
        Page::VoteMap => "Change map",
        Page::VoteGameType => "Change game type",
        Page::VoteKick => "Kick a player",
        Page::VoteClientKick => "Kick by client number",
        Page::VoteWarmup => "Warmup",
        Page::VoteTimeLimit => "Time limit, minutes",
        Page::VoteFragLimit => "Frag limit",
        Page::Sjk => "SJK",
        Page::About => "Server info",
        Page::ConfirmLeave => "Leave the server?",
        Page::ConfirmQuit => "Quit to desktop?",
        Page::Players => "Players",
        Page::ReportPlayer => "Report a player",
    })
}

/// How an entry reads when not chosen, and when chosen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Tone {
    Normal,
    /// A way back (Back, Stay) or out (the main page's Leave): quiet.
    Back,
    /// Leaving the match itself: ember when chosen.
    Leaving,
}

fn tone(page: Page, row: usize, label: &str) -> Tone {
    match page {
        Page::Leave if row == leave::SERVER || row == leave::QUIT => Tone::Leaving,
        Page::ConfirmLeave | Page::ConfirmQuit if row == 0 => Tone::Leaving,
        Page::Main if row == Entry::Leave.index() => Tone::Back,
        _ if label == "Back" || label == "Stay" => Tone::Back,
        _ => Tone::Normal,
    }
}

/// The dial (Sol's layout A, 02/12/2026): its centre, the UI ring's radius (its
/// picture, `EmblemLayer::Ring`; the emblem inside it at the main page's proportions,
/// `emblem::dial`), and the radius the entries start on round it, far enough out for
/// the dotted beam to read, as on the main page.
const DIAL: [f32; 2] = [326.0, 509.0];
const DIAL_RADIUS: f32 = 264.0;
const TEXT_RADIUS: f32 = 349.0;
/// Degrees between the entries of a short page (up to [`DIAL_ROWS`]), placed by angle
/// round the dial; longer pages keep a straight pitch ([`metrics`]).
const DIAL_STEP: f32 = 13.8;
const DIAL_ROWS: usize = 7;
/// How far the dial's ticks turn against the chosen entry's angle, and their drift
/// (radians a second).
const DIAL_SPIN: f32 = -0.7;
const DIAL_DRIFT: f64 = 0.02;
/// On the Players page the table takes the dial's place: the emblem small at the
/// left, in a ring of its own.
const SMALL_EMBLEM: [f32; 2] = [196.0, 540.0];
const SMALL_EMBLEM_SIZE: f32 = 150.0;
const SMALL_EMBLEM_RING: f32 = 112.0;
/// The main page's entries wear their picture before their label: its side, and how far
/// the label stands after the entry's place on the circle.
const ENTRY_PICTURE: f32 = 30.0;
const ENTRY_PICTURE_ROOM: f32 = 42.0;

/// How far `page`'s labels stand after their place on the circle: past the picture on
/// the main page, none elsewhere.
fn entry_indent(page: Page) -> f32 {
    if page == Page::Main {
        ENTRY_PICTURE_ROOM
    } else {
        0.0
    }
}

/// An entry's pointer area: from a little before its start, this wide.
const ENTRY_REACH: f32 = 680.0;
/// The match card's column.
const CARD_X: f32 = 1360.0;
const CARD_WIDTH: f32 = 464.0;
const CARD_TOP: f32 = 218.0;
/// The room inside the right column's panels (the vote's, the match card's, the
/// chat's) round their content, and the gap between two panels.
const CARD_PAD: f32 = 20.0;
const CHAT_PAD: f32 = 20.0;
const PANEL_GAP: f32 = 12.0;
/// A line of medals on the Players page's card.
const MEDAL_PITCH: f32 = 44.0;
/// The keys' line, and where it may run: between the profile card's panel and the docked
/// chat's, its own panel clear of both.
const KEYS_Y: f32 = 1004.0;
const KEYS_LEFT: f32 = crate::profile_card::AREA[0] + crate::profile_card::AREA[2] + 40.0;
const KEYS_RIGHT: f32 = CARD_X - CHAT_PAD - PANEL_GAP - 28.0;
/// Pointer token of the player's profile card, bottom left (`profile_card`).
pub(crate) const CARD_TOKEN: u16 = 900;
/// Pointer token of Trade on the Players page's player card (`crate::player_trades`).
pub(crate) const TRADE_TOKEN: u16 = 901;
/// The docked SJK chat on the main page: in the match card's column, under its controls
/// (Sol's layout, 11/10/2026: the card moved up and the chat squeezed in under it, so
/// the middle of the screen shows the match), its last line near the frame's foot, right
/// of the keys; a sender's card shows on its left, over the clear match and above the
/// keys. Its pointer
/// tokens follow.
pub(crate) const CHAT_PLACE: chat_dock::Place = chat_dock::Place {
    x: CARD_X,
    top: CHAT_TOP,
    width: CARD_WIDTH,
    card_floor: KEYS_Y - 24.0,
};
/// The docked chat's top: under Call a vote, the card's last line.
const CHAT_TOP: f32 = 770.0;
pub(crate) const CHAT_TOKENS: chat_dock::Tokens = chat_dock::Tokens {
    field: 940,
    open: 941,
    card: 942,
    mute: 943,
    names: 944,
    ban: 939,
};

/// The entries' spacing and type for a page of some number of entries: the gap
/// between entries, their size and the chosen one's, and whether the chosen
/// one's line goes under it (else a row's detail follows its label).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Metrics {
    pitch: f32,
    size: f32,
    chosen: f32,
    hints: bool,
}

fn metrics(count: usize) -> Metrics {
    match count {
        // Placed by angle: the pitch is the closest two come, at the ends.
        0..=DIAL_ROWS => Metrics {
            pitch: 69.0,
            size: 34.0,
            chosen: 48.0,
            hints: true,
        },
        0..=10 => Metrics {
            pitch: 68.0,
            size: 34.0,
            chosen: 48.0,
            hints: true,
        },
        11..=12 => Metrics {
            pitch: 50.0,
            size: 28.0,
            chosen: 38.0,
            hints: false,
        },
        _ => Metrics {
            pitch: 36.0,
            size: 21.0,
            chosen: 28.0,
            hints: false,
        },
    }
}

/// How far entry `index` of `count` sits below the dial's centre: a short page's
/// entries [`DIAL_STEP`] degrees apart round the dial, a longer one's a straight
/// pitch apart.
fn entry_offset(index: usize, count: usize) -> f32 {
    let place = index as f32 - (count as f32 - 1.0) * 0.5;
    if count <= DIAL_ROWS {
        TEXT_RADIUS * (place * DIAL_STEP).to_radians().sin()
    } else {
        place * metrics(count).pitch
    }
}

/// The angle (radians, clockwise from the right) of a point `offset` below
/// the dial's centre, on a circle of `radius`.
fn angle(offset: f32, radius: f32) -> f32 {
    (offset / radius).clamp(-1.0, 1.0).asin()
}

/// Where a line `offset` below the dial's centre meets the entries' circle.
fn on_circle(offset: f32) -> [f32; 2] {
    let across = (TEXT_RADIUS * TEXT_RADIUS - offset * offset)
        .max(0.0)
        .sqrt();
    [DIAL[0] + across, DIAL[1] + offset]
}

/// Where entry `index` of `count` starts, in frame pixels: round the dial, at its
/// vertical middle.
fn entry_point(index: usize, count: usize) -> [f32; 2] {
    on_circle(entry_offset(index, count))
}

/// The gold mark's motion round the dial: it eases towards the chosen entry, and the
/// dial's ticks turn with it.
#[derive(Debug, Default)]
pub(crate) struct Motion {
    /// Where the mark is (radians), `None` before the first frame.
    angle: Option<f32>,
    /// Menu time of the last frame.
    last: f64,
}

impl Motion {
    /// The mark's angle this frame, eased towards `target` since the last
    /// frame at menu time `seconds` (about 0.3 s, as the main page's arc).
    fn towards(&mut self, target: f32, seconds: f64) -> f32 {
        let elapsed = (seconds - self.last).clamp(0.0, 0.1) as f32;
        self.last = seconds;
        let current = self.angle.unwrap_or(target);
        let next = current + (target - current) * (1.0 - (-elapsed * 9.0).exp());
        self.angle = Some(next);
        next
    }
}

/// What the right side and the Players table read: the match card, and the roster
/// with the chosen player.
pub(super) struct Sides<'a> {
    pub(super) card: &'a Card,
    pub(super) players: &'a players::State,
}

/// The prepared rows of the page on show.
pub(super) struct Rows<'a> {
    pub(super) labels: &'a [String],
    pub(super) hints: &'a [String],
    pub(super) enabled: &'a [bool],
    /// Each row's team mark (1 red, 2 blue) beside its label, if any.
    pub(super) marks: &'a [Option<u8>],
    /// The page's name when it depends on more than the page (Siege's step).
    pub(super) title: Option<&'static str>,
}

/// The main page beyond its list: the tools of the row under the dial, the match
/// card's controls, the docked SJK chat while it is on and where the keyboard is
/// ([`super::sjk_focus`]).
pub(super) struct Extras<'a> {
    pub(super) focus: Focus,
    pub(super) icons: &'a [Icon],
    pub(super) controls: &'a Controls,
    pub(super) chat: Option<Chat<'a>>,
}

impl Extras<'_> {
    /// Nothing beyond the list (the other pages).
    pub(super) const NONE: Extras<'static> = Extras {
        focus: Focus::List,
        icons: &[],
        controls: &Controls::none(),
        chat: None,
    };
}

/// The docked SJK chat: what the menu keeps of it between frames and what it shows.
pub(super) struct Chat<'a> {
    pub(super) dock: &'a mut Dock,
    pub(super) view: ChatDock<'a>,
}

/// Draw `view`'s page and its right side (the match card, or a player's) into
/// `canvas`.
pub(super) fn build(
    canvas: &mut MenuCanvas,
    view: &View<'_>,
    rows: &Rows<'_>,
    sides: &Sides<'_>,
    extras: &mut Extras<'_>,
    motion: &mut Motion,
    viewport: [f32; 2],
) {
    let frame = Frame::new(viewport);
    let (card, roster) = (sides.card, sides.players);
    let table = view.page == Page::Players;
    // The player on show at the right: the one chosen in the table, or the one
    // being reported.
    let player = match view.page {
        Page::Players => roster.shown().get(view.selected_row),
        Page::ReportPlayer => roster.target(),
        _ => None,
    };
    canvas.begin_transparent(viewport);
    // Each block of the page stands on an acrylic panel, laid under it at the end.
    let mut panels = kit::Panels::open(canvas);
    let quiet = kit::PanelEdge::Quiet;
    let seconds = crate::menu::art::motion::seconds();
    if table {
        // The emblem stays, small and unboxed; the table takes the dial's place.
        anchor(canvas, &frame, view, 0, motion, seconds, false);
        players_table(canvas, &frame, view, rows, roster);
        let bottom = TABLE_TOP + rows.labels.len() as f32 * TABLE_PITCH;
        panels.add(
            [
                TABLE_X - 20.0,
                TABLE_TITLE_Y - 22.0,
                TABLE_WIDTH + 40.0,
                bottom - TABLE_TITLE_Y + 34.0,
            ],
            quiet,
        );
    } else {
        anchor(
            canvas,
            &frame,
            view,
            rows.labels.len(),
            motion,
            seconds,
            extras.focus == Focus::List,
        );
        entries(canvas, &frame, view, rows, extras.focus == Focus::List);
        panels.add(list_panel(view, rows), quiet);
    }
    let main = view.page == Page::Main;
    let vote = (main && card.known && player.is_none() && extras.controls.takes(Control::VoteYes))
        .then(|| dock::vote_place(card, extras.chat.is_some()));
    match player {
        Some(player) => {
            let blocked = roster.blocked_for(player);
            let status = match (blocked, view.page) {
                (Some(reason), _) => reason,
                (None, Page::Players) => "Enter: report this player",
                (None, _) if roster.whispered_by(player) => {
                    "Choose why: their last encrypted whisper goes with it"
                }
                (None, _) => "Choose why, then say what happened",
            };
            let under = player_card(
                canvas,
                &frame,
                player,
                roster.team_game(),
                status,
                blocked.is_none(),
            );
            // Trade, for another SJK player: gold when it can go, else why not.
            let trade = !player.you && !player.bot && player.hub.is_some();
            if trade {
                trade_button(
                    canvas,
                    &frame,
                    under,
                    roster.trade_blocked_for(player),
                    &crate::terms::say(roster.trade_hint()),
                );
            }
            let bottom = if trade { under + 50.0 } else { under - 16.0 };
            panels.add(
                [
                    CARD_X - CARD_PAD,
                    CARD_TOP - CARD_PAD,
                    CARD_WIDTH + CARD_PAD * 2.0,
                    bottom - CARD_TOP + CARD_PAD * 2.0,
                ],
                quiet,
            );
        }
        None if card.known => {
            let shift = vote.as_ref().map_or(0.0, |vote| vote.shift);
            draw_card(canvas, &frame.shifted(0.0, shift), card, main);
            if main {
                dock::card_controls(canvas, &frame, card, view, extras, vote.as_ref());
            }
            if let Some(vote) = &vote {
                panels.add(vote.panel(), kit::PanelEdge::Gold);
            }
            // The side's buttons on the main page, else the players' line.
            let bottom = shift + if main { SIDE_BOTTOM } else { 610.0 };
            panels.add(
                [
                    CARD_X - CARD_PAD,
                    CARD_TOP + shift - CARD_PAD,
                    CARD_WIDTH + CARD_PAD * 2.0,
                    bottom - CARD_TOP + CARD_PAD * 2.0,
                ],
                quiet,
            );
        }
        None => {}
    }
    if main {
        let bar = dock::bar(extras.icons, frame.s);
        if !bar.tools.is_empty() {
            panels.add(bar.rect, quiet);
        }
        if let Some(hint) = dock::tool_bar(canvas, &frame, extras, &bar) {
            panels.add(hint, quiet);
        }
        if let Some(chat) = extras.chat.as_mut() {
            chat_dock::draw(
                canvas,
                &frame,
                CHAT_PLACE,
                chat.dock,
                &chat.view,
                extras.focus == Focus::Chat,
                CHAT_TOKENS,
            );
            let place = CHAT_PLACE;
            panels.add(
                [
                    place.x - CHAT_PAD,
                    place.top - CHAT_PAD,
                    place.width + CHAT_PAD * 2.0,
                    place.bottom() - place.top + CHAT_PAD * 1.5,
                ],
                quiet,
            );
        }
    }
    if profile_card_room(view.page, if table { 0 } else { rows.labels.len() }) {
        let [x, y, width, height] = crate::profile_card::AREA;
        panels.add([x - 8.0, y - 8.0, width + 16.0, height + 16.0], quiet);
        let lit = canvas.token_hovered(CARD_TOKEN);
        crate::profile_card::with(|summary| {
            crate::profile_card::draw(
                canvas,
                &frame,
                &crate::profile_card::Card {
                    name: &summary.name,
                    detail: crate::profile_card::Detail::Line(&summary.detail),
                    summary,
                    lit,
                },
                CARD_TOKEN,
            );
        });
    }
    let chat = extras.chat.as_ref().map(|chat| chat.dock.is_typing());
    let [left, right] = keys(canvas, &frame, view.page, extras.focus, chat);
    panels.add(kit::keys_panel(left, right, KEYS_Y), quiet);
    panels.close(canvas, &frame);
    // The chat's sender card goes over everything, its targets last.
    if let Some(chat) = extras.chat.as_mut() {
        chat_dock::sender_card(
            canvas,
            &frame,
            CHAT_PLACE,
            chat.dock,
            &chat.view,
            CHAT_TOKENS,
        );
    }
    canvas.finish(dock::focus_token(view.selected_row, extras));
}

/// Whether the player's profile card has its corner on `page` with `count` entries
/// round the dial: not on the Players pages, whose table and player card take the screen, nor
/// when the last entry (and the line under it) reaches down to it.
fn profile_card_room(page: Page, count: usize) -> bool {
    if matches!(page, Page::Players | Page::ReportPlayer) {
        return false;
    }
    if count == 0 {
        return true;
    }
    let m = metrics(count);
    let [_, last] = entry_point(count - 1, count);
    let under = if m.hints { 24.0 } else { 0.0 };
    last + m.pitch * 0.5 + under <= crate::profile_card::AREA[1] - 8.0
}

/// The panel under the dial and its entries: round the ring and each entry's label as
/// wide as its letters, the chosen one's line under it and the page's name over the
/// first; short of the right column. The emblem in its ring stands on the glass too.
fn list_panel(view: &View<'_>, rows: &Rows<'_>) -> [f32; 4] {
    let count = rows.labels.len();
    let k = crate::text::style::current().scale.max(0.5);
    let pad = 30.0;
    let mut left = DIAL[0] - DIAL_RADIUS;
    let mut top = DIAL[1] - DIAL_RADIUS;
    let mut right = DIAL[0] + DIAL_RADIUS;
    let mut bottom = DIAL[1] + DIAL_RADIUS;
    if count > 0 {
        let m = metrics(count);
        if rows
            .title
            .or_else(|| page_title(view.page, view.siege))
            .is_some()
        {
            let [_, first] = on_circle(entry_offset(0, count) - m.pitch.max(56.0));
            top = top.min(first - 15.0);
        }
        // Every row measured as if chosen, so the panel keeps its size as the
        // choice moves.
        for (row, label) in rows.labels.iter().enumerate() {
            let size = m.chosen;
            let hint = rows.hints.get(row).map_or("", String::as_str);
            let letters =
                label.chars().count() + if m.hints { 0 } else { hint.chars().count() + 2 };
            let [x, y] = entry_point(row, count);
            let x = x + entry_indent(view.page);
            right = right.max(x + kit::DISPLAY_LETTER * size * k * letters as f32);
            top = top.min(y - size * 0.6);
            let mut under = y + size * 0.6;
            if m.hints && !hint.is_empty() {
                right = right.max(x + kit::BODY_LETTER * 17.0 * k * hint.chars().count() as f32);
                under = y + 44.0;
            }
            bottom = bottom.max(under);
        }
        left = left.min(DIAL[0] - DIAL_RADIUS);
    }
    let right = (right + pad).min(CARD_X - CARD_PAD - PANEL_GAP * 3.0);
    [
        left - pad,
        top - pad,
        right - (left - pad),
        bottom - top + pad * 2.0,
    ]
}

/// The dial and SJK's emblem inside it, drawn as the main page's: the UI ring, its
/// ticks turning against the chosen entry and drifting, the gold arc easing to the
/// chosen one, which the emblem's neon and the dotted beam (`lit`) point at too. With no entries (the Players
/// table) the emblem shows small in its own ring at the left, its neon free.
fn anchor(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    view: &View<'_>,
    count: usize,
    motion: &mut Motion,
    seconds: f64,
    lit: bool,
) {
    let s = frame.s;
    if count == 0 {
        let centre = frame.point(SMALL_EMBLEM[0], SMALL_EMBLEM[1]);
        let turn = (seconds * std::f64::consts::TAU / 240.0) as f32;
        emblem::rays(
            canvas,
            EmblemLayer::Ring,
            centre,
            SMALL_EMBLEM_RING * s,
            turn,
            color::alpha(color::holo(), 0.55),
        );
        let half = SMALL_EMBLEM_SIZE * 0.5 * s;
        emblem::draw(
            canvas,
            Rect::new(centre[0] - half, centre[1] - half, half * 2.0, half * 2.0),
            seconds,
        );
        return;
    }
    let centre = frame.point(DIAL[0], DIAL[1]);
    let chosen = view.selected_row.min(count - 1);
    let target = angle(entry_offset(chosen, count), TEXT_RADIUS);
    let mark = motion.towards(target, seconds);
    let spin = DIAL_SPIN * mark + (seconds * DIAL_DRIFT).rem_euclid(std::f64::consts::TAU) as f32;
    // The main page's dial (`emblem::dial`), the beam out to the chosen entry while
    // the list has the keyboard.
    emblem::dial(
        canvas,
        &emblem::Dial {
            centre,
            radius: DIAL_RADIUS * s,
            spin,
            arc: mark,
            point: target,
            beam: lit.then_some((TEXT_RADIUS - 14.0) * s),
        },
        seconds,
    );
}

/// A team's colour, for the team rows' marks and the card's team scores.
fn team_colour(team: u8) -> Color {
    if team == 1 {
        Color::new(1.0, 0.36, 0.33, 1.0)
    } else {
        Color::new(0.36, 0.6, 1.0, 1.0)
    }
}

/// The page's entries round the dial, its name over the first; the chosen one gold while
/// the list has the keyboard (`lit`), else only larger.
fn entries(canvas: &mut MenuCanvas, frame: &Frame, view: &View<'_>, rows: &Rows<'_>, lit: bool) {
    let s = frame.s;
    let count = rows.labels.len();
    if count == 0 {
        return;
    }
    let m = metrics(count);
    if let Some(title) = rows.title.or_else(|| page_title(view.page, view.siege)) {
        let [x, y] = on_circle(entry_offset(0, count) - m.pitch.max(56.0));
        text(
            canvas,
            TextFamily::Display,
            format_args!("{title}"),
            frame.rect(x, y - 15.0, 600.0, 30.0),
            24.0 * s,
            color::alpha(color::holo(), 0.85),
            FontWeight::Semibold,
            TextAlign::Start,
        );
    }
    for (row, label) in rows.labels.iter().enumerate() {
        let chosen = row == view.selected_row;
        let enabled = rows.enabled.get(row).copied().unwrap_or(true);
        let hint = rows.hints.get(row).map_or("", String::as_str);
        let colour = match (chosen, enabled, tone(view.page, row, label)) {
            (true, true, _) if !lit => color::text(),
            (true, true, Tone::Leaving) => color::ember(),
            (true, true, _) => color::gold_bright(),
            (true, false, _) => color::muted(),
            (false, false, _) => color::alpha(color::quiet(), 0.6),
            (false, true, Tone::Back) => color::quiet(),
            (false, true, _) => color::muted(),
        };
        let size = if chosen { m.chosen } else { m.size };
        let [start, y] = entry_point(row, count);
        let x = start + entry_indent(view.page);
        let picture = (view.page == Page::Main)
            .then(|| Entry::at(row))
            .flatten()
            .and_then(|entry| crate::settings_icons::picture(entry.picture()));
        if let Some(picture) = picture {
            let side = if chosen {
                ENTRY_PICTURE + 4.0
            } else {
                ENTRY_PICTURE
            };
            let mut quad = picture.quad(frame.rect(start, y - side * 0.5, side, side));
            if let DrawCommand::TexturedQuadUv { color, .. } = &mut quad {
                color.a = if chosen { 1.0 } else { 0.7 };
            }
            let _ = canvas.draw_list_mut().push(quad);
        }
        let rect = frame.rect(x, y - size * 0.6, 640.0, size * 1.2);
        if m.hints || hint.is_empty() {
            text(
                canvas,
                TextFamily::Display,
                format_args!("{label}"),
                rect,
                size * s,
                colour,
                FontWeight::Regular,
                TextAlign::Start,
            );
        } else {
            // A compact page has no room under the chosen entry: the row's
            // detail (a client number, a Siege class's side) follows its label.
            text(
                canvas,
                TextFamily::Display,
                format_args!("{label}, {hint}"),
                rect,
                size * s,
                colour,
                FontWeight::Regular,
                TextAlign::Start,
            );
        }
        if chosen && lit && m.hints && !hint.is_empty() {
            text(
                canvas,
                TextFamily::Body,
                format_args!("{hint}"),
                frame.rect(x + 2.0, y + 20.0, 600.0, 24.0),
                17.0 * s,
                color::muted(),
                FontWeight::Regular,
                TextAlign::Start,
            );
        }
        if let Some(team) = rows.marks.get(row).copied().flatten() {
            let height = size * 0.62;
            let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
                rect: frame.rect(x - 14.0, y - height * 0.5, 5.0, height),
                radius: 2.5 * s,
                color: team_colour(team),
            });
        }
        canvas.hit_region(
            row as u16,
            frame.rect(start - 24.0, y - m.pitch * 0.5, ENTRY_REACH, m.pitch),
        );
    }
}

/// The keys of the page, bottom centre: on the main page those of what has the
/// keyboard (the list, the row, the card or the chat). `chat` says whether the chat is
/// docked and typed in.
fn keys(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    page: Page,
    focus: Focus,
    chat: Option<bool>,
) -> [f32; 2] {
    let typing = chat == Some(true);
    let (list_tab, card_tab) = if chat.is_some() {
        ("next area", "chat")
    } else {
        ("tools and match", "list")
    };
    let s = frame.s;
    let back = if page == Page::Main { "resume" } else { "back" };
    let enter = match page {
        Page::Players => "report",
        Page::ReportPlayer => "write",
        _ => "open",
    };
    let rows: [(&[&str], &str); 5] = match (page, focus) {
        (Page::Main, _) if typing => [
            (&["Enter"], "send"),
            (&["Esc"], "stop typing"),
            (&["Backspace"], "erase"),
            (&[], ""),
            (&[], ""),
        ],
        (Page::Main, Focus::Chat) => [
            (&["Enter"], "type"),
            (&["Tab"], "list"),
            (&["Esc"], "list"),
            (&[], ""),
            (&[], ""),
        ],
        (Page::Main, Focus::List) => [
            (&["Up", "Down"], "choose"),
            (&["1-7"], "open"),
            (&["Tab"], list_tab),
            (&["Enter"], enter),
            (&["Esc"], back),
        ],
        (Page::Main, Focus::Row(_)) => [
            (&["Left", "Right"], "choose"),
            (&["Tab"], "match"),
            (&["Enter"], "open"),
            (&["Down", "Esc"], "list"),
            (&[], ""),
        ],
        (Page::Main, Focus::Card(control)) => [
            (&["Arrows"], "choose"),
            (&["Tab"], card_tab),
            (
                &["Enter"],
                match control {
                    Control::VoteYes | Control::VoteNo => "vote",
                    Control::Team(sjk_client::LegacyTeamChoice::Spectator) => "spectate",
                    Control::Team(_) => "join",
                    Control::SiegeClass | Control::CallVote => "open",
                },
            ),
            (&["Esc"], "list"),
            (&[], ""),
        ],
        _ => [
            (&["Up", "Down"], "choose"),
            (&["Enter"], enter),
            (&["Esc"], back),
            (&[], ""),
            (&[], ""),
        ],
    };
    let rows = rows.iter().filter(|(caps, _)| !caps.is_empty());
    let gap = 24.0 * s;
    let total: f32 = rows
        .clone()
        .map(|(caps, action)| key_hint_width(caps, action, s) + gap)
        .sum::<f32>()
        - gap;
    // Centred, but between the profile card and the docked chat's column.
    let [centre, y] = frame.point(960.0, KEYS_Y);
    let [limit, _] = frame.point(KEYS_RIGHT, 0.0);
    let [floor, _] = frame.point(KEYS_LEFT, 0.0);
    let start = (centre - total * 0.5).min(limit - total).max(floor);
    let mut x = start;
    for (caps, action) in rows {
        x = key_hint(canvas, caps, action, x, y, s) + gap;
    }
    [
        (start - frame.origin[0]) / s,
        (start + total - frame.origin[0]) / s,
    ]
}

/// The Players table's columns, in frame pixels: its left edge and width, the
/// name's start, the score's and ping's right ends, the hub column's start.
const TABLE_X: f32 = 340.0;
const TABLE_WIDTH: f32 = 960.0;
const TABLE_NAME: f32 = 30.0;
const TABLE_SCORE: f32 = 700.0;
const TABLE_PING: f32 = 800.0;
const TABLE_HUB: f32 = 840.0;
/// The table's title, its header line and first row, and the rows' pitch.
const TABLE_TITLE_Y: f32 = 164.0;
const TABLE_HEAD_Y: f32 = 232.0;
const TABLE_TOP: f32 = 262.0;
const TABLE_PITCH: f32 = 37.0;

/// The Players page: a small scoreboard of everyone on the server (name, score,
/// ping, what the SJK hub knows), More players... and Back under them, the chosen
/// row lit gold.
fn players_table(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    view: &View<'_>,
    rows: &Rows<'_>,
    roster: &players::State,
) {
    let s = frame.s;
    text(
        canvas,
        TextFamily::Display,
        format_args!("Players"),
        frame.rect(TABLE_X, TABLE_TITLE_Y, 600.0, 34.0),
        30.0 * s,
        color::alpha(color::holo(), 0.9),
        FontWeight::Semibold,
        TextAlign::Start,
    );
    let (line, colour) = match roster.gate().reason() {
        Some(reason) => (reason, color::ember()),
        None => (
            "Choose a player to report them to the SJK team",
            color::muted(),
        ),
    };
    text(
        canvas,
        TextFamily::Body,
        format_args!("{} on the server.  {line}", Players(roster.count())),
        frame.rect(TABLE_X, TABLE_TITLE_Y + 38.0, TABLE_WIDTH, 24.0),
        17.0 * s,
        colour,
        FontWeight::Regular,
        TextAlign::Start,
    );
    let head = |canvas: &mut MenuCanvas, x: f32, width: f32, label: &str, align| {
        text(
            canvas,
            TextFamily::Body,
            format_args!("{label}"),
            frame.rect(TABLE_X + x, TABLE_HEAD_Y, width, 22.0),
            14.0 * s,
            color::quiet(),
            FontWeight::Semibold,
            align,
        );
    };
    head(canvas, TABLE_NAME, 400.0, "NAME", TextAlign::Start);
    head(canvas, TABLE_SCORE - 100.0, 100.0, "SCORE", TextAlign::End);
    head(canvas, TABLE_PING - 90.0, 90.0, "PING", TextAlign::End);
    head(canvas, TABLE_HUB, 150.0, "SJK HUB", TextAlign::Start);
    fade_across(
        canvas,
        frame.rect(TABLE_X, TABLE_TOP - 6.0, TABLE_WIDTH, 1.0),
        color::alpha(color::holo(), 0.4),
        color::alpha(color::holo(), 0.05),
    );
    let shown = roster.shown();
    for (row, label) in rows.labels.iter().enumerate() {
        let y = TABLE_TOP + row as f32 * TABLE_PITCH;
        let chosen = row == view.selected_row;
        let band = frame.rect(TABLE_X, y, TABLE_WIDTH, TABLE_PITCH - 3.0);
        if chosen {
            fade_across(
                canvas,
                band,
                color::alpha(color::gold(), 0.2),
                color::alpha(color::gold(), 0.03),
            );
            let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
                rect: frame.rect(TABLE_X, y + 4.0, 4.0, TABLE_PITCH - 11.0),
                radius: 2.0 * s,
                color: color::gold_bright(),
            });
        }
        let cell = |x: f32, width: f32| frame.rect(TABLE_X + x, y + 2.0, width, TABLE_PITCH - 6.0);
        match shown.get(row) {
            Some(player) => {
                table_row(canvas, frame, roster.team_game(), player, chosen, y, &cell);
            }
            None => {
                let colour = match (chosen, label.as_str()) {
                    (true, _) => color::gold_bright(),
                    (false, "Back") => color::quiet(),
                    (false, _) => color::muted(),
                };
                text(
                    canvas,
                    TextFamily::Display,
                    format_args!("{label}"),
                    cell(TABLE_NAME, 500.0),
                    22.0 * s,
                    colour,
                    FontWeight::Regular,
                    TextAlign::Start,
                );
            }
        }
        canvas.hit_region(row as u16, band);
    }
}

/// One player's row of the Players table.
fn table_row(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    team_game: bool,
    player: &Player,
    chosen: bool,
    y: f32,
    cell: &dyn Fn(f32, f32) -> Rect,
) {
    let s = frame.s;
    let watching = player.team == 3;
    if team_game && matches!(player.team, 1 | 2) {
        let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
            rect: frame.rect(TABLE_X + 14.0, y + 9.0, 4.0, TABLE_PITCH - 21.0),
            radius: 2.0 * s,
            color: team_colour(player.team),
        });
    }
    let name_colour = match (chosen, watching) {
        (true, _) => color::gold_bright(),
        (false, true) => color::muted(),
        (false, false) => color::text(),
    };
    text(
        canvas,
        TextFamily::Display,
        format_args!("{}", player.name),
        cell(TABLE_NAME, TABLE_SCORE - TABLE_NAME - 120.0),
        23.0 * s,
        name_colour,
        FontWeight::Regular,
        TextAlign::Start,
    );
    let number = |canvas: &mut MenuCanvas, x: f32, width: f32, value: std::fmt::Arguments<'_>| {
        text(
            canvas,
            TextFamily::Display,
            value,
            cell(x - width, width),
            22.0 * s,
            if chosen {
                color::text()
            } else {
                color::muted()
            },
            FontWeight::Regular,
            TextAlign::End,
        );
    };
    match player.score {
        Some(score) if !watching => number(canvas, TABLE_SCORE, 100.0, format_args!("{score}")),
        _ => number(canvas, TABLE_SCORE, 100.0, format_args!("-")),
    }
    match (player.bot, player.ping) {
        (true, _) => number(canvas, TABLE_PING, 90.0, format_args!("bot")),
        (false, Some(ping)) => number(canvas, TABLE_PING, 90.0, format_args!("{ping}")),
        (false, None) => number(canvas, TABLE_PING, 90.0, format_args!("-")),
    }
    let (hub, colour) = match (&player.hub, player.you) {
        (Some(hub), true) if hub.verified => ("You, verified", color::gold_bright()),
        (Some(_), true) => ("You, SJK", color::holo()),
        (None, true) => ("You", color::quiet()),
        (Some(hub), false) if hub.verified => ("Verified", color::gold_bright()),
        (Some(hub), false) if hub.trust == Some(Trust::Trusted) => ("Trusted", color::TRUSTED),
        (Some(hub), false) if hub.trust == Some(Trust::Banned) => ("Chat banned", color::ember()),
        (Some(_), false) => ("SJK", color::holo()),
        (None, false) => ("", color::quiet()),
    };
    if !hub.is_empty() {
        text(
            canvas,
            TextFamily::Body,
            format_args!("{hub}"),
            cell(TABLE_HUB, 150.0),
            16.0 * s,
            colour,
            FontWeight::Regular,
            TextAlign::Start,
        );
    }
}

/// A player's card on the right, in the match card's place: their name, slot and
/// side, what the SJK hub knows of them, their score and ping, and whether they can
/// be reported (`status`, gold when `open`, else why not).
fn player_card(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    player: &Player,
    team_game: bool,
    status: &str,
    open: bool,
) -> f32 {
    let s = frame.s;
    let rule = |canvas: &mut MenuCanvas, y: f32| {
        fade_across(
            canvas,
            frame.rect(CARD_X, y, CARD_WIDTH, 1.0),
            color::alpha(color::holo(), 0.45),
            color::alpha(color::holo(), 0.08),
        );
    };
    let body = |canvas: &mut MenuCanvas, y: f32, colour: Color, value: std::fmt::Arguments<'_>| {
        text(
            canvas,
            TextFamily::Body,
            value,
            frame.rect(CARD_X, y, CARD_WIDTH, 24.0),
            17.0 * s,
            colour,
            FontWeight::Regular,
            TextAlign::Start,
        );
    };
    let mut y = CARD_TOP;
    // An SJK player's picture (or their initial) before their name.
    let name_x = match &player.hub {
        Some(hub) => {
            let radius = 34.0;
            crate::profile_card::avatar(
                canvas,
                frame.point(CARD_X + radius, CARD_TOP + radius + 4.0),
                radius * s,
                &crate::profile_card::Avatar {
                    key_id: &hub.key_id,
                    version: &hub.avatar,
                    name: &player.name,
                    verified: hub.verified,
                    tick: hub.tick,
                    trust: hub.trust,
                    preview: false,
                    lit: false,
                },
            );
            CARD_X + radius * 2.0 + 18.0
        }
        None => CARD_X,
    };
    let name_width = CARD_X + CARD_WIDTH - name_x;
    // The JoF emblem on the name's left ([`crate::jof_tag`]).
    let jof = if let Some(clan) = crate::jof_tag::clan(&player.name) {
        let side = crate::jof_tag::side(38.0);
        let emblem = frame.rect(name_x, y + 23.0 - side * 0.5, side, side);
        crate::jof_tag::draw(
            clan,
            emblem.x,
            emblem.y + emblem.height * 0.5,
            emblem.height,
            1.0,
            |command| {
                let _ = canvas.draw_list_mut().push(command);
            },
        );
        crate::jof_tag::room(clan, side)
    } else {
        0.0
    };
    text(
        canvas,
        TextFamily::Display,
        format_args!("{}", player.name),
        frame.rect(name_x + jof, y, name_width - jof, 46.0),
        38.0 * s,
        color::text(),
        FontWeight::Regular,
        TextAlign::Start,
    );
    y += 50.0;
    let side = player.side(team_game);
    let what = match (player.you, player.bot) {
        (true, _) => ", you",
        (_, true) => ", a bot",
        _ => "",
    };
    let slot_line = frame.rect(name_x, y, name_width, 24.0);
    if side.is_empty() {
        text(
            canvas,
            TextFamily::Body,
            format_args!("Slot {}{what}", player.slot),
            slot_line,
            17.0 * s,
            color::quiet(),
            FontWeight::Regular,
            TextAlign::Start,
        );
    } else {
        text(
            canvas,
            TextFamily::Body,
            format_args!("Slot {}, {side}{what}", player.slot),
            slot_line,
            17.0 * s,
            color::quiet(),
            FontWeight::Regular,
            TextAlign::Start,
        );
    }
    y += 40.0;
    rule(canvas, y);
    y += 22.0;
    let (hub, colour) = match &player.hub {
        Some(hub) if hub.verified => ("Verified SJK player", color::gold_bright()),
        Some(hub) => match hub.trust {
            Some(Trust::New) => ("New SJK player", color::holo()),
            Some(Trust::Trusted) => ("Trusted SJK player", color::TRUSTED),
            Some(Trust::Banned) => ("SJK player, banned from the chat", color::ember()),
            _ => ("SJK player", color::holo()),
        },
        None => ("Not known to the SJK hub", color::muted()),
    };
    text(
        canvas,
        TextFamily::Display,
        format_args!("{hub}"),
        frame.rect(CARD_X, y, CARD_WIDTH, 34.0),
        28.0 * s,
        colour,
        FontWeight::Regular,
        TextAlign::Start,
    );
    y += 38.0;
    if let Some(hub) = &player.hub {
        // Key ids never show in the game, the player's own or anyone else's.
        body(
            canvas,
            y,
            color::quiet(),
            format_args!("Known as {}", hub.name),
        );
    }
    y += 40.0;
    // The medals the SJK team gave them: medallions with their names, two a line.
    if let Some(hub) = player.hub.as_ref().filter(|hub| !hub.medals.is_empty()) {
        let column = CARD_WIDTH / 2.0;
        let mut lines = 0;
        for (index, (medal, count)) in hub.medals.iter().enumerate() {
            let x = CARD_X + (index % 2) as f32 * column;
            let row_y = y + (index / 2) as f32 * MEDAL_PITCH;
            let icon = frame.rect(x, row_y, 36.0, 36.0);
            let _ = canvas.draw_list_mut().push(DrawCommand::TexturedQuad {
                rect: icon,
                texture: medal.icon(),
                color: Color::new(1.0, 1.0, 1.0, 1.0),
            });
            crate::medals::rank::icon_device(canvas.draw_list_mut(), hub.medals.rank(medal), icon);
            text(
                canvas,
                TextFamily::Body,
                format_args!("{}", medal.label(count)),
                frame.rect(x + 46.0, row_y + 6.0, column - 52.0, 24.0),
                17.0 * s,
                color::text(),
                FontWeight::Regular,
                TextAlign::Start,
            );
            lines = index / 2 + 1;
        }
        y += lines as f32 * MEDAL_PITCH + 4.0;
    }
    let cells = [
        (
            "Score",
            player.score.filter(|_| player.team != 3),
            "Watching",
        ),
        ("Ping", player.ping.filter(|_| !player.bot), "-"),
    ];
    for (index, (caption, value, none)) in cells.into_iter().enumerate() {
        let x = CARD_X + index as f32 * CARD_WIDTH / 3.0;
        let rect = frame.rect(x, y, CARD_WIDTH / 3.0, 56.0);
        match value {
            Some(value) => text(
                canvas,
                TextFamily::Display,
                format_args!("{value}"),
                rect,
                50.0 * s,
                color::text(),
                FontWeight::Regular,
                TextAlign::Start,
            ),
            None => text(
                canvas,
                TextFamily::Display,
                format_args!("{none}"),
                rect,
                30.0 * s,
                color::muted(),
                FontWeight::Regular,
                TextAlign::Start,
            ),
        }
        text(
            canvas,
            TextFamily::Body,
            format_args!("{caption}"),
            frame.rect(x, y + 58.0, CARD_WIDTH / 3.0, 22.0),
            15.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Start,
        );
    }
    y += 104.0;
    rule(canvas, y);
    y += 22.0;
    if open {
        body(canvas, y, color::gold_bright(), format_args!("{status}"));
    } else {
        let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
            rect: frame.rect(CARD_X, y + 4.0, 4.0, 16.0),
            radius: 2.0 * s,
            color: color::ember(),
        });
        text(
            canvas,
            TextFamily::Body,
            format_args!("{status}"),
            frame.rect(CARD_X + 14.0, y, CARD_WIDTH - 14.0, 24.0),
            17.0 * s,
            color::text(),
            FontWeight::Regular,
            TextAlign::Start,
        );
    }
    y + 44.0
}

/// The Trade button's width, and its words beside it on one line: the hint, or why not
/// (Creyon, 24/10/2026: at 220 the hint was cut off).
const TRADE_BUTTON_W: f32 = 140.0;
const TRADE_WORDS_X: f32 = CARD_X + TRADE_BUTTON_W + 14.0;
const TRADE_WORDS_W: f32 = CARD_X + CARD_WIDTH - TRADE_WORDS_X;
const TRADE_WORDS_SIZE: f32 = 16.0;

/// Trade on the player card, under its status line: the gold button when the player can
/// be asked (`blocked` none) with what it does (`hint`), else the button dimmed and why.
fn trade_button(canvas: &mut MenuCanvas, frame: &Frame, y: f32, blocked: Option<&str>, hint: &str) {
    kit::button(
        canvas,
        frame,
        [CARD_X, y, TRADE_BUTTON_W, 50.0],
        "Trade",
        true,
        blocked.is_none(),
        false,
        TRADE_TOKEN,
    );
    let words = blocked.unwrap_or(hint);
    text(
        canvas,
        TextFamily::Body,
        format_args!("{words}"),
        frame.rect(TRADE_WORDS_X, y + 13.0, TRADE_WORDS_W, 24.0),
        TRADE_WORDS_SIZE * frame.s,
        if blocked.is_none() {
            color::muted()
        } else {
            color::quiet()
        },
        FontWeight::Regular,
        TextAlign::Start,
    );
}

/// What the player is in the match.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum You {
    /// Spectating, or not known.
    #[default]
    Watching,
    /// Playing, with `score` and `rank` (`persistant[PERS_RANK]`: 0 first,
    /// with `RANK_TIED_FLAG`).
    Playing { score: i32, rank: u32 },
}

/// The local player as the card reads them from the latest snapshot.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Local {
    pub(crate) team: u8,
    pub(crate) spectator: bool,
    /// `persistant[PERS_SCORE]`.
    pub(crate) score: i32,
    /// `persistant[PERS_RANK]`.
    pub(crate) rank: u32,
}

/// `RANK_TIED_FLAG` in `persistant[PERS_RANK]`.
const RANK_TIED: u32 = 0x4000;
/// `CS_LEVEL_START_TIME`.
const CS_LEVEL_START_TIME: usize = 21;

/// What the match card shows: the server, the map and mode with its limits,
/// the clock, the player's score and place (or the teams'), and who plays.
/// Kept between frames and refreshed from the live session ([`Self::refresh`]);
/// the server's info and the player counts are read again once a second.
#[derive(Debug, Default)]
pub(crate) struct Card {
    /// A match is on: the card shows.
    known: bool,
    hostname: String,
    address: String,
    /// The map without `mp/`.
    map: String,
    mode: &'static str,
    /// The limits in words ("30 frags, 20 minutes"), or "no limits".
    limits: String,
    team_game: bool,
    /// The time limit in milliseconds (0 for none).
    limit_ms: i32,
    /// Time left (`counting_down`) or played, in milliseconds.
    clock_ms: i32,
    counting_down: bool,
    you: You,
    team: u8,
    team_scores: [i32; 2],
    playing: usize,
    watching: usize,
    slots: i32,
    /// The vote on in words (a poll's question, with its colours), with its counts,
    /// the time it has left, whether it is the player's team's and whether it is a poll
    /// (and who asked, when the server says); empty when none is.
    vote: String,
    vote_yes: i32,
    vote_no: i32,
    vote_ms: i32,
    vote_team: bool,
    vote_poll: bool,
    vote_asker: String,
    /// Server time of the last read of the server's info.
    read_at: Option<i32>,
    /// A made-up card the tests set stays as it is.
    #[cfg(test)]
    held: bool,
}

impl Card {
    /// Refresh from `game` at server time `time`: the `local` player, the
    /// teams' scores, the `address` the client joined and the question of a JA+ poll
    /// on (`poll`, [`sjk_client::PollPrint`]).
    pub(crate) fn refresh(
        &mut self,
        game: &GameState,
        local: Local,
        time: i32,
        team_scores: [i32; 2],
        address: Option<&str>,
        poll: Option<&sjk_client::PollPrint>,
    ) {
        #[cfg(test)]
        if self.held {
            return;
        }
        let stale = self
            .read_at
            .is_none_or(|read| time < read || time - read >= 1_000);
        if !self.known || stale {
            self.read_at = Some(time);
            self.read_server(game, address);
        }
        self.known = true;
        self.team = local.team;
        self.team_scores = team_scores;
        self.you = if local.spectator {
            You::Watching
        } else {
            You::Playing {
                score: local.score,
                rank: local.rank,
            }
        };
        let start = game
            .config_string(CS_LEVEL_START_TIME)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|text| text.trim().parse::<i32>().ok())
            .unwrap_or(0);
        let elapsed = time.saturating_sub(start).max(0);
        self.counting_down = self.limit_ms > 0 && elapsed <= self.limit_ms;
        self.clock_ms = if self.counting_down {
            self.limit_ms - elapsed
        } else {
            elapsed
        };
        let vote = sjk_client::legacy_team_vote(game, local.team, time)
            .filter(|vote| vote.active)
            .unwrap_or_else(|| sjk_client::legacy_global_vote(game, time));
        self.vote.clear();
        self.vote_asker.clear();
        self.vote_poll = false;
        if vote.active {
            let global = vote.scope == sjk_client::LegacyVoteScope::Global;
            let ask = sjk_client::VoteAsk::read(vote.text, poll.filter(|_| global));
            let _ = write!(self.vote, "{ask}");
            if let sjk_client::VoteAsk::Poll { asker, .. } = ask {
                self.vote_poll = true;
                self.vote_asker.push_str(asker);
            }
            self.vote_yes = vote.yes;
            self.vote_no = vote.no;
            self.vote_ms = vote.remaining_ms;
            self.vote_team = !global;
        }
    }

    /// What Yes (`yes`) or No sends for the vote on: `teamvote` for the team's.
    pub(crate) fn vote_command(&self, yes: bool) -> &'static str {
        match (self.vote_team, yes) {
            (false, true) => "vote yes",
            (false, false) => "vote no",
            (true, true) => "teamvote yes",
            (true, false) => "teamvote no",
        }
    }

    /// Whether a match is on: the card shows.
    pub(crate) fn is_known(&self) -> bool {
        self.known
    }

    /// No match is on (the menu opened without a server): the card hides.
    pub(crate) fn forget(&mut self) {
        #[cfg(test)]
        if self.held {
            return;
        }
        self.known = false;
        self.read_at = None;
    }

    /// Read the server's info and count its players.
    fn read_server(&mut self, game: &GameState, address: Option<&str>) {
        let info = game.server_info();
        let get = |key: &str| info.as_ref().and_then(|info| info.get(key)).unwrap_or("");
        let number = |key: &str| {
            info.as_ref()
                .and_then(|info| info.get_i32(key))
                .unwrap_or(0)
        };
        self.hostname.clear();
        self.hostname.push_str(get("sv_hostname"));
        self.address.clear();
        self.address.push_str(address.unwrap_or(""));
        let map = get("mapname");
        self.map.clear();
        self.map.push_str(map.strip_prefix("mp/").unwrap_or(map));
        let gametype = info.as_ref().and_then(|info| info.get_i32("g_gametype"));
        self.mode = crate::server_browser::gametype_name(gametype);
        self.team_game = gametype.is_some_and(|gametype| gametype >= 6);
        let minutes = number("timelimit").max(0);
        self.limit_ms = minutes.saturating_mul(60_000);
        // The one score limit the game type plays to, as the stock about
        // screen shows it (`ingame_about.menu`).
        let (key, words) = match gametype {
            Some(3 | 4) => ("duellimit", "duel wins"),
            Some(8 | 9) => ("capturelimit", "captures"),
            _ => ("fraglimit", "frags"),
        };
        let score = number(key);
        self.limits.clear();
        if score > 0 {
            let _ = write!(self.limits, "{score} {words}");
        }
        if minutes > 0 {
            if !self.limits.is_empty() {
                self.limits.push_str(", ");
            }
            let _ = write!(self.limits, "{minutes} minutes");
        }
        if self.limits.is_empty() {
            self.limits.push_str("no limits");
        }
        self.slots = number("sv_maxclients");
        self.playing = 0;
        self.watching = 0;
        for client in 0..sjk_protocol::player_slots() {
            let Some(text) = crate::player_info::player_info(game, client)
                .filter(|bytes| !bytes.is_empty())
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
            else {
                continue;
            };
            let team = InfoString::parse(text)
                .ok()
                .and_then(|info| info.get_i32("t"));
            if team == Some(3) {
                self.watching += 1;
            } else {
                self.playing += 1;
            }
        }
    }
}

/// The long coloured question of [`Card::for_poll_shot`] and the HUD's poll shot, as
/// long as JA+ lets one be (149 characters).
#[cfg(test)]
pub(crate) const POLL_SHOT: &str = "Should the ^3Friday duel night^7 move to ^2Saturdays^7 at 21:00, with     ^1no saber throw^7 and a short break between rounds? Say why in the ^5SJK chat^7 please!";

/// "1st", "2nd", "3rd", "11th".
fn ordinal(place: u32) -> &'static str {
    match (place % 100, place % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    }
}

/// A clock of `millis` as minutes and seconds ("12:04").
struct Clock(i32);

impl std::fmt::Display for Clock {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let seconds = self.0.max(0) / 1_000;
        write!(formatter, "{}:{:02}", seconds / 60, seconds % 60)
    }
}

/// One of the card's numbers: what it is under it, a team's colour beside it.
enum Cell {
    Score(i32),
    Place { place: u32, tied: bool, of: usize },
    Team { team: u8, score: i32, yours: bool },
    Clock { millis: i32, left: bool },
}

/// The match card, on the right: the server and its address, the map with its
/// mode and limits, the numbers that matter (score, place or the teams', the
/// clock) and who plays. On the `main` page the side's line says whether the player
/// watches, and the controls follow ([`dock::card_controls`]).
fn draw_card(canvas: &mut MenuCanvas, frame: &Frame, card: &Card, main: bool) {
    let s = frame.s;
    let rule = |canvas: &mut MenuCanvas, y: f32| {
        fade_across(
            canvas,
            frame.rect(CARD_X, y, CARD_WIDTH, 1.0),
            color::alpha(color::holo(), 0.45),
            color::alpha(color::holo(), 0.08),
        );
    };
    let body = |canvas: &mut MenuCanvas, y: f32, colour: Color, value: std::fmt::Arguments<'_>| {
        text(
            canvas,
            TextFamily::Body,
            value,
            frame.rect(CARD_X, y, CARD_WIDTH, 24.0),
            17.0 * s,
            colour,
            FontWeight::Regular,
            TextAlign::Start,
        );
    };
    let mut y = CARD_TOP;
    let name = if card.hostname.is_empty() {
        "This server"
    } else {
        card.hostname.as_str()
    };
    text(
        canvas,
        TextFamily::Display,
        format_args!("{name}"),
        frame.rect(CARD_X, y, CARD_WIDTH, 46.0),
        38.0 * s,
        color::text(),
        FontWeight::Regular,
        TextAlign::Start,
    );
    y += 50.0;
    if !card.address.is_empty() {
        body(canvas, y, color::quiet(), format_args!("{}", card.address));
    }
    y += 40.0;
    rule(canvas, y);
    y += 22.0;
    text(
        canvas,
        TextFamily::Display,
        format_args!("{}", card.map),
        frame.rect(CARD_X, y, CARD_WIDTH, 40.0),
        34.0 * s,
        color::text(),
        FontWeight::Regular,
        TextAlign::Start,
    );
    y += 44.0;
    body(
        canvas,
        y,
        color::muted(),
        format_args!("{}, {}", card.mode, card.limits),
    );
    y += 50.0;
    // The numbers.
    let mut cells: [Option<Cell>; 4] = [None, None, None, None];
    let mut count = 0;
    let mut push = |cell| {
        cells[count] = Some(cell);
        count += 1;
    };
    if card.team_game {
        for team in [1_u8, 2] {
            push(Cell::Team {
                team,
                score: card.team_scores[usize::from(team - 1)],
                yours: card.team == team,
            });
        }
    }
    if let You::Playing { score, rank } = card.you {
        push(Cell::Score(score));
        if !card.team_game {
            push(Cell::Place {
                place: (rank & !RANK_TIED) + 1,
                tied: rank & RANK_TIED != 0,
                of: card.playing,
            });
        }
    }
    push(Cell::Clock {
        millis: card.clock_ms,
        left: card.counting_down,
    });
    let width = CARD_WIDTH / count.max(3) as f32;
    let size = if count > 3 { 42.0 } else { 50.0 };
    for (index, cell) in cells.iter().flatten().enumerate() {
        let x = CARD_X + index as f32 * width;
        let value = frame.rect(x, y, width, 56.0);
        let label = frame.rect(x, y + 58.0, width, 22.0);
        let number = |canvas: &mut MenuCanvas, value_text: std::fmt::Arguments<'_>| {
            text(
                canvas,
                TextFamily::Display,
                value_text,
                value,
                size * s,
                color::text(),
                FontWeight::Regular,
                TextAlign::Start,
            );
        };
        let caption = |canvas: &mut MenuCanvas, caption_text: std::fmt::Arguments<'_>| {
            text(
                canvas,
                TextFamily::Body,
                caption_text,
                label,
                15.0 * s,
                color::muted(),
                FontWeight::Regular,
                TextAlign::Start,
            );
        };
        match *cell {
            Cell::Score(score) => {
                number(canvas, format_args!("{score}"));
                caption(canvas, format_args!("Your score"));
            }
            Cell::Place { place, tied, of } => {
                number(canvas, format_args!("{place}{}", ordinal(place)));
                if tied {
                    caption(canvas, format_args!("Tied, of {of}"));
                } else {
                    caption(canvas, format_args!("Of {of}"));
                }
            }
            Cell::Team { team, score, yours } => {
                let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
                    rect: frame.rect(x, y + 62.0, 4.0, 14.0),
                    radius: 2.0 * s,
                    color: team_colour(team),
                });
                number(canvas, format_args!("{score}"));
                let caption_rect = frame.rect(x + 10.0, y + 58.0, width - 10.0, 22.0);
                text(
                    canvas,
                    TextFamily::Body,
                    format_args!(
                        "{}",
                        match (yours, team) {
                            (true, _) => "Your team",
                            (false, 1) => "Red team",
                            (false, _) => "Blue team",
                        }
                    ),
                    caption_rect,
                    15.0 * s,
                    color::muted(),
                    FontWeight::Regular,
                    TextAlign::Start,
                );
            }
            Cell::Clock { millis, left } => {
                number(canvas, format_args!("{}", Clock(millis)));
                caption(
                    canvas,
                    format_args!("{}", if left { "Time left" } else { "Played" }),
                );
            }
        }
    }
    y += 104.0;
    rule(canvas, y);
    y += 22.0;
    body(
        canvas,
        y,
        color::muted(),
        format_args!(
            "{} playing, {} watching, {} slots",
            card.playing, card.watching, card.slots
        ),
    );
    if card.you == You::Watching && !main {
        body(
            canvas,
            y + 28.0,
            color::quiet(),
            format_args!("You are spectating"),
        );
    }
}

/// Where this frame's SJK UI text goes: the UI's families once they are
/// loaded, Inter (in `vertices`) until then.
pub(crate) fn text_target<'a>(
    fonts: &'a mut GameFonts,
    vertices: &'a mut Vec<TextVertex>,
    font: &'a UiFont,
) -> TextTarget<'a> {
    if fonts.has_sjk() {
        let style = font.style();
        match fonts.sjk() {
            Some(families) => TextTarget::Families(families, style),
            None => unreachable!("checked above"),
        }
    } else {
        let (vertices, font) = fonts.menu(vertices, font);
        TextTarget::Inter(vertices, font)
    }
}

#[cfg(test)]
impl Card {
    /// A made-up match for the world shots and tests: an FFA on duel6, or a
    /// CTF (`team_game`) with the player on blue; the player spectating when
    /// `watching`. It stays as set ([`Self::refresh`] leaves it).
    pub(crate) fn for_shot(team_game: bool, watching: bool) -> Self {
        let mut card = Self {
            known: true,
            hostname: "^5Yavin ^7Saber Club".to_owned(),
            address: "192.0.2.11:29070".to_owned(),
            map: "duel6".to_owned(),
            mode: if team_game { "CTF" } else { "FFA" },
            limits: if team_game {
                "8 captures, 20 minutes".to_owned()
            } else {
                "30 frags, 20 minutes".to_owned()
            },
            team_game,
            limit_ms: 20 * 60_000,
            clock_ms: 12 * 60_000 + 4_000,
            counting_down: true,
            you: if watching {
                You::Watching
            } else {
                You::Playing { score: 17, rank: 2 }
            },
            team: if watching {
                3
            } else if team_game {
                2
            } else {
                0
            },
            team_scores: [3, 5],
            playing: 14,
            watching: 2,
            slots: 24,
            vote: String::new(),
            vote_yes: 0,
            vote_no: 0,
            vote_ms: 0,
            vote_team: false,
            vote_poll: false,
            vote_asker: String::new(),
            read_at: None,
            held: true,
        };
        card.vote.push_str("Change map to mp/ffa3");
        card.vote_yes = 4;
        card.vote_no = 1;
        card.vote_ms = 18_400;
        card
    }

    /// A made-up card with a JA+ poll on (a long question in colours), for the world
    /// shots and the tests.
    pub(crate) fn for_poll_shot() -> Self {
        let mut card = Self::for_shot(false, false);
        card.vote.clear();
        card.vote.push_str(POLL_SHOT);
        card.vote_poll = true;
        card.vote_asker.push_str("^5JoF^7 Rain");
        card.vote_yes = 9;
        card.vote_no = 3;
        card
    }

    /// A made-up Siege on duel6 with the player on red, for the world shots.
    pub(crate) fn for_siege_shot() -> Self {
        let mut card = Self::for_shot(true, false);
        card.mode = "Siege";
        card.limits = "20 minutes".to_owned();
        card.team = 1;
        card
    }
}

#[cfg(test)]
mod tests {
    use super::dock::icon_token;
    use super::*;

    const VIEWPORTS: [[f32; 2]; 5] = [
        [1_920.0, 1_080.0],
        [3_840.0, 2_160.0],
        [2_560.0, 1_080.0],
        [1_440.0, 1_080.0],
        [1_024.0, 768.0],
    ];

    fn view(page: Page, selected_row: usize, team_game: bool, team: u8) -> View<'static> {
        View {
            page,
            selected_row,
            team,
            following: false,
            team_game,
            siege: false,
            red_players: 4,
            blue_players: 3,
            vote_active: true,
            staff: false,
            map_editor: false,
            _frame: std::marker::PhantomData,
        }
    }

    /// A card with every line: a vote on, both sides in a CTF on blue.
    fn full_card() -> Controls {
        Controls::for_match(super::super::sjk_focus::Match {
            known: true,
            team_game: true,
            siege: false,
            team: 2,
            following: false,
            vote: true,
        })
    }

    /// Messages for the docked chat: a short one, a long one and one in between.
    const CHAT: [chat_dock::DockLine<'static>; 3] = [
        chat_dock::DockLine {
            name: "^5JoF^7 Jedi",
            text: "anyone up for duels on ffa3?",
            verified: true,
            tick: sjk_identity::Tick::None,
            staff: false,
            creator: false,
            trust: None,
            emoji: "",
            key_id: "0123456789abcdef",
            tier: None,
            gif: None,
            official: None,
        },
        chat_dock::DockLine {
            name: "Kyle",
            text: "the new HUD looks great, but the force bar in the corner feels a bit \
                   too small at 4K and the clock could move a little to the left",
            verified: false,
            tick: sjk_identity::Tick::None,
            staff: false,
            creator: false,
            trust: None,
            emoji: "",
            key_id: "00000000000000ff",
            tier: None,
            gif: None,
            official: None,
        },
        chat_dock::DockLine {
            name: "^1Fox",
            text: "in 5 min",
            verified: false,
            tick: sjk_identity::Tick::None,
            staff: false,
            creator: false,
            trust: None,
            emoji: "",
            key_id: "fedcba9876543210",
            tier: None,
            gif: None,
            official: None,
        },
    ];

    /// The main page's row (Staff tools shown), `controls` and the chat docked in
    /// `dock`, the keyboard on `focus`.
    fn main_extras<'a>(controls: &'a Controls, focus: Focus, dock: &'a mut Dock) -> Extras<'a> {
        Extras {
            focus,
            icons: Icon::shown(true, true),
            controls,
            chat: Some(Chat {
                dock,
                view: ChatDock {
                    lines: &CHAT,
                    online: 12,
                    live: true,
                    notice: "Turn the SJK identity on to chat",
                    measure: None,
                },
            }),
        }
    }

    fn rows<const N: usize>(labels: [&str; N]) -> (Vec<String>, Vec<String>, Vec<bool>) {
        (
            labels.iter().map(|label| (*label).to_owned()).collect(),
            vec![String::new(); N],
            vec![true; N],
        )
    }

    #[test]
    fn every_page_fits_between_the_title_and_the_keys() {
        for count in 1..=18 {
            let m = metrics(count);
            let [_, top] = entry_point(0, count);
            let [_, bottom] = entry_point(count - 1, count);
            // The page's name over the first entry, the chosen one's line
            // under the last, the keys below.
            assert!(top - m.pitch.max(56.0) - 15.0 > 100.0, "{count}");
            assert!(bottom + 48.0 < KEYS_Y - 40.0, "{count}");
            for index in 0..count {
                let [x, y] = entry_point(index, count);
                // Round the dial, clear of its gold mark (and of the pointer areas'
                // start, 24 before), short of the card.
                let reach = (x - DIAL[0]).hypot(y - DIAL[1]);
                assert!(reach - 24.0 > DIAL_RADIUS + 14.0, "{count} {index}");
                assert!(x + ENTRY_REACH < CARD_X, "{count} {index}");
            }
            // A short page's entries are the dial's step apart.
            if count > 1 && count <= DIAL_ROWS {
                let step = angle(entry_offset(1, count), TEXT_RADIUS)
                    - angle(entry_offset(0, count), TEXT_RADIUS);
                assert!((step.to_degrees() - DIAL_STEP).abs() < 1e-3, "{count}");
            }
            // The chosen entry and its neighbours do not overlap.
            assert!(m.pitch >= m.chosen * 0.5 + m.size * 0.5 + 8.0, "{count}");
        }
    }

    #[test]
    fn pages_draw_within_the_canvas_with_every_row_reachable() {
        let card = Card::for_shot(false, false);
        let mut roster = players::State::for_shot(32, true, players::Gate::Open);
        roster.choose(3);
        let mut table = vec!["Player".to_owned(); players::PAGE_ITEMS];
        table.extend(["More players...".to_owned(), "Back".to_owned()]);
        let maps: Vec<String> = (0..16).map(|index| format!("mp/ffa{index}")).collect();
        let mut long: Vec<&str> = maps.iter().map(String::as_str).collect();
        long.extend(["More maps...", "Back"]);
        for viewport in VIEWPORTS {
            for (page, labels) in [
                (Page::Main, Entry::MAIN.map(Entry::label).to_vec()),
                (Page::VoteMap, long.clone()),
                (
                    Page::Leave,
                    vec!["Leave the server", "Quit to desktop", "Stay"],
                ),
                (Page::Players, table.iter().map(String::as_str).collect()),
                (
                    Page::ReportPlayer,
                    sjk_identity::Category::ALL
                        .iter()
                        .map(|category| category.label())
                        .chain(["Back"])
                        .collect(),
                ),
            ] {
                let labels: Vec<String> = labels.iter().map(|label| (*label).to_owned()).collect();
                let hints = vec!["A line".to_owned(); labels.len()];
                let enabled = vec![true; labels.len()];
                let mut canvas = MenuCanvas::new();
                let mut motion = Motion::default();
                let controls = full_card();
                let mut dock = Dock::default();
                let mut extras = if page == Page::Main {
                    main_extras(&controls, Focus::Row(Icon::Staff), &mut dock)
                } else {
                    Extras::NONE
                };
                build(
                    &mut canvas,
                    &view(page, 1, false, 0),
                    &Rows {
                        labels: &labels,
                        hints: &hints,
                        enabled: &enabled,
                        marks: &[],
                        title: None,
                    },
                    &Sides {
                        card: &card,
                        players: &roster,
                    },
                    &mut extras,
                    &mut motion,
                    viewport,
                );
                assert!(!canvas.overflowed(), "{page:?} {viewport:?}");
                for row in 0..labels.len() {
                    let rect = canvas.rect_for(row as u16).expect("the row's area");
                    assert!(
                        rect.x >= 0.0 && rect.right() <= viewport[0],
                        "{page:?} {row}"
                    );
                    assert!(
                        rect.y >= 0.0 && rect.bottom() <= viewport[1],
                        "{page:?} {row}"
                    );
                }
            }
        }
    }

    /// The profile card shows bottom left wherever the entries leave it room, answers the
    /// pointer there, and no entry's area or text reaches into it.
    #[test]
    fn the_profile_card_sits_under_the_arc_when_there_is_room() {
        let card = Card::for_shot(false, false);
        let roster = players::State::for_shot(8, true, players::Gate::Open);
        for viewport in VIEWPORTS {
            for count in 1..=24 {
                let labels: Vec<String> = (0..count).map(|row| format!("Entry {row}")).collect();
                let hints = vec!["What it opens".to_owned(); count];
                let enabled = vec![true; count];
                let page = if count == Entry::MAIN.len() {
                    Page::Main
                } else {
                    Page::VoteMap
                };
                let controls = full_card();
                let mut dock = Dock::default();
                // The row's label shows over it while an icon has the keyboard.
                let mut extras = if page == Page::Main {
                    main_extras(&controls, Focus::Row(Icon::Camera), &mut dock)
                } else {
                    Extras::NONE
                };
                let mut canvas = MenuCanvas::new();
                build(
                    &mut canvas,
                    &view(page, count - 1, false, 0),
                    &Rows {
                        labels: &labels,
                        hints: &hints,
                        enabled: &enabled,
                        marks: &[],
                        title: None,
                    },
                    &Sides {
                        card: &card,
                        players: &roster,
                    },
                    &mut extras,
                    &mut Motion::default(),
                    viewport,
                );
                let Some(area) = canvas.rect_for(CARD_TOKEN) else {
                    assert!(count > 12, "{count}: every short page has the card");
                    continue;
                };
                assert!(profile_card_room(page, count));
                assert!(area.right() < viewport[0] * 0.5 && area.bottom() <= viewport[1]);
                let overlaps = |rect: Rect| {
                    rect.x < area.right()
                        && rect.right() > area.x
                        && rect.y < area.bottom()
                        && rect.bottom() > area.y
                };
                for row in 0..count {
                    let rect = canvas.rect_for(row as u16).unwrap();
                    assert!(!overlaps(rect), "{viewport:?} {count}: row {row}");
                }
                // The row of tools sits between the entries and the profile card.
                if page == Page::Main {
                    for icon in Icon::ALL {
                        let rect = canvas.rect_for(icon_token(icon)).expect("an icon's area");
                        assert!(!overlaps(rect), "{viewport:?}: {icon:?}");
                        for row in 0..count {
                            let entry = canvas.rect_for(row as u16).unwrap();
                            assert!(
                                rect.bottom() <= entry.y
                                    || rect.y >= entry.bottom()
                                    || rect.right() <= entry.x
                                    || rect.x >= entry.right(),
                                "{viewport:?}: {icon:?} over row {row}"
                            );
                        }
                    }
                }
                let inside = |rect: Rect| {
                    rect.x >= area.x - 0.5
                        && rect.right() <= area.right() + 0.5
                        && rect.y >= area.y - 0.5
                        && rect.bottom() <= area.bottom() + 0.5
                };
                for command in canvas.draw_list().commands() {
                    if let DrawCommand::Text { rect, .. } = command {
                        assert!(inside(*rect) || !overlaps(*rect), "{viewport:?} {count}");
                    }
                }
            }
        }
        // Not on the Players pages, whose table and player card take the screen.
        assert!(!profile_card_room(Page::Players, 0));
        assert!(!profile_card_room(Page::ReportPlayer, 8));
        assert!(profile_card_room(Page::Main, Entry::MAIN.len()));
        assert!(profile_card_room(Page::Leave, 3));
    }

    /// The main page's icons and card controls answer the pointer where they are
    /// drawn, inside the window, apart from each other and from the card's text above
    /// them; the keyboard's place is the canvas's focus.
    #[test]
    fn the_row_and_the_card_controls_have_their_own_places() {
        let card = Card::for_shot(true, false);
        let roster = players::State::for_shot(8, true, players::Gate::Open);
        let labels: Vec<String> = Entry::MAIN.map(Entry::label).map(str::to_owned).to_vec();
        let hints = vec!["What it opens".to_owned(); labels.len()];
        let enabled = vec![true; labels.len()];
        for viewport in VIEWPORTS {
            for (controls, focus) in [
                (full_card(), Focus::Card(Control::VoteNo)),
                (
                    Controls::for_match(super::super::sjk_focus::Match {
                        known: true,
                        team_game: false,
                        siege: false,
                        team: 3,
                        following: false,
                        vote: false,
                    }),
                    Focus::Card(Control::CallVote),
                ),
            ] {
                let mut canvas = MenuCanvas::new();
                let mut dock = Dock::default();
                let mut extras = main_extras(&controls, focus, &mut dock);
                let mut team_view = view(Page::Main, 2, true, 2);
                team_view.staff = true;
                build(
                    &mut canvas,
                    &team_view,
                    &Rows {
                        labels: &labels,
                        hints: &hints,
                        enabled: &enabled,
                        marks: &[],
                        title: None,
                    },
                    &Sides {
                        card: &card,
                        players: &roster,
                    },
                    &mut extras,
                    &mut Motion::default(),
                    viewport,
                );
                assert!(!canvas.overflowed(), "{viewport:?}");
                let mut areas: Vec<Rect> = Vec::new();
                for (index, placed) in controls.as_slice().iter().enumerate() {
                    let token = CONTROL_TOKEN + index as u16;
                    let rect = canvas.rect_for(token).expect("a control's area");
                    assert!(rect.x >= 0.0 && rect.right() <= viewport[0], "{placed:?}");
                    assert!(rect.y >= 0.0 && rect.bottom() <= viewport[1], "{placed:?}");
                    areas.push(rect);
                }
                for icon in Icon::ALL {
                    areas.push(canvas.rect_for(icon_token(icon)).expect("an icon"));
                }
                // The docked chat's field, Open chat and names, and the profile card.
                let tokens = CHAT_TOKENS;
                for token in [tokens.field, tokens.open, tokens.name(0), CARD_TOKEN] {
                    areas.push(canvas.rect_for(token).expect("a chat or card area"));
                }
                // Clear of the list's entries.
                for row in 0..labels.len() {
                    let entry = canvas.rect_for(row as u16).expect("an entry");
                    for token in [tokens.field, tokens.open, tokens.name(0)] {
                        let rect = canvas.rect_for(token).unwrap();
                        assert!(
                            rect.bottom() <= entry.y
                                || rect.y >= entry.bottom()
                                || rect.right() <= entry.x
                                || rect.x >= entry.right(),
                            "{viewport:?}: chat {token} over row {row}"
                        );
                    }
                }
                for (index, rect) in areas.iter().enumerate() {
                    for other in &areas[index + 1..] {
                        let apart = rect.bottom() <= other.y
                            || rect.y >= other.bottom()
                            || rect.right() <= other.x
                            || rect.x >= other.right();
                        assert!(apart, "{viewport:?}: {rect:?} and {other:?}");
                    }
                }
                let focused = super::dock::focus_token(2, &extras);
                assert!(focused >= CONTROL_TOKEN, "{focus:?}");
            }
        }
    }

    /// Resting the pointer on a name in the docked chat shows the sender's card left of
    /// the dock (over none of its lines, nor the match card's), above the keys, clear of
    /// the profile card and the list, inside the window; it stays while the pointer is on
    /// it.
    #[test]
    fn the_chat_sender_card_shows_left_of_the_dock() {
        use sjk_ui::{InputEvent, Vec2};
        let card = Card::for_shot(false, false);
        let roster = players::State::for_shot(8, true, players::Gate::Open);
        let labels: Vec<String> = Entry::MAIN.map(Entry::label).map(str::to_owned).to_vec();
        let hints = vec!["What it opens".to_owned(); labels.len()];
        let enabled = vec![true; labels.len()];
        let controls = full_card();
        let centre = |rect: Rect| Vec2::new(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
        let overlaps = |a: Rect, b: Rect| {
            a.x < b.right() && a.right() > b.x && a.y < b.bottom() && a.bottom() > b.y
        };
        let mut hovered = 0;
        for viewport in VIEWPORTS {
            let mut canvas = MenuCanvas::new();
            let mut dock = Dock::default();
            let draw = |canvas: &mut MenuCanvas, dock: &mut Dock| {
                build(
                    canvas,
                    &view(Page::Main, 0, false, 0),
                    &Rows {
                        labels: &labels,
                        hints: &hints,
                        enabled: &enabled,
                        marks: &[],
                        title: None,
                    },
                    &Sides {
                        card: &card,
                        players: &roster,
                    },
                    &mut main_extras(&controls, Focus::List, dock),
                    &mut Motion::default(),
                    viewport,
                );
            };
            draw(&mut canvas, &mut dock);
            assert!(canvas.rect_for(CHAT_TOKENS.card).is_none());
            for index in 0..CHAT.len() {
                let Some(name) = canvas.rect_for(CHAT_TOKENS.name(index)) else {
                    continue;
                };
                canvas.pointer(InputEvent::PointerMove(centre(name)));
                draw(&mut canvas, &mut dock);
                hovered += 1;
                assert!(!canvas.overflowed(), "{viewport:?}");
                let sender = canvas.rect_for(CHAT_TOKENS.card).expect("the sender card");
                let frame = Frame::new(viewport);
                let [dock_left, keys_top] = frame.point(CHAT_PLACE.x - 14.0, KEYS_Y - 24.0);
                assert!(sender.right() <= dock_left, "{viewport:?}: {sender:?}");
                assert!(sender.bottom() <= keys_top, "{viewport:?}: {sender:?}");
                assert!(
                    sender.x >= 0.0 && sender.y >= 0.0,
                    "{viewport:?}: {sender:?}"
                );
                for row in 0..labels.len() {
                    let entry = canvas.rect_for(row as u16).expect("an entry");
                    assert!(!overlaps(sender, entry), "{viewport:?}: over entry {row}");
                }
                let profile = canvas.rect_for(CARD_TOKEN).expect("the profile card");
                assert!(!overlaps(sender, profile), "{viewport:?}");
                // Onto the card: it stays.
                let mute = canvas.rect_for(CHAT_TOKENS.mute).expect("Mute");
                canvas.pointer(InputEvent::PointerMove(centre(mute)));
                draw(&mut canvas, &mut dock);
                assert!(canvas.rect_for(CHAT_TOKENS.card).is_some(), "{viewport:?}");
                // Off the name and the card: it stays a moment, for the way across,
                // then goes.
                canvas.pointer(InputEvent::PointerMove(Vec2::new(1.0, 1.0)));
                draw(&mut canvas, &mut dock);
                assert!(canvas.rect_for(CHAT_TOKENS.card).is_some(), "{viewport:?}");
                dock.expire_card_for_test();
                draw(&mut canvas, &mut dock);
                assert!(canvas.rect_for(CHAT_TOKENS.card).is_none(), "{viewport:?}");
            }
        }
        assert!(hovered >= VIEWPORTS.len() * 2, "{hovered} names hovered");
    }

    /// Sol's layout (11/10/2026): the chat docks in the match card's column, under its
    /// last control (Call a vote, or the side's buttons while a vote is on), inside the
    /// window and right of the keys.
    #[test]
    fn the_chat_docks_under_the_match_card() {
        let card = Card::for_shot(false, false);
        let roster = players::State::for_shot(8, true, players::Gate::Open);
        let labels: Vec<String> = Entry::MAIN.map(Entry::label).map(str::to_owned).to_vec();
        let hints = vec!["What it opens".to_owned(); labels.len()];
        let enabled = vec![true; labels.len()];
        for vote in [false, true] {
            let controls = Controls::for_match(super::super::sjk_focus::Match {
                known: true,
                team_game: true,
                siege: false,
                team: 2,
                following: false,
                vote,
            });
            for viewport in VIEWPORTS {
                let mut canvas = MenuCanvas::new();
                let mut dock = Dock::default();
                let mut shown = view(Page::Main, 0, true, 2);
                shown.vote_active = vote;
                build(
                    &mut canvas,
                    &shown,
                    &Rows {
                        labels: &labels,
                        hints: &hints,
                        enabled: &enabled,
                        marks: &[],
                        title: None,
                    },
                    &Sides {
                        card: &card,
                        players: &roster,
                    },
                    &mut main_extras(&controls, Focus::List, &mut dock),
                    &mut Motion::default(),
                    viewport,
                );
                let frame = Frame::new(viewport);
                let lowest = (0..controls.as_slice().len())
                    .filter_map(|index| canvas.rect_for(CONTROL_TOKEN + index as u16))
                    .map(Rect::bottom)
                    .fold(0.0, f32::max);
                let field = canvas.rect_for(CHAT_TOKENS.field).expect("the field");
                let open = canvas.rect_for(CHAT_TOKENS.open).expect("Open chat");
                let first = canvas.rect_for(CHAT_TOKENS.name(0)).expect("a name");
                let [column, _] = frame.point(CARD_X - 20.0, 0.0);
                let [keys_right, _] = frame.point(1_290.0, 0.0);
                assert!(first.y > lowest, "{vote} {viewport:?}: {first:?} {lowest}");
                assert!(field.x >= column && field.x >= keys_right, "{viewport:?}");
                assert!(open.bottom() <= viewport[1], "{viewport:?}: {open:?}");
                assert!(field.right() <= viewport[0], "{viewport:?}: {field:?}");
            }
        }
    }

    /// The main page, drawn once with `card`, its chosen entry `row`, a fresh motion.
    fn main_page(card: &Card, controls: &Controls, row: usize, focus: Focus) -> MenuCanvas {
        let roster = players::State::for_shot(8, true, players::Gate::Open);
        let labels: Vec<String> = Entry::MAIN.map(Entry::label).map(str::to_owned).to_vec();
        let hints = vec!["What it opens".to_owned(); labels.len()];
        let enabled = vec![true; labels.len()];
        let mut canvas = MenuCanvas::new();
        let mut dock = Dock::default();
        let mut shown = view(Page::Main, row, true, 2);
        shown.staff = true;
        build(
            &mut canvas,
            &shown,
            &Rows {
                labels: &labels,
                hints: &hints,
                enabled: &enabled,
                marks: &[],
                title: None,
            },
            &Sides {
                card,
                players: &roster,
            },
            &mut main_extras(controls, focus, &mut dock),
            &mut Motion::default(),
            [1_920.0, 1_080.0],
        );
        canvas
    }

    /// Layout A (02/12/2026), drawn as the main page's dial: choosing an entry turns the
    /// gold arc to it, its dotted beam out to the entry, and the dial's ticks by -0.7 of
    /// its angle; the main page's entries are 13.8 degrees
    /// apart round the dial.
    #[test]
    fn the_dial_turns_with_the_chosen_entry() {
        let card = Card::for_shot(true, false);
        let controls = full_card();
        let turns = |row: usize| {
            let canvas = main_page(&card, &controls, row, Focus::List);
            let commands = canvas.draw_list().commands();
            let mark = commands
                .iter()
                .find_map(|command| match command {
                    DrawCommand::Arc { start, sweep, .. } if (*sweep - 0.42).abs() < 1e-4 => {
                        Some(start + sweep * 0.5)
                    }
                    _ => None,
                })
                .expect("the gold mark");
            // The main page's dial: the gold arc alone on the ring, no notches.
            let centre = Frame::new([1_920.0, 1_080.0]).point(DIAL[0], DIAL[1]);
            let arcs = commands
                .iter()
                .filter(|command| {
                    matches!(command, DrawCommand::Arc { center, .. } if *center == centre)
                })
                .count();
            assert_eq!(arcs, 1, "row {row}");
            // The dotted beam from it towards the chosen entry.
            let gold = color::gold_bright();
            let dots = commands
                .iter()
                .filter(|command| {
                    matches!(command, DrawCommand::RoundedRect { rect, color, .. }
                        if rect.width < 3.0 && color.r == gold.r && color.g == gold.g)
                })
                .count();
            assert!(dots >= 5, "row {row}: {dots} dots");
            let ring = commands
                .iter()
                .find_map(|command| match command {
                    DrawCommand::TexturedQuadUv { texture, uv, .. }
                        if *texture == EmblemLayer::Ring.texture() =>
                    {
                        Some(-(uv[1][1] - uv[0][1]).atan2(uv[1][0] - uv[0][0]))
                    }
                    _ => None,
                })
                .expect("the dial's ring");
            (mark, ring)
        };
        let count = Entry::MAIN.len();
        let (first_mark, first_ring) = turns(0);
        let (last_mark, last_ring) = turns(count - 1);
        let at = |row| angle(entry_offset(row, count), TEXT_RADIUS);
        assert!((first_mark - at(0)).abs() < 1e-4);
        assert!((last_mark - at(count - 1)).abs() < 1e-4);
        assert!(((at(count - 1) - at(0)).to_degrees() - DIAL_STEP * 6.0).abs() < 1e-3);
        // The drift adds little between two frames.
        let spun = last_ring - first_ring;
        assert!(
            (spun - DIAL_SPIN * (last_mark - first_mark)).abs() < 0.01,
            "{spun}"
        );
    }

    /// A match with a vote on, a team game (the player on blue) or not.
    fn voting_match(team_game: bool) -> super::super::sjk_focus::Match {
        super::super::sjk_focus::Match {
            known: true,
            team_game,
            siege: false,
            team: if team_game { 2 } else { 0 },
            following: false,
            vote: true,
        }
    }

    /// The vote on gets its own card from what the client has: what is voted, the
    /// seconds left, the count, and the keys that vote; Yes and No send the team's
    /// command for a team vote. Call a vote is a button beside the side's.
    /// A JA+ poll's long coloured question shows whole in the vote's card, titled as a
    /// poll with who asked: every word on some line, in order, the colours kept; the card
    /// stays in the frame and the match card's controls stay above the docked chat.
    #[test]
    fn a_long_poll_shows_whole_in_its_card() {
        let card = Card::for_poll_shot();
        let voting = Controls::for_match(voting_match(false));
        let canvas = main_page(&card, &voting, 0, Focus::List);
        let texts: Vec<String> = canvas
            .draw_list()
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Text { text, .. } => Some(canvas.stored_text(*text).to_owned()),
                _ => None,
            })
            .collect();
        let has = |wanted: &str| texts.iter().any(|text| text == wanted);
        assert!(has("POLL  \u{b7}  18 s left"), "{texts:?}");
        assert!(has("Asked by ^5JoF^7 Rain"), "{texts:?}");
        assert!(has("9 yes, 3 no"));
        let place = dock::vote_place(&card, false);
        assert!(place.top >= 0.0, "{}", place.top);
        let plain = crate::emotes::plain_name_shown(POLL_SHOT);
        let words: Vec<&str> = plain.split_whitespace().collect();
        // The question's lines follow "Asked by" and come before Yes.
        let asked = texts
            .iter()
            .position(|text| text.starts_with("Asked by"))
            .expect("asked by");
        let lines: Vec<String> = texts[asked + 1..]
            .iter()
            .take_while(|text| *text != "Yes")
            .map(|text| crate::emotes::plain_name_shown(text))
            .collect();
        assert!(lines.len() >= 3, "{lines:?}");
        let joined = lines.join(" ");
        assert_eq!(joined.split_whitespace().collect::<Vec<_>>(), words);
        assert!(texts.iter().any(|text| text.contains("^3Friday")));
        // Nothing overlaps: the controls end above the chat's top.
        let frame = Frame::new([1_920.0, 1_080.0]);
        let lowest = (0..voting.as_slice().len())
            .filter_map(|index| canvas.rect_for(CONTROL_TOKEN + index as u16))
            .map(Rect::bottom)
            .fold(0.0, f32::max);
        assert!(lowest < frame.point(0.0, CHAT_TOP)[1], "{lowest}");
    }

    #[test]
    fn a_vote_on_has_its_own_card() {
        let mut card = Card::for_shot(false, false);
        let voting = Controls::for_match(voting_match(false));
        let canvas = main_page(&card, &voting, 0, Focus::List);
        let texts: Vec<String> = canvas
            .draw_list()
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Text { text, .. } => Some(canvas.stored_text(*text).to_owned()),
                _ => None,
            })
            .collect();
        for wanted in [
            "VOTE  \u{b7}  18 s left",
            "4 yes, 1 no",
            "Change map to mp/ffa3",
            "F1",
            "F2",
            "Yes",
            "No",
        ] {
            assert!(
                texts.iter().any(|text| text == wanted),
                "{wanted}: {texts:?}"
            );
        }
        assert_eq!(card.vote_command(true), "vote yes");
        card.vote_team = true;
        assert_eq!(card.vote_command(false), "teamvote no");
        // Without a vote, Call a vote stands on the side's line as a button.
        let quiet = Controls::for_match(super::super::sjk_focus::Match {
            vote: false,
            ..voting_match(true)
        });
        let line: Vec<_> = quiet
            .as_slice()
            .iter()
            .filter(|placed| placed.line == super::super::sjk_focus::SIDE_LINE)
            .map(|placed| placed.control)
            .collect();
        assert_eq!(line.last(), Some(&Control::CallVote));
        let canvas = main_page(&Card::for_shot(true, false), &quiet, 0, Focus::List);
        let spectate = canvas.rect_for(CONTROL_TOKEN + 2).expect("Spectate");
        let call = canvas.rect_for(CONTROL_TOKEN + 3).expect("Call a vote");
        assert!((call.y - spectate.y).abs() < 0.5 && (call.height - spectate.height).abs() < 0.5);
    }

    /// The row of tools names every tool shown, on one line at 1080 lines, under the
    /// dial and left of the match card.
    #[test]
    fn the_tools_are_a_named_bar_over_the_dial() {
        let card = Card::for_shot(true, false);
        let controls = full_card();
        let canvas = main_page(&card, &controls, 0, Focus::List);
        let texts: Vec<&str> = canvas
            .draw_list()
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Text { text, .. } => Some(canvas.stored_text(*text)),
                _ => None,
            })
            .collect();
        let mut top = None;
        for icon in Icon::shown(true, true) {
            assert!(texts.contains(&icon.label()), "{icon:?}");
            let rect = canvas.rect_for(icon_token(*icon)).expect("a tool");
            assert!(rect.bottom() < DIAL[1] - DIAL_RADIUS, "{icon:?}");
            assert!(rect.right() < CARD_X, "{icon:?}");
            assert!(
                top.is_none_or(|y: f32| (y - rect.y).abs() < 0.5),
                "{icon:?}"
            );
            top = Some(rect.y);
        }
    }

    #[test]
    fn the_main_page_lists_every_function_of_the_menu() {
        let (mut labels, mut hints, _) = rows([""; 24]);
        let count = prepare(&view(Page::Main, 0, false, 0), &mut labels, &mut hints);
        assert_eq!(count, Some(Entry::MAIN.len()));
        // Sol's six (09/10/2026): Team and Vote are on the match card, Camera
        // control and SJK's pages in the row of icons; then Collection (10/10/2026).
        assert_eq!(
            labels[..Entry::MAIN.len()],
            [
                "Resume",
                "Profile",
                "Collection",
                "Players",
                "Settings",
                "Servers",
                "Leave"
            ]
        );
        assert!(
            hints[..Entry::MAIN.len()]
                .iter()
                .all(|hint| !hint.is_empty())
        );
        for (row, entry) in Entry::MAIN.iter().enumerate() {
            assert_eq!(Entry::at(row), Some(*entry));
            assert_eq!(entry.index(), row);
        }
        assert_eq!(Entry::at(Entry::MAIN.len()), None);
    }

    #[test]
    fn team_rows_say_who_is_where() {
        let (mut labels, mut hints, _) = rows([""; 24]);
        let count = prepare(&view(Page::Team, 0, true, 2), &mut labels, &mut hints);
        assert_eq!(count, Some(5));
        assert_eq!(
            labels[..5],
            ["Auto-join", "Red team", "Blue team", "Spectate", "Back"]
        );
        assert_eq!(hints[0], "The side with fewer players: 4 red, 3 blue");
        assert_eq!(hints[1], "4 players");
        assert_eq!(hints[2], "Your team, 3 players");
        let (mut labels, mut hints, _) = rows([""; 24]);
        prepare(&view(Page::Team, 0, false, 3), &mut labels, &mut hints);
        assert_eq!(labels[..3], ["Join the game", "Spectate", "Back"]);
        assert_eq!(hints[1], "You are watching");
    }

    #[test]
    fn shared_rows_keep_their_label_and_move_the_detail_to_the_hint() {
        let (mut labels, mut hints, _) = rows([
            "Red team  /  Your team, 4 players",
            "Padawan  /  client 3",
            "Back",
        ]);
        split_hints(Page::VoteClientKick, &mut labels, &mut hints);
        assert_eq!(labels, ["Red team", "Padawan", "Back"]);
        assert_eq!(hints, ["Your team, 4 players", "client 3", ""]);
        let (mut labels, mut hints, _) = rows(["Duel  /  3"]);
        split_hints(Page::VoteGameType, &mut labels, &mut hints);
        assert_eq!((labels[0].as_str(), hints[0].as_str()), ("Duel", ""));
    }

    #[test]
    fn escape_returns_to_the_entry_that_opened_the_page() {
        assert_eq!(parent(Page::Main), None);
        assert_eq!(parent(Page::Shot), None);
        // Pages the match card opens return to the main page, the keyboard on the
        // card's control that opened them.
        for (page, focus) in [
            (
                Page::Team,
                Focus::Card(Control::Team(sjk_client::LegacyTeamChoice::Spectator)),
            ),
            (Page::Siege, Focus::Card(Control::SiegeClass)),
            (Page::CallVote, Focus::Card(Control::CallVote)),
            (Page::VoteMap, Focus::Card(Control::CallVote)),
        ] {
            assert_eq!(return_focus(page), focus, "{page:?}");
        }
        assert_eq!(parent(Page::Team).map(|(page, _)| page), Some(Page::Main));
        assert_eq!(
            parent(Page::CallVote).map(|(page, _)| page),
            Some(Page::Main)
        );
        assert_eq!(return_focus(Page::Players), Focus::List);
        assert_eq!(
            parent(Page::Players),
            Some((Page::Main, Entry::Players.index()))
        );
        assert_eq!(
            parent(Page::ReportPlayer).map(|(page, _)| page),
            Some(Page::Players)
        );
        assert_eq!(
            parent(Page::Leave),
            Some((Page::Main, Entry::Leave.index()))
        );
        for list in [
            Page::VoteMap,
            Page::VoteGameType,
            Page::VoteKick,
            Page::VoteClientKick,
            Page::VoteWarmup,
            Page::VoteTimeLimit,
            Page::VoteFragLimit,
        ] {
            let (page, row) = parent(list).expect("a call-vote list's parent");
            assert_eq!(page, Page::CallVote);
            assert_eq!(super::super::callvote::opening_row(list), Some(row));
        }
        for page in [Page::Leave, Page::Main, Page::Team] {
            assert!(row_count(page, false).is_some(), "{page:?}");
        }
    }

    #[test]
    fn only_leaving_turns_ember_and_ways_back_are_quiet() {
        assert_eq!(tone(Page::Leave, 0, "Leave the server"), Tone::Leaving);
        assert_eq!(tone(Page::Leave, 1, "Quit to desktop"), Tone::Leaving);
        assert_eq!(tone(Page::Leave, 2, "Stay"), Tone::Back);
        assert_eq!(tone(Page::Main, Entry::Leave.index(), "Leave"), Tone::Back);
        assert_eq!(tone(Page::Main, 0, "Resume"), Tone::Normal);
        assert_eq!(tone(Page::CallVote, 9, "Back"), Tone::Back);
    }

    #[test]
    fn the_card_reads_the_match_from_the_game_state() {
        let mut game = GameState::empty_local(0);
        let mut set = |index: usize, value: &str| {
            game.replace_config_string(index, value.as_bytes().to_vec())
                .expect("a config string");
        };
        set(
            0,
            "\\sv_hostname\\^4JoF ^7duels\\mapname\\mp/duel6\\g_gametype\\0\\timelimit\\20\\fraglimit\\30\\sv_maxclients\\24",
        );
        set(CS_LEVEL_START_TIME, "1000");
        for client in 0..5 {
            set(sjk_protocol::CS_PLAYERS + client, "\\n\\Player\\t\\0");
        }
        set(sjk_protocol::CS_PLAYERS + 7, "\\n\\Watcher\\t\\3");
        let mut card = Card::default();
        let local = Local {
            team: 0,
            spectator: false,
            score: 17,
            rank: 2 | RANK_TIED,
        };
        let time = 1_000 + 7 * 60_000 + 56_000;
        card.refresh(&game, local, time, [0, 0], Some("192.0.2.11:29070"), None);
        assert!(card.known);
        assert_eq!(card.hostname, "^4JoF ^7duels");
        assert_eq!(card.map, "duel6");
        assert_eq!(card.mode, "FFA");
        assert_eq!(card.limits, "30 frags, 20 minutes");
        assert_eq!((card.playing, card.watching, card.slots), (5, 1, 24));
        assert!(card.counting_down);
        assert_eq!(Clock(card.clock_ms).to_string(), "12:04");
        assert_eq!(
            card.you,
            You::Playing {
                score: 17,
                rank: 2 | RANK_TIED
            }
        );
        assert!(card.vote.is_empty());
        // Past the limit (overtime), the clock counts up.
        card.refresh(&game, local, 1_000 + 21 * 60_000, [0, 0], None, None);
        assert!(!card.counting_down);
        // A spectator, then no match at all.
        card.refresh(
            &game,
            Local {
                spectator: true,
                ..local
            },
            time,
            [0, 0],
            None,
            None,
        );
        assert_eq!(card.you, You::Watching);
        card.forget();
        assert!(!card.known);
    }

    #[test]
    fn places_and_clocks_read_as_words() {
        let words: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 101]
            .iter()
            .map(|place| format!("{place}{}", ordinal(*place)))
            .collect();
        assert_eq!(
            words,
            [
                "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "101st"
            ]
        );
        assert_eq!(Clock(0).to_string(), "0:00");
        assert_eq!(Clock(65_999).to_string(), "1:05");
        assert_eq!(Clock(-5).to_string(), "0:00");
        assert_eq!(Players(1).to_string(), "1 player");
        assert_eq!(Players(0).to_string(), "0 players");
    }

    #[test]
    fn the_mark_eases_towards_the_chosen_entry() {
        let mut motion = Motion::default();
        assert_eq!(motion.towards(0.5, 10.0), 0.5);
        let next = motion.towards(-0.2, 10.05);
        assert!(next < 0.5 && next > -0.2);
    }

    /// Trade sits on the Players page's player card, under its status line, for another
    /// SJK player: lit while the hub lets players trade, dimmed with why otherwise, and
    /// never for the player themselves.
    #[test]
    fn the_players_card_offers_trade_to_another_sjk_player() {
        let card = Card::for_shot(false, false);
        let labels = vec!["Player".to_owned(); 9];
        let hints = vec!["A line".to_owned(); 9];
        let enabled = vec![true; 9];
        let draw = |roster: &players::State, row: usize| {
            let mut canvas = MenuCanvas::new();
            let mut extras = Extras::NONE;
            build(
                &mut canvas,
                &view(Page::Players, row, false, 0),
                &Rows {
                    labels: &labels,
                    hints: &hints,
                    enabled: &enabled,
                    marks: &[],
                    title: None,
                },
                &Sides {
                    card: &card,
                    players: roster,
                },
                &mut extras,
                &mut Motion::default(),
                [1920.0, 1080.0],
            );
            canvas
        };
        let mut roster = players::State::for_shot(8, false, players::Gate::Open);
        let row = |roster: &players::State, slot: u8| {
            roster.shown().iter().position(|p| p.slot == slot).unwrap()
        };
        let other = row(&roster, 0);
        let canvas = draw(&roster, other);
        let texts: Vec<String> = canvas.text_runs().map(str::to_owned).collect();
        assert!(canvas.rect_for(TRADE_TOKEN).is_some(), "{texts:?}");
        assert!(
            texts
                .iter()
                .any(|t| t == "Trading is not open on the SJK hub"),
            "{texts:?}"
        );
        roster.set_trading(true, true);
        let canvas = draw(&roster, other);
        let button = canvas.rect_for(TRADE_TOKEN).expect("Trade");
        assert!(
            button.bottom() < 1004.0 - 24.0,
            "above the keys: {button:?}"
        );
        let texts: Vec<String> = canvas.text_runs().map(str::to_owned).collect();
        assert!(
            texts
                .iter()
                .any(|t| t == "Swap holocrons and duplicate kybers"),
            "{texts:?}"
        );
        // Not for the player themselves.
        let canvas = draw(&roster, row(&roster, 2));
        assert!(canvas.rect_for(TRADE_TOKEN).is_none());
    }

    /// Every line beside Trade fits on one line in the card, in the SJK UI's fonts
    /// (Inter, and Exo 2 for the other text style), with room for the text scale of 1.2:
    /// measured from the fonts' own advances at the line height the text is set at, as
    /// `crate::text::display_width` does.
    #[test]
    fn the_trade_buttons_words_fit_on_one_line() {
        use fontdue::{Font, FontSettings};
        let faces: [&[u8]; 2] = [
            include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
            include_bytes!("../../assets/fonts/Exo2-Regular.ttf"),
        ];
        for bytes in faces {
            let font = Font::from_bytes(bytes, FontSettings::default()).unwrap();
            let line = font.horizontal_line_metrics(100.0).unwrap().new_line_size;
            for words in players::State::TRADE_LINES {
                let advances: f32 = words
                    .chars()
                    .map(|c| font.metrics(c, 100.0).advance_width)
                    .sum();
                let width = advances / line * TRADE_WORDS_SIZE * 1.2;
                assert!(
                    width <= TRADE_WORDS_W,
                    "{words}: {width:.0} of {TRADE_WORDS_W:.0}"
                );
            }
        }
    }
}
