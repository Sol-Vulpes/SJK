//! World shots of map fogs' colours (22/12/2026, Neffie's report): JoF's
//! `bendu_sum_ladder`, whose pit stands in a 0.5 grey fog under a sky portal that shows a
//! flat grey (128) box, matched to it by eye, and `taspir1`'s global fog.
//! Ignored like the other world shots; the map (`{JoF}BenduSummit.pk3`) must be in the
//! `base` folder of `JKA_GAME_DATA`, else nothing is drawn.

use super::*;

/// The pit from its start, looking about and up.
#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn bendu_summit_pit_sky() {
    on_big_stack(|| {
        let start = [-18368.0, 0.0, -29280.0];
        let views: [([f32; 3], f32, f32); 6] = [
            (start, 0.0, 12.0),
            (start, 60.0, 30.0),
            (start, 180.0, 40.0),
            (start, 270.0, 30.0),
            ([-19500.0, 2500.0, -29200.0], 315.0, 35.0),
            ([-18368.0, 0.0, -27000.0], 90.0, 20.0),
        ];
        let mut images = Vec::new();
        let Some((mut gpu, _profile)) = open("maps/bendu_sum_ladder.bsp", [1280, 720], None, &[])
        else {
            return;
        };
        gpu.is_menu_world = false;
        // The server's CS_SKYBOXORG: the map's sky is its sky portal's view.
        let entities = sjk_entity::parse_entity_lump(gpu.bsp.entities()).unwrap_or_default();
        let sky = entities
            .iter()
            .find(|entity| entity.classname() == Some("misc_skyportal"))
            .expect("the map's sky portal");
        let mut game = sjk_protocol::GameState::empty_local(0);
        game.replace_config_string(
            sjk_game_jka::map_scenery::CS_SKYBOXORG,
            sjk_game_jka::map_scenery::sky_portal(sky),
        )
        .expect("the sky portal's config string");
        gpu.resident.scenery = Some((game, super::scene_views_shots::snapshot(Vec::new())));
        for (eye, yaw, pitch) in views {
            aim(&mut gpu, eye, yaw, pitch);
            images.push(frame(&mut gpu, 12));
        }
        aim(&mut gpu, start, 60.0, 30.0);
        for mode in ["2", "1", "0"] {
            gpu.console
                .as_mut()
                .expect("a console")
                .set_cvar("r_drawfog", mode);
            images.push(frame(&mut gpu, 12));
        }
        let sheet = sheet(&images, 3, 800, "bendu_summit_pit_sky");
        println!("{}", sheet.display());
    });
}

/// `taspir1`'s sky, which is its global fog's colour alone, and its walls fading into it.
#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn taspir1_global_fog() {
    on_big_stack(|| {
        let Some((mut gpu, _profile)) = open("maps/taspir1.bsp", [1280, 720], None, &[]) else {
            return;
        };
        gpu.is_menu_world = false;
        let origin = gpu.camera_position.to_array();
        let images = [0.0, 90.0, 180.0, 270.0].map(|yaw| {
            aim(&mut gpu, origin, yaw, 10.0);
            frame(&mut gpu, 12)
        });
        let sheet = sheet(&images, 2, 800, "taspir1_global_fog");
        println!("{}", sheet.display());
    });
}
