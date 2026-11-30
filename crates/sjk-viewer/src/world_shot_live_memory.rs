//! Host memory (not VRAM) across live local games, one map after another: hub report
//! #348 saw the client at 6 GB after start and 11 to 17 GB in play. Starts a local game
//! on each map `SJK_SHOT_MAPS` names (comma separated, default
//! `mp/ffa3,mp/duel6,academy6,mp/ffa5,mp/ffa3,mp/duel6`), with `SJK_MEMORY_BOTS` bots
//! (default 4), plays `SJK_PROFILE_FRAMES` frames (default 1200) on each and prints the
//! process's private bytes and working set after each, so memory a map leaves behind shows
//! as a rising floor. `SJK_SHOT_PRESET` picks a graphics preset, as in `live_map_cost`.
//! `SJK_MEMORY_BREAKDOWN` then says what dropping each part of the players' meshes frees,
//! after the first map (and stops there). The Rust heap is counted in release builds.
//!
//! Run: `JKA_GAME_DATA=<GameData> JKA_DEDICATED=<sjk-server> cargo test --release -p
//! sjk-viewer --bin sjk live_map_memory -- --ignored --test-threads=1 --nocapture`.

use super::graphics_reload::{step, until};
use super::*;

/// Counts the Rust heap's bytes in use, to tell it from what the graphics driver
/// commits (release test builds only: the debug ones count allocations with
/// `assert_no_alloc`).
#[cfg(not(debug_assertions))]
#[global_allocator]
static ALLOCATOR: sjk_gpu_memory::CountingAllocator = sjk_gpu_memory::CountingAllocator;

fn heap_bytes() -> u64 {
    #[cfg(not(debug_assertions))]
    return sjk_gpu_memory::CountingAllocator::in_use() as u64;
    #[cfg(debug_assertions)]
    0
}

fn mib(bytes: u64) -> u64 {
    bytes / (1024 * 1024)
}

fn print_memory(label: &str) {
    match sjk_gpu_memory::process() {
        Some(memory) => println!(
            "memory {label}: private {} MiB, working set {} MiB, peak {} MiB, Rust heap {} MiB, decoded images {} MiB",
            mib(memory.private),
            mib(memory.working_set),
            mib(memory.peak_working_set),
            mib(heap_bytes()),
            mib(crate::decoded_image_cache::held_bytes() as u64),
        ),
        None => println!("memory {label}: not readable here"),
    }
}

