//! Tactical mode (Sol, 11/11/2026): one switch, `cg_tactical`, that strips SJK's extras
//! for a player who wants to fight, not look. Each level holds the ones below it:
//!
//! - **Minimal** (1): nothing social over the game. Other players' emotes and toys are
//!   not seen nor heard ([`hides_fun`], read where their relayed events are taken), the
//!   notification banners wait until Tactical is off again (`unlock_toast.rs`), and the toys'
//!   own switches, custom status balloon pictures, tags and the playstyle badges over
//!   nameplates go off; the talk balloon returns to the stock game picture. (Holocron banners went off too until 16/11/2026, when the
//!   holocron still waited for the game menu's pop-up; with the pop-up gone, they wait with
//!   the other banners, so a holocron found under Tactical is still told once it is off.)
//! - **Medium** (2): the Vanilla graphics preset (`graphics_quality.rs`), no weather,
//!   clouds, weather sounds or map fog, every blade stock (`cg_stockBlades 2`), no
//!   finishers, Force Speed afterimages, toon shading or feats (their medals and
//!   announcer).
//! - **Max** (3): the world flat (`r_flatWorld`, `flat_world.rs`: each surface in its
//!   texture's average colour under the map's light, only its first stage drawn), no
//!   server remaps (by default, [`REMAPS_CVAR`]), and every other player drawn plain
//!   ([`plain_players`]):
//!   in [`MODEL_CVAR`] (Kyle by default, a team game's red or blue kept), with the
//!   default saber in the default blue, without hat, cape or blade skin, as a muted
//!   player is (`muted_players.rs`), their chat and sounds untouched.
//!
//! **Tactical in duels** ([`DUEL_CVAR`], Sol, 11/11/2026) raises the level while the
//! player duels, and Do not disturb can follow duels too (`chat/quiet.rs`).
//!
//! **Server remaps** (Creo, 10/12/2026: "could tactical mode not show remaps?") go from
//! the level [`REMAPS_CVAR`] names: Max by default, as before, Minimal or Medium by the
//! player's choice, or never ([`hides_remaps`]). They are not a setting put aside: the
//! remap mode reads the flag each frame (`remap_blocked_maps.rs`), so the player's own
//! remap settings stay as they are and the world takes the server's remaps off and back
//! live, under a duel's level too. A map the player set "on" gives way as well.
//!
//! At every level, and with Do not disturb on in a duel, the map edits' seasonal
//! decorations are not drawn ([`hides_decorations`], `map_edits/seasons.rs`).
//!
//! The settings a level changes are put aside first, `cvar=value` pairs in
//! [`RESTORE_CVAR`], and given back when the level drops, as `renderer vanilla` does
//! (`graphics_quality::toggle_vanilla`): Tactical off leaves the player's settings as they
//! were. A setting changed by hand while Tactical holds it goes back when Tactical lets
//! go. EJK mode and `renderer vanilla` hold some of the same settings: `cvar_restore.rs`
//! tells the three of one another, so each record keeps the player's own value and a
//! setting another mode still holds stays on that mode's value. The level is followed each frame ([`crate::GpuState::update_tactical`]), so
//! the console, the Settings row and a config all switch it.

use crate::console::ViewerConsole;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// Archived, default 0: 0 off, 1 minimal, 2 medium, 3 max.
pub(crate) const CVAR: &str = "cg_tactical";
/// Archived, default 0: the level Tactical rises to while the player is in a duel (a
/// private duel, or a Duel or Power Duel server, as `duel_blades::in_duel` says), 0 none;
/// it drops back to [`CVAR`]'s when the duel ends.
pub(crate) const DUEL_CVAR: &str = "cg_tacticalDuel";
/// Archived: the model other players are drawn in at Max, `model` or `model/skin`.
pub(crate) const MODEL_CVAR: &str = "cg_tacticalModel";
/// [`MODEL_CVAR`]'s default: Kyle, the game's own stand-in.
pub(crate) const MODEL_DEFAULT: &str = "kyle";
/// Archived, default 3: the lowest level that hides server remaps ([`hides_remaps`]); 0
/// never.
pub(crate) const REMAPS_CVAR: &str = "cg_tacticalRemaps";
/// [`REMAPS_CVAR`]'s default: Max, the level that hid them before it existed.
pub(crate) const REMAPS_DEFAULT: i64 = 3;
/// Archived: what the current level put aside, `cvar=value` pairs joined by `;`.
pub(crate) const RESTORE_CVAR: &str = "cg_tacticalRestore";
/// Console command that names or sets the level.
pub(crate) const COMMAND: &str = "tactical";
/// Help text for completion and `cmdlist`.
pub(crate) const HELP: &str = "Show or set Tactical mode: off, minimal (no emotes, toys or \
     pop-ups), medium (also lowest graphics, no weather, fog or blade skins) or max (also a \
     flat world, everyone in one model with a blue stock saber); cg_tacticalRemaps names the \
     level server remaps go from";

