//! Functional menu options, not legacy .menu widget mirrors.
use super::*;

/// Register settings consumed by browser filtering or the Force allocation editor.
pub(super) fn register(cvars: &mut CvarRegistry) -> Result<(), sjk_shell::CvarError> {
    for (name, value, help) in [
        (
            "ui_freeSaber",
            0_i64,
            "Free first saber offense/defense levels in the Force menu",
        ),
        (
            "ui_browserShowEmpty",
            1_i64,
            "Show servers with no human players",
        ),
        ("ui_browserShowFull", 1, "Show full servers"),
        (
            "ui_shaderList",
            0,
            "Collection, Kybers and the Forge: 0 shows the kybers as tiles, 1 as a list",
        ),
        (
            crate::console::collection_panel::hall::CVAR,
            1,
            "Collection: 1 opens it on its hall, a tile to each kind; 0 on the kind used last (Kybers at first)",
        ),
        (
            "ui_browserShowPasswordProtected",
            1,
            "Show password-protected servers",
        ),
        (
            "ui_browserFilterInvalidInfo",
            1,
            "Hide invalid server information",
        ),
        (
            "ui_browserMod",
            0,
            "Server browser mod filter: 0 all, 1 base, 2 JA+, 3 JAPRO, 4 other mods",
        ),
        (
            "ui_browserMaxPing",
            0,
            "Server browser: hide servers whose ping is above this (ms), 0 shows every ping",
        ),
        (
            "ui_browserSort",
            3,
            "Server browser sort: 0 name, 1 map, 2 players, 3 ping, 4 game type",
        ),
        (
            "ui_browserSortDescending",
            0,
            "Server browser: 1 sorts its column from the highest down",
        ),
        (
            "ui_gametype",
            -1,
            "Browser mode: -1 all, otherwise protocol gametype",
        ),
        (
            "ui_actualNetGametype",
            -1,
            "Browser network mode, synchronized with ui_gametype",
        ),
    ] {
        cvars.register(CvarDefinition::new(name, value, CvarFlags::ARCHIVE, help))?;
    }
    crate::rarity_fx::register(cvars)?;
    crate::menu::sjk::effects::register(cvars)?;
    crate::menu::sjk::effects::snow::register(cvars)?;
    crate::menu_pictures::register(cvars)?;
    // Create game's last choices.
    for (name, value, help) in crate::menu::create_game::INTEGER_CVARS {
        cvars.register(CvarDefinition::new(name, value, CvarFlags::ARCHIVE, help))?;
    }
    for (name, value, help) in crate::menu::create_game::TEXT_CVARS {
        cvars.register(CvarDefinition::new(name, value, CvarFlags::ARCHIVE, help))?;
    }
    Ok(())
}
