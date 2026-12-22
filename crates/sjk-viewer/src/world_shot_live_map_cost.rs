//! Frame cost on a live local game of the map `SJK_SHOT_MAP` names (`mp/ffa3` by default,
//! without `maps/` or `.bsp`): its server (named by `JKA_DEDICATED`) runs the map's effects,
//! movers and speakers, so the cost includes what a static world shot leaves out. Prints
//! each GPU section's median and the host phases' means over `SJK_PROFILE_FRAMES` (600)
//! frames, under `SJK_SHOT_CVARS`. `SJK_COST_SIZE` sets the window (default 1920x1080), `SJK_SHOT_PRESET`
//! a graphics preset (`vanilla`, `vanillaplus`, `low` .. `ultra`), `SJK_VIEWPOS` (`x y z yaw`)
//! where the player stands, in noclip. `SJK_COST_BOTS` fills the server with that many bots
//! (none by default), `SJK_COST_MODEL` draws every player with that model (`cg_forceModel`),
//! `SJK_COST_HOST_ONLY` skips the GPU sections and their wait after every frame, and the
//! release test build also prints the Rust heap's allocator calls a frame.
//!
//! Run: `JKA_GAME_DATA=<GameData> JKA_DEDICATED=<sjk-server> cargo test --release -p
//! sjk-viewer --bin sjk live_map_cost -- --ignored --test-threads=1 --nocapture`.

use super::dynamic_light_cost::section_medians;
use super::graphics_reload::{step, until};
use super::*;

/// Allocator calls so far, counted in release test builds only.
fn heap_calls() -> usize {
    #[cfg(not(debug_assertions))]
    return sjk_gpu_memory::CountingAllocator::calls();
    #[cfg(debug_assertions)]
    0
}

