//! The status bar (Sol's requests, 15/11/2026 and 16/11/2026: "stick it to the top or
//! bottom of the screen, not a bubble"; 21/11/2026: "merge the new top bar we did with the
//! bottom bar, so we only have a bottom bar"): one thin strip docked to the screen's
//! bottom edge over play, full width, flush with the edge, in the SJK UI's look (clear
//! acrylic glass, the game blurred behind it, and an amber hairline along its top), its
//! contents in a left, a centre and a right group. From 16/11 to 21/11/2026 a second bar
//! stood on the top edge (`cg_statusBarTop`, retired) with the match's parts.
//!
//! - **Left:** every toy's switch, its picture lit while on (Sol, 10/12/2026: "put the toys
//!   on the left"; they stood first in the right group until then, and
//!   `cg_statusBarToysSide 1` puts them back there), then the player's credits and DOOM
//!   coins (the hub's numbers, each an icon and
//!   its number), then their match: the Force powers known (the selected one lit, one in
//!   use dotted), their place and score (the teams' scores in a team game) and the time
//!   left when the server sets a time limit (in the centre, after the weapons, until
//!   10/12/2026; Sol: "the time left on the left side, not in the middle"). Until
//!   25/11/2026 the kyber shards, the dormant kybers, the Collection's New nudge, the
//!   saber's kyber and what was on about the player stood there too (Sol: not needed).
//!   The Force powers' levels are not shown: protocol 26 sends only Jump's and Sense's,
//!   and the rest would be guesses.
//! - **Centre:** the weapons they hold, by their selection icons, the one in hand lit with
//!   its ammunition after the row.
//! - **Right:** who joins and leaves
//!   ([`feed`]), the server's name, the map, the game type, the players on the server over
//!   its slots, the ping (the server's measure, as the scoreboard shows it, [`ping`]), the
//!   frame rate, then the local time (24-hour) and the date (day first).
//!
//! It is on by default (Sol, 16/11/2026), offered again in the News panel's settings to
//! review, and each part has its own switch ([`Part::cvar`]; all on but the server's name,
//! the game type and the date, [`Part::on_by_default`], since 21/11/2026 the one bar holds
//! everything), so a player keeps only what they want. A part without a value (no hub, no
//! time limit) is left out rather than shown empty; when the bar runs out of room, the
//! parts that matter least go first ([`Part::keep`], the server's name, the toys and the
//! feed before the clock and the time left, [`arrange`]). Tactical mode, which is there to
//! fight, leaves the toys out.
//!
//! **Its look** ([`Look`], 10/12/2026) is the player's too: which side the toys stand on
//! ([`TOYS_SIDE_CVAR`]), its size ([`SIZE_CVAR`], every piece and the room it keeps
//! scaled together) and its ground ([`GLASS_CVAR`]: clear, the acrylic glass, or a darker
//! glass). Each starts as the bar was, the toys on their new side.
//!
//! They show over play only, as the HUD's elements do: not under the menus or the
//! console, not at an intermission, not over a demo (they tell the player's own things,
//! not the recording's), nor while the HUD switch hides the elements (`cg_drawHud 0`).
//! They stay under the scoreboard, so the HUD does not jump each time it is held.
//!
//! **They keep their room** ([`Reserved`], `State::reserved`): rather than the bars
//! dodging the HUD, the HUD and every 2D element drawn against a screen edge move inside
//! them, the 3D view untouched. Each frame [`crate::GpuState::reserve_status_bars`] works
//! out, before the HUD is laid out, how tall each bar is (0 while it is off or hidden),
//! and the HUD's elements, the game HUD, the chat, the console's notify lines and the
//! other overlays move in by that much ([`Reserved::shift`] for an element nearer the
//! top or the bottom). Other modules read the room with
//! `GpuState.status_bar.reserved()`: the top and bottom heights in window pixels for this
//! frame. While a bar shows the frame rate, the match timer or the time and date, the
//! HUD's own readout of the same thing is not drawn ([`State::shows`]): `cg_drawFps`'s
//! rate (its frame times stay), the match timer (in the layouts and the upper right) and
//! `cg_drawClock`.
//!
//! What they show is read four times a second into fixed storage, the clock once a
//! second; a bar is laid out again only when what it shows, its switches or the screen
//! change, and a frame otherwise hands its kept shapes on, allocating nothing. The feed's
//! fading is counted in steps ([`feed::STEPS`]), so a fade lays the top bar out a few
//! times, not every frame.

mod feed;
mod pieces;
mod ping;
mod read;
mod times;

pub(crate) use pieces::{TOY_COUNT, toys};
#[cfg(test)]
pub(crate) use times::{Clock, Date, Left};

use crate::console::ViewerConsole;
use crate::menu::sjk::color;
use crate::menu_widgets::MenuCanvas;
use pieces::{Measures, Piece, Texts};
use sjk_shell::{CvarDefinition, CvarFlags, CvarRegistry};
use sjk_ui::{DrawCommand, Rect, TextureId};
use std::time::{Duration, Instant};

/// The bar's switch: on by default (Sol, 16/11/2026).
pub(crate) const CVAR: &str = "cg_statusBar";
/// The top bar's switch until 21/11/2026, dropped from saved settings at load.
pub(crate) const RETIRED_TOP_CVAR: &str = "cg_statusBarTop";
/// Archived, default 0: the toys' side, 0 left, 1 right (where they stood until
/// 10/12/2026).
pub(crate) const TOYS_SIDE_CVAR: &str = "cg_statusBarToysSide";
/// Archived, default 100: the bar's size in percent, its pieces and the room it keeps
/// scaled together, held to [`SIZE_RANGE`].
pub(crate) const SIZE_CVAR: &str = "cg_statusBarSize";
/// The sizes [`SIZE_CVAR`] takes, in percent.
pub(crate) const SIZE_RANGE: std::ops::RangeInclusive<i64> = 70..=150;
/// Archived, default 1: the bar's ground, 0 clear (its hairline only), 1 the acrylic
/// glass, 2 a darker glass.
pub(crate) const GLASS_CVAR: &str = "cg_statusBarGlass";

/// How often what the bars show is read again; the clock is read once a second.
const EVERY: Duration = Duration::from_millis(250);
const CLOCK_EVERY: Duration = Duration::from_secs(1);

/// Where a part stands on its bar.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Group {
    Left,
    Centre,
    Right,
}

impl Group {
    /// Its place along the bar, left first.
    const fn rank(self) -> usize {
        self as usize
    }
}

/// The bar's ground ([`GLASS_CVAR`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Glass {
    /// No ground: the pieces straight over the game, the hairline along the top kept.
    Clear,
    /// The SJK UI's clear acrylic glass (the default).
    Acrylic,
    /// The same glass, darker, for a busy or bright map.
    Dark,
}

/// How the player set the bar out: the toys' side, its size and its ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    /// Whether the toys stand in the left group (the default), else first in the right.
    pub(crate) toys_left: bool,
    /// Its size, 1.0 as designed.
    pub(crate) size: f32,
    pub(crate) glass: Glass,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            toys_left: true,
            size: 1.0,
            glass: Glass::Acrylic,
        }
    }
}

impl Look {
    /// The look `console` sets; an unread or out-of-range value keeps its default.
    pub(crate) fn read(console: Option<&ViewerConsole>) -> Self {
        let integer = |name: &str| console.and_then(|console| console.integer_cvar(name));
        let size = integer(SIZE_CVAR).unwrap_or(100);
        Self {
            toys_left: integer(TOYS_SIDE_CVAR) != Some(1),
            size: size.clamp(*SIZE_RANGE.start(), *SIZE_RANGE.end()) as f32 / 100.0,
            glass: match integer(GLASS_CVAR) {
                Some(0) => Glass::Clear,
                Some(2) => Glass::Dark,
                _ => Glass::Acrylic,
            },
        }
    }
}

/// A part of a bar, each with its own switch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Part {
    Credits,
    Coins,
    Weapons,
    Toys,
    Time,
    Date,
    Force,
    Score,
    TimeLeft,
    Feed,
    Server,
    Map,
    Mode,
    Players,
    Ping,
    Fps,
}

