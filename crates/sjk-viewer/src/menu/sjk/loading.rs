//! The SJK UI's loading screen (`docs/sjk-ui.md`, Loading): what a join shows
//! from the moment it starts until the game is on screen, and what a failed
//! one says.
//!
//! The screen is the player's own stage (Sol, 10/12/2026: "the map into a small
//! window and the rest we just see our character, name, random stuffs of the
//! collection or kyber used and a random tip"):
//!
//! - On the left the player's model, drawn live by the model preview
//!   ([`crate::menu_stage::preview`]) in their saber stance with the blades lit, under
//!   a lamp, their name with its colours resolving under it and their model and blade
//!   in words.
//! - On the right the map's levelshot in a framed window of dark glass, its edge
//!   glowing, with the map's name, the rules and the gold load line under it, the
//!   step in words, the server's name, setup and message of the day; before the map
//!   is known the window holds the server's name and address.
//! - Under them the kyber the player wears, three lit tiles rising in (the tag they
//!   wear in the middle, two things of their collection either side), and a tip about SJK ([`super::loading_tips`]), picked once a
//!   join ([`super::loading_showcase`]).
//! - A failed join keeps the stage and the window and says what went wrong where the
//!   tiles stood, its buttons along the bottom.
//!
//! It is the classic loading screen's state ([`ClassicLoading`]) drawn another way.
//! The world is left out under it: nothing of it shows. Positions are pixels of the
//! SJK UI's 16:9 frame ([`Frame`]), each area fixed.

use super::loading_showcase as showcase;
use super::loading_tips::Tip;
use super::{
    Frame, TextTarget, color, fade, fade_across, key_hint, key_hint_button, key_hint_width, kit,
    lit, text, wrap,
};
use crate::menu::classic::loading::{
    CS_MESSAGE, CS_MOTD, ClassicLoading, MASTERY, Stage, WorldStage, config_text, server_info,
};
use crate::menu::join_failure::{
    Failure, KEEP_TRYING_TOKEN, Kind, Offers, PASSWORD_TOKEN, RECONNECT_TOKEN,
};
use crate::menu::levelshot::{Preview, cover_uv, screen_fit};
use crate::menu::{ClientMenu, ClientPhase};
use crate::menu_widgets::{MenuCanvas, TextFamily};
use crate::player_menu::{ModelPreview, PreviewArea};
use crate::server_browser::ServerEntry;
use crate::text::Plain;
use sjk_protocol::{GameState, InfoString};
use sjk_ui::{Color, DrawCommand, FontWeight, Rect, TextAlign};
use std::fmt::{self, Write as _};

/// Seconds the levelshot takes to fade in.
const FADE: f64 = 0.45;
/// Where the player's name starts on the left, and where the keys end on the right.
const LEFT: f32 = 96.0;
const RIGHT: f32 = 1824.0;
/// The player's model, and its name's top under it.
const MODEL: [f32; 4] = [160.0, 40.0, 600.0, 800.0];
const NAME_Y: f32 = 864.0;
/// The room the camera leaves round the body (retail's framing is 1), and where the
/// feet stand then: the preview frames the body's middle, 8 units over its origin, at
/// the area's middle, 40 units times the room to its half height, the soles 26 under the
/// origin (`menu_stage::preview::camera`).
const ROOM: f32 = 0.92;
const FEET_Y: f32 = MODEL[1] + MODEL[3] * 0.5 + MODEL[3] * 0.5 * 34.0 / (40.0 * ROOM);
/// The map's window and its corners.
const WINDOW: [f32; 4] = [920.0, 72.0, 904.0, 508.0];
const WINDOW_RADIUS: f32 = 8.0;
/// Under the window: the load line and its thickness, the step in words, the server's
/// name, and the characters a line of its facts holds.
const LINE_Y: f32 = 594.0;
const BAR_HEIGHT: f32 = 3.0;
const STEP_Y: f32 = 608.0;
const SERVER_Y: f32 = 650.0;
const FACT_LINE: usize = 84;
/// The kyber's tile, and the collection's tiles beside it.
const KYBER: [f32; 4] = [920.0, 790.0, 420.0, 128.0];
const TILE_WIDTH: f32 = 149.0;
const TILE_GAP: f32 = 12.0;
/// The tip.
const TIP: [f32; 4] = [920.0, 930.0, 904.0, 54.0];
/// The bottom row's top: the way out, a failure's buttons.
const ROW_Y: f32 = 992.0;
/// A failure's words' top, where the tiles stand while it loads.
const FAILURE_Y: f32 = 790.0;
/// The pointer token of the way out (the Esc key), as the classic screen's.
const BACK_TOKEN: u16 = crate::menu::join_failure::BACK_TOKEN;
/// A failure's advice: characters a line, the lines' pitch, the title's room
/// above them.
const ADVICE_LINE: usize = 84;
const ADVICE_PITCH: f32 = 30.0;
const TITLE_HEIGHT: f32 = 52.0;
/// The failure screen's buttons along the bottom row: their size and gap.
const BUTTON_WIDTH: f32 = 196.0;
const BUTTON_HEIGHT: f32 = 44.0;
const BUTTON_GAP: f32 = 14.0;

/// One step of a join, in the order they come.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Step {
    /// No answer yet (`CA_CONNECTING`).
    Asking,
    /// Challenged, waiting for the connect answer.
    Connecting,
    /// Connected, waiting for the gamestate.
    GameState,
    /// The gamestate is in; waiting for the first snapshot and the spawn.
    Joining,
    /// The session's map is read.
    Map,
    /// The world is built for the GPU.
    Graphics,
    /// Built: the game comes on screen.
    Entering,
}

impl Step {
    const COUNT: u8 = 7;

    /// The step a load at `stage` shows: the connection's until the session is
    /// in hand (`joined`), then its world's.
    pub(crate) fn of(stage: Stage, world: Option<WorldStage>, joined: bool) -> Self {
        if joined {
            return match world {
                None | Some(WorldStage::Parsing) => Self::Map,
                Some(WorldStage::Building) => Self::Graphics,
                Some(WorldStage::Ready) => Self::Entering,
            };
        }
        match stage {
            Stage::Connecting => Self::Asking,
            Stage::Challenging => Self::Connecting,
            Stage::Connected => Self::GameState,
            Stage::Loading => Self::Joining,
        }
    }

    /// How much of the line or bar is gold at this step: the step itself
    /// counts, so the last fills it.
    pub(crate) fn fraction(self) -> f32 {
        f32::from(self as u8 + 1) / f32::from(Self::COUNT)
    }
}

/// The step in words: `map` is the destination without `mp/`; a download in
/// progress speaks for itself.
struct StepWords<'a> {
    step: Step,
    map: &'a str,
    download: Option<&'a str>,
}

impl fmt::Display for StepWords<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(download) = self.download {
            return formatter.write_str(download);
        }
        match self.step {
            Step::Asking => formatter.write_str("Asking the server"),
            Step::Connecting => formatter.write_str("Connecting"),
            Step::GameState => formatter.write_str("Receiving the game state"),
            Step::Joining => formatter.write_str("Joining the game"),
            Step::Map if self.map.is_empty() => formatter.write_str("Loading the map"),
            Step::Map => write!(formatter, "Loading {}", self.map),
            Step::Graphics => formatter.write_str("Preparing the graphics"),
            Step::Entering => formatter.write_str("Entering the game"),
        }
    }
}

