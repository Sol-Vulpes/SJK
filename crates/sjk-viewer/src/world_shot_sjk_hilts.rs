//! World shots of the SJK hilts (`crate::sjk_hilts`), Anduril's first: on the menus' stage in
//! the model's hand, and on a local game of duel6 (its server named by `JKA_DEDICATED`): on
//! the belt, as the blade comes out, whole, with another blade, over two sabers and thrown.
//! Off-screen renders, ignored like the other world shots; `SJK_TEST_PACKS` names a folder
//! with the hub's packs (`sjk_hilts.pk3`, `sjk_skins.pk3`).
//!
//! Run: `JKA_GAME_DATA=<GameData> JKA_DEDICATED=<sjk-server> SJK_TEST_PACKS=<packs> cargo
//! test -p sjk-viewer sjk_hilts_on -- --ignored --nocapture`; the pictures are in
//! `target/world-shots`.

use super::graphics_reload::{step, until};
use super::*;
use std::time::{Duration, Instant};

const HILT: (&str, &str) = (crate::sjk_hilts::CVAR, "hilt_anduril");

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn sjk_hilts_on_the_stage() {
    on_big_stack(|| {
        super::saber_skins::mount_test_packs();
        let mut shots = Vec::new();
        for skin in ["saber_anduril", "", "saber_sun"] {
            let menu = menu::ClientMenu::new(true, String::new());
            let cvars = [
                ("ui_menuStyle", "sjk"),
                (crate::settings::quick::HIDE_CVAR, "1"),
                (crate::unlockables::SABER_SKIN_CVAR, skin),
                HILT,
            ];
            let Some((mut gpu, _profile)) =
                open("maps/mp/duel6.bsp", [1920, 1080], Some(menu), &cvars)
            else {
                return;
            };
            gpu.looks.shot_owns_unlocks = true;
            let _ = frame(&mut gpu, 4);
            if let (Some(menu), Some(console)) = (gpu.client_menu.as_mut(), gpu.console.as_ref()) {
                menu.open_player(console, crate::player_menu::ReturnTarget::MainMenu);
            }
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(8) {
                let _ = frame(&mut gpu, 10);
            }
            gpu.ui_epoch -= Duration::from_millis(3_000);
            shots.push(frame(&mut gpu, 8));
        }
        println!("{}", sheet(&shots, 1, 1920, "sjk-hilts-stage").display());
    });
}

/// The player's saber names in the match, as drawn.
fn names(gpu: &GpuState) -> [Option<String>; 2] {
    let me = gpu
        .live_session
        .as_ref()
        .map(|session| session.game_state().client_num)
        .unwrap_or_default();
    gpu.actor_meshes
        .iter()
        .find(|mesh| !mesh.corpse_pool && mesh.entity_id == Some(EntityId::new(me as u64 + 1)))
        .map(|mesh| mesh.saber_names.clone())
        .unwrap_or_default()
}

#[test]
#[ignore = "renders with the GPU, the installed game data named by JKA_GAME_DATA and a local sjk-server named by JKA_DEDICATED"]
fn sjk_hilts_on_a_server() {
    on_big_stack(|| {
        let size = [1920, 1080];
        super::saber_skins::mount_test_packs();
        let menu = menu::ClientMenu::new(true, String::new());
        let cvars = [
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
            (crate::unlockables::SABER_SKIN_CVAR, "saber_anduril"),
            ("cg_thirdPersonRange", "60"),
            ("cg_thirdPersonAngle", "150"),
            ("cg_thirdPersonVertOffset", "-14"),
            ("cg_draw2D", "0"),
            HILT,
        ];
        let Some((mut gpu, _profile)) = open("maps/mp/duel6.bsp", size, Some(menu), &cvars) else {
            return;
        };
        gpu.looks.shot_owns_unlocks = true;
        let mut parked = crate::menu_world::Parked::new();
        gpu.start_local_game(crate::connection::local_server::HostSettings {
            map: "mp/duel6".into(),
            gametype: "ffa",
            hostname: "SJK hilts".into(),
            bots: Vec::new(),
            bot_skill: 1,
            fraglimit: 0,
            timelimit: 0,
            capturelimit: 0,
            allow_lan: false,
            cheats: true,
            server_mod: crate::connection::local_server::BASE_SERVER_MOD,
        });
        until(&mut gpu, &mut parked, size, 120, "joined duel6", |gpu| {
            gpu.live_map_installed && gpu.live_session.is_some()
        });
        gpu.looks.shot_owns_unlocks = true;
        until(&mut gpu, &mut parked, size, 30, "the hilt worn", |gpu| {
            names(gpu)[0]
                .as_deref()
                .is_some_and(|name| name.ends_with("+hilt_anduril"))
        });
        let queue = |gpu: &mut GpuState, command: &str| {
            gpu.console
                .as_mut()
                .expect("a console")
                .queue_command(command)
                .expect("the command queues");
        };
        let mut wait = |gpu: &mut GpuState, millis: u64| {
            let started = Instant::now();
            while started.elapsed() < Duration::from_millis(millis) {
                step(gpu, &mut parked, size);
            }
        };
        wait(&mut gpu, 6_000);
        let mut shots = vec![frame(&mut gpu, 2)];
        // Out: the hilt alone; lit again: its shards join, then it is steel.
        queue(&mut gpu, "sv_saberswitch");
        wait(&mut gpu, 1_500);
        shots.push(frame(&mut gpu, 2));
        queue(&mut gpu, "sv_saberswitch");
        for millis in [450, 350, 500, 900] {
            wait(&mut gpu, millis);
            shots.push(frame(&mut gpu, 1));
        }
        // A swing, then thrown.
        queue(&mut gpu, "+attack");
        for _ in 0..3 {
            wait(&mut gpu, 220);
            shots.push(frame(&mut gpu, 1));
        }
        queue(&mut gpu, "-attack");
        wait(&mut gpu, 1_500);
        queue(&mut gpu, "+altattack");
        for _ in 0..3 {
            wait(&mut gpu, 260);
            shots.push(frame(&mut gpu, 1));
        }
        queue(&mut gpu, "-altattack");
        wait(&mut gpu, 2_500);
        // Another blade out of the same guard, then the stock one.
        for skin in ["saber_sun", ""] {
            queue(
                &mut gpu,
                &format!("set {} \"{skin}\"", crate::unlockables::SABER_SKIN_CVAR),
            );
            wait(&mut gpu, 2_500);
            shots.push(frame(&mut gpu, 1));
        }
        println!("{}", sheet(&shots, 3, 1920, "sjk-hilts-match").display());
        // Off, the saber the player chose in the game.
        queue(&mut gpu, &format!("set {} 0", crate::sjk_hilts::SHOW_CVAR));
        until(&mut gpu, &mut parked, size, 10, "the hilt off", |gpu| {
            names(gpu)
                .iter()
                .flatten()
                .all(|name| crate::sjk_hilts::split(name).is_none())
        });
    });
}
