//! The picture each Settings sub-heading wears.
//!
//! Every heading of the SJK UI's Settings (a category's sections, First setup's and
//! Simple's groups, a search's groups) has a settings icon
//! ([`crate::settings_icons`]) drawn before its name, so a long category reads as a
//! list of pictured sections and the eye finds "Nameplates" or "Sabers" without
//! reading every heading. One entry per heading; a test checks that no heading a
//! category shows is missing here.

/// Each heading (any case) and its icon's name. Since 03/12/2026 a heading shares
/// another's picture only where it is the same thing in other words (Layout and HUD,
/// Chat box and Chat, SJK and SJK online).
const ICONS: &[(&str, &str)] = &[
    // Display.
    ("Screen", "video"),
    ("Frame rate", "frame_rate"),
    ("View", "view"),
    // Graphics.
    ("Quality", "quality"),
    ("Preset", "preset"),
    ("Image", "image"),
    ("Textures", "textures"),
    ("Effects", "effects"),
    ("Materials", "materials"),
    ("Solar Renderer lighting", "sunlight"),
    ("Light shafts", "light_shafts"),
    ("Time of day", "time"),
    ("Shadows", "shadows"),
    ("Weather", "weather"),
    ("Rain looks", "rain_looks"),
    ("Low FPS Night", "low_fps_night"),
    // Sound.
    ("Volume", "sound"),
    ("Game sounds", "game_sounds"),
    ("3D sound", "headphones"),
    ("Emotes", "emotes"),
    ("Toys", "toys"),
    ("Notifications", "notifications"),
    ("Chat sounds", "chat_sounds"),
    // Gameplay.
    ("Players and models", "players"),
    ("Sabers", "gameplay"),
    ("Force", "force_powers"),
    ("Duels", "duels"),
    ("Maps and remaps", "maps"),
    ("Camera", "camera"),
    ("Prediction", "prediction"),
    ("Away", "away"),
    // Interface.
    ("Menus", "interface"),
    ("Theme", "theme"),
    ("Console", "console"),
    // HUD.
    ("Layout", "hud"),
    ("HUD", "hud"),
    ("Crosshair", "crosshair"),
    ("Names and cards", "cards"),
    ("Nameplates", "nameplates"),
    ("Playstyle", "playstyle"),
    ("Readouts", "readouts"),
    ("Match", "match"),
    ("Movement", "movement"),
    ("Status bar", "status_bar"),
    ("Scoreboard", "scoreboard"),
    ("Over the game", "over_game"),
    // Chat.
    ("Chat box", "text"),
    ("Chat", "text"),
    ("Chat look", "chat_look"),
    ("Chat tabs", "chat_tabs"),
    ("Do not disturb", "dnd"),
    ("Private duels", "duel_lines"),
    ("SJK chat", "sjk_chat"),
    ("Translation", "translation"),
    ("Privacy and blocks", "privacy"),
    // Mods.
    ("Packs", "packs"),
    ("Server mods", "server_mods"),
    ("JA+ plugin options", "plugin_options"),
    ("jaPRO plugin options", "plugin_options"),
    ("JoF content", "jof"),
    ("Sith cloud", "sith_cloud"),
    ("Map tools", "map_tools"),
    ("Experimental", "experimental"),
    // Network.
    ("SJK online", "online"),
    ("SJK", "online"),
    ("Connection", "network"),
    // First setup.
    ("From another client", "import"),
    ("Look", "theme"),
    ("Camera and aim", "camera_aim"),
    ("Force shells", "force_shells"),
    // A search's groups, where the category's own picture does not answer.
    (super::search::BEST, "best_match"),
    (super::sections::MORE, "more"),
    ("Display", "video"),
    ("Graphics", "graphics"),
    ("Sound", "sound"),
    ("Controls", "mouse_joystick"),
    ("Gameplay", "gameplay"),
    ("Interface", "interface"),
    ("Quick wheel", crate::quick_wheel::catalog::WHEEL_ICON),
    ("Mods", "options"),
    ("Network", "network"),
    ("First setup", "first_setup"),
    ("Graphics: image", "image"),
    ("Graphics: lighting", "lighting"),
    ("Graphics: shadows", "shadows"),
    ("Graphics: weather", "weather"),
    ("Graphics: low FPS night", "low_fps_night"),
];

/// The icon of the sub-heading `heading` (any case).
pub(super) fn of(heading: &str) -> Option<&'static str> {
    ICONS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(heading))
        .map(|(_, icon)| *icon)
}

#[cfg(test)]
mod tests {
    use super::super::{Group, Line};
    use super::*;

    #[test]
    fn every_icon_named_exists() {
        for (heading, icon) in ICONS {
            assert!(
                crate::settings_icons::picture(icon).is_some(),
                "{heading}: no icon {icon}"
            );
        }
    }

    /// Every heading a category of the SJK UI's Settings shows, and every group a
    /// search lists results under.
    #[test]
    fn every_heading_shown_has_its_picture() {
        let groups = Group::sjk_only().chain([Group::Quick]);
        for group in groups {
            for line in group.lines() {
                if let Line::Heading(heading) = line {
                    assert!(of(heading).is_some(), "{group:?}: {heading} has no picture");
                }
            }
        }
        for query in ["a", "e", "hud", "chat", "sound", "o"] {
            for line in super::super::search::lines(query) {
                if let Line::Heading(heading) = line {
                    assert!(of(heading).is_some(), "search: {heading} has no picture");
                }
            }
        }
    }
}
