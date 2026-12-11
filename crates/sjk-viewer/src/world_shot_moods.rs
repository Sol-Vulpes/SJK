//! World shots of the colour moods (`r_colorMood`,
//! [`crate::frame_target::aa::color::grade`]) and the tone curves (`r_toneCurve`): a map
//! from its start under each, then 21 sampled frames' GPU times ([`crate::gpu_phases`],
//! printed with `SJK_GPU_PHASES=1`). Off-screen renders (no game window), ignored like the
//! other world shots: they need a GPU adapter and the installed game data named by
//! `JKA_GAME_DATA`.
//!
//! Run: `JKA_GAME_DATA=<GameData> cargo test --release -p sjk-viewer mood_shots --
//! --ignored --test-threads=1 --nocapture`; the pictures are in `target/world-shots`,
//! named `mood-<number>` and `curve-<number>`. `SJK_MOOD_MAP` names another map (default
//! `maps/mp/ffa3.bsp`).

use super::*;
use crate::frame_target::aa::color::grade::{CHOICES, MOOD_CVAR};

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn mood_shots() {
    on_big_stack(|| {
        let map = std::env::var("SJK_MOOD_MAP").unwrap_or_else(|_| "maps/mp/ffa3.bsp".to_owned());
        std::fs::create_dir_all(directory()).expect("the shot directory");
        let moods = CHOICES.iter().map(|value| ("mood", MOOD_CVAR, *value));
        let curves = ["1", "2"].map(|value| ("curve", "r_toneCurve", value));
        for (name, cvar, value) in moods.chain(curves) {
            let Some((mut gpu, _profile)) = open(&map, [1920, 1080], None, &[(cvar, value)]) else {
                return;
            };
            let image = frame(&mut gpu, 40);
            let path = directory().join(format!("{name}-{value}.png"));
            image.save(&path).expect("write the shot");
            eprintln!("{cvar} {value}: {}", path.display());
            for _ in 0..32 * 21 {
                let _ = gpu.render(&mut None);
                let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            }
        }
    });
}
