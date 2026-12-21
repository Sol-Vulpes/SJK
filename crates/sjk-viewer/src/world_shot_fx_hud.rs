//! World shots of the HUD and Collection refresh (`docs/sjk-ui.md`, "Where the menus use
//! them", `personal/fx-hud`): the game's chat over duel6 with a line that mentions the
//! player and the list under `@`; the Collection's Kybers on a made-up profile holding
//! Legendary and Mythical blades, the wall and the list at moments their sheens pass, and
//! a Mythical blade's hover card; and a holocron's prize revealed (the crate's stop, a
//! Mythical blade arriving and settled, a Mythical card turned over). Then a contact
//! sheet. Off-screen renders (no game window), ignored like the other world shots: they
//! need a GPU adapter and the installed game data named by `JKA_GAME_DATA`.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test -p sjk-viewer fx_hud_shots -- --ignored
//! --test-threads=1 --nocapture`; the pictures are in `target/world-shots`.

use super::*;
use crate::cards::{FINISHES, RARITIES};
use crate::console::holocrons_panel::opening::{Found, Prize, Shown};
use crate::profile_hub::Tab;
use crate::unlockables::Rarity;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The shots taken, in order, for the sheet.
type Kept = Arc<Mutex<Vec<PathBuf>>>;

/// Render `frames` frames and save the last as `name`, keeping it for the sheet.
fn keep(gpu: &mut GpuState, frames: u32, name: &str, kept: &Kept) {
    let path = shoot(gpu, frames, name);
    println!("{}", path.display());
    kept.lock().expect("the shots").push(path);
}

/// The first `count` blades of `tier` the catalogue lists.
fn blades(tier: Rarity, count: usize) -> Vec<&'static crate::unlockables::Unlockable> {
    crate::unlockables::blade_skins()
        .filter(|skin| skin.tier == tier && !skin.hidden_unless_held())
        .take(count)
        .collect()
}

