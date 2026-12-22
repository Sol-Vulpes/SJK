//! World shots of the SJK hilts (`crate::sjk_hilts`), Anduril's first: on the menus' stage in
//! the model's hand, and on a local game of duel6 (its server named by `JKA_DEDICATED`): on
//! the belt, as the blade comes out, whole, with another blade, over two sabers and thrown.
//! Off-screen renders, ignored like the other world shots; `SJK_TEST_PACKS` names a folder
//! with the hub's packs (`sjk_hilts.pk3`, `sjk_skins.pk3`).
//!
//! Run: `JKA_GAME_DATA=<GameData> JKA_DEDICATED=<sjk-server> SJK_TEST_PACKS=<packs> cargo
//! test -p sjk-viewer sjk_hilts_on -- --ignored --nocapture`; the pictures are in
//! `target/world-shots`. `SJK_SHOT_HILT` names another hilt of the catalogue
//! (`hilt_vibroblade`), shown with its own blade.

use super::graphics_reload::{step, until};
use super::*;
use std::time::{Duration, Instant};

/// The hilt the shots show: Anduril's, or the one `SJK_SHOT_HILT` names.
fn hilt() -> &'static crate::sjk_hilts::SjkHilt {
    let id = std::env::var("SJK_SHOT_HILT").unwrap_or_else(|_| "hilt_anduril".into());
    crate::sjk_hilts::get(&id).expect("a hilt of the catalogue")
}

