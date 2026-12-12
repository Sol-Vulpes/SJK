//! World shots of the hover backdrop and the Forge's refresh (`docs/sjk-ui.md`, "Hover
//! backdrop" and "Forge"), over duel6 in the SJK UI: the main page's entries and
//! servers, Settings' rail and rows (a pill sliding between two, and a press), the
//! server browser's rows, the Collection's hall, the player screen's tabs, then the
//! Forge's sections (the Shop's offers, Craft's grid, Break down's list, Fuse and Refine)
//! with the pointer on a thing and the moment a purchase and a craft complete. Each
//! moment is taken on a menu clock stepped 16 ms a frame, so a slide caught half way is
//! the same every run. Off-screen renders (no game window), ignored like the other world
//! shots: they need a GPU adapter and the installed game data named by `JKA_GAME_DATA`
//! (and the hub's packs in `SJK_TEST_PACKS` for the blades).
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test -p sjk-viewer fx_hover_shots -- --ignored
//! --test-threads=1 --nocapture`; the pictures are in `target/world-shots`.

use super::forge_shots::{data, holdings, open_forge, outcome, set};
use super::*;
use crate::console::collection_panel::forge::Section;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton};

/// The menu clock, stepped by hand so every slide is caught at the same place.
struct Clock {
    seconds: f64,
}

impl Clock {
    /// Render `frames` frames, 16 ms of menu time apart.
    fn run(&mut self, gpu: &mut GpuState, frames: u32) {
        for _ in 0..frames {
            self.seconds += 0.016;
            gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(self.seconds);
            let _ = frame(gpu, 1);
        }
    }

    /// Render one more frame and save it as `name`.
    fn keep(&mut self, gpu: &mut GpuState, name: &str, pictures: &mut Vec<image::RgbaImage>) {
        self.seconds += 0.016;
        gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(self.seconds);
        let path = shoot(gpu, 1, &format!("fx-hover-{name}"));
        println!("{}", path.display());
        pictures.push(image::open(&path).expect("the shot").to_rgba8());
    }
}

/// Move the pointer to `point` (window pixels).
fn point(gpu: &mut GpuState, [x, y]: [f64; 2]) {
    gpu.pointer_moved(PhysicalPosition::new(x, y));
}

/// The pointer resting on `from`, then moved to `to`: a picture of it settled on `from`,
/// four frames into the slide and settled on `to`.
fn slide(
    gpu: &mut GpuState,
    clock: &mut Clock,
    [from, to]: [[f64; 2]; 2],
    name: &str,
    pictures: &mut Vec<image::RgbaImage>,
) {
    point(gpu, from);
    clock.run(gpu, 30);
    clock.keep(gpu, &format!("{name}-rest"), pictures);
    point(gpu, to);
    clock.run(gpu, 4);
    clock.keep(gpu, &format!("{name}-sliding"), pictures);
    clock.run(gpu, 30);
    clock.keep(gpu, &format!("{name}-settled"), pictures);
}