/// A Tactical level; each holds the ones below it.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Level {
    /// Everything as the player set it (0, the default).
    #[default]
    Off,
    /// No emotes, toys or pop-ups from others (1).
    Minimal,
    /// Also the lowest graphics, no weather or fog, stock blades (2).
    Medium,
    /// Also a flat world and every other player plain (3).
    Max,
}

impl Level {
    /// Every level, lowest first.
    pub(crate) const ALL: [Self; 4] = [Self::Off, Self::Minimal, Self::Medium, Self::Max];

    /// The level `value` of [`CVAR`] names; out of range is held to Off..Max.
    pub(crate) fn of(value: Option<i64>) -> Self {
        match value.unwrap_or(0) {
            ..=0 => Self::Off,
            1 => Self::Minimal,
            2 => Self::Medium,
            _ => Self::Max,
        }
    }

    /// The value [`CVAR`] holds for it.
    pub(crate) fn value(self) -> i64 {
        self as i64
    }

    /// Its name in the console and the Settings row.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Minimal => "minimal",
            Self::Medium => "medium",
            Self::Max => "max",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        if let Ok(value) = name.parse::<i64>() {
            return (0..=3).contains(&value).then(|| Self::of(Some(value)));
        }
        Self::ALL
            .into_iter()
            .find(|level| level.name().eq_ignore_ascii_case(name))
    }

    /// What the level takes away, for the console.
    fn words(self) -> &'static str {
        match self {
            Self::Off => "everything as you set it",
            Self::Minimal => {
                "no emotes, toys, tags, playstyle badges, custom status pictures or reward banners"
            }
            Self::Medium => {
                "minimal, plus Vanilla graphics, no weather or fog, stock blades, no finishers or \
                 feats"
            }
            Self::Max => "medium, plus a flat world, everyone plain with a blue saber",
        }
    }
}

/// The level in force, for code far from the console.
static LEVEL: AtomicU8 = AtomicU8::new(0);
/// Whether the player was in a duel at the last frame, for the console command.
static IN_DUEL: AtomicBool = AtomicBool::new(false);
/// Whether server remaps are hidden ([`hides_remaps`]).
static REMAPS_HIDDEN: AtomicBool = AtomicBool::new(false);
/// Whether seasonal decorations are hidden ([`hides_decorations`]).
static DECORATIONS_HIDDEN: AtomicBool = AtomicBool::new(false);
/// Whether the level was followed once since the client started: a client closed in a
/// duel gives the duel's settings back on its first frame.
static STARTED: AtomicBool = AtomicBool::new(false);

/// The level in force (the last one [`apply`] set).
pub(crate) fn level() -> Level {
    Level::of(Some(i64::from(LEVEL.load(Ordering::Relaxed))))
}

/// Whether other players' emotes, toys and the banners are hidden (Minimal and up).
pub(crate) fn hides_fun() -> bool {
    level() >= Level::Minimal
}

/// Whether the map edits' seasonal decorations are not drawn
/// (`map_edits/seasons.rs`): Tactical at any level (a duel's included), or Do not
/// disturb on while the player duels.
pub(crate) fn hides_decorations() -> bool {
    DECORATIONS_HIDDEN.load(Ordering::Relaxed)
}

/// [`hides_decorations`] from the level in force, Do not disturb and the duel.
fn decorations_hidden(level: Level, do_not_disturb: bool, in_duel: bool) -> bool {
    level >= Level::Minimal || (do_not_disturb && in_duel)
}

/// Whether the server's shader remaps are left out (`remap_blocked_maps.rs`): the level in
/// force (a duel's included) is at or above the one [`REMAPS_CVAR`] names.
pub(crate) fn hides_remaps() -> bool {
    REMAPS_HIDDEN.load(Ordering::Relaxed)
}

