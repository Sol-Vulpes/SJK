//! World shots of the effects in the Collection (`docs/sjk-ui.md`, "Where the menus use
//! them"): the hall opening (its tiles rising in, its counts ticking), the pointer on a
//! tile and the keys on one, then each page the hall opens with the pointer on one of its
//! things, over duel6 in the SJK UI on a made-up profile. Each moment is taken at a set
//! time on the menu clock (`ui_epoch` moved before each picture), then a contact sheet.
//! Off-screen renders (no game window), ignored like the other world shots: they need a
//! GPU adapter and the installed game data named by `JKA_GAME_DATA`.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test -p sjk-viewer fx_collection_shots -- --ignored
//! --test-threads=1 --nocapture`; the pictures are in `target/world-shots`.

use super::*;
use crate::player_menu::ReturnTarget;
use crate::profile_hub::Tab;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalPosition;

/// The menu clock a moment is taken at: far from the start.
const BASE: f64 = 200.0;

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

/// Settle `frames` frames at `seconds` on the menu clock (eases run on it).
fn settle(gpu: &mut GpuState, seconds: f64, frames: u32) {
    for step in 0..frames {
        gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(seconds + f64::from(step) * 0.016);
        let _ = frame(gpu, 1);
    }
}

/// What the made-up player holds: blades, a finisher, a tag, crystals, cards.
fn unlocks() -> Vec<sjk_identity::Unlock> {
    let sun = super::collection::sun();
    let mut unlocks: Vec<sjk_identity::Unlock> = crate::unlockables::blade_skins()
        .filter(|skin| skin.id != "saber_sun")
        .step_by(23)
        .take(7)
        .enumerate()
        .map(|(index, skin)| sjk_identity::Unlock {
            id: skin.id.to_owned(),
            count: 1 + index as u32 % 3,
            ..sun.clone()
        })
        .collect();
    unlocks.push(sun.clone());
    unlocks.push(sjk_identity::Unlock {
        id: "finisher_disintegrate".to_owned(),
        ..sun.clone()
    });
    if let Some(tag) = crate::tags::CATALOGUE.iter().find(|tag| !tag.free) {
        unlocks.push(sjk_identity::Unlock {
            id: tag.id.to_owned(),
            count: 3,
            ..sun
        });
    }
    unlocks
}