#[test]
#[ignore = "renders with the GPU, the installed game data named by JKA_GAME_DATA and a local sjk-server named by JKA_DEDICATED"]
fn live_map_cost() {
    on_big_stack(|| {
        let size = std::env::var("SJK_COST_SIZE")
            .ok()
            .and_then(|size| {
                let (w, h) = size.split_once('x')?;
                Some([w.parse().ok()?, h.parse().ok()?])
            })
            .unwrap_or([1920, 1080]);
        let map = std::env::var("SJK_SHOT_MAP").unwrap_or_else(|_| "mp/ffa3".to_owned());
        let frames: usize = std::env::var("SJK_PROFILE_FRAMES")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(600);
        let menu = menu::ClientMenu::new(true, String::new());
        let mut cvars = vec![
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
        ];
        // `SJK_SHOT_PRESET`: vanilla, vanillaplus, low, medium, high or ultra.
        use crate::graphics_quality::{Level, preset_cvars};
        let level = match std::env::var("SJK_SHOT_PRESET").as_deref() {
            Ok("vanilla") => Some(Level::Vanilla),
            Ok("vanillaplus") => Some(Level::VanillaPlus),
            Ok("low") => Some(Level::SolarLow),
            Ok("medium") => Some(Level::SolarMedium),
            Ok("high") => Some(Level::SolarHigh),
            Ok("ultra") => Some(Level::SolarUltra),
            _ => None,
        };
        if let Some(level) = level {
            cvars.extend(preset_cvars(level));
        }
        let bots: usize = std::env::var("SJK_COST_BOTS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        let worn = std::env::var("SJK_COST_MODEL").ok();
        if let Some(model) = &worn {
            cvars.extend([("model", model.as_str()), ("cg_forceModel", "1")]);
        }
        let Some((mut gpu, _profile)) = open("maps/mp/duel6.bsp", size, Some(menu), &cvars) else {
            return;
        };
        let mut parked = crate::menu_world::Parked::new();
        gpu.start_local_game(crate::connection::local_server::HostSettings {
            map: map.clone(),
            gametype: "ffa",
            hostname: "SJK map cost".into(),
            bots: super::live_memory::bot_names(bots),
            bot_skill: 1,
            fraglimit: 0,
            timelimit: 0,
            capturelimit: 0,
            allow_lan: false,
            cheats: true,
            server_mod: crate::connection::local_server::BASE_SERVER_MOD,
        });
        until(&mut gpu, &mut parked, size, 180, "joined", |gpu| {
            gpu.live_map_installed && gpu.live_session.is_some()
        });
        // `SJK_VIEWPOS` (`x y z yaw`): stand there in noclip, e.g. in a map's void where
        // a server places its `misc_bsp` arenas.
        if let Ok(position) = std::env::var("SJK_VIEWPOS") {
            // The command's angles are the camera's: turn it too.
            if let Some(yaw) = position
                .split_whitespace()
                .nth(3)
                .and_then(|yaw| yaw.parse::<f32>().ok())
            {
                gpu.camera_yaw = yaw.to_radians();
                gpu.camera_pitch = 0.0;
            }
            for command in ["noclip".to_owned(), format!("setviewpos {position}")] {
                gpu.console
                    .as_mut()
                    .expect("a console")
                    .queue_command(&command)
                    .expect("the command queues");
                for _ in 0..30 {
                    step(&mut gpu, &mut parked, size);
                }
            }
        }
        // Let the map's effects start and pipelines settle.
        for _ in 0..600 {
            step(&mut gpu, &mut parked, size);
        }
        let mut sections: Vec<(&'static str, Vec<f32>)> = Vec::new();
        let mut hosts = Vec::with_capacity(frames);
        let (cpu_start, wall_start) = (
            sjk_gpu_memory::process_cpu_seconds().unwrap_or(0.0),
            std::time::Instant::now(),
        );
        let calls_start = heap_calls();
        let host_only = std::env::var_os("SJK_COST_HOST_ONLY").is_some();
        for _ in 0..frames {
            if host_only {
                let _ = gpu.render(&mut None);
                hosts.push(gpu.frame_pacer.last);
                continue;
            }
            for (name, ms) in section_medians(&mut gpu, 1) {
                match sections.iter_mut().find(|(seen, _)| *seen == name) {
                    Some((_, values)) => values.push(ms),
                    None => sections.push((name, vec![ms])),
                }
            }
            hosts.push(gpu.frame_pacer.last);
        }
        let calls = heap_calls() - calls_start;
        let tag = std::env::var("SJK_SHOT_TAG").unwrap_or_else(|_| "live".to_owned());
        if let Some(list) = gpu.world_materials.direct_lamp_list() {
            // The header: three dispatch sizes, then the count of uncached receivers.
            let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("direct-lamp count readback"),
                size: 16,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(list, 0, &readback, 0, 16);
            gpu.queue.submit([encoder.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |result| result.expect("map the count"));
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            let words: Vec<u32> =
                bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped")).to_vec();
            let pixels = (size[0] / 2) * (size[1] / 2);
            println!(
                "{tag} direct-lamp receivers: {} of {pixels} light texels ({:.1} %)",
                words[3],
                100.0 * f64::from(words[3]) / f64::from(pixels)
            );
        }
        let (cpu, wall) = (
            sjk_gpu_memory::process_cpu_seconds().unwrap_or(0.0) - cpu_start,
            wall_start.elapsed().as_secs_f64(),
        );
        println!(
            "{tag} process CPU: {cpu:.2} s over {wall:.2} s, {:.2} cores busy, {:.2} ms a frame",
            cpu / wall,
            cpu * 1000.0 / frames as f64
        );
        if let Some(texture) = gpu.headless_frame.as_ref() {
            std::fs::create_dir_all(directory()).expect("the shot directory");
            let path = directory().join(format!("live-cost-{tag}.png"));
            read_back(&gpu.device, &gpu.queue, texture)
                .save(&path)
                .expect("write the shot");
            println!("{}", path.display());
        }
        println!("{tag} on {map}, {frames} frames, GPU section medians (ms):");
        for (name, mut values) in sections {
            values.sort_by(f32::total_cmp);
            let median = values[values.len() / 2];
            let p99 = values[values.len() * 99 / 100];
            if median >= 0.02 || name == "total" {
                println!("  {name:<28} {median:7.3}   p99 {p99:7.3}");
            }
        }
        let mut work: Vec<f64> = hosts.iter().map(|sample| sample.work).collect();
        work.sort_by(f64::total_cmp);
        println!(
            "{tag} host work ms: mean {:.3}, median {:.3}, p99 {:.3}, max {:.3}",
            work.iter().sum::<f64>() / work.len() as f64,
            work[work.len() / 2],
            work[work.len() * 99 / 100],
            work[work.len() - 1]
        );
        println!(
            "{tag} {} players, {} actor meshes, {:.1} allocator calls a frame (every thread)",
            bots + 1,
            gpu.actor_meshes.len(),
            calls as f64 / frames as f64
        );
        let names = frame_pacing::budget::NAMES;
        // The slowest frames' own phases: what a spike is made of.
        let mut worst: Vec<_> = hosts.iter().collect();
        worst.sort_by(|a, b| b.work.total_cmp(&a.work));
        for sample in worst.iter().take(5) {
            let mut phases: Vec<_> = names.iter().zip(sample.phases).collect();
            phases.sort_by(|a, b| b.1.total_cmp(&a.1));
            let top: Vec<String> = phases
                .iter()
                .take(4)
                .map(|(name, ms)| format!("{name}={ms:.2}"))
                .collect();
            println!("{tag} slow frame {:.2} ms: {}", sample.work, top.join(" "));
        }
        let mut means = [0.0; frame_pacing::budget::NAMES.len()];
        for sample in &hosts {
            for (mean, value) in means.iter_mut().zip(sample.phases) {
                *mean += value / hosts.len() as f64;
            }
        }
        for (name, value) in names.iter().zip(means) {
            if value >= 0.05 {
                println!("  {name:<32} {value:.3}");
            }
        }
    });
}