impl Part {
    /// Every part, in the bar's order: the left group's, the centre's, the right's, the
    /// toys first wherever they stand (first on the left, or first on the right as they
    /// were until 10/12/2026).
    pub(crate) const ALL: [Self; 16] = [
        Self::Toys,
        Self::Credits,
        Self::Coins,
        Self::Force,
        Self::Score,
        Self::TimeLeft,
        Self::Weapons,
        Self::Feed,
        Self::Server,
        Self::Map,
        Self::Mode,
        Self::Players,
        Self::Ping,
        Self::Fps,
        Self::Time,
        Self::Date,
    ];

    /// Its place in [`Part::ALL`], the bar's order.
    const fn order(self) -> usize {
        let mut index = 0;
        while index < Self::ALL.len() {
            if Self::ALL[index] as u32 == self as u32 {
                return index;
            }
            index += 1;
        }
        index
    }

    /// Whether its switch starts on (Sol, 21/11/2026: one bar holds everything, so the
    /// server's name, the game type and the date start off).
    pub(crate) const fn on_by_default(self) -> bool {
        !matches!(self, Self::Server | Self::Mode | Self::Date)
    }

    /// Its switch: archived, on by default.
    pub(crate) const fn cvar(self) -> &'static str {
        match self {
            Self::Credits => "cg_statusBarCredits",
            Self::Coins => "cg_statusBarCoins",
            Self::Weapons => "cg_statusBarWeapons",
            Self::Toys => "cg_statusBarToys",
            Self::Time => "cg_statusBarTime",
            Self::Date => "cg_statusBarDate",
            Self::Force => "cg_statusBarTopForce",
            Self::Score => "cg_statusBarTopScore",
            Self::TimeLeft => "cg_statusBarTopTimeLeft",
            Self::Feed => "cg_statusBarTopFeed",
            Self::Server => "cg_statusBarTopServer",
            Self::Map => "cg_statusBarTopMap",
            Self::Mode => "cg_statusBarTopMode",
            Self::Players => "cg_statusBarTopPlayers",
            Self::Ping => "cg_statusBarTopPing",
            Self::Fps => "cg_statusBarTopFps",
        }
    }

    /// The switch's line in `cvarlist`.
    const fn help(self) -> &'static str {
        match self {
            Self::Credits => "Status bar shows your credits",
            Self::Coins => "Status bar shows your DOOM coins",
            Self::Weapons => {
                "Status bar shows the weapons you hold, the one in hand lit with its ammunition"
            }
            Self::Toys => "Status bar shows every toy's switch, lit while on",
            Self::Time => "Status bar shows the local time, 24-hour",
            Self::Date => "Status bar shows the date, day first",
            Self::Force => "Status bar shows the Force powers you know, the selected one lit",
            Self::Score => "Status bar shows your place and score, or the teams' scores",
            Self::TimeLeft => "Status bar shows the match time left when the server sets a limit",
            Self::Feed => "Status bar tells who joins and leaves the server",
            Self::Server => "Status bar shows the server's name",
            Self::Map => "Status bar shows the map",
            Self::Mode => "Status bar shows the game type",
            Self::Players => "Status bar shows the players on the server and its slots",
            Self::Ping => "Status bar shows your ping",
            Self::Fps => "Status bar shows your frame rate",
        }
    }

    /// Where it stands on its bar, the toys on their side (`toys_left`, [`Look`]).
    pub(crate) const fn group(self, toys_left: bool) -> Group {
        match self {
            Self::Toys if toys_left => Group::Left,
            Self::Credits | Self::Coins | Self::Force | Self::Score | Self::TimeLeft => Group::Left,
            Self::Weapons => Group::Centre,
            _ => Group::Right,
        }
    }

    /// How long it stays when the bar runs out of room: the lowest goes first. The
    /// server's name, the game type, the date, the toys and the feed before the money,
    /// the match and the clock (21/11/2026, the two bars' ranks merged).
    pub(crate) const fn keep(self) -> u8 {
        match self {
            Self::Server => 1,
            Self::Mode => 2,
            Self::Date => 3,
            Self::Toys => 4,
            Self::Feed => 5,
            Self::Coins => 6,
            Self::Players => 7,
            Self::Score => 8,
            Self::Force => 9,
            Self::Map => 10,
            Self::Ping => 11,
            Self::Credits => 12,
            Self::Fps => 13,
            Self::Weapons => 14,
            Self::TimeLeft => 15,
            Self::Time => 16,
        }
    }

    /// Which of its pieces goes first when room runs out: its first (the feed's oldest
    /// entry) rather than its last.
    const fn drops_first_piece(self) -> bool {
        matches!(self, Self::Feed)
    }

    const fn bit(self) -> u32 {
        1 << self as u32
    }
}

/// The parts switched on, a bit per [`Part`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Parts(u32);

impl Parts {
    /// Every part.
    #[cfg(test)]
    pub(crate) const ALL: Self = Self((1 << Part::ALL.len()) - 1);

    /// The parts whose switch is on in `console` (on when a switch is unread).
    pub(crate) fn read(console: Option<&ViewerConsole>) -> Self {
        Self::from_switches(|part| {
            console
                .and_then(|console| console.bool_cvar(part.cvar()))
                .unwrap_or(part.on_by_default())
        })
    }

    /// The parts `on` says are on.
    pub(crate) fn from_switches(on: impl Fn(Part) -> bool) -> Self {
        Self(
            Part::ALL
                .into_iter()
                .filter(|part| on(*part))
                .fold(0, |bits, part| bits | part.bit()),
        )
    }

    pub(crate) fn has(self, part: Part) -> bool {
        self.0 & part.bit() != 0
    }

    /// These parts but `part`.
    pub(crate) fn without(self, part: Part) -> Self {
        Self(self.0 & !part.bit())
    }

    /// Whether any part is on.
    pub(crate) fn any_on(self) -> bool {
        self.0 != 0
    }
}

/// Register the bars' options.
pub(crate) fn register(cvars: &mut CvarRegistry) -> Result<(), sjk_shell::CvarError> {
    cvars.register(CvarDefinition::new(
        CVAR,
        true,
        CvarFlags::ARCHIVE,
        "Status bar at the bottom with your credits, DOOM coins, Force, score, weapons, time left, toys, joins and leaves, map, players, ping, frame rate and time",
    ))?;
    for part in Part::ALL {
        cvars.register(CvarDefinition::new(
            part.cvar(),
            part.on_by_default(),
            CvarFlags::ARCHIVE,
            part.help(),
        ))?;
    }
    cvars.register(CvarDefinition::new(
        TOYS_SIDE_CVAR,
        0_i64,
        CvarFlags::ARCHIVE,
        "Status bar's toys: 0 on the left (default), 1 on the right",
    ))?;
    cvars.register(CvarDefinition::new(
        SIZE_CVAR,
        100_i64,
        CvarFlags::ARCHIVE,
        "Status bar's size in percent, 70 to 150 (100 default)",
    ))?;
    cvars.register(CvarDefinition::new(
        GLASS_CVAR,
        1_i64,
        CvarFlags::ARCHIVE,
        "Status bar's ground: 0 clear, 1 glass (default), 2 dark glass",
    ))?;
    Ok(())
}

/// What the bars keep of the screen's edges this frame, in window pixels: 0 for a bar
/// off or hidden. The HUD and the overlays drawn against an edge stay inside it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Reserved {
    pub(crate) top: f32,
    pub(crate) bottom: f32,
}

impl Reserved {
    /// No bar.
    pub(crate) const NONE: Self = Self {
        top: 0.0,
        bottom: 0.0,
    };

    /// How far down an element whose box is `rect` moves to stay inside the bars on a
    /// screen `height` tall: by the top bar's height when it stands nearer the top edge
    /// (its box's middle above the screen's), up by the bottom bar's otherwise, so each
    /// half of the HUD keeps its own arrangement.
    pub(crate) fn shift(self, rect: Rect, height: f32) -> f32 {
        if rect.y + rect.bottom() < height {
            self.top
        } else {
            -self.bottom
        }
    }
}

