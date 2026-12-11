//! World shots of the 3D medals ([`crate::medals::model`]) and the pictures drawn from
//! them. Off-screen renders (no game window), ignored like the other world shots: they
//! need a GPU adapter and the installed game data named by `JKA_GAME_DATA`.
//!
//! - `medal_model_pictures`: every medal drawn by the client's own renderer, facing and
//!   still, the whole medal (1024, scaled to 512) and the medallion alone (256, scaled to
//!   128), into `target/world-shots/medal-models/`; with `SJK_WRITE_MEDAL_PICTURES=1`
//!   also over `assets/medals/<id>.png` and `<id>_small.png`, which is how those
//!   pictures are made (so the small icons and the live medals match).
//! - `duel6_medal_models_popup`: the new medal pop-up over the main page on the live
//!   duel6, each medal at moments of its ceremony (spinning in, landing, the band of
//!   light, standing still, a glint), the classic+ look, and the effects held still.
//! - `duel6_medal_models_honors`: the Collection's medals page, the medal up close live.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test -p sjk-viewer medal_model -- --ignored
//! --test-threads=1 --nocapture`.

use super::*;
use crate::medals::Medal;
use crate::medals::model::Pose;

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

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn medal_model_pictures() {
    on_big_stack(|| {
        let Some(mut gpu) = main_page("sjk") else {
            return;
        };
        let write = std::env::var("SJK_WRITE_MEDAL_PICTURES").is_ok_and(|value| value == "1");
        let folder = directory().join("medal-models");
        std::fs::create_dir_all(&folder).expect("the folder");
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/medals");
        let mut pictures = Vec::new();
        for medal in Medal::ALL {
            let GpuState {
                device,
                queue,
                ui_shapes,
                ..
            } = &mut gpu;
            let whole = ui_shapes.medal_picture(device, queue, medal, Pose::STILL, true, 1_024);
            let whole = image::imageops::resize(&whole, 512, 512, image::imageops::Lanczos3);
            let small = ui_shapes.medal_picture(device, queue, medal, Pose::STILL, false, 256);
            let small = image::imageops::resize(&small, 128, 128, image::imageops::Lanczos3);
            for (picture, name) in [
                (&whole, medal.id().to_owned()),
                (&small, format!("{}_small", medal.id())),
            ] {
                let path = folder.join(format!("{name}.png"));
                picture.save(&path).expect("write the picture");
                println!("{}", path.display());
                if write {
                    picture
                        .save(assets.join(format!("{name}.png")))
                        .expect("write the asset");
                }
            }
            // The picture is opaque round the medallion's middle and clear in its corners.
            let middle = whole.get_pixel(256, 353);
            assert!(middle[3] > 250, "{medal:?}: {middle:?}");
            assert_eq!(whole.get_pixel(4, 508)[3], 0, "{medal:?}");
            pictures.push(whole);
        }
        println!(
            "{}",
            sheet(&pictures, 5, 512, "medal-models-pictures").display()
        );
    });
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn duel6_medal_models_popup() {
    use crate::medal_popup::MedalPopup;
    use crate::medal_popup::award::{ENTRANCE, EXIT};
    on_big_stack(|| {
        let moments = [
            (0.3, None, "spin"),
            (0.6, None, "landing"),
            (1.3, None, "sweep"),
            (ENTRANCE + 0.6, None, "still"),
            (ENTRANCE + 1.5 + 0.45, None, "glint"),
            (ENTRANCE + 2.0, Some(EXIT * 0.5), "leaving"),
        ];
        let award = |medal: Medal, rank: u8| {
            crate::medals::awards(&[sjk_identity::Medal {
                id: medal.id().to_owned(),
                count: 1,
                awarded: 1_791_336_225,
                note: "Thanks for all the testing nights.".to_owned(),
                rank,
            }])
        };
        let mut pictures = Vec::new();
        let Some(mut gpu) = main_page("sjk") else {
            return;
        };
        for medal in Medal::ALL {
            let shown: &[_] = if medal == Medal::BugHunter {
                &moments
            } else {
                &moments[2..4]
            };
            for (at, leaving, name) in shown {
                gpu.medal_popup = MedalPopup::preview(award(medal, 1), *at, *leaving);
                let name = format!("medal-models-popup-{}-{name}", medal.id());
                let path = shoot(&mut gpu, 6, &name);
                println!("{}", path.display());
                pictures.push(image::open(&path).expect("the shot").to_rgba8());
            }
        }
        // A rank V medal: its corona and motes over the model.
        gpu.medal_popup = MedalPopup::preview(award(Medal::Supporter, 5), ENTRANCE + 0.6, None);
        let path = shoot(&mut gpu, 6, "medal-models-popup-supporter-solar");
        pictures.push(image::open(&path).expect("the shot").to_rgba8());
        // The effects off: it stands still, facing, lit.
        crate::menu::sjk::effects::hold_still(true);
        gpu.medal_popup = MedalPopup::preview(award(Medal::Tester, 1), 0.6, None);
        let path = shoot(&mut gpu, 6, "medal-models-popup-early_tester-held-still");
        println!("{}", path.display());
        pictures.push(image::open(&path).expect("the shot").to_rgba8());
        crate::menu::sjk::effects::hold_still(false);
        drop(gpu);
        let Some(mut gpu) = main_page("classic") else {
            return;
        };
        gpu.medal_popup = MedalPopup::preview(award(Medal::Contributor, 1), ENTRANCE + 0.6, None);
        let path = shoot(&mut gpu, 6, "medal-models-popup-classic-still");
        println!("{}", path.display());
        pictures.push(image::open(&path).expect("the shot").to_rgba8());
        println!(
            "{}",
            sheet(&pictures, 4, 960, "medal-models-popup-sheet").display()
        );
    });
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn duel6_medal_models_honors() {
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
        for (index, wait) in [(0, 30), (2, 40), (2, 90)] {
            if let Some(console) = gpu.console.as_mut() {
                console.collection_hover_for_shot(Some(index));
            }
            let name = format!("medal-models-honors-{index}-{wait}");
            let path = shoot(&mut gpu, wait, &name);
            println!("{}", path.display());
            pictures.push(image::open(&path).expect("the shot").to_rgba8());
        }
        println!(
            "{}",
            sheet(&pictures, 3, 960, "medal-models-honors-sheet").display()
        );
    });
}