/// What the gamestate says of the server and its game, as the screen shows
/// it; empty until the gamestate is in.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Facts {
    /// `sv_hostname`, with its colour codes.
    pub(crate) hostname: String,
    /// The map's own name from its worldspawn (`CS_MESSAGE`).
    pub(crate) title: String,
    /// The game type and its limits: "Free for all, 30 frags, 20 minutes".
    pub(crate) rules: String,
    /// The mod and how the server plays: "JA+ Mod v2.6 · Saber only".
    pub(crate) setup: String,
    /// The message of the day.
    pub(crate) motd: String,
}

impl Facts {
    /// Read `game`'s server info, system info, map name and message of the
    /// day, as `CG_DrawInformation` does.
    pub(crate) fn from_game(game: &GameState) -> Self {
        let info = server_info(game);
        let system = config_text(game, 1).and_then(|text| InfoString::parse(text).ok());
        let value = |key: &str| info.as_ref().and_then(|info| info.get(key)).unwrap_or("");
        let number = |key: &str| value(key).trim().parse::<i32>().unwrap_or(0);
        let gametype = number("g_gametype");
        let mut rules = String::from(mode_words(gametype));
        let mut limit = |value: i32, one: &str, many: &str| {
            if value > 0 {
                if !rules.is_empty() {
                    rules.push_str(", ");
                }
                let unit = if value == 1 { one } else { many };
                let _ = write!(rules, "{value} {unit}");
            }
        };
        if gametype != 7 && gametype < 8 {
            limit(number("fraglimit"), "frag", "frags");
            if gametype == 3 || gametype == 4 {
                limit(number("duel_fraglimit"), "duel win", "duel wins");
            }
        }
        if gametype >= 8 {
            limit(number("capturelimit"), "capture", "captures");
        }
        if gametype != 7 {
            limit(number("timelimit"), "minute", "minutes");
        }
        let mut setup = Vec::with_capacity(5);
        let mod_name = clean(value("gamename"));
        if !mod_name.is_empty() && !mod_name.eq_ignore_ascii_case("basejka") {
            setup.push(mod_name);
        }
        if gametype != 7 {
            let no_force = number("g_forcePowerDisable") != 0;
            if !no_force {
                let rank = number("g_maxForceRank");
                let rank = if (1..8).contains(&rank) { rank } else { 7 };
                setup.push(format!("Force mastery: {}", MASTERY[rank as usize]));
            }
            let weapons = if gametype == 3 || gametype == 4 {
                number("g_duelWeaponDisable")
            } else {
                number("g_weaponDisable")
            };
            if gametype != 2 && weapons != 0 {
                setup.push("Saber only".to_owned());
            }
            if no_force {
                setup.push("No Force powers".to_owned());
            }
        }
        if gametype >= 6 && number("g_forceBasedTeams") != 0 {
            setup.push("Force-based teams".to_owned());
        }
        if system
            .as_ref()
            .and_then(|system| system.get("sv_cheats"))
            .is_some_and(|cheats| cheats.starts_with('1'))
        {
            setup.push("Cheats on".to_owned());
        }
        Self {
            hostname: printable(value("sv_hostname")),
            title: clean(config_text(game, CS_MESSAGE).unwrap_or("")),
            rules,
            setup: setup.join(" \u{b7} "),
            motd: clean(config_text(game, CS_MOTD).unwrap_or("")),
        }
    }
}

/// A game type in words.
fn mode_words(gametype: i32) -> &'static str {
    match gametype {
        0 => "Free for all",
        1 => "Holocron",
        2 => "Jedi Master",
        3 => "Duel",
        4 => "Power duel",
        5 => "Cooperative",
        6 => "Team free for all",
        7 => "Siege",
        8 => "Capture the flag",
        9 => "Capture the ysalamiri",
        _ => "",
    }
}

/// `text` without control characters, trimmed; its colour codes kept.
fn printable(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

/// `text` without its colour codes or control characters, trimmed.
fn clean(text: &str) -> String {
    printable(&Plain(text).to_string())
}

/// `text` with its first letter in capitals, for an error the network layer
/// words in lower case.
pub(super) struct Capital<'a>(pub(super) &'a str);

impl fmt::Display for Capital<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut characters = self.0.chars();
        match characters.next() {
            Some(first) => {
                write!(formatter, "{}", first.to_uppercase())?;
                formatter.write_str(characters.as_str())
            }
            None => Ok(()),
        }
    }
}

/// The screen's memory across frames: which join it shows, the furthest step
/// that join has reached, the levelshot's fade, and what it shows of the player for
/// that join (picked once as it starts).
#[derive(Debug, Default)]
pub(crate) struct LoadingPage {
    /// The join or map load shown ([`ClassicLoading::generation`]).
    generation: u32,
    /// The furthest step shown for it, so the line never runs back (the
    /// menu world's preview of a map gives way to the session's own build).
    furthest: Option<Step>,
    /// The map whose levelshot is fading in, and since when (menu clock).
    shown: String,
    since: Option<f64>,
    /// The join the player's part was picked for, and when it began (menu clock).
    join: Option<u32>,
    began: f64,
    /// The player's name with its colours and their model and blade in words, as the
    /// profile card has them ([`crate::profile_card`]).
    name: String,
    detail: String,
    /// The kyber worn, the collection's tiles and the tip of this join.
    kyber: showcase::Kyber,
    tiles: Vec<showcase::Item>,
    tip: Option<&'static Tip>,
    /// The model preview has a frame to show, and since when it has (menu clock).
    model_ready: bool,
    model_since: Option<f64>,
    /// The join whose sabers and outfit the model was dressed in from the settings.
    dressed: Option<u32>,
}

impl LoadingPage {
    /// The step to show for join `generation` now at `step`: never one before
    /// the furthest it has shown. A new join starts over.
    fn advance(&mut self, generation: u32, step: Step) -> Step {
        if self.generation != generation {
            self.generation = generation;
            self.furthest = None;
            self.shown.clear();
            self.since = None;
        }
        let step = self.furthest.map_or(step, |furthest| furthest.max(step));
        self.furthest = Some(step);
        step
    }

    /// How far `map`'s levelshot has faded in at `now`, once it is `ready`.
    fn fade(&mut self, map: &str, ready: bool, now: f64) -> f32 {
        if !ready || map.is_empty() {
            return 0.0;
        }
        let since = match self.since {
            Some(since) if self.shown == map => since,
            _ => {
                self.shown.clear();
                self.shown.push_str(map);
                self.since = Some(now);
                now
            }
        };
        ((now - since) / FADE).clamp(0.0, 1.0) as f32
    }

    /// Pick what join `generation` shows of the player as it starts at `now`: their
    /// name, kyber, tiles and tip, read once from memory.
    fn follow_join(&mut self, generation: u32, now: f64) {
        if self.join == Some(generation) {
            return;
        }
        self.join = Some(generation);
        self.began = now;
        self.model_since = None;
        crate::profile_card::with(|card| {
            self.name.clone_from(&card.name);
            self.detail.clone_from(&card.detail);
        });
        let held = showcase::gather_now();
        let seed = join_seed(generation);
        self.kyber = held.kyber;
        self.tiles = showcase::pick(&held, seed);
        self.tip = Some(super::loading_tips::pick(seed));
    }

