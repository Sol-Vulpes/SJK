//! The tips the SJK UI's loading screen shows, one a join (`docs/sjk-ui.md`, Loading):
//! short and true, each about something SJK has, with the page of the wiki that says so.
//! A new tip is a new entry of [`TIPS`]; the screen picks one at random for each join
//! ([`pick`]) and nothing else reads them.

/// One tip: what the player reads, and the wiki page (and heading) it rests on, so a
/// change there can find the tip that has to follow.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tip {
    pub(crate) text: &'static str,
    /// Where the wiki says so: `docs/<page>.md`, its heading (read by the tests only).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) source: &'static str,
}

const fn tip(text: &'static str, source: &'static str) -> Tip {
    Tip { text, source }
}

/// Every tip, in no order. Kept to two lines of the screen ([`MAX_CHARS`]).
pub(crate) const TIPS: [Tip; 34] = [
    tip(
        "Hold the quick wheel's key, flick the mouse towards a choice and let go to run it: \
         Force powers, toys and weather.",
        "client.md, Quick wheels",
    ),
    tip(
        "Middle mouse pings a spot for the SJK players on your server: a gold ring they see \
         through walls for 7 seconds.",
        "client.md, World pings",
    ),
    tip(
        "Holocrons drop about every 30 minutes of play on a server, up to 8 a day. The day \
         starts again at 9:00, Paris time.",
        "holocrons.md, the Holocrons page",
    ),
    tip(
        "Every achievement brings one dormant kyber. Attune it in the Collection and it \
         always gives a kyber.",
        "holocrons.md, Dormant kybers",
    ),
    tip(
        "Want to fight, not look? tactical minimal, medium or max strips SJK's extras \
         over the match.",
        "client.md, Tactical mode",
    ),
    tip(
        "r_showBrushes 1 shows a map's invisible clips and triggers the way Radiant does.",
        "client.md, Invisible brushes",
    ),
    tip(
        "Turn on Feats in Settings > HUD for multi-kill and spree medals with an announcer.",
        "client.md, Feats",
    ),
    tip(
        "Say how you like to play (duels, FFA, goofing, teaching) in Settings: SJK players \
         see it over your nameplate.",
        "client.md, Playstyle badges",
    ),
    tip(
        "dnd turns on Do not disturb: public and team chat stay hidden until the map \
         changes; whispers still come.",
        "client.md, Joining and changing maps (Do not disturb)",
    ),
    tip(
        "With the chat field open, click a foreign chat line to translate it. Nothing is \
         translated on its own.",
        "client.md, Chat translation",
    ),
    tip(
        "Whispers to another SJK player go end-to-end encrypted through the SJK hub, marked \
         ENCRYPTED.",
        "client.md, Encrypted whispers",
    ),
    tip(
        "F8 (while it has no binding) opens Camera control, to frame screenshots and \
         recordings.",
        "client.md, Camera control",
    ),
    tip(
        "toy_illuminate floats a holocron by your shoulder, its warm light showing the way \
         in dark maps.",
        "client.md, Illuminate",
    ),
    tip(
        "toy_ragdoll makes you go limp and fall where physics takes you. Once more to get \
         up.",
        "client.md, Ragdoll",
    ),
    tip(
        "freecam flies the Drone: a little seeker the other SJK players see, your name \
         over it.",
        "client.md, Drone",
    ),
    tip(
        "toy_tag sticks your tag on the wall you look at, for every SJK player on the map. \
         SJK, GG and Fox are free.",
        "client.md, Tag",
    ),
    tip(
        "The Forge in the Collection trades kyber shards and credits: four offers a day, and \
         crafts of kybers you lack.",
        "cards.md, The Forge",
    ),
    tip(
        "A full server? Keep trying joins it again every 8 seconds until there is room.",
        "sjk-ui.md, Loading",
    ),
    tip(
        "First setup can import your settings from JA+, OpenJK, EternalJK or TaystJK.",
        "client.md, Importing from another client",
    ),
    tip(
        "strafehelper draws guides for strafe-jumping, as JAPRO clients do.",
        "client.md, Strafe helper",
    ),
    tip(
        "/peek <name> follows a player from behind for a few seconds; /peek off stops.",
        "client.md, Timed player peek",
    ),
    tip(
        "Low frame rate on a heavy map? Vanilla graphics turn SJK's real-time lighting off \
         as a whole.",
        "client.md, Low FPS help",
    ),
    tip(
        "Vote with F1 and F2 while a vote's card is up.",
        "client.md, Vote panel",
    ),
    tip(
        "Every hat and cape is free to wear: pick yours on the player screen.",
        "client.md, Hats and capes",
    ),
    tip(
        "Sound sonar (Settings > Sound) draws arcs round the crosshair towards the sounds \
         you hear.",
        "client.md, Sound sonar",
    ),
    tip(
        "Settings > HUD > Local time puts your PC's clock on the HUD.",
        "client.md, Local time clock",
    ),
    tip(
        "Prefer the original menus? Settings > Menu style switches to the classic layout.",
        "client.md, Menu style",
    ),
    tip(
        "Menu effects too busy? Settings > Interface > Menus turns them off.",
        "sjk-ui.md, Effects",
    ),
    tip(
        "Found a bug? Report it from the in-game menu's row of icons: it reaches the SJK \
         team with the map and server.",
        "sjk-ui.md, Report a bug and its dialogs",
    ),
    tip(
        "The kill feed at the top right can move: drag it in the HUD editor (hud_edit).",
        "client.md, Kill feed",
    ),
    tip(
        "Settings > Chat > Save game chat logs keeps your matches' chat on disk.",
        "client.md, Chat logs",
    ),
    tip(
        "In team games blades take the team's red or blue (Team saber colours), whatever \
         colour you chose.",
        "client.md, Team saber colours",
    ),
    tip(
        "Gameplay FPS keeps movement as at 125, 142, 250 or 333 FPS, whatever frame rate \
         you draw at.",
        "client.md, Gameplay FPS",
    ),
    tip(
        "Your kybers, tags, medals and cards are all on the Collection, with how to get the \
         ones you lack.",
        "sjk-ui.md, Collection",
    ),
];

/// The longest a tip may be, in characters: two lines of the screen.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const MAX_CHARS: usize = 2 * LINE_CHARS;
/// Characters a line of the tip holds.
pub(crate) const LINE_CHARS: usize = 84;

/// The tip for `seed` (a join's own number).
pub(crate) fn pick(seed: u64) -> &'static Tip {
    &TIPS[(mix(seed) % TIPS.len() as u64) as usize]
}

/// `seed` scattered, so joins one after another land far apart in a table.
pub(crate) fn mix(seed: u64) -> u64 {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tip_fits_two_lines_and_names_its_page() {
        for tip in &TIPS {
            assert!(tip.text.chars().count() <= MAX_CHARS, "{}", tip.text);
            assert!(
                super::super::wrap(tip.text, LINE_CHARS).count() <= 2,
                "{}",
                tip.text
            );
            let page = tip.source.split(',').next().unwrap_or("");
            assert!(page.ends_with(".md"), "{}", tip.source);
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/");
            assert!(
                std::path::Path::new(path).join(page).exists(),
                "{}",
                tip.source
            );
        }
    }

    #[test]
    fn joins_in_a_row_see_different_tips() {
        let seen: std::collections::HashSet<_> = (0..12).map(|seed| pick(seed).text).collect();
        assert!(seen.len() >= 8, "{}", seen.len());
    }
}