/// What the made-up player holds: four Legendary and four Mythical blades, a Rare one.
fn unlocks() -> Vec<sjk_identity::Unlock> {
    let sun = super::collection::sun();
    blades(Rarity::Legendary, 4)
        .into_iter()
        .chain(blades(Rarity::Mythical, 4))
        .chain(blades(Rarity::Rare, 1))
        .map(|skin| sjk_identity::Unlock {
            id: skin.id.to_owned(),
            ..sun.clone()
        })
        .collect()
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn fx_hud_shots() {
    let kept: Kept = Arc::default();
    let chat = kept.clone();
    on_big_stack(move || chat_shots(&chat));
    let collection = kept.clone();
    on_big_stack(move || collection_shots(&collection));
    let pictures: Vec<image::RgbaImage> = kept
        .lock()
        .expect("the shots")
        .iter()
        .map(|path| image::open(path).expect("the shot").to_rgba8())
        .collect();
    println!("{}", sheet(&pictures, 3, 960, "fxhud-sheet").display());
}

/// The game's chat: a line that mentions the player, then the list under `@`.
fn chat_shots(kept: &Kept) {
    let cvars = [
        ("cg_chatbox", "600000"),
        ("name", "^1Sol^7Vulpes"),
        (crate::discord_presence::CVAR, "0"),
    ];
    let Some((mut gpu, _profile)) = open("maps/mp/duel6.bsp", [1920, 1080], None, &cvars) else {
        return;
    };
    let _ = frame(&mut gpu, 1);
    let tour = menu_backdrop::tour_for("Yavin Training Grounds").expect("duel6's tour");
    let (yaw, pitch) = look(tour[0].from, tour[0].at);
    aim(&mut gpu, tour[0].from, yaw, pitch);
    if let Some(console) = gpu.console.as_mut() {
        console.set_open(false);
    }
    let message = |id: u64, name: &str, text: &str| sjk_identity::ChatMessage {
        reactions: Default::default(),
        id,
        at: 0,
        key_id: format!("{id:016x}"),
        name: name.to_owned(),
        verified: true,
        tick: sjk_identity::Tick::None,
        tick_skin: sjk_identity::TickSkin::None,
        staff: false,
        creator: false,
        trust: None,
        emoji: String::new(),
        client: String::new(),
        text: text.to_owned(),
        holocron: None,
        official: None,
    };
    let state = |messages: Vec<sjk_identity::ChatMessage>| sjk_identity::ChatState {
        messages: messages.into_iter().collect(),
        loaded: Some(1),
        ..sjk_identity::ChatState::default()
    };
    let now = Instant::now();
    let chat = &mut gpu.chat;
    chat.for_shot = true;
    chat.set_mentions(true, crate::mentions::own_names(None, Some("SolVulpes")));
    chat.sync_sjk(&state(Vec::new()), |_| false, now);
    for line in [
        "^7Kyle^7: ^2anyone up for a duel?",
        "^4Blue^7Fox^7: ^7gg wp",
    ] {
        chat.receive(
            sjk_client::ServerEventKind::Chat,
            line.to_owned(),
            None,
            now,
        );
    }
    let messages = vec![
        message(1, "^5Creyon", "@SolVulpes the new blade looks great"),
        message(2, "^3Lumaya", "see you on the server tonight"),
    ];
    chat.sync_sjk(&state(messages.clone()), |_| false, now);
    chat.note_sjk_mentions(&messages, 0, |_| false, None, now);
    let _ = frame(&mut gpu, 2);
    keep(&mut gpu, 6, "fxhud-chat-mention", kept);
    gpu.chat.sjk_draft_for_shot(
        "hi @",
        vec![
            "Creyon".to_owned(),
            "Lumaya".to_owned(),
            "Kushina".to_owned(),
        ],
    );
    keep(&mut gpu, 6, "fxhud-chat-mention-list", kept);
}

/// The Collection's Kybers and a holocron's prize.
fn collection_shots(kept: &Kept) {
    super::saber_skins::mount_test_packs();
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
    gpu.looks.shot_owns_unlocks = true;
    let _ = frame(&mut gpu, 10);
    gpu.ui_epoch = Instant::now() - Duration::from_secs(300);
    if let Some(console) = gpu.console.as_mut() {
        console.preview_profile(super::collection::preview());
        console.preview_collection(Some(unlocks()), 0.0);
        console.preview_holocrons(super::holocrons_tab::holdings(), 0);
    }
    gpu.open_profile_hub(Tab::Shaders);
    let _ = frame(&mut gpu, 60);
    // The wall, then the list, at moments the sheens pass.
    for (view, name) in [("0", "wall"), ("1", "list")] {
        if let Some(console) = gpu.console.as_mut() {
            let _ = console.set_cvar(crate::console::collection_panel::SHADER_VIEW_CVAR, view);
        }
        let _ = frame(&mut gpu, 20);
        for seconds in [0.6_f32, 2.0] {
            if let Some(console) = gpu.console.as_mut() {
                console.collection_seconds_for_shot(seconds);
            }
            gpu.ui_epoch = Instant::now() - Duration::from_secs_f32(300.0 + seconds);
            keep(
                &mut gpu,
                8,
                &format!("fxhud-kybers-{name}-{:04}ms", (seconds * 1000.0) as u32),
                kept,
            );
        }
    }
    // A Mythical blade's hover card on the wall.
    if let Some(console) = gpu.console.as_mut() {
        let _ = console.set_cvar(crate::console::collection_panel::SHADER_VIEW_CVAR, "0");
    }
    let _ = frame(&mut gpu, 10);
    let mythical = blades(Rarity::Mythical, 1)[0].id;
    if let Some(console) = gpu.console.as_mut() {
        let row = console.collection_shader_row_for_shot(mythical);
        console.collection_hover_for_shot(row);
        console.collection_seconds_for_shot(1.0);
    }
    keep(&mut gpu, 20, "fxhud-kybers-hover-mythical", kept);
    if let Some(console) = gpu.console.as_mut() {
        console.collection_hover_for_shot(None);
    }

    // A holocron's prize: the crate's stop, a Mythical blade arriving and settled, a
    // Mythical card turned over.
    gpu.profile_hub_show_for_shot(Tab::Holocrons);
    gpu.holocron_stage_seconds = Some(2.4);
    let _ = frame(&mut gpu, 30);
    let skin = blades(Rarity::Mythical, 1)[0];
    let blade = || {
        Prize::Shader(Found {
            holocron: 7,
            tier: 3,
            skin: Some(skin),
            tag: None,
            id: skin.id.to_owned(),
            name: skin.name.to_owned(),
            count: 1,
            unknown: "kyber",
        })
    };
    let card = Prize::Card(Shown {
        holocron: 1,
        tier: 3,
        rarity: &RARITIES[4],
        finish: &FINISHES[0],
        edition: "Alpha Edition".to_owned(),
        credits: 311,
        shards: 0,
        card: None,
        bonus: None,
    });
    for (elapsed, name, prize) in [
        (-0.4, "crate-stop", blade()),
        (0.9, "blade-arrives", blade()),
        (1.9, "blade-settled", blade()),
        (2.6, "card-turned", card),
    ] {
        if let Some(console) = gpu.console.as_mut() {
            console.preview_opening(Some(vec![prize]), elapsed, 3.1);
        }
        keep(&mut gpu, 2, &format!("fxhud-opening-{name}"), kept);
    }
}