/// A made-up History: things that came, opened and traded.
fn history() -> sjk_identity::HistoryState {
    use crate::console::collection_panel::history::tests::{came, ledger};
    let now = 1_793_440_000;
    sjk_identity::HistoryState {
        serial: 1,
        lines: vec![
            came(now - 60, "rare", "bought"),
            came(now - 90_000, "kyber_rare", "achievement"),
            came(now - 100_000, "rare", "play"),
            came(now - 100_000, "uncommon", "play"),
            sjk_identity::history::HistoryLine::Credits(ledger(
                now - 120_000,
                500,
                "reward",
                "Bug hunting week",
            )),
            came(now - 130_000, "mythical", "staff"),
            came(now - 140_000, "legendary", "play"),
        ],
        more: false,
        before: now - 140_000,
        message: String::new(),
    }
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn fx_collection_shots() {
    on_big_stack(|| {
        super::saber_skins::mount_test_packs();
        let cvars = [
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
            (crate::unlockables::SABER_SKIN_CVAR, "saber_sun"),
            ("name", "^1Sol^7Vulpes"),
            (crate::discord_presence::CVAR, "0"),
        ];
        let menu = menu::ClientMenu::new(true, String::new());
        let Some((mut gpu, _profile)) = open("maps/mp/duel6.bsp", [1920, 1080], Some(menu), &cvars)
        else {
            return;
        };
        gpu.looks.shot_owns_unlocks = true;
        let _ = frame(&mut gpu, 10);
        let mut preview = super::collection::preview();
        if let Some(me) = preview.snapshot.me.as_mut() {
            me.credits = 12_340;
            me.shards = 865;
            me.holocron_counts = sjk_identity::HolocronCounts {
                uncommon: 4,
                rare: 2,
                legendary: 1,
                mythical: 0,
            };
            me.gif_tags = Some(Vec::new());
        }
        let cards: Vec<sjk_identity::CardStack> = serde_json::from_str(
            r#"[{"card": "sjk_alpha_000", "rarity": "legendary", "finish": "holo", "edition": "alpha", "count": 1},
                {"card": "sjk_alpha_003", "rarity": "rare", "finish": "normal", "edition": "alpha", "count": 3},
                {"rarity": "uncommon", "finish": "normal", "edition": "alpha", "count": 2}]"#,
        )
        .expect("made-up cards");
        let mut pictures = Vec::new();
        point(&mut gpu, [4.0, 1076.0]);
        if let Some(console) = gpu.console.as_mut() {
            console.preview_profile(preview);
            console.preview_collection(Some(unlocks()), 0.8);
            console.preview_cards(cards, 12_340, 865);
            console.preview_forge(Some(crate::console::collection_panel::forge::sample_data(
                865,
                12_340,
                5 * 3_600,
                true,
            )));
            console.preview_holocrons(super::holocrons_tab::holdings(), 0);
            console.preview_history(Some(std::sync::Arc::new(history())));
            let landing = console.collection_landing();
            console.open_profile_hub_page(landing, ReturnTarget::MainMenu);
        }
        for _ in 0..240 {
            let _ = frame(&mut gpu, 1);
            if crate::medals::art::decoded().is_some() {
                break;
            }
        }
        let _ = frame(&mut gpu, 30);

        // The hall opening: away from it a while, then shown again.
        gpu.ui_epoch = Instant::now() - Duration::from_secs_f64(BASE);
        let _ = frame(&mut gpu, 1);
        for since in [0.12, 0.35, 0.7, 1.6] {
            let name = format!("fx-collection-hall-open-{:04}ms", (since * 1000.0) as u32);
            at(&mut gpu, BASE + since, &name, &mut pictures);
        }
        // The pointer on the Kybers tile (the big one), then on Toys.
        // (The menu clock runs on without a gap of a second, so the hall stays open.)
        for (spot, place, name) in [
            (2.0, [520.0, 250.0], "fx-collection-hall-pointer-kybers"),
            (3.0, [300.0, 600.0], "fx-collection-hall-pointer-toys"),
        ] {
            point(&mut gpu, place);
            settle(&mut gpu, BASE + spot, 30);
            at(&mut gpu, BASE + spot + 0.6, name, &mut pictures);
        }
        // The keys on a tile: the light runs round it.
        point(&mut gpu, [4.0, 1076.0]);
        crate::menu::sjk::effects::live::note_keys();
        settle(&mut gpu, BASE + 4.0, 20);
        at(
            &mut gpu,
            BASE + 4.5,
            "fx-collection-hall-keys",
            &mut pictures,
        );

        // Every page the hall opens, the pointer on one of its things.
        for (index, (tab, place)) in [
            (Tab::Shaders, [440.0, 740.0]),
            (Tab::Toys, [500.0, 420.0]),
            (Tab::Tags, [500.0, 420.0]),
            (Tab::Medals, [500.0, 420.0]),
            (Tab::Achievements, [500.0, 420.0]),
            (Tab::Cards, [500.0, 420.0]),
            (Tab::Holocrons, [1300.0, 350.0]),
            (Tab::Forge, [700.0, 560.0]),
            (Tab::Inventory, [600.0, 560.0]),
            (Tab::History, [600.0, 420.0]),
        ]
        .into_iter()
        .enumerate()
        {
            gpu.profile_hub_show_for_shot(tab);
            let spot = BASE + 60.0 + index as f64 * 10.0;
            point(&mut gpu, [4.0, 1076.0]);
            settle(&mut gpu, spot, 40);
            point(&mut gpu, place);
            settle(&mut gpu, spot + 1.0, 30);
            let name = format!("fx-collection-{}", tab.label().to_lowercase());
            at(&mut gpu, spot + 1.6, &name, &mut pictures);
        }
        // The Kybers list (`ui_shaderList 1`), the pointer on a row.
        gpu.profile_hub_show_for_shot(Tab::Shaders);
        if let Some(console) = gpu.console.as_mut() {
            let _ = console.set_cvar(crate::console::collection_panel::SHADER_VIEW_CVAR, "1");
        }
        point(&mut gpu, [500.0, 700.0]);
        settle(&mut gpu, BASE + 200.0, 30);
        at(
            &mut gpu,
            BASE + 200.6,
            "fx-collection-shaders-list",
            &mut pictures,
        );
        if let Some(console) = gpu.console.as_mut() {
            let _ = console.set_cvar(crate::console::collection_panel::SHADER_VIEW_CVAR, "0");
            console.preview_extras(crate::console::collection_panel::SaberPage::Finishers);
        }
        settle(&mut gpu, BASE + 210.0, 30);
        at(
            &mut gpu,
            BASE + 210.6,
            "fx-collection-finishers",
            &mut pictures,
        );
        println!(
            "{}",
            sheet(&pictures, 4, 960, "fx-collection-sheet").display()
        );
    });
}