/// Text of at most `N` bytes (`N` below 256) kept inline, so what a bar shows copies and
/// compares without allocating. Longer text is cut at a character's boundary.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) struct Line<const N: usize> {
    bytes: [u8; N],
    len: u8,
}

impl<const N: usize> Default for Line<N> {
    fn default() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
        }
    }
}

impl<const N: usize> Line<N> {
    pub(crate) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl<const N: usize> From<&str> for Line<N> {
    fn from(text: &str) -> Self {
        let room = N.min(usize::from(u8::MAX));
        let mut end = text.len().min(room);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let mut line = Self::default();
        line.bytes[..end].copy_from_slice(&text.as_bytes()[..end]);
        line.len = end as u8;
        line
    }
}

impl<const N: usize> std::fmt::Debug for Line<N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self.as_str(), f)
    }
}

/// Most weapons it lists (`LAST_USEABLE_WEAPON`).
pub(crate) const MAX_WEAPONS: usize = 16;
/// Most Force powers the top bar lists (the Force wheel's entries).
pub(crate) const MAX_POWERS: usize = sjk_client::force_wheel::MAX_SLOTS;

/// The weapons held, as the bottom bar shows them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Weapons {
    /// Each weapon's selection icon in the wheel's order, and whether it is in hand.
    pub(crate) held: [Option<(TextureId, bool)>; MAX_WEAPONS],
    /// The ammunition's room after the row, while a weapon held takes ammunition: the
    /// one in hand's count (`None` when it takes none) and whether it runs low.
    pub(crate) ammo: Option<(Option<u32>, bool)>,
}

/// What the bottom bar shows, as last read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Inputs {
    /// The hub's numbers; `None` while unknown (no hub, or not read yet).
    pub(crate) credits: Option<u64>,
    /// The credits shown while they count up to `credits` after a gain.
    pub(crate) counted: Option<u64>,
    pub(crate) coins: Option<u64>,
    /// Each toy's switch, in `pieces::TOYS`' order ([`toys`]).
    pub(crate) toys: [bool; TOY_COUNT],
    pub(crate) weapons: Weapons,
    /// The local time and date, once read.
    pub(crate) clock: Option<times::Clock>,
    pub(crate) date: Option<times::Date>,
}

impl Default for Inputs {
    fn default() -> Self {
        Self {
            credits: None,
            counted: None,
            coins: None,
            toys: [false; TOY_COUNT],
            weapons: Weapons::default(),
            clock: None,
            date: None,
        }
    }
}

/// The player's standing in the match, as the top bar shows it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Score {
    /// A game without teams: the place (from 1, tied or not) and the score.
    Place { place: u32, tied: bool, score: i32 },
    /// A team game: the teams' scores and the player's team (1 red, 2 blue).
    Teams { red: i32, blue: i32, team: u8 },
}

/// The bytes kept of the server's and the map's names.
pub(crate) const SERVER_BYTES: usize = 96;
pub(crate) const MAP_BYTES: usize = 48;

/// What the top bar shows, as last read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TopInputs {
    /// The Force powers known in the wheel's order: picture, selected, in use.
    pub(crate) powers: [Option<(TextureId, bool, bool)>; MAX_POWERS],
    pub(crate) score: Option<Score>,
    pub(crate) left: Option<times::Left>,
    /// The feed's entries showing, the newest first.
    pub(crate) feed: [Option<feed::Shown>; feed::SHOWN],
    /// The server's name, colour codes kept; empty when unknown.
    pub(crate) server: Line<SERVER_BYTES>,
    /// The map's name without `mp/`; empty when unknown.
    pub(crate) map: Line<MAP_BYTES>,
    pub(crate) mode: Option<&'static str>,
    /// The players on the server and its slots.
    pub(crate) players: Option<(u8, u16)>,
    pub(crate) ping: Option<u16>,
    pub(crate) fps: Option<u32>,
}

impl Default for TopInputs {
    fn default() -> Self {
        Self {
            powers: [None; MAX_POWERS],
            score: None,
            left: None,
            feed: [None; feed::SHOWN],
            server: Line::default(),
            map: Line::default(),
            mode: None,
            players: None,
            ping: None,
            fps: None,
        }
    }
}

/// A made-up feed for world shots: each entry's name, whether it joined and its strength
/// in [`feed::STEPS`]ths, the newest first.
#[cfg(test)]
pub(crate) fn feed_for_shot(entries: &[(&str, bool, u8)]) -> [Option<feed::Shown>; feed::SHOWN] {
    let mut out = [None; feed::SHOWN];
    for (slot, (name, joined, step)) in out.iter_mut().zip(entries) {
        *slot = Some(feed::Shown {
            name: feed::Name::from(*name),
            joined: *joined,
            step: *step,
        });
    }
    out
}

/// Most pieces the bar holds: what was the bottom bar's and the top bar's.
const MAX_PIECES: usize = 96;
const BOTTOM_MOST: usize = 2 + MAX_WEAPONS + 1 + TOY_COUNT + 2;
const TOP_MOST: usize = MAX_POWERS + 1 + 1 + feed::SHOWN + 7;
const _: () = assert!(BOTTOM_MOST + TOP_MOST <= MAX_PIECES);

/// A placeholder piece, to fill fixed storage.
const NO_PIECE: (Part, Piece) = (
    Part::Toys,
    Piece::Toy {
        index: 0,
        on: false,
    },
);

/// The bottom bar's pieces `inputs` give for `parts`, in the bar's order, into `out`;
/// how many.
fn bottom_pieces(inputs: &Inputs, parts: Parts, out: &mut [(Part, Piece); MAX_PIECES]) -> usize {
    let mut count = 0;
    let mut push = |part: Part, piece: Piece| {
        if parts.has(part) && count < MAX_PIECES {
            out[count] = (part, piece);
            count += 1;
        }
    };
    use pieces::Money;
    let amounts = [
        (Part::Credits, inputs.credits, Money::Credits),
        (Part::Coins, inputs.coins, Money::Doom),
    ];
    for (part, value, money) in amounts {
        if let Some(value) = value {
            let shown = match money {
                Money::Credits => inputs.counted.unwrap_or(value),
                Money::Doom => value,
            };
            push(
                part,
                Piece::Amount {
                    value,
                    money,
                    shown,
                },
            );
        }
    }
    for (texture, current) in inputs.weapons.held.iter().flatten() {
        push(
            Part::Weapons,
            Piece::Weapon {
                texture: *texture,
                current: *current,
            },
        );
    }
    if let Some((value, low)) = inputs.weapons.ammo {
        push(Part::Weapons, Piece::Ammo { value, low });
    }
    for (index, on) in inputs.toys.iter().enumerate() {
        push(Part::Toys, Piece::Toy { index, on: *on });
    }
    if let Some(clock) = inputs.clock {
        push(Part::Time, Piece::Time(clock));
    }
    if let Some(date) = inputs.date {
        push(Part::Date, Piece::Date(date));
    }
    count
}

/// The top bar's pieces, as [`bottom_pieces`]: the feed's oldest entry first, so the
/// newest stands beside the server's name.
fn top_pieces(inputs: &TopInputs, parts: Parts, out: &mut [(Part, Piece); MAX_PIECES]) -> usize {
    let mut count = 0;
    let mut push = |part: Part, piece: Piece| {
        if parts.has(part) && count < MAX_PIECES {
            out[count] = (part, piece);
            count += 1;
        }
    };
    for (texture, selected, active) in inputs.powers.iter().flatten() {
        push(
            Part::Force,
            Piece::Power {
                texture: *texture,
                selected: *selected,
                active: *active,
            },
        );
    }
    match inputs.score {
        Some(Score::Place { place, tied, score }) => {
            push(Part::Score, Piece::Place { place, tied, score });
        }
        Some(Score::Teams { red, blue, team }) => {
            push(Part::Score, Piece::Teams { red, blue, team });
        }
        None => {}
    }
    if let Some(left) = inputs.left {
        push(Part::TimeLeft, Piece::Left(left));
    }
    for index in (0..feed::SHOWN).rev() {
        if inputs.feed[index].is_some() {
            push(Part::Feed, Piece::Feed(index as u8));
        }
    }
    if !inputs.server.is_empty() {
        push(Part::Server, Piece::Server);
    }
    if !inputs.map.is_empty() {
        push(Part::Map, Piece::Map);
    }
    if let Some(mode) = inputs.mode {
        push(Part::Mode, Piece::Mode(mode));
    }
    if let Some((count, slots)) = inputs.players {
        push(Part::Players, Piece::Players { count, slots });
    }
    if let Some(ping) = inputs.ping {
        push(Part::Ping, Piece::Ping(ping));
    }
    if let Some(fps) = inputs.fps {
        push(Part::Fps, Piece::Fps(fps));
    }
    count
}

