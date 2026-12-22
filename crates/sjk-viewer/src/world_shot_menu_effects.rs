//! World shots of the effects in the real menus (`docs/sjk-ui.md`, "Where the menus use
//! them") over duel6 in the SJK UI: the main page's servers' heading appearing under its
//! lamp, the Collection hall with the pointer on a tile, the Holocrons page's credits
//! counting up after a find with its main button under the pointer and then under the
//! keys, and the Profile screen's tabs with the pointer on one. Each moment is taken at
//! a set time on the menu clock (`ui_epoch` moved before each picture), then a contact
//! sheet. Off-screen renders (no game window), ignored like the other world shots: they
//! need a GPU adapter and the installed game data named by `JKA_GAME_DATA`.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test -p sjk-viewer menu_effects_shots -- --ignored
//! --test-threads=1 --nocapture`; the pictures are in `target/world-shots`.

use super::*;
use crate::player_menu::ReturnTarget;
use crate::profile_hub::Tab;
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

/// Move the pointer to `point` (window pixels).
fn point(gpu: &mut GpuState, [x, y]: [f64; 2]) {
    gpu.pointer_moved(PhysicalPosition::new(x, y));
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn menu_effects_shots() {
    on_big_stack(|| {
        let cvars = [
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
            ("name", "^1Sol^7Vulpes"),
            (crate::discord_presence::CVAR, "0"),
        ];
        let menu = menu::ClientMenu::new(true, String::new());
        let Some((mut gpu, _profile)) = open("maps/mp/duel6.bsp", [1920, 1080], Some(menu), &cvars)
        else {
            return;
        };
        let _ = frame(&mut gpu, 20);
        let mut pictures = Vec::new();

        // The main page, its servers' heading appearing under the lamp.
        point(&mut gpu, [960.0, 1070.0]);
        if let Some(menu) = gpu.client_menu.as_mut() {
            menu.sjk_home_open_again_for_shot(); // branch-only
        }
        gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(BASE);
        let _ = frame(&mut gpu, 1);
        for since in [0.12, 0.3, 0.6, 2.5] {
            let name = format!("menu-effects-main-{:04}ms", (since * 1000.0) as u32);
            at(&mut gpu, BASE + since, &name, &mut pictures);
        }

        // The Collection hall, the pointer on a tile.
        if let Some(console) = gpu.console.as_mut() {
            let landing = console.collection_landing();
            console.open_profile_hub_page(landing, ReturnTarget::MainMenu);
        }
        let _ = frame(&mut gpu, 30);
        point(&mut gpu, [360.0, 330.0]);
        let _ = frame(&mut gpu, 2);
        point(&mut gpu, [420.0, 360.0]);
        let _ = frame(&mut gpu, 20);
        at(
            &mut gpu,
            BASE + 10.0,
            "menu-effects-hall-pointer",
            &mut pictures,
        );
        point(&mut gpu, [560.0, 640.0]);
        let _ = frame(&mut gpu, 20);
        at(
            &mut gpu,
            BASE + 11.0,
            "menu-effects-hall-pointer-2",
            &mut pictures,
        );

        // The Holocrons page: the credits count up after a find.
        let mut data = super::holocrons_tab::holdings();
        data.credits = Some(12_340);
        data.shards = Some(865);
        if let Some(console) = gpu.console.as_mut() {
            console.preview_holocrons(data.clone(), 0);
        }
        gpu.open_profile_hub(Tab::Holocrons);
        let _ = frame(&mut gpu, 60);
        gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(BASE + 20.0);
        let _ = frame(&mut gpu, 1);
        data.credits = Some(13_715);
        data.shards = Some(905);
        if let Some(console) = gpu.console.as_mut() {
            console.preview_holocrons(data, 0);
        }
        gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(BASE + 30.0);
        let _ = frame(&mut gpu, 1);
        for since in [0.15, 0.45, 1.3] {
            let name = format!(
                "menu-effects-holocrons-gain-{:04}ms",
                (since * 1000.0) as u32
            );
            at(&mut gpu, BASE + 30.0 + since, &name, &mut pictures);
        }
        // Its main button under the keys: the light runs round it.
        crate::menu::sjk::effects::live::note_keys(); // branch-only
        for since in [0.4, 1.2] {
            let name = format!(
                "menu-effects-holocrons-keys-{:04}ms",
                (since * 1000.0) as u32
            );
            at(&mut gpu, BASE + 40.0 + since, &name, &mut pictures);
        }

        // The Profile screen's tabs, the pointer on Saber.
        gpu.open_profile_hub(Tab::Profile);
        let _ = frame(&mut gpu, 30);
        let saber = (0..108)
            .flat_map(|y| (0..192).map(move |x| [x as f32 * 10.0, y as f32 * 10.0]))
            .find(|[x, y]| {
                crate::profile_hub::tab_at([1920.0, 1080.0], sjk_ui::Vec2::new(*x, *y))
                    == Some(Tab::Saber)
            });
        if let Some([x, y]) = saber {
            point(&mut gpu, [f64::from(x) + 12.0, f64::from(y) + 10.0]);
        }
        let _ = frame(&mut gpu, 20);
        at(
            &mut gpu,
            BASE + 50.0,
            "menu-effects-profile-tabs",
            &mut pictures,
        );
        // A click on "See the board": the button sinks and springs back (let go off it,
        // so nothing opens).
        point(&mut gpu, [1482.0, 362.0]);
        gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(BASE + 60.0);
        let _ = frame(&mut gpu, 1);
        gpu.pointer_button(MouseButton::Left, ElementState::Pressed);
        at(
            &mut gpu,
            BASE + 60.06,
            "menu-effects-profile-press",
            &mut pictures,
        );
        point(&mut gpu, [960.0, 1070.0]);
        gpu.pointer_button(MouseButton::Left, ElementState::Released);
        // The keys moved last: the light runs round the keyboard's button.
        crate::menu::sjk::effects::live::note_keys(); // branch-only
        if let Some(console) = gpu.console.as_mut() {
            console.profile_focus_board();
        }
        at(
            &mut gpu,
            BASE + 70.6,
            "menu-effects-profile-keys",
            &mut pictures,
        );
        at(
            &mut gpu,
            BASE + 72.2,
            "menu-effects-profile-keys-2",
            &mut pictures,
        );
        println!(
            "{}",
            sheet(&pictures, 3, 960, "menu-effects-sheet").display()
        );
    });
}

/// The main page in summer, then on 24 December with the seasonal menu's snow, at 1080p
/// and 4K, with the snow at three moments (`docs/sjk-ui.md`, "Seasonal menu").
#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn seasonal_menu_shots() {
    on_big_stack(|| {
        let cvars = [
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
            ("name", "^1Sol^7Vulpes"),
            (crate::discord_presence::CVAR, "0"),
        ];
        for size in [[1920_u32, 1080_u32], [3840, 2160]] {
            let menu = menu::ClientMenu::new(true, String::new());
            let Some((mut gpu, _profile)) = open("maps/mp/duel6.bsp", size, Some(menu), &cvars)
            else {
                return;
            };
            let _ = frame(&mut gpu, 20);
            point(&mut gpu, [960.0, 1070.0]);
            let tall = size[1];
            let mut pictures = Vec::new();
            let day = &crate::menu::sjk::effects::snow::DAY_FOR_SHOT;
            // The first picture is taken as the page fades in; the second replaces it.
            day.set((7, 1));
            let before = format!("seasonal-menu-{tall}p-before");
            for since in [0.0, 4.0] {
                at(&mut gpu, BASE + since, &before, &mut pictures);
            }
            day.set((12, 24));
            for since in [4.0, 8.0] {
                let name = format!("seasonal-menu-{tall}p-snow-{since:.0}s");
                at(&mut gpu, BASE + since, &name, &mut pictures);
            }
            day.set((7, 1));
        }
    });
}