/// [`hides_remaps`] from the level in force and [`REMAPS_CVAR`]'s value (0 never).
fn remaps_hidden(level: Level, from: Option<i64>) -> bool {
    let from = from.unwrap_or(REMAPS_DEFAULT);
    from > 0 && level != Level::Off && level >= Level::of(Some(from))
}

/// Whether other players are drawn plain (Max).
pub(crate) fn plain_players() -> bool {
    level() >= Level::Max
}

/// The settings Minimal sets: the toys' and pop-ups' own switches.
const MINIMAL: &[(&str, &str)] = &[
    (crate::toy_sight::ILLUMINATE, "0"),
    (crate::toy_sight::RAGDOLL, "0"),
    (crate::toy_sight::DRONE, "0"),
    (crate::toy_sight::BOOMBOX, "0"),
    (crate::monitor::SHOW_CVAR, "0"),
    (crate::tags::SHOW_CVAR, "0"),
    (crate::tags::GIF_SHOW_CVAR, "0"),
    (crate::status_balloons::CVAR, "0"),
    (crate::playstyle::SHOW_CVAR, "0"),
];

/// The settings Medium adds to the Vanilla preset's.
const MEDIUM: &[(&str, &str)] = &[
    (crate::weather::settings::CVAR, "0"),
    (crate::weather::settings::FOG_CVAR, "0"),
    (crate::weather::settings::CLOUDS_CVAR, "0"),
    (crate::weather::settings::LIGHTNING_CVAR, "0"),
    (crate::weather::sound::CVAR, "0"),
    ("r_drawfog", "0"),
    (crate::stock_blades::CVAR, "2"),
    (crate::finishers::CVAR, "0"),
    (crate::sjk_hilts::SHOW_CVAR, "0"),
    ("cg_speedTrail", "0"),
    (crate::dynamic_lights::TOON_MODELS_CVAR, "0"),
    (crate::hud::feats::CVAR, "0"),
];

/// The settings Max adds. The server remap switches left this list on 10/12/2026
/// ([`hides_remaps`]): a profile saved at Max before then gets the two it put aside back
/// when Tactical drops, as `cvar_restore.rs` gives back a setting its table no longer
/// names.
const MAX: &[(&str, &str)] = &[(crate::flat_world::CVAR, "1")];

/// Every setting `level` holds, and the value it holds it at; a setting two lists name
/// takes the later (the higher level's) value.
pub(crate) fn values(level: Level) -> Vec<(&'static str, &'static str)> {
    let mut values: Vec<(&'static str, &'static str)> = Vec::new();
    let mut add = |list: &[(&'static str, &'static str)]| {
        for &(cvar, value) in list {
            match values
                .iter_mut()
                .find(|(known, _)| known.eq_ignore_ascii_case(cvar))
            {
                Some(entry) => entry.1 = value,
                None => values.push((cvar, value)),
            }
        }
    };
    if level >= Level::Minimal {
        add(MINIMAL);
    }
    if level >= Level::Medium {
        add(&crate::graphics_quality::preset_cvars(
            crate::graphics_quality::Level::Vanilla,
        ));
        add(MEDIUM);
    }
    if level >= Level::Max {
        add(MAX);
    }
    values
}

/// Give back what the last level put aside, put aside what `level` changes and set it;
/// [`level`] says `level` from then on. Settings `level` names that this client does not
/// have (a build without a toy) are skipped.
pub(crate) fn apply(console: &mut ViewerConsole, level: Level) {
    set(console, level);
    LEVEL.store(level as u8, Ordering::Relaxed);
}

/// [`apply`]'s settings, without telling the rest of the client. [`CVAR`] is the player's
/// choice and is left as it is: a duel's level ([`DUEL_CVAR`]) is never saved there.
/// What the last level held goes back first (to another mode that still holds it, else
/// to the player: `cvar_restore.rs`), then `level`'s settings are put aside and set.
fn set(console: &mut ViewerConsole, level: Level) {
    crate::cvar_restore::give_back(console, &MODE);
    crate::cvar_restore::put_aside(console, &MODE, &values(level));
}

/// [`set`], for the tests of the settings put aside (`cvar_restore.rs`).
#[cfg(test)]
pub(crate) fn set_for_test(console: &mut ViewerConsole, level: Level) {
    set(console, level);
}