    /// How far the model has faded in at `now`: it comes in once the renderer has a
    /// frame of it.
    fn model_shown(&mut self, now: f64) -> f32 {
        if !self.model_ready {
            self.model_since = None;
            return 0.0;
        }
        let since = *self.model_since.get_or_insert(now);
        if !super::effects::enabled() {
            return 1.0;
        }
        ((now - since) / MODEL_FADE).clamp(0.0, 1.0) as f32
    }

    /// Whether the model preview has a frame to show (`menu_stage::preview`).
    pub(crate) fn set_model_ready(&mut self, ready: bool) {
        self.model_ready = ready;
    }
}

/// The number a join's random picks follow: its generation, mixed with the clock so a
/// new session does not repeat the last one's (the tests keep to the generation).
fn join_seed(generation: u32) -> u64 {
    #[cfg(test)]
    let clock = 0;
    #[cfg(not(test))]
    let clock = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos() as u64);
    u64::from(generation) ^ clock
}

/// Seconds the model takes to fade in once it is drawn.
const MODEL_FADE: f64 = 0.6;

/// What the screen says of the game being joined, under the map's window.
enum Status<'a> {
    Step(StepWords<'a>),
    Failed(FailedView<'a>),
}

/// A failure as the screen shows it: worded, with its ways on.
struct FailedView<'a> {
    failure: Failure<'a>,
    offers: Offers,
    /// The "keep trying" mode: whole seconds to the next try and tries made.
    retry: Option<(u64, u32)>,
}

/// The destination's rules: the gamestate's, or the server list's before it.
enum Rules<'a> {
    None,
    Game(&'a str),
    Listed {
        mode: &'static str,
        players: u16,
        capacity: u16,
    },
}

impl fmt::Display for Rules<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::None => Ok(()),
            Self::Game(rules) => formatter.write_str(rules),
            Self::Listed {
                mode,
                players,
                capacity,
            } => {
                let comma = if mode.is_empty() { "" } else { ", " };
                write!(formatter, "{mode}{comma}{players} of {capacity} playing")
            }
        }
    }
}

/// Everything the screen shows this frame.
struct View<'a> {
    /// The small line over the map's name: "Joining", "Could not join"...
    kicker: &'static str,
    /// The server's name, with its colours.
    name: &'a str,
    /// The address, while the map is unknown.
    address: Option<&'a str>,
    /// The map without `mp/`; empty while unknown.
    map: &'a str,
    title: &'a str,
    rules: Rules<'a>,
    setup: &'a str,
    motd: &'a str,
    status: Status<'a>,
    /// How much of the line is gold.
    progress: f32,
    /// What Escape does.
    back: &'static str,
    /// The levelshot's opacity and size, once it is in.
    picture: Option<(f32, [u32; 2])>,
    /// The player's part: their name, model and blade in words, the kyber, the tiles
    /// and the tip.
    page: &'a LoadingPage,
    /// How far the model has faded in.
    model: f32,
    /// The menu clock, and seconds since the join began.
    seconds: f64,
    since: f32,
}

/// A map's name without the `mp/` every multiplayer map starts with.
fn short_map(map: &str) -> &str {
    map.strip_prefix("mp/").unwrap_or(map)
}

/// The model the loading screen shows: standing in its saber stance with the blades
/// lit, the camera turning slowly round it (held at a three-quarter view with the
/// effects off).
fn model_preview() -> ModelPreview {
    ModelPreview {
        area: PreviewArea::Sjk(MODEL),
        stance: "BOTH_STAND2",
        sabers: true,
        pose: None,
        shell: None,
        effect: None,
        showcase: false,
        room: ROOM,
        angle: Some(model_angle()),
    }
}

/// The model's angle in degrees: a three-quarter view from its front swaying gently
/// either side (every 12 s), held still with the effects off.
fn model_angle() -> f32 {
    const THREE_QUARTER: f32 = -28.0;
    if !super::effects::enabled() {
        return THREE_QUARTER;
    }
    let turn = super::effects::live::seconds() * std::f32::consts::TAU / 12.0;
    THREE_QUARTER + 26.0 * turn.sin()
}

impl ClientMenu {
    /// Whether the SJK UI's loading screen is on show.
    pub(crate) fn sjk_loading_on_show(&self) -> bool {
        self.menu_style == crate::menu::style::MenuStyle::Sjk && self.is_loading_screen()
    }

    /// Whether the SJK UI's loading screen leaves the world out: always, as it stands
    /// on a ground of its own (the map is in its window), so the GPU draws no world
    /// while a join loads.
    pub(crate) fn sjk_loading_hides_world(&self) -> bool {
        true
    }

    /// The player's model the loading screen shows, while it is on show.
    pub(crate) fn sjk_loading_preview(&self) -> Option<ModelPreview> {
        self.sjk_loading_on_show().then(model_preview)
    }

    /// Dress the model in the player's sabers and outfit from the settings once a
    /// join, as the Collection's stage does, unless the player screen is open.
    pub(crate) fn follow_loading_stage(&mut self, console: &crate::console::ViewerConsole) {
        if !self.sjk_loading_on_show() {
            self.sjk_loading.dressed = None;
            return;
        }
        let generation = self.loading.generation();
        if self.sjk_loading.dressed != Some(generation) {
            self.sjk_loading.dressed = Some(generation);
            self.player.read_for_stage(console);
        }
    }

    /// Draw the SJK UI's loading screen, its text to `target`.
    pub(crate) fn append_sjk_loading(&mut self, target: TextTarget<'_>, viewport: [f32; 2]) {
        self.build_sjk_loading(viewport, crate::menu::art::motion::seconds());
        target.append(&self.ui, viewport);
    }

    /// Lay the loading screen out on `self.ui` at menu clock `now`.
    fn build_sjk_loading(&mut self, viewport: [f32; 2], now: f64) {
        let local = self.hosting_local() || self.loading.is_local();
        let failed = matches!(self.state.phase(), ClientPhase::ConnectionError);
        let loading = &self.loading;
        let step = self.sjk_loading.advance(
            loading.generation(),
            Step::of(loading.stage(), loading.world(), loading.joined()),
        );
        self.sjk_loading.follow_join(loading.generation(), now);
        let levelshot = loading.named_map();
        let ready = self.create_game.levelshot_preview(levelshot) == Preview::Image;
        let opacity = self.sjk_loading.fade(levelshot, ready, now);
        let picture = ready.then(|| {
            let size = self.create_game.levelshot_size(levelshot);
            (opacity, size.unwrap_or([4, 3]))
        });
        let model = self.sjk_loading.model_shown(now);
        let address = loading.server();
        let entry = address
            .parse::<std::net::SocketAddr>()
            .ok()
            .and_then(|parsed| {
                self.browser
                    .entries()
                    .iter()
                    .find(|entry| entry.address == parsed)
            });
        let facts = loading.facts();
        let map = short_map(levelshot);
        let wall = std::time::Instant::now();
        let status = if failed {
            Status::Failed(FailedView {
                failure: Failure::of(self.state.status()),
                offers: self.failure_offers(),
                retry: self
                    .keep_trying()
                    .map(|keep| (keep.seconds_left(wall).unwrap_or(0), keep.attempts)),
            })
        } else {
            let download = match self.state.phase() {
                ClientPhase::Connecting(text) if text.starts_with("Downloading") => {
                    Some(text.as_str())
                }
                _ => None,
            };
            Status::Step(StepWords {
                step,
                map,
                download,
            })
        };
        let view = View {
            kicker: kicker(failed, local, loading, self.keep_trying().is_some()),
            name: server_name(facts, entry, &self.recent, address, local),
            address: (!local && !address.is_empty()).then_some(address),
            map,
            title: &facts.title,
            rules: rules(facts, entry),
            setup: &facts.setup,
            motd: &facts.motd,
            status,
            progress: step.fraction(),
            back: if failed {
                "back to servers"
            } else if loading.is_map_change() && !local {
                "leave the server"
            } else {
                "cancel"
            },
            picture,
            page: &self.sjk_loading,
            model,
            seconds: now,
            since: (now - self.sjk_loading.began).max(0.0) as f32,
        };
        draw(&mut self.ui, viewport, &view);
    }
}