#[test]
#[ignore = "renders with the GPU, the installed game data named by JKA_GAME_DATA and a local sjk-server named by JKA_DEDICATED"]
fn live_map_memory() {
    on_big_stack(|| {
        let size = [1920, 1080];
        let maps = std::env::var("SJK_SHOT_MAPS")
            .unwrap_or_else(|_| "mp/ffa3,mp/duel6,academy6,mp/ffa5,mp/ffa3,mp/duel6".to_owned());
        let frames: usize = std::env::var("SJK_PROFILE_FRAMES")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(1200);
        let bots: usize = std::env::var("SJK_MEMORY_BOTS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(4);
        let mut cvars = vec![
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
        ];
        use crate::graphics_quality::{Level, preset_cvars};
        let level = match std::env::var("SJK_SHOT_PRESET").as_deref() {
            Ok("vanillaplus") => Level::VanillaPlus,
            Ok("low") => Level::SolarLow,
            Ok("medium") => Level::SolarMedium,
            Ok("high") => Level::SolarHigh,
            Ok("ultra") => Level::SolarUltra,
            _ => Level::Vanilla,
        };
        cvars.extend(preset_cvars(level));
        print_memory("before the client");
        let menu = menu::ClientMenu::new(true, String::new());
        let Some((mut gpu, _profile)) = open("maps/mp/duel6.bsp", size, Some(menu), &cvars) else {
            return;
        };
        let mut parked = crate::menu_world::Parked::new();
        for _ in 0..60 {
            step(&mut gpu, &mut parked, size);
        }
        print_memory("menu world");
        for map in maps.split(',').map(str::trim).filter(|map| !map.is_empty()) {
            gpu.start_local_game(crate::connection::local_server::HostSettings {
                map: map.to_owned(),
                gametype: "ffa",
                hostname: "SJK memory".into(),
                bots: [
                    "Jedi",
                    "Kyle",
                    "Luke",
                    "Tavion",
                    "Desann",
                    "Reborn",
                    "Alora",
                    "Cultist",
                    "Galak",
                    "Lannik",
                    "Rax",
                    "Shadowtrooper",
                    "Snowtrooper",
                    "Stormtrooper",
                    "Swamptrooper",
                    "Boba",
                    "Chiss",
                    "Gran",
                    "Noghri",
                    "Reelo",
                    "Rodian",
                    "Trandoshan",
                    "Tusken",
                    "Weequay",
                    "Chewbacca",
                    "Jan",
                    "Morgan",
                    "Rosh",
                    "Ugnaught",
                    "Prisoner",
                ]
                .iter()
                .cycle()
                .take(bots)
                .map(|bot| (*bot).to_owned())
                .collect(),
                bot_skill: 1,
                fraglimit: 0,
                timelimit: 0,
                capturelimit: 0,
                allow_lan: false,
                cheats: true,
                server_mod: crate::connection::local_server::BASE_SERVER_MOD,
            });
            until(&mut gpu, &mut parked, size, 240, "joined", |gpu| {
                gpu.live_map_installed && gpu.live_session.is_some()
            });
            print_memory(&format!("{map} joined"));
            let started = std::time::Instant::now();
            for frame in 1..=frames {
                step(&mut gpu, &mut parked, size);
                if frame % 1000 == 0 {
                    print_memory(&format!(
                        "{map} frame {frame} ({:.0} s)",
                        started.elapsed().as_secs_f64()
                    ));
                }
            }
            print_memory(&format!("{map} after {frames} frames"));
            // What one more copy of each loaded model's mesh would cost (each body and
            // limb copy held its own before #348).
            let meshes: Vec<_> = gpu
                .actor_meshes
                .iter()
                .map(|mesh| Arc::clone(&mesh.preview.mesh))
                .collect();
            let before = heap_bytes();
            let copies: Vec<sjk_model::Glm> = meshes.iter().map(|mesh| (**mesh).clone()).collect();
            println!(
                "{} actor meshes, {} of them body copies; a copy of each mesh: {} MiB",
                gpu.actor_meshes.len(),
                gpu.actor_meshes
                    .iter()
                    .filter(|mesh| mesh.corpse_pool)
                    .count(),
                mib(heap_bytes().saturating_sub(before))
            );
            drop(copies);
            if std::env::var_os("SJK_MEMORY_BREAKDOWN").is_some() {
                let glas: std::collections::HashSet<_> = gpu
                    .actor_meshes
                    .iter()
                    .map(|mesh| {
                        (
                            Arc::as_ptr(&mesh.preview.animation) as usize,
                            mesh.preview.animation.name.clone(),
                        )
                    })
                    .collect();
                println!("skeletons: {glas:?}");
                let pose: usize = gpu
                    .actor_meshes
                    .iter()
                    .map(|mesh| mesh.pose_vertices.capacity() * std::mem::size_of::<GpuVertex>())
                    .sum();
                println!(
                    "{} distinct skeletons, pose vertices {} MiB",
                    glas.len(),
                    mib(pose as u64)
                );
                let mut freed = |label: &str, drop_it: &mut dyn FnMut(&mut GpuState)| {
                    let before = heap_bytes();
                    drop_it(&mut gpu);
                    println!(
                        "dropping {label} frees {} MiB",
                        (before as i64 - heap_bytes() as i64) >> 20
                    );
                };
                freed(
                    "the meshes' sound prefetches and the gla cache",
                    &mut |gpu| {
                        for mesh in &mut gpu.actor_meshes {
                            mesh.preview.event_sounds = None;
                        }
                        gpu.clientinfo_watch.gla_cache = Default::default();
                    },
                );
                freed("the stock emotes", &mut |gpu| {
                    for mesh in &mut gpu.actor_meshes {
                        mesh.preview.stock_emotes = None;
                    }
                });
                freed("the rig poses, cosmetics and ragdolls", &mut |gpu| {
                    for mesh in &mut gpu.actor_meshes {
                        mesh.preview.rig_pose = Default::default();
                        mesh.cosmetics = Default::default();
                        mesh.ragdoll = Default::default();
                        mesh.gpu_palette = None;
                    }
                });
                freed("the pose vertices and draws", &mut |gpu| {
                    for mesh in &mut gpu.actor_meshes {
                        mesh.pose_vertices = Vec::new();
                        mesh.draws = Vec::new();
                        mesh.vertex_ranges = Vec::new();
                    }
                });
                freed("the animators", &mut |gpu| {
                    for mesh in &mut gpu.actor_meshes {
                        mesh.animator =
                            crate::actor_pose::storage(&mesh.preview.animation).expect("storage");
                    }
                });
                freed("the retained poses", &mut |gpu| {
                    for mesh in &mut gpu.actor_meshes {
                        mesh.retained_pose = Default::default();
                    }
                });
                freed("appended actor materials", &mut |gpu| {
                    gpu.clientinfo_watch.appended = Vec::new();
                });
                freed("the gla cache", &mut |gpu| {
                    gpu.clientinfo_watch.gla_cache = Default::default();
                });
                freed("body copies", &mut |gpu| {
                    gpu.actor_meshes.retain(|mesh| !mesh.corpse_pool);
                });
                freed("the other actor meshes", &mut |gpu| {
                    gpu.actor_meshes = Vec::new();
                });
                return;
            }
        }
    });
}