/// A press at `at`, let go off anything: pictures 120 and 300 ms after it.
fn press(
    gpu: &mut GpuState,
    clock: &mut Clock,
    at: [f64; 2],
    name: &str,
    pictures: &mut Vec<image::RgbaImage>,
) {
    point(gpu, at);
    clock.run(gpu, 30);
    gpu.pointer_button(MouseButton::Left, ElementState::Pressed);
    clock.run(gpu, 7);
    clock.keep(gpu, &format!("{name}-press"), pictures);
    clock.run(gpu, 11);
    clock.keep(gpu, &format!("{name}-ripple"), pictures);
    point(gpu, [1900.0, 1070.0]);
    gpu.pointer_button(MouseButton::Left, ElementState::Released);
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn fx_hover_shots() {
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
        let mut clock = Clock { seconds: 300.0 };
        clock.run(&mut gpu, 20);
        let mut pictures = Vec::new();

        // The main page: from one entry to the next along the arc, then between servers.
        slide(
            &mut gpu,
            &mut clock,
            [[900.0, 492.0], [900.0, 588.0]],
            "main-entries",
            &mut pictures,
        );
        slide(
            &mut gpu,
            &mut clock,
            [[1640.0, 348.0], [1640.0, 444.0]],
            "main-servers",
            &mut pictures,
        );
        let main_sheet = pictures.len();

        // Settings (Interface): between two rows, between two categories, a press.
        point(&mut gpu, [1900.0, 1070.0]);
        if let (Some(menu), Some(console)) = (gpu.client_menu.as_mut(), gpu.console.as_ref()) {
            menu.open_sjk_settings(console, 3, crate::player_menu::ReturnTarget::MainMenu);
        }
        clock.run(&mut gpu, 6);
        slide(
            &mut gpu,
            &mut clock,
            [[760.0, 176.0 + 56.0 * 3.5], [760.0, 176.0 + 56.0 * 5.5]],
            "settings-rows",
            &mut pictures,
        );
        slide(
            &mut gpu,
            &mut clock,
            [[240.0, 236.0 + 60.0 * 5.0], [240.0, 236.0 + 60.0 * 7.0]],
            "settings-rail",
            &mut pictures,
        );
        press(
            &mut gpu,
            &mut clock,
            [700.0, 176.0 + 56.0 * 5.5],
            "settings-row",
            &mut pictures,
        );
        // The rail's Controls categories, their icons (Key bindings' single key).
        point(&mut gpu, [240.0, 236.0 + 60.0 * 4.0]);
        clock.run(&mut gpu, 30);
        clock.keep(&mut gpu, "settings-icons", &mut pictures);
        let settings_sheet = pictures.len();

        // The player screen's row of tabs.
        point(&mut gpu, [1900.0, 1070.0]);
        if let (Some(menu), Some(console)) = (gpu.client_menu.as_mut(), gpu.console.as_ref()) {
            menu.open_player(console, crate::player_menu::ReturnTarget::MainMenu);
        }
        clock.run(&mut gpu, 30);
        slide(
            &mut gpu,
            &mut clock,
            [[330.0, 163.0], [520.0, 163.0]],
            "player-tabs",
            &mut pictures,
        );
        let player_sheet = pictures.len();
        // The server browser: from one row to the next.
        point(&mut gpu, [1900.0, 1070.0]);
        if let Some(menu) = gpu.client_menu.as_mut() {
            menu.browser_for_shot();
        }
        clock.run(&mut gpu, 20);
        slide(
            &mut gpu,
            &mut clock,
            [[1080.0, 398.0], [1080.0, 502.0]],
            "browser-rows",
            &mut pictures,
        );
        let browser_sheet = pictures.len();

        println!(
            "{}",
            sheet(&pictures[..main_sheet], 3, 960, "fx-hover-main-sheet").display()
        );
        println!(
            "{}",
            sheet(
                &pictures[main_sheet..settings_sheet],
                3,
                960,
                "fx-hover-settings-sheet"
            )
            .display()
        );
        println!(
            "{}",
            sheet(
                &pictures[settings_sheet..browser_sheet],
                3,
                960,
                "fx-hover-browser-player-sheet"
            )
            .display()
        );
        let _ = player_sheet;
    });
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn fx_hover_forge_shots() {
    on_big_stack(|| {
        let Some(mut gpu) = open_forge([1920, 1080], holdings(), data(300, true), Section::Shop)
        else {
            return;
        };
        let mut clock = Clock { seconds: 300.0 };
        let mut pictures = Vec::new();
        clock.run(&mut gpu, 10);

        // The Collection's hall first: between two tiles.
        if let Some(console) = gpu.console.as_mut() {
            let landing = console.collection_landing();
            console.open_profile_hub_page(landing, crate::player_menu::ReturnTarget::MainMenu);
        }
        clock.run(&mut gpu, 30);
        slide(
            &mut gpu,
            &mut clock,
            [[300.0, 420.0], [700.0, 420.0]],
            "hall",
            &mut pictures,
        );
        let hall_sheet = pictures.len();

        // The Shop: the offers coming in, the pointer between two offers, a section chip.
        gpu.profile_hub_show_for_shot(crate::profile_hub::Tab::Forge);
        set(
            &mut gpu,
            Section::Shop,
            holdings(),
            data(300, true),
            0,
            (false, false, false),
        );
        point(&mut gpu, [1900.0, 1070.0]);
        clock.run(&mut gpu, 8);
        clock.keep(&mut gpu, "shop-opening", &mut pictures);
        slide(
            &mut gpu,
            &mut clock,
            [[540.0, 560.0], [980.0, 560.0]],
            "shop-offers",
            &mut pictures,
        );
        point(&mut gpu, [330.0, 230.0]);
        clock.run(&mut gpu, 30);
        clock.keep(&mut gpu, "shop-chip", &mut pictures);
        // Bought: the moment on the offer.
        let mut bought = data(225, true);
        bought.trade = Some(outcome(sjk_identity::Trade::Buy, "saber_sakura", 75, 0));
        point(&mut gpu, [1900.0, 1070.0]);
        set(
            &mut gpu,
            Section::Shop,
            holdings(),
            bought,
            1,
            (false, false, true),
        );
        clock.run(&mut gpu, 12);
        clock.keep(&mut gpu, "shop-bought-200ms", &mut pictures);
        clock.run(&mut gpu, 30);
        clock.keep(&mut gpu, "shop-bought-700ms", &mut pictures);
        let shop_sheet = pictures.len();

        // Craft as a grid, the pointer between two tiles; then crafted.
        if let Some(console) = gpu.console.as_mut() {
            let _ = console.set_cvar(crate::console::collection_panel::SHADER_VIEW_CVAR, "0");
        }
        set(
            &mut gpu,
            Section::Craft,
            holdings(),
            data(320, true),
            2,
            (false, false, false),
        );
        clock.run(&mut gpu, 30);
        slide(
            &mut gpu,
            &mut clock,
            [[200.0, 470.0], [380.0, 470.0]],
            "craft-grid",
            &mut pictures,
        );
        let mut crafted = data(120, true);
        // A later answer than the purchase's, as the hub numbers them.
        let mut answer = outcome(sjk_identity::Trade::Craft, "saber_frost", 200, 0);
        answer.serial = 3;
        crafted.trade = Some(answer);
        point(&mut gpu, [1900.0, 1070.0]);
        set(
            &mut gpu,
            Section::Craft,
            holdings(),
            crafted,
            2,
            (false, false, true),
        );
        clock.run(&mut gpu, 12);
        clock.keep(&mut gpu, "craft-done-200ms", &mut pictures);
        clock.run(&mut gpu, 40);
        clock.keep(&mut gpu, "craft-done-850ms", &mut pictures);

        // Break down as a list, the pointer on a row; Fuse; Refine.
        if let Some(console) = gpu.console.as_mut() {
            let _ = console.set_cvar(crate::console::collection_panel::SHADER_VIEW_CVAR, "1");
        }
        set(
            &mut gpu,
            Section::Break,
            holdings(),
            data(320, true),
            1,
            (false, false, false),
        );
        clock.run(&mut gpu, 30);
        slide(
            &mut gpu,
            &mut clock,
            [[500.0, 420.0], [500.0, 520.0]],
            "break-list",
            &mut pictures,
        );
        for (section, name) in [(Section::Fuse, "fuse"), (Section::Refine, "refine")] {
            set(
                &mut gpu,
                section,
                holdings(),
                data(320, true),
                0,
                (false, false, false),
            );
            point(&mut gpu, [500.0, 420.0]);
            clock.run(&mut gpu, 40);
            clock.keep(&mut gpu, name, &mut pictures);
        }
        println!(
            "{}",
            sheet(&pictures[..hall_sheet], 3, 960, "fx-hover-hall-sheet").display()
        );
        println!(
            "{}",
            sheet(
                &pictures[hall_sheet..shop_sheet],
                3,
                960,
                "fx-hover-forge-shop-sheet"
            )
            .display()
        );
        println!(
            "{}",
            sheet(&pictures[shop_sheet..], 3, 960, "fx-hover-forge-sheet").display()
        );
    });
}
