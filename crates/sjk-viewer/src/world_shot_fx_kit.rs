//! World shots of the kit's flourishes on the shared pieces (`docs/sjk-ui.md`, "Where the
//! menus use them"): the main page with the pointer on a server, Settings with the
//! pointer on a row, on the rail, on a segment and a switch, then the HUD page with the
//! keys on a row, and the What's new page's
//! rail. Off-screen renders (no game window), ignored like the other world shots: they
//! need a GPU adapter and the installed game data named by `JKA_GAME_DATA`.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test -p sjk-viewer fx_kit_shots -- --ignored
//! --test-threads=1 --nocapture`; the pictures are in `target/world-shots`.

use super::*;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalPosition;

/// Move the pointer to `point` (window pixels).
fn point(gpu: &mut GpuState, [x, y]: [f64; 2]) {
    gpu.pointer_moved(PhysicalPosition::new(x, y));
}

/// Render a few frames and save the last as `name`, keeping it for the sheet.
fn keep(gpu: &mut GpuState, name: &str, pictures: &mut Vec<image::RgbaImage>) {
    let path = shoot(gpu, 12, name);
    println!("{}", path.display());
    pictures.push(image::open(&path).expect("the shot").to_rgba8());
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn fx_kit_shots() {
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
        gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(100.0);
        let mut pictures = Vec::new();

        // The main page, the pointer on the first server.
        point(&mut gpu, [1640.0, 320.0]);
        keep(&mut gpu, "fxkit-main-server", &mut pictures);

        // What's new, its releases down the rail.
        if let Some(console) = gpu.console.as_mut() {
            console.open_changelog();
        }
        point(&mut gpu, [240.0, 400.0]);
        keep(&mut gpu, "fxkit-whats-new", &mut pictures);
        if let Some(console) = gpu.console.as_mut() {
            console.toggle_changelog();
        }

        // Settings (Interface), the pointer on a row, then on the rail.
        if let (Some(menu), Some(console)) = (gpu.client_menu.as_mut(), gpu.console.as_ref()) {
            menu.open_sjk_settings(console, 3, crate::player_menu::ReturnTarget::MainMenu);
        }
        let _ = frame(&mut gpu, 6);
        point(&mut gpu, [760.0, 176.0 + 56.0 * 3.5]);
        keep(&mut gpu, "fxkit-settings-row", &mut pictures);
        point(&mut gpu, [240.0, 210.0 + 60.0 * 2.0 + 26.0]);
        keep(&mut gpu, "fxkit-settings-rail", &mut pictures);
        // The pointer on a segment, then on a switch's row.
        point(&mut gpu, [1168.0, 651.0]);
        keep(&mut gpu, "fxkit-settings-segment", &mut pictures);
        point(&mut gpu, [1150.0, 596.0]);
        keep(&mut gpu, "fxkit-settings-switch", &mut pictures);
        // HUD, its headings appearing, the keys on its first row, the pointer gone.
        point(&mut gpu, [1900.0, 1070.0]);
        if let (Some(menu), Some(console)) = (gpu.client_menu.as_mut(), gpu.console.as_ref()) {
            menu.open_sjk_settings(console, 8, crate::player_menu::ReturnTarget::MainMenu);
        }
        let _ = frame(&mut gpu, 4);
        crate::menu::sjk::effects::live::note_keys();
        if let Some(menu) = gpu.client_menu.as_mut() {
            menu.select_setting_for_shot("cg_drawHud");
        }
        keep(&mut gpu, "fxkit-settings-keys", &mut pictures);

        println!("{}", sheet(&pictures, 2, 960, "fxkit-sheet").display());
    });
}