/// The name of a shot's picture: `name`, and which hilt when it is not Anduril's.
fn picture(name: &str) -> String {
    match hilt().id {
        "hilt_anduril" => name.to_owned(),
        id => format!("{name}-{}", id.trim_start_matches("hilt_")),
    }
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn sjk_hilts_on_the_stage() {
    on_big_stack(|| {
        super::saber_skins::mount_test_packs();
        let mut shots = Vec::new();
        let own = hilt().steel_skin.unwrap_or_default();
        for skin in [own, "", "saber_sun"] {
            let menu = menu::ClientMenu::new(true, String::new());
            let cvars = [
                ("ui_menuStyle", "sjk"),
                (crate::settings::quick::HIDE_CVAR, "1"),
                (crate::unlockables::SABER_SKIN_CVAR, skin),
                (crate::sjk_hilts::CVAR, hilt().id),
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
        println!(
            "{}",
            sheet(&shots, 1, 1920, &picture("sjk-hilts-stage")).display()
        );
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
            (
                crate::unlockables::SABER_SKIN_CVAR,
                hilt().steel_skin.unwrap_or_default(),
            ),
            ("cg_thirdPersonRange", "60"),
            ("cg_thirdPersonAngle", "150"),
            ("cg_thirdPersonVertOffset", "-14"),
            ("cg_draw2D", "0"),
            (crate::sjk_hilts::CVAR, hilt().id),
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
                .and_then(crate::sjk_hilts::split)
                .is_some_and(|(_, worn)| worn == hilt())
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
        println!(
            "{}",
            sheet(&shots, 3, 1920, &picture("sjk-hilts-match")).display()
        );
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

/// Every whole sword of the catalogue but Anduril, close by, in one local game: from three
/// sides, swung, as it is lit, and its blade on the game's own hilt (`sjk-hilts-close-<name>`).
#[test]
#[ignore = "renders with the GPU, the installed game data named by JKA_GAME_DATA and a local sjk-server named by JKA_DEDICATED"]
fn sjk_hilts_up_close() {
    on_big_stack(|| {
        let size = [1600, 1200];
        super::saber_skins::mount_test_packs();
        let menu = menu::ClientMenu::new(true, String::new());
        let cvars = [
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
            ("cg_thirdPersonRange", "70"),
            ("cg_thirdPersonVertOffset", "-8"),
            ("cg_fov", "50"),
            ("cg_draw2D", "0"),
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
        for hilt in crate::sjk_hilts::CATALOGUE.iter().skip(1) {
            let skin = hilt.steel_skin.unwrap_or_default();
            let before = gpu.saber_gpu.signatures_built().0;
            queue(
                &mut gpu,
                &format!("set {} {}", crate::sjk_hilts::CVAR, hilt.id),
            );
            queue(
                &mut gpu,
                &format!("set {} {skin}", crate::unlockables::SABER_SKIN_CVAR),
            );
            wait(&mut gpu, 3_000);
            // Its blade is drawn plain while its shader compiles.
            let started = Instant::now();
            while gpu.saber_gpu.signatures_built().0 <= before
                && started.elapsed() < Duration::from_secs(60)
            {
                wait(&mut gpu, 250);
            }
            let mut shots = Vec::new();
            for angle in [150, 100, 15] {
                queue(&mut gpu, &format!("set cg_thirdPersonAngle {angle}"));
                wait(&mut gpu, 700);
                shots.push(frame(&mut gpu, 1));
            }
            queue(&mut gpu, "set cg_thirdPersonAngle 150");
            wait(&mut gpu, 300);
            queue(&mut gpu, "+attack");
            wait(&mut gpu, 330);
            shots.push(frame(&mut gpu, 1));
            queue(&mut gpu, "-attack");
            wait(&mut gpu, 1_500);
            queue(&mut gpu, "sv_saberswitch");
            wait(&mut gpu, 1_500);
            queue(&mut gpu, "sv_saberswitch");
            for millis in [300, 180, 250, 700] {
                wait(&mut gpu, millis);
                shots.push(frame(&mut gpu, 1));
            }
            // The same blade out of the hilt the player chose in the game.
            queue(&mut gpu, &format!("set {} \"\"", crate::sjk_hilts::CVAR));
            wait(&mut gpu, 2_500);
            shots.push(frame(&mut gpu, 1));
            let name = format!("sjk-hilts-close-{}", hilt.id.trim_start_matches("hilt_"));
            println!("{}", sheet(&shots, 4, 1600, &name).display());
        }
    });
}

/// A sword as it is carried (`crate::sword_carry`), the one `SJK_SHOT_HILT` names: held from
/// the front, the side and behind, running, in three cuts, put away and on the back from both
/// sides, beside another weapon, and drawn (`sword-carry-<name>`).
#[test]
#[ignore = "renders with the GPU, the installed game data named by JKA_GAME_DATA and a local sjk-server named by JKA_DEDICATED"]
fn swords_are_carried() {
    on_big_stack(|| {
        let size = [1200, 1000];
        super::saber_skins::mount_test_packs();
        let menu = menu::ClientMenu::new(true, String::new());
        let cvars = [
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
            ("cg_thirdPersonRange", "85"),
            ("cg_thirdPersonVertOffset", "-4"),
            ("cg_fov", "50"),
            ("cg_draw2D", "0"),
            (crate::sjk_hilts::CVAR, hilt().id),
            (
                crate::unlockables::SABER_SKIN_CVAR,
                hilt().steel_skin.unwrap_or_default(),
            ),
        ];
        let Some((mut gpu, _profile)) = open("maps/mp/duel6.bsp", size, Some(menu), &cvars) else {
            return;
        };
        gpu.looks.shot_owns_unlocks = true;
        let mut parked = crate::menu_world::Parked::new();
        gpu.start_local_game(crate::connection::local_server::HostSettings {
            map: "mp/duel6".into(),
            gametype: "ffa",
            hostname: "SJK swords".into(),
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
        let mut wait = |gpu: &mut GpuState, millis: u64| {
            let started = Instant::now();
            while started.elapsed() < Duration::from_millis(millis) {
                step(gpu, &mut parked, size);
            }
        };
        wait(&mut gpu, 3_000);
        let started = Instant::now();
        while gpu.saber_gpu.signatures_built().0 == 0 && started.elapsed().as_secs() < 60 {
            wait(&mut gpu, 250);
        }
        let mut shots = Vec::new();
        // What is asked, how long after it the picture is, and from which side.
        let steps: &[(&str, u64)] = &[
            ("set cg_thirdPersonAngle 160", 500),
            ("set cg_thirdPersonAngle 90", 500),
            ("set cg_thirdPersonAngle 270", 500),
            ("set cg_thirdPersonAngle 20", 500),
            ("set cg_thirdPersonAngle 120;+forward", 600),
            ("-forward;set cg_thirdPersonAngle 160;+attack", 200),
            ("", 200),
            ("", 200),
            ("", 200),
            ("-attack", 0),
            ("", 1_500),
            // Put away, seen from behind; then all round.
            ("set cg_thirdPersonAngle 40;sv_saberswitch", 90),
            ("", 90),
            ("", 130),
            ("", 900),
            ("set cg_thirdPersonAngle 0", 400),
            ("set cg_thirdPersonAngle 90", 400),
            ("set cg_thirdPersonAngle 160", 400),
            ("set cg_thirdPersonAngle 0;set cg_swordCarry back_left", 400),
            ("set cg_swordCarry low", 400),
            ("set cg_thirdPersonAngle 90", 400),
            ("set cg_thirdPersonAngle 0;set cg_swordCarry hip", 400),
            ("set cg_thirdPersonAngle 270", 400),
            ("set cg_swordCarry back", 0),
            ("set cg_thirdPersonAngle 40;+forward", 500),
            ("-forward;give all;weapon 4", 1_300),
            ("weapon 1", 1_500),
            // Drawn.
            ("sv_saberswitch", 60),
            ("", 70),
            ("", 70),
            ("", 90),
            ("", 400),
        ];
        for (commands, millis) in steps {
            for command in commands.split(';').filter(|command| !command.is_empty()) {
                gpu.console
                    .as_mut()
                    .expect("a console")
                    .queue_command(command)
                    .expect("the command queues");
            }
            if *millis > 0 {
                wait(&mut gpu, *millis);
                shots.push(frame(&mut gpu, 1));
            }
        }
        let name = format!("sword-carry-{}", hilt().id.trim_start_matches("hilt_"));
        println!("{}", sheet(&shots, 5, 1200, &name).display());
    });
}
