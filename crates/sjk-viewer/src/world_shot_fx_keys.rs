//! World shots of the key caps (`docs/sjk-ui.md`, "Key caps"): the main page's hints at
//! rest and with a key held, Settings' way back under the pointer, and Key bindings (at
//! rest, a key just pressed landing, a row listening). Off-screen
//! renders (no game window), ignored like the other world shots: they need a GPU adapter
//! and the installed game data named by `JKA_GAME_DATA`.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test -p sjk-viewer fx_keys_shots -- --ignored
//! --test-threads=1 --nocapture`; the pictures are in `target/world-shots`.

use super::*;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalPosition;

/// Move the pointer to `point` (window pixels).
fn point(gpu: &mut GpuState, [x, y]: [f64; 2]) {
    gpu.pointer_moved(PhysicalPosition::new(x, y));
}

/// Key `label` went down `ago` milliseconds before the next frame (held).
fn press(gpu: &mut GpuState, label: &str, ago: u64) {
    let now = gpu.ui_epoch.elapsed().as_millis() as u64;
    crate::menu::sjk::effects::live::note_key_at(label, true, now.saturating_sub(ago));
}

/// Let go of `label`, so later shots show its caps still.
fn release(label: &str) {
    crate::menu::sjk::effects::live::note_key_at(label, false, 0);
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn fx_keys_shots() {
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

        // The main page at rest, the pointer away.
        point(&mut gpu, [1900.0, 1070.0]);
        println!("{}", shoot(&mut gpu, 8, "fxkeys-main").display());
        // Up held: its cap sunk and flashing, its ring spreading.
        press(&mut gpu, "Up", 60);
        println!("{}", shoot(&mut gpu, 2, "fxkeys-main-up").display());
        release("Up");

        // Settings (Interface), the pointer on the way back.
        if let (Some(menu), Some(console)) = (gpu.client_menu.as_mut(), gpu.console.as_ref()) {
            menu.open_sjk_settings(console, 3, crate::player_menu::ReturnTarget::MainMenu);
        }
        let _ = frame(&mut gpu, 6);
        point(&mut gpu, [118.0, 88.0]);
        println!("{}", shoot(&mut gpu, 12, "fxkeys-settings-back").display());
        point(&mut gpu, [1900.0, 1070.0]);

        // Key bindings, W moved to Move back's second key, Move forward focused.
        if let Some(console) = gpu.console.as_mut() {
            console.rebind_action("+back", 1, "W");
        }
        if let (Some(menu), Some(console)) = (gpu.client_menu.as_mut(), gpu.console.as_ref()) {
            menu.sjk_keys_for_shot(console, "+forward", false);
        }
        println!("{}", shoot(&mut gpu, 8, "fxkeys-keys").display());
        // W just pressed (as when it was bound): its caps land.
        press(&mut gpu, "W", 90);
        println!("{}", shoot(&mut gpu, 2, "fxkeys-keys-landed").display());
        release("W");
        // The row listening for its second key.
        if let (Some(menu), Some(console)) = (gpu.client_menu.as_mut(), gpu.console.as_ref()) {
            menu.sjk_keys_for_shot(console, "+forward", true);
        }
        println!("{}", shoot(&mut gpu, 8, "fxkeys-keys-listen").display());
    });
}
