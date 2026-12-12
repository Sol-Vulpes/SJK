//! World shots of the SJK UI's server browser with its effects (`docs/sjk-ui.md`,
//! "Where the menus use them") over duel6, on the made-up servers of
//! [`menu::ClientMenu::browser_for_shot`]: the pointer resting on a row, then on the map's
//! picture; another server chosen by the keys, its name resolving; the servers answering
//! again with new counts that tick; Join pressed. Each moment is taken at a set time on
//! the menu clock (`ui_epoch` moved before each picture), then a contact sheet.
//! Off-screen renders (no game window), ignored like the other world shots: they need a
//! GPU adapter and the installed game data named by `JKA_GAME_DATA`.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test -p sjk-viewer fx_browser_shots -- --ignored
//! --test-threads=1 --nocapture`; the pictures are in `target/world-shots`.

use super::*;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton};

/// The menu clock a moment is taken at: far from the start, so every moment is
/// `BASE` plus its own seconds.
const BASE: f64 = 100.0;

/// Render one frame at `seconds` on the menu clock and save it as `name`.
fn at(gpu: &mut GpuState, seconds: f64, name: &str, pictures: &mut Vec<image::RgbaImage>) {
    gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(seconds);
    let path = shoot(gpu, 1, name);
    println!("{}", path.display());
    pictures.push(image::open(&path).expect("the shot").to_rgba8());
}

/// Move the pointer to `point` (window pixels), letting a few frames ease it in.
fn point(gpu: &mut GpuState, [x, y]: [f64; 2]) {
    gpu.pointer_moved(PhysicalPosition::new(x, y));
    let _ = frame(gpu, 12);
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn fx_browser_shots() {
    on_big_stack(|| {
        let cvars = [
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
            (crate::discord_presence::CVAR, "0"),
        ];
        let menu = menu::ClientMenu::new(true, String::new());
        let Some((mut gpu, _profile)) = open("maps/mp/duel6.bsp", [1920, 1080], Some(menu), &cvars)
        else {
            return;
        };
        let _ = frame(&mut gpu, 10);
        if let Some(menu) = gpu.client_menu.as_mut() {
            menu.browser_for_shot();
        }
        for _ in 0..240 {
            let _ = frame(&mut gpu, 1);
            if gpu
                .client_menu
                .as_ref()
                .is_some_and(menu::ClientMenu::browser_picture_settled)
            {
                break;
            }
        }
        let mut pictures = Vec::new();

        // At rest, the pointer off the list.
        point(&mut gpu, [960.0, 1070.0]);
        at(&mut gpu, BASE, "fx-browser-rest", &mut pictures);
        // The pointer on the fourth row (Sith Academy), towards its right end.
        point(&mut gpu, [1080.0, 398.0]);
        at(&mut gpu, BASE + 1.0, "fx-browser-row-hover", &mut pictures);
        // The pointer on the map's picture.
        point(&mut gpu, [1520.0, 240.0]);
        at(&mut gpu, BASE + 2.0, "fx-browser-picture", &mut pictures);
        // The pointer on the source Favourites.
        point(&mut gpu, [200.0, 276.0]);
        at(
            &mut gpu,
            BASE + 3.0,
            "fx-browser-source-hover",
            &mut pictures,
        );

        // Another server chosen by the keys: its name resolves.
        point(&mut gpu, [960.0, 1070.0]);
        gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(BASE + 10.0);
        if let Some(menu) = gpu.client_menu.as_mut() {
            menu.browser_select_for_shot(3);
        }
        crate::menu::sjk::effects::live::note_keys();
        let _ = frame(&mut gpu, 1);
        for since in [0.3, 0.6, 1.6] {
            let name = format!("fx-browser-chosen-{:04}ms", (since * 1000.0) as u32);
            at(&mut gpu, BASE + 10.0 + since, &name, &mut pictures);
        }

        // The servers answer again: the counts tick to their new values.
        gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(BASE + 20.0);
        if let Some(menu) = gpu.client_menu.as_mut() {
            menu.browser_bump_for_shot();
        }
        let _ = frame(&mut gpu, 1);
        for since in [0.25, 0.6] {
            let name = format!("fx-browser-tick-{:04}ms", (since * 1000.0) as u32);
            at(&mut gpu, BASE + 20.0 + since, &name, &mut pictures);
        }

        // Join pressed (let go off it, so nothing joins).
        point(&mut gpu, [1420.0, 680.0]);
        gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(BASE + 30.0);
        let _ = frame(&mut gpu, 1);
        gpu.pointer_button(MouseButton::Left, ElementState::Pressed);
        at(
            &mut gpu,
            BASE + 30.12,
            "fx-browser-join-press",
            &mut pictures,
        );
        at(
            &mut gpu,
            BASE + 30.3,
            "fx-browser-join-ripple",
            &mut pictures,
        );
        gpu.pointer_moved(PhysicalPosition::new(960.0, 1070.0));
        gpu.pointer_button(MouseButton::Left, ElementState::Released);

        println!("{}", sheet(&pictures, 3, 960, "fx-browser-sheet").display());
    });
}