/// The small line over the server's or map's name.
fn kicker(failed: bool, local: bool, loading: &ClassicLoading, retrying: bool) -> &'static str {
    match (failed, local) {
        (true, _) if loading.joined() => "Connection lost",
        (true, _) => "Could not join",
        (false, false) if retrying => "Trying again",
        (false, true) => "Starting your game",
        (false, false) if loading.is_map_change() => "Next map",
        (false, false) => "Joining",
    }
}

/// The server's name with its colour codes: the gamestate's, else the server
/// list's or the recent servers', else its address.
fn server_name<'a>(
    facts: &'a Facts,
    entry: Option<&'a ServerEntry>,
    recent: &'a super::recent::RecentServers,
    address: &'a str,
    local: bool,
) -> &'a str {
    if !facts.hostname.is_empty() {
        return &facts.hostname;
    }
    if local {
        return "Your game";
    }
    if let Some(entry) = entry.filter(|entry| !entry.name.trim().is_empty()) {
        return &entry.name;
    }
    recent
        .servers()
        .iter()
        .find(|server| {
            !server.name.is_empty() && super::recent::same_address(&server.address, address)
        })
        .map_or(address, |server| server.name.as_str())
}

/// The destination's rules: the gamestate's, or the server list's game type
/// and players before it is in.
fn rules<'a>(facts: &'a Facts, entry: Option<&'a ServerEntry>) -> Rules<'a> {
    if !facts.rules.is_empty() {
        return Rules::Game(&facts.rules);
    }
    match entry {
        Some(entry) => Rules::Listed {
            mode: mode_words(entry.mode.unwrap_or(-1)),
            players: entry.players,
            capacity: entry.capacity,
        },
        None => Rules::None,
    }
}

fn push(canvas: &mut MenuCanvas, command: DrawCommand) {
    let _ = canvas.draw_list_mut().push(command);
}

/// The whole screen: its ground with the map's picture faint over it, the player's
/// stage on the left (model, name, blade in words), the map's window on the right
/// with the join under it, the kyber and the collection's tiles, the tip, the way out.
fn draw(ui: &mut MenuCanvas, viewport: [f32; 2], view: &View<'_>) {
    let frame = Frame::new(viewport);
    ui.begin_transparent(viewport);
    ground(ui, viewport, view);
    draw_player(ui, &frame, view);
    draw_window(ui, &frame, view);
    draw_join(ui, &frame, view);
    match &view.status {
        Status::Step(_) => {
            draw_showcase(ui, &frame, view);
            let width = key_hint_width(&["Esc"], view.back, frame.s);
            let [right, y] = frame.point(RIGHT, ROW_Y);
            key_hint_button(
                ui,
                BACK_TOKEN,
                &["Esc"],
                view.back,
                right - width,
                y,
                frame.s,
            );
        }
        Status::Failed(failed) => {
            draw_failure(ui, &frame, failed, view.seconds);
            draw_failure_buttons(ui, &frame, failed);
        }
    }
    ui.finish(BACK_TOKEN);
}

/// The screen's ground: the UI's dark, the map's levelshot faint across the whole
/// window once it is in, deeper towards the edges and the bottom.
fn ground(ui: &mut MenuCanvas, viewport: [f32; 2], view: &View<'_>) {
    let [width, height] = viewport;
    let window = Rect::new(0.0, 0.0, width, height);
    push(
        ui,
        DrawCommand::SolidRect {
            rect: window,
            color: color::space(),
        },
    );
    if let Some((opacity, size)) = view.picture.filter(|(opacity, _)| *opacity > 0.0) {
        push(
            ui,
            DrawCommand::TexturedQuadUv {
                rect: window,
                texture: crate::ui_renderer::LEVELSHOT_TEXTURE,
                color: Color::new(1.0, 1.0, 1.0, WASH * opacity),
                uv: cover_uv(size, width / height.max(1.0)),
            },
        );
    }
    let space = |alpha| color::alpha(color::space(), alpha);
    fade(
        ui,
        Rect::new(0.0, height * 0.55, width, height * 0.45),
        space(0.0),
        space(0.85),
    );
    fade_across(
        ui,
        Rect::new(0.0, 0.0, width * 0.18, height),
        space(0.6),
        space(0.0),
    );
    fade_across(
        ui,
        Rect::new(width * 0.82, 0.0, width * 0.18, height),
        space(0.0),
        space(0.6),
    );
}

/// How much of the levelshot shows across the ground.
const WASH: f32 = 0.16;

/// The player's side: the stage light, their model in it once it is drawn, their name
/// resolving under it and their model and blade in words.
fn draw_player(ui: &mut MenuCanvas, frame: &Frame, view: &View<'_>) {
    let s = frame.s;
    showcase::stage(ui, frame, MODEL, FEET_Y, view.since);
    if view.model > 0.0 {
        showcase::model(ui, frame, MODEL, view.model);
    }
    let page = view.page;
    let millis = (view.since * 1000.0) as u64;
    lit::decrypt(
        ui,
        frame,
        &page.name,
        [LEFT, NAME_Y, MODEL[0] + MODEL[2] - LEFT + 60.0, 72.0],
        &lit::Look {
            size: 60.0,
            colour: color::text(),
            carried: "",
        },
        0,
        millis,
    );
    let shown = showcase::entrance(view.since, 0.5, 0.6);
    if shown > 0.0 && !page.detail.is_empty() {
        text(
            ui,
            TextFamily::Body,
            format_args!("{}", page.detail),
            frame.rect(LEFT + 2.0, NAME_Y + 76.0, 760.0, 28.0),
            20.0 * s,
            color::alpha(color::muted(), shown),
            FontWeight::Regular,
            TextAlign::Start,
        );
    }
}

