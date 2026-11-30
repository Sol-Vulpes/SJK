//! Frame cost inside a server's BSP instance (`misc_bsp`, codemp `SP_misc_bsp`) placed in
//! a map's void, as JoF places `academy2` (hub #351: "game slows in the academy of
//! FFA1"). The client is built as a session with the instance would build it: the
//! sub-BSP named in `CS_BSP_MODELS` is appended at load ([`crate::bsp_instances`]) and
//! drawn as a mover at `SJK_INSTANCE_ORIGIN` (`x,y,z`, default 12000,0,0). The camera
//! stands at the sub-BSP's `info_player_start`, then turns round in 8 steps; each view
//! prints its GPU section medians and host work.
//!
//! `SJK_SHOT_MAP` names the main map (`maps/mp/ffa1.bsp`), `SJK_INSTANCE` the sub-BSP
//! (`academy2`), `SJK_SHOT_PRESET` a graphics preset as `live_map_cost` reads it.
//! Ignored like the other world shots.

use super::dynamic_light_cost::section_medians;
use super::*;

const CS_BSP_MODELS: usize = 1612;

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn bsp_instance_cost() {
    on_big_stack(|| {
        let map = std::env::var("SJK_SHOT_MAP").unwrap_or_else(|_| "maps/mp/ffa1.bsp".into());
        let sub = std::env::var("SJK_INSTANCE").unwrap_or_else(|_| "academy2".into());
        let origin: [f32; 3] = std::env::var("SJK_INSTANCE_ORIGIN")
            .ok()
            .and_then(|text| {
                let v: Vec<f32> = text
                    .split(',')
                    .filter_map(|v| v.trim().parse().ok())
                    .collect();
                v.try_into().ok()
            })
            .unwrap_or([12000.0, 0.0, 0.0]);
        let size = std::env::var("SJK_COST_SIZE")
            .ok()
            .and_then(|size| {
                let (w, h) = size.split_once('x')?;
                Some([w.parse().ok()?, h.parse().ok()?])
            })
            .unwrap_or([1920, 1080]);
        use crate::graphics_quality::{Level, preset_cvars};
        let level = match std::env::var("SJK_SHOT_PRESET").as_deref() {
            Ok("vanillaplus") => Level::VanillaPlus,
            Ok("low") => Level::SolarLow,
            Ok("medium") => Level::SolarMedium,
            Ok("high") => Level::SolarHigh,
            Ok("ultra") => Level::SolarUltra,
            _ => Level::Vanilla,
        };
        let cvars = preset_cvars(level);
        let (mut input, _profile) = world_input(&map, None, &cvars);
        let mut game = sjk_protocol::GameState::empty_local(0);
        game.replace_config_string(CS_BSP_MODELS + 1, format!("#{sub}").into_bytes())
            .expect("the sub-BSP config string");
        input.build_game_state = Some(game);
        let main_models = input.bsp.render().models().len();
        // The sub-BSP's own start, moved to where the instance stands.
        let sub_bsp =
            assets::load_bsp_from_vfs(&input.vfs, &format!("maps/{sub}.bsp")).expect("the sub-BSP");
        let mut gpu = match pollster::block_on(GpuState::new_for_target(None, size, input)) {
            Ok(gpu) => gpu,
            Err(error) => {
                eprintln!("no windowless GPU state ({error}); skipped");
                return;
            }
        };
        gpu.is_menu_world = false;
        attach_target(&mut gpu, size);
        let instance_model = main_models;
        let (start, yaw) = assets::initial_camera(&sub_bsp).expect("a start in the sub-BSP");
        let eye = [
            start[0] + origin[0],
            start[1] + origin[1],
            start[2] + origin[2] + 40.0,
        ];
        let tag = std::env::var("SJK_SHOT_TAG").unwrap_or_else(|_| "instance".to_owned());
        let measure = |gpu: &mut GpuState, label: &str| {
            let medians = section_medians(gpu, 120);
            let line: Vec<String> = medians
                .iter()
                .filter(|(_, ms)| *ms >= 0.02)
                .map(|(name, ms)| format!("{name}={ms:.3}"))
                .collect();
            let mut work = Vec::new();
            let mut worst = gpu.frame_pacer.last;
            for _ in 0..120 {
                let _ = gpu.render(&mut None);
                work.push(gpu.frame_pacer.last.work);
                if gpu.frame_pacer.last.work > worst.work {
                    worst = gpu.frame_pacer.last;
                }
            }
            work.sort_by(f64::total_cmp);
            println!(
                "{tag} {label}: host median {:.3} p99 {:.3} | {}",
                work[work.len() / 2],
                work[work.len() * 99 / 100],
                line.join(" ")
            );
            let names = crate::frame_pacing::budget::NAMES;
            let phases = worst.phases;
            let mut top: Vec<_> = names.iter().zip(phases).collect();
            top.sort_by(|a, b| b.1.total_cmp(&a.1));
            let top: Vec<String> = top
                .iter()
                .take(5)
                .map(|(name, ms)| format!("{name}={ms:.2}"))
                .collect();
            println!("{tag} {label}: slowest frame phases {}", top.join(" "));
        };
        MOVERS_PINNED.with(|pinned| pinned.set(true));
        gpu.movers = vec![crate::movers::Presented {
            entity_number: 300,
            model_index: instance_model,
            origin,
            angles: [0.; 3],
            rotation: [0., 0., 0., 1.],
            visible: true,
        }];
        aim(&mut gpu, eye, yaw.to_degrees(), 0.0);
        let _ = frame(&mut gpu, 300);
        let mut images = Vec::new();
        for step in 0..8 {
            let turn = yaw.to_degrees() + step as f32 * 45.0;
            aim(&mut gpu, eye, turn, 0.0);
            let _ = frame(&mut gpu, 20);
            measure(&mut gpu, &format!("view {step} yaw {turn:.0}"));
            images.push(frame(&mut gpu, 1));
        }
        println!(
            "{}",
            sheet(&images, 4, 480, &format!("bsp-instance-{tag}")).display()
        );
    });
}
