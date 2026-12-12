//! The SJK UI's loading screen as a player sees it (`docs/sjk-ui.md`, Loading): their
//! model on its stage, the map's window, the kyber, the collection's tiles and the tip,
//! over duel6 as the menu's map, joining the JoF server of the made-up profile
//! (`super::tests::profile_preview`, with a few more things held). Off-screen, ignored
//! like the other world shots: it needs a GPU adapter and the installed game data named
//! by `JKA_GAME_DATA`.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test -p sjk-viewer duel6_sjk_loading_stage --
//! --ignored --test-threads=1 --nocapture`.

use super::*;
use menu::classic::loading::{Stage, WorldStage};

/// The made-up profile's holdings, with a tag, the finisher and a card besides its
/// medals and the Sun blade it wears.
fn held() -> crate::menu::sjk::loading_showcase::Held {
    let mut preview = super::tests::profile_preview();
    if let Some(me) = preview.snapshot.me.as_mut() {
        for id in ["tag_kyber", "finisher_disintegrate"] {
            me.unlocks.push(sjk_identity::Unlock {
                holo: 0,
                solar: 0,
                id: id.to_owned(),
                granted: 1_791_336_225,
                note: String::new(),
                count: 1,
                medal: None,
                card: None,
            });
        }
    }
    crate::menu::sjk::loading_showcase::gather(
        true,
        Some(&preview.snapshot),
        "saber_sun",
        "tag_kyber",
        "blue",
    )
}

/// The loading screen's states at 1920x1080, and loading at two other window shapes.
#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn duel6_sjk_loading_stage() {
    on_big_stack(|| {
        *crate::menu::sjk::loading_showcase::PRETEND
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(held());
        type State = (
            &'static str,
            Stage,
            bool,
            Option<WorldStage>,
            bool,
            Option<&'static str>,
        );
        let states: [State; 3] = [
            (
                "duel6-loading-stage-joining",
                Stage::Challenging,
                false,
                None,
                false,
                None,
            ),
            (
                "duel6-loading-stage-map",
                Stage::Loading,
                true,
                Some(WorldStage::Building),
                true,
                None,
            ),
            (
                "duel6-loading-stage-failed",
                Stage::Loading,
                true,
                None,
                false,
                Some("connection rejected: Server is full."),
            ),
        ];
        for (size, suffix) in [
            ([1920, 1080], ""),
            ([2560, 1080], "-wide"),
            ([1280, 1024], "-square"),
        ] {
            let cvars = [
                ("ui_menuStyle", "sjk"),
                (crate::settings::quick::HIDE_CVAR, "1"),
                (crate::unlockables::SABER_SKIN_CVAR, "saber_sun"),
                ("name", "^1Sol^7Vulpes"),
                ("model", "kyle/default"),
            ];
            let menu = menu::ClientMenu::new(true, String::new());
            let Some((mut gpu, _profile)) = open("maps/mp/duel6.bsp", size, Some(menu), &cvars)
            else {
                return;
            };
            gpu.looks.shot_owns_unlocks = true;
            let _ = frame(&mut gpu, 10);
            for (name, stage, map, world, joined, error) in states {
                if !suffix.is_empty() && !name.ends_with("-map") {
                    continue;
                }
                if let Some(menu) = gpu.client_menu.as_mut() {
                    menu.loading_for_shot(stage, map, world, joined, error);
                }
                // The levelshot decodes on its worker; the model loads.
                for _ in 0..240 {
                    let _ = frame(&mut gpu, 1);
                    if gpu
                        .client_menu
                        .as_ref()
                        .is_some_and(menu::ClientMenu::loading_picture_settled)
                    {
                        break;
                    }
                }
                // Past the entrances: the name resolved, the tiles risen, the tip in.
                let path = shoot(&mut gpu, 150, &format!("{name}{suffix}"));
                println!("{}", path.display());
            }
            // The first moments of a join: the name resolving, the tiles rising.
            if suffix.is_empty() {
                if let Some(menu) = gpu.client_menu.as_mut() {
                    menu.loading_for_shot(Stage::Connecting, false, None, false, None);
                }
                let path = shoot(&mut gpu, 22, "duel6-loading-stage-entrance");
                println!("{}", path.display());
            }
        }
        *crate::menu::sjk::loading_showcase::PRETEND
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    });
}