/// The map's window: a frame of dark glass with the levelshot fading in inside, shaded
/// towards its bottom where the map's name stands (the server's while the map is not
/// known), its edge glowing where a light slowly goes round it.
fn draw_window(ui: &mut MenuCanvas, frame: &Frame, view: &View<'_>) {
    let s = frame.s;
    let [x, y, width, height] = WINDOW;
    let area = frame.rect(x, y, width, height);
    push(
        ui,
        DrawCommand::RoundedRect {
            rect: frame.rect(x + 6.0, y + 14.0, width, height),
            radius: WINDOW_RADIUS * s,
            color: color::alpha(color::space(), 0.7),
        },
    );
    push(
        ui,
        DrawCommand::RoundedRect {
            rect: area,
            radius: WINDOW_RADIUS * s,
            color: color::glass(),
        },
    );
    if let Some((opacity, size)) = view.picture.filter(|(opacity, _)| *opacity > 0.0) {
        // A 2:1 HD shot keeps its whole width (its title sits at its left edge).
        let (rect, uv) = screen_fit(size, area);
        push(
            ui,
            DrawCommand::TexturedQuadUv {
                rect,
                texture: crate::ui_renderer::LEVELSHOT_TEXTURE,
                color: Color::new(1.0, 1.0, 1.0, opacity),
                uv,
            },
        );
    }
    if view.picture.is_none_or(|(opacity, _)| opacity < 1.0) {
        // SJK's emblem, faint, while the map's picture is not in.
        let side = 220.0;
        let faded = 1.0 - view.picture.map_or(0.0, |(opacity, _)| opacity);
        push(
            ui,
            DrawCommand::TexturedQuad {
                rect: frame.rect(x + (width - side) * 0.5, y + 70.0, side, side),
                texture: crate::ui_renderer::LOGO_TEXTURE,
                color: Color::new(1.0, 1.0, 1.0, 0.14 * faded),
            },
        );
    }
    let space = |alpha| color::alpha(color::space(), alpha);
    fade(
        ui,
        frame.rect(x, y + height * 0.4, width, height * 0.6),
        space(0.0),
        space(0.92),
    );
    push(
        ui,
        DrawCommand::Border {
            rect: area,
            radius: WINDOW_RADIUS * s,
            width: 1.5 * s,
            color: color::alpha(color::holo(), 0.5),
        },
    );
    // A light going round the frame once every 9 s, the edge glowing nearest it.
    if super::effects::enabled() {
        let turn = view.seconds as f32 * std::f32::consts::TAU / 9.0;
        let light = frame.point(
            x + width * (0.5 + 0.62 * turn.cos()),
            y + height * (0.5 + 0.7 * turn.sin()),
        );
        super::effects::elements::glow_edge(ui, frame, WINDOW, WINDOW_RADIUS, light, 0.85);
    }
    // The caption, from the bottom up: the line under the name, the name, the kicker.
    let left = x + 32.0;
    let inner = width - 64.0;
    let bottom = y + height - 28.0;
    let failed = matches!(view.status, Status::Failed(_));
    let (large, under): (&str, Under<'_>) = if view.map.is_empty() {
        (view.name, Under::Address(view.address.unwrap_or("")))
    } else if view.title.is_empty() {
        (view.map, Under::Rules(&view.rules, ""))
    } else {
        (view.title, Under::Rules(&view.rules, view.map))
    };
    text(
        ui,
        TextFamily::Body,
        format_args!("{under}"),
        frame.rect(left + 2.0, bottom - 26.0, inner, 26.0),
        19.0 * s,
        color::alpha(color::text(), 0.82),
        FontWeight::Regular,
        TextAlign::Start,
    );
    // Rajdhani SemiBold sets about half its size a character: a long name steps down
    // so it stays on the line.
    let size = if lit::letter_count(large) > 22 {
        48.0
    } else {
        64.0
    };
    text(
        ui,
        TextFamily::Display,
        format_args!("{large}"),
        frame.rect(left - 2.0, bottom - 30.0 - 72.0, inner, 72.0),
        size * s,
        color::text(),
        FontWeight::Semibold,
        TextAlign::Start,
    );
    text(
        ui,
        TextFamily::Display,
        format_args!("{}", view.kicker.to_uppercase()),
        frame.rect(left, bottom - 30.0 - 72.0 - 28.0, inner, 26.0),
        19.0 * s,
        if failed {
            color::ember()
        } else {
            color::gold_bright()
        },
        FontWeight::Semibold,
        TextAlign::Start,
    );
}

/// What stands under the name in the window: the address before the map is known, else
/// the map's file name and the rules.
enum Under<'a> {
    Address(&'a str),
    Rules(&'a Rules<'a>, &'a str),
}

impl fmt::Display for Under<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Address(address) => formatter.write_str(address),
            Self::Rules(rules, map) => {
                formatter.write_str(map)?;
                if !map.is_empty() && !matches!(rules, Rules::None) {
                    formatter.write_str("  \u{b7}  ")?;
                }
                write!(formatter, "{rules}")
            }
        }
    }
}

/// Under the window: the load line with its step in words, then, once the map is
/// known, the server's name, its setup and its message of the day.
fn draw_join(ui: &mut MenuCanvas, frame: &Frame, view: &View<'_>) {
    let s = frame.s;
    let [x, _, width, _] = WINDOW;
    if let Status::Step(words) = &view.status {
        line(ui, frame, [x, LINE_Y, width], view.progress);
        activity(ui, frame, x + 10.0, STEP_Y + 12.0, view.seconds);
        text(
            ui,
            TextFamily::Body,
            format_args!("{words}"),
            frame.rect(x + 32.0, STEP_Y, width - 32.0, 24.0),
            18.0 * s,
            color::text(),
            FontWeight::Regular,
            TextAlign::Start,
        );
    }
    if view.map.is_empty() {
        return;
    }
    let mut y = SERVER_Y;
    text(
        ui,
        TextFamily::Display,
        format_args!("{}", view.name),
        frame.rect(x, y, width, 40.0),
        32.0 * s,
        color::text(),
        FontWeight::Semibold,
        TextAlign::Start,
    );
    y += 42.0;
    for (value, colour) in [
        (view.setup, color::muted()),
        (view.motd, color::alpha(color::text(), 0.85)),
    ] {
        if value.is_empty() {
            continue;
        }
        if let Some(part) = wrap(value, FACT_LINE).next() {
            text(
                ui,
                TextFamily::Body,
                format_args!("{part}"),
                frame.rect(x + 2.0, y, width, 26.0),
                18.0 * s,
                colour,
                FontWeight::Regular,
                TextAlign::Start,
            );
            y += 26.0;
        }
    }
}

/// The player's things: the kyber worn and the collection's tiles rising in one after
/// another, then the tip fading in.
fn draw_showcase(ui: &mut MenuCanvas, frame: &Frame, view: &View<'_>) {
    let page = view.page;
    let [x, y, width, height] = KYBER;
    let rise = |index: usize| showcase::entrance(view.since, 0.35 + index as f32 * 0.09, 0.42);
    showcase::risen(ui, frame, rise(0), |ui, frame| {
        showcase::kyber(ui, frame, [x, y, width, height], &page.kyber);
    });
    for (index, item) in page.tiles.iter().enumerate() {
        let left = x + width + TILE_GAP + index as f32 * (TILE_WIDTH + TILE_GAP);
        showcase::risen(ui, frame, rise(index + 1), |ui, frame| {
            showcase::tile(ui, frame, [left, y, TILE_WIDTH, height], item);
        });
    }
    if let Some(tip) = page.tip {
        showcase::tip(ui, frame, TIP, tip, view.since);
    }
}