/// Tactical as the settings put aside know it (`cvar_restore.rs`): going off, it gives
/// every setting back, one changed by hand too.
pub(crate) const MODE: crate::cvar_restore::Mode = crate::cvar_restore::Mode {
    name: "Tactical",
    record: RESTORE_CVAR,
    values: held,
    keeps_hand_changes: false,
};

/// The settings Tactical holds now: those of the highest level whose every setting is
/// put aside (none while it is off).
fn held(console: &ViewerConsole) -> Vec<(&'static str, &'static str)> {
    let kept = console
        .cvar(RESTORE_CVAR)
        .map(sjk_shell::CvarValue::as_text)
        .unwrap_or_default();
    if kept.is_empty() {
        return Vec::new();
    }
    let named = |cvar: &str| crate::cvar_restore::pairs(&kept).any(|(name, _)| name == cvar);
    [Level::Max, Level::Medium, Level::Minimal]
        .into_iter()
        .map(values)
        .find(|values| {
            values
                .iter()
                .filter(|(cvar, _)| console.cvar(cvar).is_some())
                .all(|(cvar, _)| named(cvar))
        })
        .unwrap_or_default()
}

/// Take up `level` without touching a setting when the profile already holds it: every
/// value it sets in place and the originals put aside for each (a restart at a level).
/// Returns whether it did; else [`apply`] must, as giving back and setting again would
/// flip each setting twice for nothing.
fn adopt(console: &ViewerConsole, level: Level) -> bool {
    if level == Level::Off || self::level() != Level::Off || !holds(console, level) {
        return false;
    }
    LEVEL.store(level as u8, Ordering::Relaxed);
    true
}

/// Whether the profile holds `level`: each value it sets in place, each original put aside.
fn holds(console: &ViewerConsole, level: Level) -> bool {
    let kept = console
        .cvar(RESTORE_CVAR)
        .map(sjk_shell::CvarValue::as_text)
        .unwrap_or_default();
    values(level)
        .into_iter()
        .filter(|(cvar, _)| console.cvar(cvar).is_some())
        .all(|(cvar, value)| {
            crate::graphics_quality::holds(console, cvar, value)
                && crate::cvar_restore::pairs(&kept).any(|(name, _)| name == cvar)
        })
}

/// The level [`CVAR`] asks for.
pub(crate) fn asked(console: &ViewerConsole) -> Level {
    Level::of(console.integer_cvar(CVAR))
}

/// The level in force: [`CVAR`]'s, or [`DUEL_CVAR`]'s while the player is `in_duel` when
/// that one is higher.
pub(crate) fn wanted(console: &ViewerConsole, in_duel: bool) -> Level {
    let duel = if in_duel {
        Level::of(console.integer_cvar(DUEL_CVAR))
    } else {
        Level::Off
    };
    asked(console).max(duel)
}

/// The model other players are drawn in at Max, as `model/skin` (`default` when the
/// cvar names no skin; Kyle when it is empty).
pub(crate) fn model(console: Option<&ViewerConsole>) -> String {
    let value = console
        .and_then(|console| console.text_cvar(MODEL_CVAR).ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.contains(['\\', '"', ';']))
        .unwrap_or(MODEL_DEFAULT);
    if value.contains('/') {
        value.to_owned()
    } else {
        format!("{value}/default")
    }
}

/// `tactical [off|minimal|medium|max|0-3]`: name the level, or set it.
pub(crate) fn command(console: &mut ViewerConsole, args: &[String]) -> Result<Vec<String>, String> {
    let names = || Level::ALL.map(Level::name).join(", ");
    let shown = |level: Level| format!("Tactical: {} ({})", level.name(), level.words());
    match args {
        [] => Ok(vec![
            shown(asked(console)),
            format!("usage: {COMMAND} [{}]", names()),
        ]),
        [name] => {
            let level =
                Level::parse(name).ok_or_else(|| format!("usage: {COMMAND} [{}]", names()))?;
            console.set_cvar(CVAR, &level.value().to_string());
            let in_force = wanted(console, IN_DUEL.load(Ordering::Relaxed));
            let graphics = (in_force >= Level::Medium) != (self::level() >= Level::Medium);
            apply(console, in_force);
            let mut lines = vec![shown(level)];
            if in_force != level {
                lines.push(format!("In this duel: {} ({DUEL_CVAR})", in_force.name()));
            }
            if graphics {
                lines.push(
                    "Some graphics settings apply after a graphics reload (vid_restart), the \
                     flat world on the next map"
                        .to_owned(),
                );
            }
            Ok(lines)
        }
        _ => Err(format!("usage: {COMMAND} [{}]", names())),
    }
}