/// The bar's pieces for `parts`: those of `inputs` and `top` (the match's, the top bar's
/// until 21/11/2026), in the bar's order ([`Part::ALL`]; each part's pieces in their own
/// order), into `out`; how many. Sorted in place by insertion, allocating nothing.
fn bar_pieces(
    inputs: &Inputs,
    top: &TopInputs,
    parts: Parts,
    out: &mut [(Part, Piece); MAX_PIECES],
) -> usize {
    let mut count = bottom_pieces(inputs, parts, out);
    let mut more = [NO_PIECE; MAX_PIECES];
    let extra = top_pieces(top, parts, &mut more);
    for piece in &more[..extra] {
        if count < MAX_PIECES {
            out[count] = *piece;
            count += 1;
        }
    }
    for index in 1..count {
        let mut at = index;
        while at > 0 && out[at - 1].0.order() > out[at].0.order() {
            out.swap(at - 1, at);
            at -= 1;
        }
    }
    count
}

/// Sizes in pixels at 1080 lines, before the text size: the bar's height, the room
/// inside the screen's ends, between two pieces of a part, between two parts (where a
/// thin rule stands in the middle) and the least between two groups.
const HEIGHT: f32 = 28.0;
const PAD: f32 = 14.0;
const GAP: f32 = 7.0;
const PART_GAP: f32 = 21.0;
const GROUP_GAP: f32 = 32.0;
/// The rule's distance from the bar's ends, top and bottom.
const RULE_INSET: f32 = 7.0;

/// A bar's height in pixels at 1080 lines at text size `k`.
fn bar_height(k: f32) -> f32 {
    HEIGHT * k.max(1.0)
}

/// Where each piece goes along a bar `screen` pixels wide (at 1080 lines), the pieces
/// given by their part (`parts`, in the bar's order: the left group's, the centre's, the
/// right's; the toys in the group `toys_left` says) and width: their left edges from the
/// screen's into `xs`, and whether each is
/// kept into `kept`. The left group starts at the screen's left (past [`PAD`]), the right
/// one ends at its right, the centre one is centred; while groups would come nearer than
/// [`GROUP_GAP`], the piece of the part that matters least ([`Part::keep`]) among those
/// in the way is left out, one at a time. A piece without width is left out.
fn arrange(
    parts: &[Part],
    widths: &[f32],
    screen: f32,
    toys_left: bool,
    xs: &mut [f32],
    kept: &mut [bool],
) {
    let count = parts.len().min(widths.len()).min(xs.len()).min(kept.len());
    let group_of = |index: usize| parts[index].group(toys_left);
    for index in 0..count {
        kept[index] = widths[index] > 0.0;
    }
    let group_width = |group: Group, kept: &[bool]| {
        let mut width = 0.0_f32;
        let mut last: Option<Part> = None;
        for index in 0..count {
            if !kept[index] || group_of(index) != group {
                continue;
            }
            width += match last {
                None => 0.0,
                Some(previous) if previous == parts[index] => GAP,
                Some(_) => PART_GAP,
            } + widths[index];
            last = Some(parts[index]);
        }
        width
    };
    let room = (screen - 2.0 * PAD).max(0.0);
    let middle = screen * 0.5;
    // Each pass leaves one piece out, so this ends.
    for _ in 0..=count {
        let [left, centre, right] =
            [Group::Left, Group::Centre, Group::Right].map(|group| group_width(group, kept));
        let mut crowded = [false; 3];
        if centre > 0.0 {
            if left > 0.0 && PAD + left + GROUP_GAP > middle - centre * 0.5 {
                crowded[0] = true;
                crowded[1] = true;
            }
            if right > 0.0 && middle + centre * 0.5 + GROUP_GAP > screen - PAD - right {
                crowded[1] = true;
                crowded[2] = true;
            }
        } else if left > 0.0 && right > 0.0 && left + GROUP_GAP + right > room {
            crowded[0] = true;
            crowded[2] = true;
        }
        for (group, width) in [left, centre, right].into_iter().enumerate() {
            if width > room {
                crowded[group] = true;
            }
        }
        if crowded == [false; 3] {
            break;
        }
        let in_way = |index: usize| kept[index] && crowded[group_of(index).rank()];
        let Some(least) = (0..count)
            .filter(|index| in_way(*index))
            .map(|index| parts[index].keep())
            .min()
        else {
            break;
        };
        let mut losing = (0..count).filter(|index| in_way(*index) && parts[*index].keep() == least);
        let drop = if parts[losing.clone().next().unwrap_or(0)].drops_first_piece() {
            losing.next()
        } else {
            losing.next_back()
        };
        match drop {
            Some(index) => kept[index] = false,
            None => break,
        }
    }
    let [left, centre, right] =
        [Group::Left, Group::Centre, Group::Right].map(|group| group_width(group, kept));
    for (group, start) in [
        (Group::Left, PAD),
        (Group::Centre, middle - centre * 0.5),
        (Group::Right, screen - PAD - right),
    ] {
        let mut x = start;
        let mut last: Option<Part> = None;
        for index in 0..count {
            if !kept[index] || group_of(index) != group {
                continue;
            }
            x += match last {
                None => 0.0,
                Some(previous) if previous == parts[index] => GAP,
                Some(_) => PART_GAP,
            };
            xs[index] = x;
            x += widths[index];
            last = Some(parts[index]);
        }
    }
    let _ = left;
}

/// What a bar was last laid out from: the same again keeps its shapes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid<I> {
    inputs: I,
    parts: Parts,
    look: Look,
    viewport: [f32; 2],
    /// The text size.
    k: f32,
}

/// One bar's laid-out storage.
struct Strip<I> {
    canvas: MenuCanvas,
    laid: Option<(Laid<I>, bool)>,
    /// The bar shows this frame ([`crate::GpuState::reserve_status_bars`]).
    shown: bool,
    /// It was drawn this frame.
    drawn: bool,
}

impl<I> Default for Strip<I> {
    fn default() -> Self {
        Self {
            canvas: MenuCanvas::with_capacities(64, 48, 200),
            laid: None,
            shown: false,
            drawn: false,
        }
    }
}

/// The bars' storage, kept for the game's run.
pub(crate) struct State {
    bar: Strip<(Inputs, TopInputs)>,
    /// What the bar shows, as last read, and when: the player's things and the match's
    /// (the top bar's until 21/11/2026).
    inputs: Inputs,
    top_inputs: TopInputs,
    read: Option<Instant>,
    clock_read: Option<Instant>,
    /// Who joins and leaves, and when the slots were last read.
    feed: feed::Feed,
    feed_read: Option<Instant>,
    /// The ping the top bar shows, followed snapshot by snapshot ([`ping`]).
    ping: ping::Ping,
    /// The bars' switches, their parts' and the look, as read at an archive revision of
    /// the console's cvars ([`ViewerConsole::archive_revision`]).
    switches: Option<(u64, bool, Parts, Look)>,
    /// The parts on this frame (Tactical mode's taken out).
    parts: Parts,
    /// The look this frame.
    look: Look,
    /// The room the bars keep this frame.
    reserved: Reserved,
    /// The parts showing a value this frame.
    showing: Parts,
    /// Text formatted to be measured.
    scratch: String,
    /// The credits counting up after a gain.
    credits_count: crate::menu::sjk::effects::elements::Counted,
    /// What a world shot shows, kept as set.
    #[cfg(test)]
    pub(crate) preview: Option<Inputs>,
    #[cfg(test)]
    pub(crate) preview_top: Option<TopInputs>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            bar: Strip::default(),
            inputs: Inputs::default(),
            top_inputs: TopInputs::default(),
            read: None,
            clock_read: None,
            feed: feed::Feed::default(),
            feed_read: None,
            ping: ping::Ping::default(),
            switches: None,
            parts: Parts(0),
            look: Look::default(),
            reserved: Reserved::NONE,
            showing: Parts(0),
            scratch: String::with_capacity(48),
            credits_count: Default::default(),
            #[cfg(test)]
            preview: None,
            #[cfg(test)]
            preview_top: None,
        }
    }
}