/// A thin line from (`x`, `y`), `width` long: holo, gold up to `progress`.
fn line(ui: &mut MenuCanvas, frame: &Frame, at: [f32; 3], progress: f32) {
    let [x, y, width] = at;
    push(
        ui,
        DrawCommand::SolidRect {
            rect: frame.rect(x, y, width, BAR_HEIGHT),
            color: color::alpha(color::holo(), 0.22),
        },
    );
    let lit = width * progress.clamp(0.0, 1.0);
    if lit > 0.0 {
        push(
            ui,
            DrawCommand::RoundedRect {
                rect: frame.rect(x, y, lit, BAR_HEIGHT),
                radius: BAR_HEIGHT * 0.5 * frame.s,
                color: color::gold(),
            },
        );
        // A light sweeps along the gold while it loads (the kit's shimmer).
        let into = super::effects::live::seconds() % SWEEP_EVERY;
        super::effects::elements::shimmer(
            ui,
            frame,
            [x, y - 5.0, lit, BAR_HEIGHT + 10.0],
            (BAR_HEIGHT + 10.0) * 0.5,
            into,
        );
    }
}

/// Seconds between two lights sweeping along the load line.
const SWEEP_EVERY: f32 = 1.6;

/// A failure's words under the window, where the player's things stand while it
/// loads: its title in the ember of what went wrong, the advice under it, then what the
/// server said or, while the screen keeps trying, when it tries next.
fn draw_failure(ui: &mut MenuCanvas, frame: &Frame, failed: &FailedView<'_>, seconds: f64) {
    let s = frame.s;
    let failure = &failed.failure;
    let [x, _, width, _] = WINDOW;
    let mut y = FAILURE_Y;
    if !failure.title.is_empty() {
        text(
            ui,
            TextFamily::Display,
            format_args!("{}", failure.title),
            frame.rect(x, y, width, 44.0),
            36.0 * s,
            title_colour(failure.kind),
            FontWeight::Semibold,
            TextAlign::Start,
        );
        y += TITLE_HEIGHT;
    }
    for (index, part) in wrap(failure.advice, ADVICE_LINE).take(2).enumerate() {
        // Only the advice's start takes a capital, not a wrapped line's.
        let (first, rest) = if index == 0 { (part, "") } else { ("", part) };
        text(
            ui,
            TextFamily::Body,
            format_args!("{}{rest}", Capital(first)),
            frame.rect(x + 2.0, y, width, 26.0),
            21.0 * s,
            color::text(),
            FontWeight::Regular,
            TextAlign::Start,
        );
        y += ADVICE_PITCH;
    }
    let below = y + 8.0;
    if let Some((left, attempts)) = failed.retry {
        activity(ui, frame, x + 10.0, below + 11.0, seconds);
        text(
            ui,
            TextFamily::Body,
            format_args!("{}", RetryWords { left, attempts }),
            frame.rect(x + 32.0, below, width, 22.0),
            18.0 * s,
            color::gold_bright(),
            FontWeight::Regular,
            TextAlign::Start,
        );
    } else if failure.shows_detail() {
        text(
            ui,
            TextFamily::Body,
            format_args!("The server said: {}", clean(failure.detail)),
            frame.rect(x + 2.0, below, width, 22.0),
            17.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Start,
        );
    }
}

/// "Trying again in 6 s (3 tries so far)": the keep-trying line.
struct RetryWords {
    left: u64,
    attempts: u32,
}

impl fmt::Display for RetryWords {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.left {
            0 => formatter.write_str("Trying again now")?,
            left => write!(formatter, "Trying again in {left} s")?,
        }
        match self.attempts {
            0 => Ok(()),
            1 => formatter.write_str(" (1 try so far)"),
            tries => write!(formatter, " ({tries} tries so far)"),
        }
    }
}

/// The title's colour: the ember of what went wrong, gold for a wait that
/// will pass (a full server, a restart).
fn title_colour(kind: Kind) -> Color {
    match kind {
        Kind::Full | Kind::TooSoon | Kind::Closed => color::gold_bright(),
        _ => color::ember(),
    }
}

/// The failure screen's buttons, right to left from the frame's right edge:
/// the way back, keep trying, reconnect, the password; the main one gold.
fn failure_buttons(
    offers: Offers,
    retrying: bool,
) -> impl DoubleEndedIterator<Item = (&'static str, u16, bool)> {
    let main_is_password = offers.password;
    [
        offers
            .password
            .then_some(("Enter password", PASSWORD_TOKEN, true)),
        offers.reconnect.then_some((
            if retrying { "Try now" } else { "Reconnect" },
            RECONNECT_TOKEN,
            !main_is_password,
        )),
        offers.keep_trying.then_some((
            if retrying {
                "Stop trying"
            } else {
                "Keep trying"
            },
            KEEP_TRYING_TOKEN,
            false,
        )),
    ]
    .into_iter()
    .flatten()
}

/// The buttons along the bottom row, each with its key under it.
fn draw_failure_buttons(ui: &mut MenuCanvas, frame: &Frame, failed: &FailedView<'_>) {
    let s = frame.s;
    let y = ROW_Y - 10.0;
    let mut x = RIGHT - BUTTON_WIDTH;
    let mut place = |ui: &mut MenuCanvas, label: &str, key: &str, token: u16, primary: bool| {
        kit::button(
            ui,
            frame,
            [x, y, BUTTON_WIDTH, BUTTON_HEIGHT],
            label,
            primary,
            true,
            false,
            token,
        );
        let width = key_hint_width(&[key], "", s) - 16.0 * s;
        let [centre, top] = frame.point(x + BUTTON_WIDTH * 0.5, y + BUTTON_HEIGHT + 8.0);
        key_hint(ui, &[key], "", centre - width * 0.5, top, s);
        x -= BUTTON_WIDTH + BUTTON_GAP;
    };
    let main = failed.offers.password || failed.offers.reconnect;
    place(ui, "Back to servers", "Esc", BACK_TOKEN, !main);
    let retrying = failed.retry.is_some();
    for (label, token, primary) in failure_buttons(failed.offers, retrying).rev() {
        let key = match token {
            PASSWORD_TOKEN if primary => "Enter",
            RECONNECT_TOKEN if primary => "Enter",
            PASSWORD_TOKEN => "P",
            RECONNECT_TOKEN => "R",
            _ => "K",
        };
        place(ui, label, key, token, primary);
    }
}

/// The activity mark centred on (`x`, `y`): a faint ring with a gold arc
/// slowly turning round it (the report card's while it sends, too).
pub(crate) fn activity(ui: &mut MenuCanvas, frame: &Frame, x: f32, y: f32, seconds: f64) {
    let s = frame.s;
    let center = frame.point(x, y);
    push(
        ui,
        DrawCommand::Arc {
            center,
            radius: 8.0 * s,
            width: 2.0 * s,
            start: 0.0,
            sweep: std::f32::consts::TAU,
            color: color::alpha(color::holo(), 0.22),
            knockout: None,
        },
    );
    // A turn every three seconds.
    let start = (seconds * std::f64::consts::TAU / 3.0).rem_euclid(std::f64::consts::TAU) as f32;
    push(
        ui,
        DrawCommand::Arc {
            center,
            radius: 8.0 * s,
            width: 2.2 * s,
            start,
            sweep: std::f32::consts::FRAC_PI_2 * 1.2,
            color: color::gold_bright(),
            knockout: None,
        },
    );
}

