//! World shots of the medals' shine ([`sjk_ui::PictureShine`], `medals/rank.rs`): the
//! painted pictures shining against the same pictures plain (the effects held still).
//! Off-screen renders (no game window), ignored like the other world shots: they need a
//! GPU adapter and the installed game data named by `JKA_GAME_DATA`.
//!
//! - `duel6_medal_shine_popup`: the new medal pop-up over the main page on the live
//!   duel6, each medal at moments of its ceremony (turning in, its back, landing, the
//!   band of light, standing still, a glint, leaving), shining (`medal-shine-popup-*`)
//!   and plain (`medal-plain-popup-*`); a rank V and a rank III medal, and the classic+
//!   look.
//! - `duel6_medal_shine_honors`: the Collection's medals page, the medal up close
//!   shining as time passes, and plain.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test -p sjk-viewer medal_shine -- --ignored
//! --test-threads=1 --nocapture`.

use super::*;
use crate::medals::Medal;

/// Open the main page on duel6 with the menus in `style`, the medals' pictures loaded.
fn main_page(style: &str) -> Option<GpuState> {
    let menu = menu::ClientMenu::new(true, String::new());
    let cvars = [
        ("ui_menuStyle", style),
        (crate::settings::quick::HIDE_CVAR, "1"),
        // Never the machine's own Discord.
        (crate::discord_presence::CVAR, "0"),
    ];
    let (mut gpu, _profile) = open("maps/mp/duel6.bsp", [1920, 1080], Some(menu), &cvars)?;
    let _ = frame(&mut gpu, 10);
    crate::medals::art::request();
    for _ in 0..240 {
        let _ = frame(&mut gpu, 1);
        if crate::medals::art::decoded().is_some() {
            break;
        }
    }
    Some(gpu)
}

/// One award of `medal` at `rank`, as the hub sends it.
fn award(medal: Medal, rank: u8) -> Vec<crate::medals::Award> {
    crate::medals::awards(&[sjk_identity::Medal {
        id: medal.id().to_owned(),
        count: 1,
        awarded: 1_791_336_225,
        note: "Thanks for all the testing nights.".to_owned(),
        rank,
    }])
}

/// The pop-up with `medal` at `rank`, `at` seconds in (and `leaving`), shot shining
/// then plain as `medal-shine-popup-<name>` and `medal-plain-popup-<name>`.
fn both(
    gpu: &mut GpuState,
    medal: Medal,
    rank: u8,
    at: f32,
    leaving: Option<f32>,
    name: &str,
) -> Vec<image::RgbaImage> {
    let mut pictures = Vec::new();
    for (still, look) in [(false, "shine"), (true, "plain")] {
        crate::menu::sjk::effects::hold_still(still);
        gpu.medal_popup = crate::medal_popup::MedalPopup::preview(award(medal, rank), at, leaving);
        let path = shoot(gpu, 6, &format!("medal-{look}-popup-{name}"));
        println!("{}", path.display());
        pictures.push(image::open(&path).expect("the shot").to_rgba8());
    }
    crate::menu::sjk::effects::hold_still(false);
    pictures
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn duel6_medal_shine_popup() {
    use crate::medal_popup::award::{ENTRANCE, EXIT};
    on_big_stack(|| {
        let moments = [
            (0.2, None, "flip"),
            (0.4, None, "turning"),
            (0.6, None, "landing"),
            (1.3, None, "sweep"),
            (ENTRANCE + 0.6, None, "still"),
            (ENTRANCE + 1.5 + 0.45, None, "glint"),
            (ENTRANCE + 2.0, Some(EXIT * 0.5), "leaving"),
        ];
        let Some(mut gpu) = main_page("sjk") else {
            return;
        };
        let mut pictures = Vec::new();
        for medal in Medal::listed() {
            let shown: &[_] = if medal == Medal::BugHunter {
                &moments
            } else {
                &moments[3..6]
            };
            for (at, leaving, moment) in shown {
                let name = format!("{}-{moment}", medal.id());
                pictures.extend(both(&mut gpu, medal, 1, *at, *leaving, &name));
            }
        }
        let still = ENTRANCE + 0.6;
        pictures.extend(both(
            &mut gpu,
            Medal::Supporter,
            5,
            still,
            None,
            "supporter-solar",
        ));
        pictures.extend(both(
            &mut gpu,
            Medal::Tester,
            3,
            still,
            None,
            "early_tester-engraved",
        ));
        drop(gpu);
        let Some(mut gpu) = main_page("classic") else {
            return;
        };
        pictures.extend(both(
            &mut gpu,
            Medal::Contributor,
            1,
            still,
            None,
            "classic-still",
        ));
        pictures.extend(both(
            &mut gpu,
            Medal::Contributor,
            1,
            1.3,
            None,
            "classic-sweep",
        ));
        println!(
            "{}",
            sheet(&pictures, 4, 960, "medal-shine-popup-sheet").display()
        );
    });
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn duel6_medal_shine_honors() {
    use crate::player_menu::ReturnTarget;
    use crate::profile_hub::Tab;
    on_big_stack(|| {
        let cvars = [
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
            (crate::discord_presence::CVAR, "0"),
        ];
        let Some((mut gpu, _profile)) = open(
            "maps/mp/duel6.bsp",
            [1920, 1080],
            Some(menu::ClientMenu::new(true, String::new())),
            &cvars,
        ) else {
            return;
        };
        gpu.looks.shot_owns_unlocks = true;
        let _ = frame(&mut gpu, 10);
        if let Some(console) = gpu.console.as_mut() {
            console.preview_profile(super::collection::preview());
            console.preview_collection(Some(vec![super::collection::sun()]), 0.8);
            console.open_profile_hub_page(Tab::Medals, ReturnTarget::MainMenu);
        }
        for _ in 0..240 {
            let _ = frame(&mut gpu, 1);
            if crate::medals::art::decoded().is_some() {
                break;
            }
        }
        gpu.profile_hub_show_for_shot(Tab::Medals);
        let mut pictures = Vec::new();
        for index in [0, 2] {
            if let Some(console) = gpu.console.as_mut() {
                console.collection_hover_for_shot(Some(index));
            }
            for step in 0..8 {
                let name = format!("medal-shine-honors-{index}-{step}");
                let path = shoot(&mut gpu, if step == 0 { 30 } else { 20 }, &name);
                println!("{}", path.display());
                pictures.push(image::open(&path).expect("the shot").to_rgba8());
            }
        }
        crate::menu::sjk::effects::hold_still(true);
        let path = shoot(&mut gpu, 10, "medal-plain-honors-2");
        println!("{}", path.display());
        pictures.push(image::open(&path).expect("the shot").to_rgba8());
        crate::menu::sjk::effects::hold_still(false);
        println!(
            "{}",
            sheet(&pictures, 4, 960, "medal-shine-honors-sheet").display()
        );
    });
}