impl State {
    /// The room the bars keep at the screen's top and bottom this frame, in window
    /// pixels: a bar's height while it shows, 0 while it is off or hidden. Set before the
    /// HUD is laid out ([`crate::GpuState::reserve_status_bars`]), for everything drawn
    /// against an edge to stay inside the bars.
    pub(crate) fn reserved(&self) -> Reserved {
        self.reserved
    }

    /// Whether a bar shows `part` with a value this frame, so the HUD leaves out its own
    /// readout of the same thing.
    pub(crate) fn shows(&self, part: Part) -> bool {
        self.showing.has(part)
    }

    /// The bar's shapes, after [`crate::GpuState::append_status_bars`] drew it this
    /// frame.
    pub(crate) fn draw_list(&self) -> Option<&sjk_ui::DrawList> {
        self.bar.drawn.then(|| self.bar.canvas.draw_list())
    }

    /// Whether the bar is drawn this frame (world shots: the 2D pass runs for it without
    /// a session).
    #[cfg(test)]
    pub(crate) fn drawn(&self) -> bool {
        self.bar.drawn
    }

    /// Forget the kept layout, so the next frame lays the bar out again (the timing shot
    /// measures both ways).
    #[cfg(test)]
    pub(crate) fn forget_layout(&mut self) {
        self.bar.laid = None;
    }

    /// A snapshot that shows our own commands run (not a followed player's, not the
    /// intermission's) came at `now` with the stock ping `ping`
    /// ([`sjk_client::ClientSession::snapshot_ping`]), for the top bar's ping ([`ping`]).
    pub(crate) fn observe_snapshot_ping(&mut self, ping: i32, now: Instant) {
        self.ping.snapshot(ping, now);
    }

    /// Note a `scores` reply newer than the last seen, with our own row's ping, for the top
    /// bar's ping ([`ping`]): a revision compared each frame, the rows read only when it
    /// changes.
    pub(crate) fn observe_scores(&mut self, session: &sjk_client::ClientSession, now: Instant) {
        let own = session.game_state().client_num;
        self.ping.scores(
            session.scores_revision(),
            || {
                session
                    .scores()
                    .iter()
                    .find(|row| i32::from(row.client_num) == own)
                    .map(|row| row.ping)
            },
            now,
        );
    }

    /// Forget the ping followed: another session or time line.
    pub(crate) fn forget_ping(&mut self) {
        self.ping.clear();
    }

    /// Whether what the bars show is due to be read again at `now`.
    fn due(&self, now: Instant) -> bool {
        self.read
            .is_none_or(|at| now.saturating_duration_since(at) >= EVERY)
    }
}

/// Lay a bar out from `list` (its pieces, `count` of them) on `canvas` as `look` says;
/// whether anything was drawn.
#[allow(clippy::too_many_arguments)]
fn build(
    canvas: &mut MenuCanvas,
    list: &[(Part, Piece)],
    texts: Texts<'_>,
    viewport: [f32; 2],
    k: f32,
    look: Look,
    measures: Measures<'_>,
    scratch: &mut String,
) -> bool {
    let s = crate::menu::sjk::scale(viewport) * look.size;
    canvas.begin_transparent(viewport);
    let count = list.len().min(MAX_PIECES);
    let mut widths = [0.0_f32; MAX_PIECES];
    let mut owners = [Part::Toys; MAX_PIECES];
    for (index, (part, piece)) in list[..count].iter().enumerate() {
        widths[index] = pieces::width(piece, texts, measures, scratch, s);
        owners[index] = *part;
    }
    let mut xs = [0.0_f32; MAX_PIECES];
    let mut kept = [false; MAX_PIECES];
    arrange(
        &owners[..count],
        &widths[..count],
        viewport[0] / s,
        look.toys_left,
        &mut xs[..count],
        &mut kept[..count],
    );
    let height = bar_height(k) * s;
    let top = viewport[1] - height;
    let bar = Rect::new(0.0, top, viewport[0], height);
    glass(canvas, bar, s, look.glass);
    let mut pen = pieces::Pen {
        canvas,
        middle: top + height * 0.5,
        s,
        k,
    };
    // The last part drawn in each group: a rule stands between two parts of one group.
    let mut previous: [Option<Part>; 3] = [None; 3];
    for index in 0..count {
        if !kept[index] {
            continue;
        }
        let (part, piece) = list[index];
        let x = xs[index] * s;
        let group = part.group(look.toys_left).rank();
        if let Some(previous) = previous[group]
            && previous != part
        {
            let rule = x - PART_GAP * 0.5 * s;
            let _ = pen.canvas.draw_list_mut().push(DrawCommand::SolidRect {
                rect: Rect::new(
                    rule,
                    top + RULE_INSET * s,
                    1.0_f32.max(s),
                    height - 2.0 * RULE_INSET * s,
                ),
                color: color::alpha(color::holo(), 0.28),
            });
        }
        previous[group] = Some(part);
        pieces::draw(
            &mut pen,
            piece,
            texts,
            measures,
            scratch,
            x,
            widths[index] * s,
        );
    }
    canvas.finish(0);
    true
}

/// The bar's glass: clear acrylic across the screen (the game behind it blurred, a third of
/// the ground's tint over it, `color::acrylic::BAR`; Sol, 17/11/2026: "the top bar and
/// bottom bar really need much more transparency"), an amber hairline along its top.
/// [`Glass::Dark`] lays [`DARK_GLASS`] of the ground instead; [`Glass::Clear`] keeps the
/// hairline alone.
fn glass(canvas: &mut MenuCanvas, bar: Rect, s: f32, glass: Glass) {
    let list = canvas.draw_list_mut();
    let tint = match glass {
        Glass::Clear => None,
        Glass::Acrylic => Some(color::acrylic::BAR),
        Glass::Dark => Some(DARK_GLASS),
    };
    if let Some(amount) = tint {
        let _ = list.push(DrawCommand::Backdrop {
            rect: bar,
            radius: 0.0,
            tint: color::tint(amount),
        });
    }
    let hair = 1.0_f32.max(s);
    let _ = list.push(DrawCommand::SolidRect {
        rect: Rect::new(bar.x, bar.y, bar.width, hair),
        color: color::alpha(color::holo(), 0.34),
    });
}

/// How much of the ground [`Glass::Dark`] lays over the blurred game: a panel's
/// (`color::acrylic::PANEL`), against the bar's own third.
const DARK_GLASS: f32 = color::acrylic::PANEL;

impl crate::GpuState {
    /// Whether play shows for the bars this frame, as for the HUD's elements: a game
    /// (or a demo) on, `cg_draw2D` on, no menu or console over it, no intermission
    /// (`intermission`), the elements not hidden (`cg_drawHud 0`). It mirrors the
    /// frame's own `information_visible`, read here before the HUD is laid out.
    pub(crate) fn status_bar_play(&self, intermission: bool) -> bool {
        let console = self.console.as_ref();
        (self.live_session.is_some() || self.demo_session.is_some())
            && console
                .and_then(|console| console.bool_cvar("cg_draw2D"))
                .unwrap_or(true)
            && !self.game_menu
            && !console.is_some_and(ViewerConsole::is_open)
            && !self
                .client_menu
                .as_ref()
                .is_some_and(|menu| menu.is_visible())
            && !intermission
            && !crate::hud::toggle::hides(console, crate::hud::toggle::Part::Elements)
    }

