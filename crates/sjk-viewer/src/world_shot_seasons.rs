//! World shots of seasonal map edits ([`crate::map_edits::seasons`]): part of Kushina's
//! Christmas corner on mp/ffa3 (a sled, gift piles and candy canes, as the live hub has
//! them on 10/12/2026) beside a chair placed all year, with "Seasonal decorations" on,
//! then off (the chair stays), then the map editor's Edits page with its Season row.
//! Ignored like the other world shots.

use super::*;
use crate::map_edits::document::{Document, Kind};
use crate::map_edits::panel::Tab;

/// The Christmas props: model, origin, yaw, scale (edits 5 to 17 of the hub's mp/ffa3).
const CORNER: &[(&str, [f32; 3], f32, f32)] = &[
    ("sled", [1061.0, -755.0, 288.0], 183.0, 2.85),
    ("gift_pile", [1065.0, -684.0, 289.0], 179.0, 1.0),
    ("gift_pile", [1065.0, -631.0, 289.0], 179.0, 1.0),
    ("gift_pile", [1065.0, -584.0, 289.0], 179.0, 1.0),
    ("gift_pile", [1065.0, -533.0, 289.0], 179.0, 1.0),
    ("gift_pile", [1065.0, -484.0, 289.0], 179.0, 1.0),
    ("gift_pile", [1065.0, -438.0, 289.0], 179.0, 1.0),
    ("gift_pink", [1062.0, -369.0, 287.0], 169.0, 2.59),
    ("candy_cane_blue", [1052.0, -419.0, 287.0], 169.0, 7.4),
    ("candy_cane_blue", [1052.0, -510.0, 287.0], 169.0, 7.4),
    ("candy_cane_blue", [1052.0, -608.0, 287.0], 169.0, 7.4),
    ("candy_cane_blue", [1052.0, -726.0, 287.0], 169.0, 7.4),
];

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn ffa3_christmas_corner_with_seasonal_decorations_on_and_off() {
    on_big_stack(|| {
        // The hub's packs cached beside the game data (sjk_xmas among them), as a
        // player's client mounts them at start.
        let game_data = std::path::PathBuf::from(
            std::env::var_os("JKA_GAME_DATA").expect("JKA_GAME_DATA names the GameData"),
        );
        crate::sjk_packs::mount_at_start(&game_data.join("SJK"));
        let Some((mut gpu, _profile)) = open("maps/mp/ffa3.bsp", [1920, 1080], None, &[]) else {
            return;
        };
        if let Some(console) = gpu.console.as_mut() {
            console.close_for_connection();
        }
        let mut document = Document::new("mp/ffa3", 1);
        for (model, origin, yaw, scale) in CORNER {
            document.add(
                Kind::Place {
                    model: format!("models/map_objects/sjk_xmas/{model}.md3"),
                    origin: *origin,
                    angles: [0.0, *yaw, 0.0],
                    scale: [*scale; 3],
                },
                None,
            );
        }
        // A retail chair, placed all year beside them.
        let chair = "models/map_objects/hoth/chair.md3";
        let all_year = document.add(
            Kind::Place {
                model: chair.to_owned(),
                origin: [960.0, -560.0, 288.0],
                angles: [0.0, 200.0, 0.0],
                scale: [1.5; 3],
            },
            None,
        );
        let models: Vec<String> = CORNER
            .iter()
            .map(|(model, ..)| format!("models/map_objects/sjk_xmas/{model}.md3"))
            .chain([chair.to_owned()])
            .collect();
        gpu.shot_map_edits(Some(document));
        // The client's frame work the shots skip: the placed models loaded on demand,
        // then the edits applied again to draw them.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !models.iter().all(|model| {
            gpu.object_meshes
                .iter()
                .any(|mesh| mesh.appearance.model.eq_ignore_ascii_case(model))
        }) {
            assert!(std::time::Instant::now() < deadline, "the corner's meshes");
            gpu.refresh_demand_models();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let document = gpu.map_edits.document.clone();
        gpu.shot_map_edits(document);
        assert!(gpu.map_edits.wanted_models().next().is_none(), "all drawn");
        // Seasonal decorations on or off, as the setting's change applies it.
        let seasonal = |gpu: &mut GpuState, on: bool| {
            if let Some(console) = gpu.console.as_mut() {
                console.set_cvar(crate::map_edits::SEASONAL_CVAR, if on { "1" } else { "0" });
            }
            gpu.shot_map_edits_seasonal(on);
        };
        // The view that shows the corner best: of a ring of views around it, the one
        // where turning the setting off changes the most pixels.
        let target = Vec3::new(1058.0, -560.0, 310.0);
        let mut best = (0, Vec3::ZERO);
        for step in 0..12 {
            let turn = step as f32 * std::f32::consts::TAU / 12.0;
            for (reach, rise) in [(260.0, 90.0), (420.0, 200.0)] {
                let camera = target + Vec3::new(turn.cos() * reach, turn.sin() * reach, rise);
                let (yaw, pitch) = look(camera.to_array(), target.to_array());
                aim(&mut gpu, camera.to_array(), yaw, pitch);
                seasonal(&mut gpu, true);
                let on = frame(&mut gpu, 4);
                seasonal(&mut gpu, false);
                let off = frame(&mut gpu, 4);
                let changed = differing(&on, &off);
                if changed > best.0 {
                    best = (changed, camera);
                }
            }
        }
        let camera = best.1;
        let (yaw, pitch) = look(camera.to_array(), target.to_array());
        aim(&mut gpu, camera.to_array(), yaw, pitch);
        println!("camera at {camera:?} ({} pixels in the ring)", best.0);
        seasonal(&mut gpu, true);
        let on = frame(&mut gpu, 60);
        seasonal(&mut gpu, false);
        let off = frame(&mut gpu, 20);
        let changed = differing(&on, &off);
        println!("all-year {chair} (edit {all_year}); pixels changed {changed}");
        println!(
            "{}",
            sheet(&[on.clone(), off.clone()], 2, 960, "seasons-ffa3-on-off").display()
        );
        on.save(directory().join("seasons-ffa3-on.png")).unwrap();
        off.save(directory().join("seasons-ffa3-off.png")).unwrap();

        // The editor draws every edit; its Edits page with Christmas for new edits and
        // the newest Christmas prop chosen.
        seasonal(&mut gpu, true);
        gpu.shot_map_edit_panel(Tab::Edits, None);
        let answer = gpu.shot_map_edit_run("mapedit_season", &["xmas"]);
        println!("mapedit_season xmas: {answer:?}");
        gpu.map_edits.panel.edit_row = 1;
        gpu.map_edits.panel.stale();
        println!("{}", shoot(&mut gpu, 6, "seasons-editor-edits").display());
    });
}

/// How many pixels differ visibly between two shots of the same size.
fn differing(a: &image::RgbaImage, b: &image::RgbaImage) -> usize {
    a.pixels()
        .zip(b.pixels())
        .filter(|(a, b)| a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > 24))
        .count()
}