impl crate::GpuState {
    /// Follow [`CVAR`], and [`DUEL_CVAR`] while the player is in a duel: when they ask
    /// for another level than the one in force, apply it. A profile saved at a level
    /// comes back at it, its settings already set and the originals still put aside:
    /// then the level is only taken up ([`adopt`]). Do not disturb follows the duel too
    /// (`chat/quiet.rs`).
    pub(crate) fn update_tactical(&mut self) {
        let in_duel = self.live_session.as_ref().is_some_and(|session| {
            crate::duel_blades::in_duel(
                Some(session.game_state()),
                Some(&session.latest_snapshot().player),
            )
        });
        IN_DUEL.store(in_duel, Ordering::Relaxed);
        let Some(console) = self.console.as_mut() else {
            return;
        };
        crate::chat::quiet::follow_duel(console, in_duel);
        let wanted = wanted(console, in_duel);
        let started = STARTED.swap(true, Ordering::Relaxed);
        if (wanted != level() || !started) && !adopt(console, wanted) {
            apply(console, wanted);
        }
        REMAPS_HIDDEN.store(
            remaps_hidden(level(), console.integer_cvar(REMAPS_CVAR)),
            Ordering::Relaxed,
        );
        let do_not_disturb = console.bool_cvar(crate::chat::quiet::CVAR).unwrap_or(false);
        DECORATIONS_HIDDEN.store(
            decorations_hidden(level(), do_not_disturb, in_duel),
            Ordering::Relaxed,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn console() -> (tempfile::TempDir, ViewerConsole) {
        let directory = tempfile::tempdir().unwrap();
        let console = ViewerConsole::new(directory.path().join("config.cfg")).unwrap();
        (directory, console)
    }

    fn text(console: &ViewerConsole, cvar: &str) -> String {
        console
            .cvar(cvar)
            .map(sjk_shell::CvarValue::as_text)
            .unwrap_or_default()
    }

    #[test]
    fn decorations_hide_under_tactical_or_do_not_disturb_in_a_duel() {
        assert!(!decorations_hidden(Level::Off, false, false));
        assert!(!decorations_hidden(Level::Off, false, true));
        assert!(!decorations_hidden(Level::Off, true, false));
        assert!(decorations_hidden(Level::Off, true, true));
        for level in [Level::Minimal, Level::Medium, Level::Max] {
            assert!(decorations_hidden(level, false, false));
        }
    }

    #[test]
    fn remaps_go_from_the_chosen_level() {
        // The default: Max only, as before the choice existed.
        assert!(!remaps_hidden(Level::Medium, None));
        assert!(remaps_hidden(Level::Max, None));
        assert!(!remaps_hidden(Level::Off, Some(1)));
        assert!(remaps_hidden(Level::Minimal, Some(1)));
        assert!(!remaps_hidden(Level::Minimal, Some(2)));
        assert!(remaps_hidden(Level::Medium, Some(2)));
        for level in Level::ALL {
            assert!(!remaps_hidden(level, Some(0)), "0: never");
        }
        // No remap switch is put aside: the player's own stay as they are.
        assert!(values(Level::Max).iter().all(|(cvar, _)| {
            *cvar != crate::remap_blocked_maps::SERVER_CVAR
                && *cvar != crate::remap_blocked_maps::SHARED_CVAR
        }));
    }

    #[test]
    fn each_level_holds_the_ones_below_it() {
        let minimal = values(Level::Minimal);
        let medium = values(Level::Medium);
        let max = values(Level::Max);
        assert!(values(Level::Off).is_empty());
        assert!(
            minimal
                .iter()
                .all(|entry| medium.iter().any(|(cvar, _)| *cvar == entry.0))
        );
        assert!(
            medium
                .iter()
                .all(|entry| max.iter().any(|(cvar, _)| *cvar == entry.0))
        );
        assert!(max.contains(&(crate::flat_world::CVAR, "1")));
        assert!(medium.contains(&(crate::stock_blades::CVAR, "2")));
        assert!(
            !minimal
                .iter()
                .any(|(cvar, _)| *cvar == crate::stock_blades::CVAR)
        );
    }

    #[test]
    fn every_setting_a_level_names_exists_and_takes_its_value() {
        let (_directory, mut console) = console();
        for (cvar, value) in values(Level::Max) {
            assert!(console.cvar(cvar).is_some(), "{cvar} is registered");
            assert!(
                console.try_set_cvar(cvar, value).is_ok(),
                "{cvar} takes {value}"
            );
        }
    }

    #[test]
    fn off_gives_back_the_players_own_settings() {
        let (_directory, mut console) = console();
        console.set_cvar(crate::stock_blades::CVAR, "1");
        console.set_cvar(crate::weather::settings::FOG_CVAR, "2");
        let before: Vec<(&str, String)> = values(Level::Max)
            .into_iter()
            .map(|(cvar, _)| (cvar, text(&console, cvar)))
            .collect();
        set(&mut console, Level::Max);
        assert_eq!(text(&console, crate::stock_blades::CVAR), "2");
        assert_eq!(text(&console, crate::flat_world::CVAR), "1");
        // Down a level: Max's own settings come back, Medium's stay held.
        set(&mut console, Level::Medium);
        assert_eq!(text(&console, crate::flat_world::CVAR), "0");
        assert_eq!(text(&console, crate::stock_blades::CVAR), "2");
        set(&mut console, Level::Off);
        for (cvar, value) in before {
            assert_eq!(text(&console, cvar), value, "{cvar} is given back");
        }
        assert_eq!(text(&console, RESTORE_CVAR), "");
    }

    #[test]
    fn a_saved_level_comes_back_without_losing_the_originals() {
        let (_directory, mut console) = console();
        console.set_cvar(crate::stock_blades::CVAR, "1");
        console.set_cvar(CVAR, "2");
        set(&mut console, Level::Medium);
        // A restart: the profile holds Medium's values and the originals, and
        // following the cvar applies Medium again.
        let asked = asked(&console);
        set(&mut console, asked);
        assert_eq!(text(&console, crate::stock_blades::CVAR), "2");
        set(&mut console, Level::Off);
        assert_eq!(text(&console, crate::stock_blades::CVAR), "1");
    }

    #[test]
    fn a_restart_at_a_level_takes_it_up_without_setting_anything() {
        let (_directory, mut console) = console();
        assert!(!holds(&console, Level::Medium));
        set(&mut console, Level::Medium);
        assert!(holds(&console, Level::Medium));
        assert!(!holds(&console, Level::Max));
        // A setting changed while the game was closed: set the level again.
        console.set_cvar(crate::stock_blades::CVAR, "0");
        assert!(!holds(&console, Level::Medium));
    }

    #[test]
    fn a_duel_raises_the_level_and_never_lowers_it() {
        let (_directory, mut console) = console();
        assert_eq!(wanted(&console, true), Level::Off);
        console.set_cvar(DUEL_CVAR, "2");
        assert_eq!(wanted(&console, false), Level::Off);
        assert_eq!(wanted(&console, true), Level::Medium);
        console.set_cvar(CVAR, "3");
        assert_eq!(wanted(&console, true), Level::Max);
        // The duel's level is not the player's choice: it is never written to the cvar.
        console.set_cvar(CVAR, "0");
        let level = wanted(&console, true);
        set(&mut console, level);
        assert_eq!(console.integer_cvar(CVAR), Some(0));
        assert_eq!(text(&console, crate::stock_blades::CVAR), "2");
        let level = wanted(&console, false);
        set(&mut console, level);
        assert_eq!(text(&console, crate::stock_blades::CVAR), "0");
    }

    #[test]
    fn levels_parse_by_name_and_number() {
        assert_eq!(Level::parse("MAX"), Some(Level::Max));
        assert_eq!(Level::parse("1"), Some(Level::Minimal));
        assert_eq!(Level::parse("4"), None);
        assert_eq!(Level::parse("loud"), None);
        assert_eq!(Level::of(Some(9)), Level::Max);
        assert_eq!(Level::of(Some(-1)), Level::Off);
    }

    #[test]
    fn the_model_names_a_skin() {
        let (_directory, mut console) = console();
        assert_eq!(model(Some(&console)), "kyle/default");
        console.set_cvar(MODEL_CVAR, "jedi_hm/blue");
        assert_eq!(model(Some(&console)), "jedi_hm/blue");
        console.set_cvar(MODEL_CVAR, "reborn");
        assert_eq!(model(Some(&console)), "reborn/default");
        console.set_cvar(MODEL_CVAR, " ");
        assert_eq!(model(Some(&console)), "kyle/default");
    }
}