// The areas keep apart: the model and the name on the left, the window and what stands
// under it on the right, each above the next, the bottom row's key under the tip.
const _: () = assert!(MODEL[0] + MODEL[2] < WINDOW[0]);
const _: () = assert!(LEFT + 780.0 < WINDOW[0] && NAME_Y + 104.0 < 1080.0);
const _: () = assert!(WINDOW[1] + WINDOW[3] < LINE_Y && LINE_Y + BAR_HEIGHT < STEP_Y);
const _: () = assert!(STEP_Y + 24.0 < SERVER_Y && SERVER_Y + 42.0 + 2.0 * 26.0 < KYBER[1]);
const _: () = assert!(KYBER[1] + KYBER[3] < TIP[1] && TIP[1] + 2.0 * 27.0 < ROW_Y);
const _: () = assert!(
    KYBER[0] + KYBER[2] + 3.0 * (TILE_WIDTH + TILE_GAP) <= WINDOW[0] + WINDOW[2] + TILE_GAP
);
const _: () = assert!(FAILURE_Y + TITLE_HEIGHT + 2.0 * ADVICE_PITCH + 30.0 < ROW_Y - 10.0);

#[cfg(test)]
impl ClientMenu {
    /// Show the loading screen for the world shots and tests: a join of the
    /// JoF server listed in the browser (its name and players known), at
    /// `stage`, with mp/ffa3 known as the map and the gamestate in when
    /// `map`, its world at `world` once `joined`; `error` fails it. The
    /// levelshot's fade is over.
    pub(crate) fn loading_for_shot(
        &mut self,
        stage: Stage,
        map: bool,
        world: Option<WorldStage>,
        joined: bool,
        error: Option<&str>,
    ) {
        const ADDRESS: &str = "135.125.145.49:29070";
        self.browser.list_for_test(
            vec![ServerEntry::for_test(
                ADDRESS,
                "^4JoF ^7FFA & duels",
                "mp/ffa3",
                18,
                32,
                24,
                0,
                sjk_client::CompatProfile::JaPlus { version: None },
                false,
            )],
            &[],
        );
        self.state_connecting(ADDRESS.to_owned());
        self.begin_join(ADDRESS);
        if map {
            self.loading
                .set_game(&test_game(), false, &std::collections::HashMap::new());
        }
        self.loading.hold_for_test(stage, world, joined);
        if let Some(error) = error {
            self.join_failed(error);
        }
        self.past_loading_fade();
    }

    /// Move the join on show to a server map change whose map is not named
    /// yet, the session in hand, as a server's change of map starts.
    pub(crate) fn map_change_for_shot(&mut self) {
        self.state_loading("next map");
        self.loading
            .hold_for_test(Stage::Loading, Some(WorldStage::Parsing), true);
        self.past_loading_fade();
    }

    /// Put the levelshot's fade behind the screen on show.
    fn past_loading_fade(&mut self) {
        self.sjk_loading
            .advance(self.loading.generation(), Step::Asking);
        self.sjk_loading.shown = self.loading.named_map().to_owned();
        self.sjk_loading.since = Some(-1.0e9);
    }

    /// The loading screen's levelshot is in the levelshot texture (or there is
    /// none, or no map is known).
    pub(crate) fn loading_picture_settled(&self) -> bool {
        let map = self.loading.named_map();
        map.is_empty() || self.create_game.levelshot_preview(map) != Preview::Loading
    }
}

