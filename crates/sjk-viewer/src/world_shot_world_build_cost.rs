//! What a map change or a join waits for: each map of `SJK_SHOT_MAPS` (comma separated,
//! default `mp/duel6,mp/ffa3,t2_rogue`) loaded and built as the map loader and the world
//! installer do, `SJK_BUILD_ROUNDS` times (default 5), on one context, with
//! `SJK_SHOT_CVARS`. Each world is dropped before the next is built, as the unloaded map
//! is. Prints the median of the mount, the shader scripts with the map, and the world's
//! build; the build's phases go to the log (`world load phase ...`). Ignored like the
//! other world shots: it needs a GPU adapter and the installed game data named by
//! `JKA_GAME_DATA`; `SJK_TEST_PACKS` mounts the hub's packs too.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test --release -p sjk-viewer --bin sjk
//! world_build_cost -- --ignored --test-threads=1 --nocapture`.

use super::*;
use std::time::Instant;

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn world_build_cost() {
    on_big_stack(|| {
        super::saber_skins::mount_test_packs();
        let maps = std::env::var("SJK_SHOT_MAPS")
            .unwrap_or_else(|_| "mp/duel6,mp/ffa3,t2_rogue".to_owned());
        let rounds: usize = std::env::var("SJK_BUILD_ROUNDS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(5);
        let screen = [1920, 1080];
        let Some((gpu, _profile)) = open("maps/mp/duel6.bsp", screen, None, &[]) else {
            return;
        };
        let context = Arc::clone(&gpu.context);
        drop(gpu);
        let ms = |since: Instant| since.elapsed().as_secs_f64() * 1e3;
        for map in maps.split(',').map(str::trim).filter(|map| !map.is_empty()) {
            let (mut mounts, mut loads, mut builds) = (Vec::new(), Vec::new(), Vec::new());
            for _ in 0..rounds {
                let game_data = PathBuf::from(std::env::var_os("JKA_GAME_DATA").expect("set"));
                let started = Instant::now();
                let vfs = assets::mount_game_data(&game_data).expect("the mounts");
                mounts.push(ms(started));
                let started = Instant::now();
                let bsp =
                    assets::load_bsp_from_vfs(&vfs, &format!("maps/{map}.bsp")).expect("the map");
                let scene =
                    StaticWorld::build(&bsp, MeshBuildOptions::default().with_sky_surfaces())
                        .expect("the map's meshes");
                let shaders = assets::load_shaders(&vfs);
                loads.push(ms(started));
                let (camera_origin, camera_yaw) = assets::initial_camera(&bsp).expect("a camera");
                let bounds = bsp.render().models()[0].clone();
                let input = GpuWorldInput {
                    scene,
                    bsp,
                    vfs: Arc::new(vfs),
                    shaders,
                    world_minimums: bounds.minimums,
                    world_maximums: bounds.maximums,
                    camera_origin,
                    camera_yaw,
                    player_preview: None,
                    live_session: None,
                    demo_session: None,
                    build_game_state: None,
                    build_snapshot: None,
                    console: None,
                    client_menu: None,
                    game_data,
                    connect_timeline: None,
                    game_fonts: false,
                    completed_map_changes: 0,
                    remap_mode: None,
                };
                let started = Instant::now();
                let world = pollster::block_on(GpuState::new_with_context(
                    Arc::clone(&context),
                    screen,
                    input,
                    None,
                ))
                .expect("the world is built");
                builds.push(ms(started));
                drop(world);
                let _ = context.device.poll(wgpu::PollType::wait_indefinitely());
            }
            println!(
                "{map}: mount {:.0} ms, map and scripts {:.0} ms, world build {:.0} ms \
                 (medians of {rounds}; builds {builds:.0?})",
                median(mounts),
                median(loads),
                median(builds.clone()),
            );
        }
    });
}