    /// What the bars show this frame that the HUD then leaves out ([`State::shows`]).
    pub(crate) fn status_bar_readouts(&self) -> crate::hud::BarReadouts {
        let state = &self.status_bar;
        crate::hud::BarReadouts {
            timer: state.shows(Part::TimeLeft),
            time: state.shows(Part::Time),
            date: state.shows(Part::Date),
            fps: state.shows(Part::Fps),
        }
    }

    /// Decide whether the bar shows this frame and how much of the screen's bottom edge it
    /// keeps ([`State::reserved`]), before the HUD is laid out: it shows when its switch
    /// and a part of it are on and `play` shows (a live game, no menu or console over it,
    /// no intermission, the HUD's elements not hidden), never over a demo. Reads what the
    /// bar shows when due, and who joins and leaves while a game is on.
    pub(crate) fn reserve_status_bars(&mut self, viewport: [f32; 2], play: bool) {
        let now = Instant::now();
        self.observe_join_feed(now);
        let console = self.console.as_ref();
        // The switches are archived: read again only when one of those changes.
        let revision = console.map(ViewerConsole::archive_revision);
        let (on, mut parts, look) = match self.status_bar.switches {
            Some((kept, on, parts, look)) if Some(kept) == revision => (on, parts, look),
            _ => {
                let on = console
                    .and_then(|console| console.bool_cvar(CVAR))
                    .unwrap_or(true);
                let read = (on, Parts::read(console), Look::read(console));
                self.status_bar.switches =
                    revision.map(|revision| (revision, read.0, read.1, read.2));
                read
            }
        };
        // Tactical mode is there to fight: no toys (switched off anyway).
        if crate::tactical::level() != crate::tactical::Level::Off {
            parts = parts.without(Part::Toys);
        }
        // Over a demo it would tell the viewer's own things, not the recording's.
        let live = self.live_session.is_some() && play;
        let shown = live && on && parts.any_on();
        // A world shot shows the bar it made up, without a game.
        #[cfg(test)]
        let shown =
            shown || self.status_bar.preview.is_some() || self.status_bar.preview_top.is_some();
        if shown && self.status_bar.due(now) {
            self.read_status_bars(now);
        }
        #[cfg(test)]
        {
            if let Some(preview) = self.status_bar.preview {
                self.status_bar.inputs = preview;
            }
            if let Some(preview) = self.status_bar.preview_top {
                self.status_bar.top_inputs = preview;
            }
        }
        let held = self.status_bar_feed_held();
        let state = &mut self.status_bar;
        if !held {
            state.top_inputs.feed = state.feed.shown(now);
        }
        state.bar.shown = shown;
        state.parts = parts;
        state.look = look;
        let s = crate::menu::sjk::scale(viewport) * look.size;
        let height = bar_height(self.ui_font.style().scale.max(0.5)) * s;
        state.reserved = Reserved {
            top: 0.0,
            bottom: if shown { height } else { 0.0 },
        };
        let mut showing = Parts(0);
        let mut show = |part: Part, value: bool| {
            if shown && value && parts.has(part) {
                showing.0 |= part.bit();
            }
        };
        show(Part::Fps, state.top_inputs.fps.is_some());
        show(Part::TimeLeft, state.top_inputs.left.is_some());
        show(Part::Time, state.inputs.clock.is_some());
        show(Part::Date, state.inputs.date.is_some());
        state.showing = showing;
    }

    /// A world shot's made-up feed stays as set.
    fn status_bar_feed_held(&self) -> bool {
        #[cfg(test)]
        if self.status_bar.preview_top.is_some() {
            return true;
        }
        false
    }

