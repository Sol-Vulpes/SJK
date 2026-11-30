//! Expedition's Sith masks (`textures/duelroom/sithmask_shader`): `polygonOffset` patches a
//! unit in front of their wall, far from the map's origin, which fought with the wall as
//! the camera moved (hub report #350; [rendering.md](../../../docs/rendering.md)).

use super::*;

/// Shoot the mask at x -21952 from 300 to 1500 units, each view at eight eye positions a
/// third of a unit apart, and count the pixels that change by more than a quarter of their
/// range from one step to the next: steps that small move the picture by a fraction of a
/// pixel, so what changes that much is the wall showing through the mask. Prints the
/// count per distance and saves a contact sheet of the first step of each view.
#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn expedition_sith_mask_depth() {
    on_big_stack(|| {
        let Some((mut gpu, _profile)) = open("maps/expedition.bsp", [1280, 720], None, &[]) else {
            return;
        };
        let _ = frame(&mut gpu, 30);
        let mask = [-21_952.0, -22_536.0, 1_736.0];
        let mut sheet_images = Vec::new();
        // Straight on down the corridor, then along the wall at a grazing angle.
        let views = [300.0, 600.0, 900.0, 1_200.0, 1_500.0]
            .map(|distance| (distance, [mask[0] - distance, mask[1], mask[2] + 48.0]))
            .into_iter()
            .chain(
                [150.0, 300.0, 500.0]
                    .map(|along| (along, [mask[0] - 60.0, mask[1] + along, mask[2] + 48.0])),
            );
        for (distance, base) in views {
            {
                let side = if base[1] == mask[1] { "on" } else { "along" };
                let mut previous: Option<image::RgbaImage> = None;
                let mut changed = 0usize;
                for step in 0..8 {
                    let eye = [base[0], base[1] + step as f32 / 3.0, base[2]];
                    let (yaw, pitch) = look(eye, mask);
                    aim(&mut gpu, eye, yaw, pitch);
                    let image = frame(&mut gpu, 2);
                    if let Some(previous) = &previous {
                        changed += image
                            .pixels()
                            .zip(previous.pixels())
                            .filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) > 64))
                            .count();
                    } else {
                        sheet_images.push(image.clone());
                    }
                    previous = Some(image);
                }
                let solid = gpu.bsp.point_contents(base, 1) != 0;
                println!(
                    "{side} {distance}: {changed} pixels flipped over 7 steps{}",
                    if solid { " (eye in a wall)" } else { "" }
                );
            }
        }
        println!(
            "{}",
            sheet(&sheet_images, 4, 480, "expedition-sith-mask").display()
        );
    });
}