/// A gamestate as the JoF server's might be: JA+ on mp/ffa3, free for all
/// to 30 frags or 20 minutes, with a message of the day.
#[cfg(test)]
fn test_game() -> GameState {
    let mut game = GameState::empty_local(0);
    let mut set = |index: usize, text: &str| {
        game.replace_config_string(index, text.as_bytes().to_vec())
            .expect("a valid config string");
    };
    set(
        0,
        "\\sv_hostname\\^4JoF ^7FFA & duels\\mapname\\mp/ffa3\\g_gametype\\0\\fraglimit\\30\\timelimit\\20\\gamename\\JA+ Mod v2.6\\g_maxForceRank\\7",
    );
    set(1, "\\sv_pure\\1");
    set(CS_MESSAGE, "Tatooine FFA");
    set(
        CS_MOTD,
        "^3Welcome to JoF!^7 Duels on the bridge, be kind, and have fun.",
    );
    game
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::ViewerConsole;

    const VIEWPORTS: [[f32; 2]; 4] = [
        [1_920.0, 1_080.0],
        [3_840.0, 2_160.0],
        [2_560.0, 1_080.0],
        [1_280.0, 1_024.0],
    ];

    fn menu() -> (ClientMenu, ViewerConsole, tempfile::TempDir) {
        let directory = tempfile::tempdir().expect("a profile");
        let console = ViewerConsole::new(directory.path().join("config.cfg")).expect("a console");
        let mut menu = ClientMenu::new(true, String::new());
        menu.menu_style = crate::menu::style::MenuStyle::Sjk;
        (menu, console, directory)
    }

    #[test]
    fn steps_follow_the_join_and_fill_the_line() {
        use Stage::{Challenging, Connected, Connecting, Loading};
        assert_eq!(Step::of(Connecting, None, false), Step::Asking);
        assert_eq!(Step::of(Challenging, None, false), Step::Connecting);
        assert_eq!(Step::of(Connected, None, false), Step::GameState);
        // A preview of the map built before the session counts for nothing.
        assert_eq!(
            Step::of(Loading, Some(WorldStage::Ready), false),
            Step::Joining
        );
        assert_eq!(Step::of(Loading, None, true), Step::Map);
        assert_eq!(
            Step::of(Loading, Some(WorldStage::Building), true),
            Step::Graphics
        );
        assert_eq!(
            Step::of(Loading, Some(WorldStage::Ready), true),
            Step::Entering
        );
        assert!(Step::Asking.fraction() > 0.0);
        assert!(Step::Map.fraction() > Step::Joining.fraction());
        assert_eq!(Step::Entering.fraction(), 1.0);
        let words = |step, download| {
            StepWords {
                step,
                map: "ffa3",
                download,
            }
            .to_string()
        };
        assert_eq!(words(Step::Map, None), "Loading ffa3");
        assert_eq!(
            words(Step::Asking, Some("Downloading jof.pk3: 12 / 900 KiB")),
            "Downloading jof.pk3: 12 / 900 KiB"
        );
    }

    #[test]
    fn the_line_never_runs_back_within_a_join() {
        let mut page = LoadingPage::default();
        assert_eq!(page.advance(1, Step::Graphics), Step::Graphics);
        // The session's own build starts over after a preview.
        assert_eq!(page.advance(1, Step::Map), Step::Graphics);
        assert_eq!(page.advance(1, Step::Entering), Step::Entering);
        // The next join starts from its own first step.
        assert_eq!(page.advance(2, Step::Asking), Step::Asking);
    }

    #[test]
    fn the_levelshot_fades_in_once_it_is_ready() {
        let mut page = LoadingPage::default();
        page.advance(1, Step::Asking);
        assert_eq!(page.fade("mp/ffa3", false, 10.0), 0.0);
        assert_eq!(page.fade("mp/ffa3", true, 10.0), 0.0);
        let half = page.fade("mp/ffa3", true, 10.0 + FADE * 0.5);
        assert!((half - 0.5).abs() < 1e-4);
        assert_eq!(page.fade("mp/ffa3", true, 11.0), 1.0);
        // Another map, or a new join of the same map, fades in again.
        assert_eq!(page.fade("mp/duel6", true, 12.0), 0.0);
    }

    #[test]
    fn facts_read_the_gamestate_in_words() {
        let facts = Facts::from_game(&test_game());
        assert_eq!(facts.hostname, "^4JoF ^7FFA & duels");
        assert_eq!(facts.title, "Tatooine FFA");
        assert_eq!(facts.rules, "Free for all, 30 frags, 20 minutes");
        assert_eq!(
            facts.setup,
            "JA+ Mod v2.6 \u{b7} Force mastery: Jedi Master"
        );
        assert_eq!(
            facts.motd,
            "Welcome to JoF! Duels on the bridge, be kind, and have fun."
        );
        let mut duel = GameState::empty_local(0);
        duel.replace_config_string(
            0,
            b"\\g_gametype\\3\\fraglimit\\1\\duel_fraglimit\\5\\timelimit\\0\\g_duelWeaponDisable\\1\\gamename\\basejka\\g_forcePowerDisable\\1".to_vec(),
        )
        .expect("a valid config string");
        let facts = Facts::from_game(&duel);
        assert_eq!(facts.rules, "Duel, 1 frag, 5 duel wins");
        assert_eq!(facts.setup, "Saber only \u{b7} No Force powers");
        assert!(facts.hostname.is_empty() && facts.motd.is_empty());
        let mut siege = GameState::empty_local(0);
        siege
            .replace_config_string(0, b"\\g_gametype\\7\\timelimit\\30".to_vec())
            .expect("a valid config string");
        assert_eq!(Facts::from_game(&siege).rules, "Siege");
        assert_eq!(Capital("server is full").to_string(), "Server is full");
    }

    #[test]
    fn the_names_come_from_the_gamestate_then_the_list() {
        let (mut menu, _console, _profile) = menu();
        menu.loading_for_shot(Stage::Challenging, false, None, false, None);
        assert!(menu.sjk_screen() && menu.sjk_loading_on_show());
        let facts = Facts::default();
        let entry = menu.browser.entries().first();
        let address = "135.125.145.49:29070";
        assert_eq!(
            server_name(&facts, entry, &menu.recent, address, false),
            "^4JoF ^7FFA & duels"
        );
        assert_eq!(
            server_name(&facts, None, &menu.recent, address, false),
            address
        );
        assert_eq!(
            server_name(&facts, None, &menu.recent, "localhost", true),
            "Your game"
        );
        let game = Facts::from_game(&test_game());
        assert!(matches!(rules(&game, entry), Rules::Game(_)));
        assert!(matches!(
            rules(&facts, entry),
            Rules::Listed {
                mode: "Free for all",
                players: 18,
                capacity: 32
            }
        ));
        assert_eq!(kicker(false, false, &menu.loading, false), "Joining");
        assert_eq!(kicker(true, false, &menu.loading, false), "Could not join");
        assert_eq!(
            kicker(false, true, &menu.loading, false),
            "Starting your game"
        );
    }

    /// A made-up join: its stage, whether the map and gamestate are in, the
    /// session's world, whether the session is in hand and its error.
    type Join = (Stage, bool, Option<WorldStage>, bool, Option<&'static str>);

    #[test]
    fn every_state_fits_the_canvas_with_its_way_out() {
        let states: [Join; 5] = [
            (Stage::Connecting, false, None, false, None),
            (Stage::Loading, true, Some(WorldStage::Building), true, None),
            (Stage::Loading, true, None, false, Some("server is full")),
            (
                Stage::Challenging,
                false,
                None,
                false,
                Some(
                    "timed out waiting for the server to answer the challenge after five tries, which usually means the server is down or a firewall drops the reply",
                ),
            ),
            (Stage::Loading, true, Some(WorldStage::Ready), true, None),
        ];
        for (stage, map, world, joined, error) in states {
            for viewport in VIEWPORTS {
                let (mut menu, _console, _profile) = menu();
                menu.loading_for_shot(stage, map, world, joined, error);
                menu.build_sjk_loading(viewport, 3.0);
                assert!(
                    menu.ui.rect_for(BACK_TOKEN).is_some(),
                    "{stage:?} {viewport:?}"
                );
                assert!(!menu.ui.overflowed(), "{stage:?} {viewport:?}");
            }
        }
    }

    #[test]
    fn only_the_key_cap_leaves() {
        let (mut menu, _console, _profile) = menu();
        menu.loading_for_shot(Stage::Connected, false, None, false, None);
        menu.build_sjk_loading([1920.0, 1080.0], 0.0);
        // The classic screen's whole-screen target is the Esc key cap here,
        // bottom right, so a stray click does not end the join.
        let cap = menu.ui.rect_for(BACK_TOKEN).expect("the way out");
        assert!(cap.width < 300.0 && cap.x > 1400.0 && cap.y > 950.0);
    }

    #[test]
    fn a_change_to_the_next_map_has_no_map_yet() {
        let (mut menu, _console, _profile) = menu();
        menu.loading_for_shot(Stage::Loading, true, None, true, None);
        assert_eq!(menu.loading.named_map(), "mp/ffa3");
        menu.map_change_for_shot();
        // The classic screen keeps the last map; this one waits for the new.
        assert_eq!(menu.loading.map(), "mp/ffa3");
        assert_eq!(menu.loading.named_map(), "");
        assert_eq!(kicker(false, false, &menu.loading, false), "Next map");
        menu.build_sjk_loading([1920.0, 1080.0], 1.0);
        assert!(!menu.ui.overflowed());
        // The gamestate names it.
        menu.loading.set_map("maps/mp/duel6.bsp");
        assert_eq!(menu.loading.named_map(), "mp/duel6");
    }

    #[test]
    fn the_world_is_left_out_and_the_model_asked_for_while_it_loads() {
        let (mut menu, _console, _profile) = menu();
        assert!(menu.sjk_loading_preview().is_none());
        menu.loading_for_shot(Stage::Loading, true, None, false, None);
        // The screen stands on its own ground: no world under it, menu map or not.
        assert!(menu.sjk_loading_hides_world());
        let preview = menu.sjk_loading_preview().expect("the player's model");
        assert!(preview.sabers && !preview.showcase);
        assert_eq!(preview.area, PreviewArea::Sjk(MODEL));
        // The model fades in once the renderer has a frame of it.
        assert_eq!(menu.sjk_loading.model_shown(5.0), 0.0);
        menu.sjk_loading.set_model_ready(true);
        let _ = menu.sjk_loading.model_shown(5.0);
        assert_eq!(menu.sjk_loading.model_shown(5.0 + MODEL_FADE), 1.0);
    }

    #[test]
    fn a_join_picks_its_tiles_and_tip_once() {
        let (mut menu, _console, _profile) = menu();
        menu.loading_for_shot(Stage::Connecting, false, None, false, None);
        menu.build_sjk_loading([1920.0, 1080.0], 1.0);
        let tip = menu.sjk_loading.tip.map(|tip| tip.text);
        let tiles = menu.sjk_loading.tiles.clone();
        assert!(tip.is_some());
        assert!(!tiles.is_empty(), "the free tags and the toys at least");
        menu.build_sjk_loading([1920.0, 1080.0], 4.0);
        assert_eq!(menu.sjk_loading.tip.map(|tip| tip.text), tip);
        assert_eq!(menu.sjk_loading.tiles, tiles);
    }
}
