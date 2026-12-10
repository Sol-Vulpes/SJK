//! World shots of the effects gallery ([`crate::ui_effects_gallery`]) over duel6 under the
//! SJK UI, opened by `ui_effectsGallery`: at 0.3, 1 and 2.5 seconds after it opened, so
//! the motion shows, in the Solar and Sith themes, then held still (Space) once, and a
//! contact sheet of them all. Off-screen renders (no game window), ignored like the other
//! world shots: they need a GPU adapter and the installed game data named by
//! `JKA_GAME_DATA`.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test -p sjk-viewer ui_effects_gallery_shots --
//! --ignored --test-threads=1 --nocapture`; the pictures are in `target/world-shots`.

use super::*;
use std::time::Duration;

/// Seconds after opening each picture is taken at.
const TIMES: [f32; 3] = [0.3, 1.0, 2.5];

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn ui_effects_gallery_shots() {
    on_big_stack(|| {
        let mut pictures = Vec::new();
        for theme in ["warm", "sith"] {
            let menu = menu::ClientMenu::new(true, String::new());
            let cvars = [
                ("ui_menuStyle", "sjk"),
                (crate::menu::sjk::theme::CVAR, theme),
                (crate::settings::quick::HIDE_CVAR, "1"),
            ];
            let Some((mut gpu, _profile)) =
                open("maps/mp/duel6.bsp", [1920, 1080], Some(menu), &cvars)
            else {
                return;
            };
            let _ = frame(&mut gpu, 20);
            gpu.ui_epoch -= Duration::from_millis(2_000);
            gpu.ui_effects_gallery_command()
                .expect("ui_effectsGallery opens the gallery");
            for seconds in TIMES {
                gpu.ui_effects_gallery.card.set_clock_for_shot(seconds);
                let name = format!("ui-effects-{theme}-{:04}ms", (seconds * 1000.0) as u32);
                let path = shoot(&mut gpu, 4, &name);
                println!("{}", path.display());
                assert!(gpu.ui_effects_gallery.card.is_open(), "the gallery shows");
                pictures.push(image::open(&path).expect("the shot").to_rgba8());
            }
            if theme == "warm" {
                crate::menu::sjk::effects::hold_still(true);
                let path = shoot(&mut gpu, 4, "ui-effects-warm-still");
                println!("{}", path.display());
                pictures.push(image::open(&path).expect("the shot").to_rgba8());
                crate::menu::sjk::effects::hold_still(false);
            }
            gpu.ui_effects_gallery_choice(Some(crate::ui_effects_gallery::Choice::Close));
        }
        println!("{}", sheet(&pictures, 2, 960, "ui-effects-sheet").display());
    });
}