    /// Lay out the bar [`Self::reserve_status_bars`] showed this frame (kept as it was
    /// when what it shows has not changed) and add its text; whether it was drawn, so its
    /// shapes go into the frame's layers.
    pub(crate) fn append_status_bars(&mut self, viewport: [f32; 2]) -> bool {
        let parts = self.status_bar.parts;
        let look = self.status_bar.look;
        let k = self.ui_font.style().scale.max(0.5);
        let state = &mut self.status_bar;
        if !state.bar.shown {
            state.bar.drawn = false;
            return false;
        }
        // The credits count up to a gain (`docs/sjk-ui.md`, "Effects"): the bar is laid
        // out again each frame of the count, and keeps its layout otherwise.
        state.inputs.counted = state.inputs.credits.and_then(|credits| {
            let now = crate::menu::sjk::effects::live::millis();
            let (shown, _) = state.credits_count.follow(credits as i64, now);
            let shown = shown.max(0) as u64;
            (shown != credits).then_some(shown)
        });
        let target = crate::ingame_menu::sjk_view::text_target(
            &mut self.game_fonts,
            &mut self.text_vertices,
            &self.ui_font,
        );
        let measures = Measures {
            display: target.display_measure(),
            body: target.body_measure(),
        };
        let texts = Texts {
            server: state.top_inputs.server.as_str(),
            map: state.top_inputs.map.as_str(),
            feed: &state.top_inputs.feed,
        };
        let laid = Laid {
            inputs: (state.inputs, state.top_inputs),
            parts,
            look,
            viewport,
            k,
        };
        let ok = match state.bar.laid {
            Some((kept, ok)) if kept == laid => ok,
            _ => {
                let mut list = [NO_PIECE; MAX_PIECES];
                let count = bar_pieces(&state.inputs, &state.top_inputs, parts, &mut list);
                let ok = build(
                    &mut state.bar.canvas,
                    &list[..count],
                    texts,
                    viewport,
                    k,
                    look,
                    measures,
                    &mut state.scratch,
                );
                state.bar.laid = Some((laid, ok));
                ok
            }
        };
        state.bar.drawn = ok;
        if ok {
            target.append(&state.bar.canvas, viewport);
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pieces::Money;

    fn amount(value: u64) -> Piece {
        Piece::Amount {
            value,
            money: Money::Credits,
            shown: value,
        }
    }

    /// The bar is on, with every part but the server's name, the game type and the date,
    /// for a profile that never chose; the top bar's switch is gone.
    #[test]
    fn the_bar_is_on_by_default() {
        let mut cvars = CvarRegistry::default();
        register(&mut cvars).unwrap();
        assert_eq!(
            cvars.get(CVAR).unwrap().value,
            sjk_shell::CvarValue::Bool(true)
        );
        for part in Part::ALL {
            let on = !matches!(part, Part::Server | Part::Mode | Part::Date);
            assert_eq!(part.on_by_default(), on, "{part:?}");
            assert_eq!(
                cvars.get(part.cvar()).unwrap().value,
                sjk_shell::CvarValue::Bool(on),
                "{part:?}"
            );
        }
        assert!(cvars.get(RETIRED_TOP_CVAR).is_none(), "retired");
        assert!(!Parts::read(None).has(Part::Server));
        assert!(Parts::read(None).has(Part::Map));
        assert!(cvars.get("cg_statusBarPosition").is_none(), "gone");
        assert!(!Parts::ALL.without(Part::Toys).has(Part::Toys));
        assert!(Parts::ALL.without(Part::Toys).has(Part::Credits));
    }

    #[test]
    fn each_part_has_its_own_switch_and_rank() {
        let mut cvars: Vec<&str> = Part::ALL.iter().map(|part| part.cvar()).collect();
        cvars.sort_unstable();
        cvars.dedup();
        assert_eq!(cvars.len(), Part::ALL.len());
        assert!(
            Part::ALL
                .iter()
                .all(|part| part.cvar().starts_with("cg_statusBar"))
        );
        let only_toys = Parts::from_switches(|part| part == Part::Toys);
        assert!(only_toys.has(Part::Toys));
        assert!(only_toys.any_on());
        assert!(!Parts::from_switches(|_| false).any_on());
        assert!(Part::ALL.iter().all(|part| Parts::ALL.has(*part)));
        assert_eq!(Parts::from_switches(|_| true), Parts::ALL);
        // Each part a rank of its own, its place in the order, and the order goes left,
        // centre, right.
        let mut keeps: Vec<u8> = Part::ALL.iter().map(|part| part.keep()).collect();
        keeps.sort_unstable();
        keeps.dedup();
        assert_eq!(keeps.len(), Part::ALL.len());
        for (index, part) in Part::ALL.iter().enumerate() {
            assert_eq!(part.order(), index);
        }
        let groups: Vec<Group> = Part::ALL.iter().map(|part| part.group(true)).collect();
        assert!(
            groups
                .windows(2)
                .all(|pair| pair[0].rank() <= pair[1].rank())
        );
        // The toys on the left by default, first on the right when set there.
        assert_eq!(Part::Toys.group(true), Group::Left);
        assert_eq!(Part::Toys.group(false), Group::Right);
        assert_eq!(Part::ALL[0], Part::Toys);
    }

    /// The look starts as the bar was designed, the toys on the left; the console's values
    /// are held to their range.
    #[test]
    fn the_look_reads_its_three_settings() {
        assert_eq!(Look::read(None), Look::default());
        let directory = tempfile::tempdir().unwrap();
        let mut console = ViewerConsole::new(directory.path().join("config.cfg")).unwrap();
        assert_eq!(Look::read(Some(&console)), Look::default());
        console.set_cvar(TOYS_SIDE_CVAR, "1");
        console.set_cvar(SIZE_CVAR, "125");
        console.set_cvar(GLASS_CVAR, "2");
        let look = Look::read(Some(&console));
        assert!(!look.toys_left);
        assert_eq!(look.size, 1.25);
        assert_eq!(look.glass, Glass::Dark);
        console.set_cvar(SIZE_CVAR, "400");
        console.set_cvar(GLASS_CVAR, "0");
        let look = Look::read(Some(&console));
        assert_eq!(look.size, 1.5);
        assert_eq!(look.glass, Glass::Clear);
    }

    /// The one bar holds the player's things and the match's in the bar's order: the
    /// Force and the score after the money, the time left after the weapons, the feed,
    /// the map and the frame rate before the time.
    #[test]
    fn one_bar_holds_both_in_order() {
        let inputs = Inputs {
            credits: Some(5),
            clock: Some(times::Clock::default()),
            ..Inputs::default()
        };
        let mut powers = [None; MAX_POWERS];
        powers[0] = Some((TextureId(1), true, false));
        let top = TopInputs {
            powers,
            left: Some(times::Left(60)),
            map: Line::from("ffa3"),
            fps: Some(144),
            ..TopInputs::default()
        };
        let mut out = [NO_PIECE; MAX_PIECES];
        let count = bar_pieces(&inputs, &top, Parts::ALL, &mut out);
        let parts: Vec<Part> = out[..count].iter().map(|(part, _)| *part).collect();
        assert!(parts.starts_with(&[Part::Toys; TOY_COUNT]));
        let at = |part: Part| parts.iter().position(|p| *p == part).unwrap();
        assert_eq!(at(Part::Credits), TOY_COUNT);
        assert!(at(Part::Credits) < at(Part::Force));
        assert!(at(Part::Force) < at(Part::TimeLeft));
        assert!(at(Part::TimeLeft) < at(Part::Map));
        assert!(at(Part::Map) < at(Part::Fps));
        assert!(at(Part::Fps) < at(Part::Time));
        assert_eq!(*parts.last().unwrap(), Part::Time);
    }

    /// An element nearer the top moves down by the top bar's height, one nearer the
    /// bottom up by the bottom's; no bar, no move.
    #[test]
    fn elements_move_inside_the_bars_by_their_nearer_edge() {
        let room = Reserved {
            top: 28.0,
            bottom: 30.0,
        };
        let timer = Rect::new(900.0, 10.0, 120.0, 40.0);
        let health = Rect::new(0.0, 940.0, 300.0, 140.0);
        let middle_low = Rect::new(800.0, 560.0, 100.0, 40.0);
        assert_eq!(room.shift(timer, 1080.0), 28.0);
        assert_eq!(room.shift(health, 1080.0), -30.0);
        assert_eq!(room.shift(middle_low, 1080.0), -30.0);
        assert_eq!(Reserved::NONE.shift(timer, 1080.0), 0.0);
        assert_eq!(Reserved::NONE.shift(health, 1080.0), 0.0);
        // One bar alone moves only its own half.
        let top_only = Reserved {
            top: 28.0,
            bottom: 0.0,
        };
        assert_eq!(top_only.shift(timer, 1080.0), 28.0);
        assert_eq!(top_only.shift(health, 1080.0), 0.0);
    }

    #[test]
    fn lines_keep_their_text_cut_at_a_character() {
        let line = Line::<8>::from("duel6");
        assert_eq!(line.as_str(), "duel6");
        assert!(!line.is_empty());
        assert!(Line::<8>::default().is_empty());
        assert_eq!(Line::<4>::from("abcdef").as_str(), "abcd");
        // "é" is two bytes: cut before it rather than through it.
        assert_eq!(Line::<4>::from("abcé").as_str(), "abc");
        assert_eq!(Line::<8>::from("abc"), Line::<8>::from("abc"));
        assert_ne!(Line::<8>::from("abc"), Line::<8>::from("abd"));
    }

    #[test]
    fn unknown_numbers_and_switched_off_parts_are_left_out() {
        let mut inputs = Inputs {
            credits: Some(1250),
            coins: Some(1),
            ..Inputs::default()
        };
        inputs.toys[toys::DRONE] = true;
        let mut out = [NO_PIECE; MAX_PIECES];
        // No weapon, no clock read yet: not shown.
        let count = bottom_pieces(&inputs, Parts::ALL, &mut out);
        assert_eq!(out[0], (Part::Credits, amount(1250)));
        assert_eq!(
            out[1],
            (
                Part::Coins,
                Piece::Amount {
                    value: 1,
                    money: Money::Doom,
                    shown: 1,
                }
            )
        );
        assert_eq!(count, 2 + TOY_COUNT);
        assert_eq!(
            out[2 + toys::DRONE],
            (
                Part::Toys,
                Piece::Toy {
                    index: toys::DRONE,
                    on: true
                }
            )
        );
        let without = Parts::from_switches(|part| !matches!(part, Part::Toys | Part::Coins));
        assert_eq!(bottom_pieces(&inputs, without, &mut out), 1);
        assert_eq!(out[0].0, Part::Credits);
    }

    /// The weapons in hand and held, the ammunition's room after them, then the clock and
    /// the date at the end of the bottom bar.
    #[test]
    fn weapons_then_the_toys_the_time_and_the_date() {
        let mut inputs = Inputs {
            clock: Some(times::Clock {
                hour: 21,
                minute: 7,
            }),
            date: Some(times::Date {
                day: 16,
                month: 11,
                year: 2026,
            }),
            ..Inputs::default()
        };
        inputs.weapons.held[0] = Some((TextureId(1), false));
        inputs.weapons.held[1] = Some((TextureId(2), true));
        inputs.weapons.ammo = Some((Some(40), false));
        let parts =
            Parts::from_switches(|part| matches!(part, Part::Weapons | Part::Time | Part::Date));
        let mut out = [NO_PIECE; MAX_PIECES];
        assert_eq!(bottom_pieces(&inputs, parts, &mut out), 5);
        assert_eq!(
            out[1].1,
            Piece::Weapon {
                texture: TextureId(2),
                current: true
            }
        );
        assert_eq!(
            out[2].1,
            Piece::Ammo {
                value: Some(40),
                low: false
            }
        );
        assert!(matches!(out[3].1, Piece::Time(_)));
        assert!(matches!(out[4].1, Piece::Date(_)));
        assert!(
            out[..5]
                .windows(2)
                .all(|pair| pair[0].0.group(true).rank() <= pair[1].0.group(true).rank()),
            "in the groups' order"
        );
    }

    /// The top bar: powers, the score, the time left, then the feed oldest first and the
    /// match's facts, the frame rate last; parts without a value are left out.
    #[test]
    fn the_top_bar_reads_from_the_powers_to_the_frame_rate() {
        let mut inputs = TopInputs {
            score: Some(Score::Place {
                place: 2,
                tied: false,
                score: 15,
            }),
            left: Some(times::Left(754)),
            map: Line::from("duel6"),
            mode: Some("Duel"),
            players: Some((5, 24)),
            ping: Some(48),
            fps: Some(144),
            ..TopInputs::default()
        };
        inputs.powers[0] = Some((TextureId(9), true, false));
        let shown = |name: &str| feed::Shown {
            name: feed::Name::from(name),
            joined: true,
            step: feed::STEPS,
        };
        inputs.feed[0] = Some(shown("newest"));
        inputs.feed[1] = Some(shown("older"));
        let mut out = [NO_PIECE; MAX_PIECES];
        let count = top_pieces(&inputs, Parts::ALL, &mut out);
        let order: Vec<Part> = out[..count].iter().map(|(part, _)| *part).collect();
        assert_eq!(
            order,
            [
                Part::Force,
                Part::Score,
                Part::TimeLeft,
                Part::Feed,
                Part::Feed,
                Part::Map,
                Part::Mode,
                Part::Players,
                Part::Ping,
                Part::Fps
            ],
            "no server name known: left out"
        );
        assert_eq!(out[3].1, Piece::Feed(1), "the older entry first");
        assert_eq!(out[4].1, Piece::Feed(0));
        let none = top_pieces(&TopInputs::default(), Parts::ALL, &mut out);
        assert_eq!(none, 0, "nothing known, nothing shown");
    }

    /// Groups sit at the bar's left, centre and right, with more room between parts than
    /// between pieces of a part.
    #[test]
    fn groups_stand_at_the_ends_and_the_middle() {
        let parts = [
            Part::Credits,
            Part::Credits,
            Part::Coins,
            Part::Weapons,
            Part::Time,
        ];
        let widths = [20.0, 20.0, 50.0, 40.0, 30.0];
        let mut xs = [0.0; 5];
        let mut kept = [false; 5];
        arrange(&parts, &widths, 1920.0, true, &mut xs, &mut kept);
        assert_eq!(kept, [true; 5]);
        assert_eq!(xs[0], PAD);
        assert_eq!(xs[1], PAD + 20.0 + GAP);
        assert_eq!(xs[2], PAD + 40.0 + GAP + PART_GAP);
        assert_eq!(xs[3], 960.0 - 20.0, "centred");
        assert_eq!(xs[4], 1920.0 - PAD - 30.0, "against the right end");
    }

    /// When the groups crowd each other, the part that matters least among those in the
    /// way goes first, one piece at a time from its end (the feed from its oldest);
    /// a group out of the way keeps everything.
    #[test]
    fn what_matters_least_goes_first_when_room_runs_out() {
        // Right group (the toys set on the right): 4 toys and the time; centre: the
        // weapons. 400 wide.
        let parts = [
            Part::Weapons,
            Part::Toys,
            Part::Toys,
            Part::Toys,
            Part::Toys,
            Part::Time,
        ];
        let widths = [60.0, 30.0, 30.0, 30.0, 30.0, 40.0];
        let mut xs = [0.0; 6];
        let mut kept = [false; 6];
        arrange(&parts, &widths, 410.0, false, &mut xs, &mut kept);
        // Middle 205, the weapons 175..235; the right group must end by 396 and start at
        // 267 or later: the time (40) and two toys (30 + 7 + 30, + 21 to the time) fit.
        assert_eq!(kept, [true, true, true, false, false, true]);
        assert!(xs[1] >= 235.0 + GROUP_GAP, "{xs:?}");
        // Ten narrower: one toy fewer.
        arrange(&parts, &widths, 400.0, false, &mut xs, &mut kept);
        assert_eq!(kept, [true, true, false, false, false, true]);
        // Narrower: the toys all go, the time stays.
        arrange(&parts, &widths, 300.0, false, &mut xs, &mut kept);
        assert_eq!(kept, [true, false, false, false, false, true]);
        // The feed loses its oldest (first) entry first.
        let parts = [Part::TimeLeft, Part::Feed, Part::Feed, Part::Fps];
        let widths = [60.0, 50.0, 50.0, 40.0];
        let mut xs = [0.0; 4];
        let mut kept = [false; 4];
        // The time left stands on the left (60), the feed and frame rate on the right (168):
        // with 232 of room, one feed entry has to go.
        arrange(&parts, &widths, 260.0, true, &mut xs, &mut kept);
        assert_eq!(kept, [true, false, true, true]);
        // A piece without width is never kept; with room, everything is.
        arrange(
            &parts,
            &[60.0, 0.0, 50.0, 40.0],
            1920.0,
            true,
            &mut xs,
            &mut kept,
        );
        assert_eq!(kept, [true, false, true, true]);
    }

    /// The toys on the left stand first from the screen's left end, the money after them;
    /// set on the right, they stand first in the right group, the time at its end.
    #[test]
    fn the_toys_stand_on_their_side() {
        let parts = [Part::Toys, Part::Toys, Part::Credits, Part::Time];
        let widths = [17.0, 17.0, 60.0, 40.0];
        let mut xs = [0.0; 4];
        let mut kept = [false; 4];
        arrange(&parts, &widths, 1920.0, true, &mut xs, &mut kept);
        assert_eq!(kept, [true; 4]);
        assert_eq!(xs[0], PAD);
        assert_eq!(xs[1], PAD + 17.0 + GAP);
        assert_eq!(xs[2], PAD + 34.0 + GAP + PART_GAP);
        assert_eq!(xs[3], 1920.0 - PAD - 40.0);
        arrange(&parts, &widths, 1920.0, false, &mut xs, &mut kept);
        assert_eq!(xs[2], PAD, "the money at the left end");
        assert_eq!(xs[3], 1920.0 - PAD - 40.0);
        assert_eq!(xs[1], xs[3] - PART_GAP - 17.0);
        assert_eq!(xs[0], xs[1] - GAP - 17.0);
    }

    /// Two sides without a centre share the room; one group too wide for the screen loses
    /// its least kept pieces.
    #[test]
    fn sides_without_a_centre_share_the_room() {
        let parts = [Part::Force, Part::Force, Part::Server, Part::Fps];
        let widths = [100.0, 100.0, 150.0, 50.0];
        let mut xs = [0.0; 4];
        let mut kept = [false; 4];
        arrange(&parts, &widths, 480.0, true, &mut xs, &mut kept);
        // Room 452: 207 + 32 + 221 = 460 > 452, so the server's name goes.
        assert_eq!(kept, [true, true, false, true]);
        let parts = [Part::Force; 3];
        let mut xs = [0.0; 3];
        let mut kept = [false; 3];
        arrange(&parts, &[100.0; 3], 250.0, true, &mut xs, &mut kept);
        assert_eq!(kept, [true, true, false]);
    }

    #[test]
    fn full_bars_fit_their_storage() {
        let mut inputs = Inputs {
            credits: Some(u64::MAX),
            coins: Some(4),
            clock: Some(times::Clock::default()),
            date: Some(times::Date::default()),
            ..Inputs::default()
        };
        inputs.toys = [true; TOY_COUNT];
        inputs.weapons.held = [Some((TextureId(1), false)); MAX_WEAPONS];
        inputs.weapons.ammo = Some((Some(1), true));
        let mut out = [NO_PIECE; MAX_PIECES];
        assert_eq!(
            bottom_pieces(&inputs, Parts::ALL, &mut out),
            2 + MAX_WEAPONS + 1 + TOY_COUNT + 2
        );
        let top = TopInputs {
            powers: [Some((TextureId(1), false, true)); MAX_POWERS],
            score: Some(Score::Teams {
                red: 1,
                blue: 2,
                team: 1,
            }),
            left: Some(times::Left(1)),
            feed: [Some(feed::Shown::default()); feed::SHOWN],
            server: Line::from("server"),
            map: Line::from("map"),
            mode: Some("CTF"),
            players: Some((1, 2)),
            ping: Some(1),
            fps: Some(1),
        };
        assert_eq!(
            top_pieces(&top, Parts::ALL, &mut out),
            MAX_POWERS + 2 + feed::SHOWN + 6
        );
    }
}
