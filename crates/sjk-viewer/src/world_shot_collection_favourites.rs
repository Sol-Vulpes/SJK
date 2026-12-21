//! World shots of the Kybers page with this PC's favourites (18/12/2026, Creo's idea,
//! [`crate::favourite_kybers`]): no hub keeping marks, two favourites among the kybers
//! held, the one chosen starred on its card (the star alone, no padlock); then the
//! Favourites chip on, on the wall and in the list. On the made-up profile of
//! [`super::preview`], the packs `SJK_TEST_PACKS` names.

use super::*;

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn duel6_sjk_kybers_favourites() {
    on_big_stack(|| {
        super::super::saber_skins::mount_test_packs();
        let cvars = [
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
            (crate::unlockables::SABER_SKIN_CVAR, "saber_sun"),
            ("name", "^1Sol^7Vulpes"),
            (crate::discord_presence::CVAR, "0"),
        ];
        let Some((mut gpu, _profile)) = open(
            "maps/mp/duel6.bsp",
            [1920, 1080],
            Some(menu::ClientMenu::new(true, String::new())),
            &cvars,
        ) else {
            return;
        };
        gpu.looks.shot_owns_unlocks = true;
        let _ = frame(&mut gpu, 10);
        let unlocks: Vec<sjk_identity::Unlock> = [
            "saber_sun",
            "saber_void",
            "saber_storm",
            "saber_frost",
            "saber_sakura",
            "saber_circuit",
        ]
        .iter()
        .map(|id| sjk_identity::Unlock {
            id: (*id).to_owned(),
            count: 1,
            ..sun()
        })
        .collect();
        if let Some(console) = gpu.console.as_mut() {
            console.preview_profile(preview());
            console.preview_collection(Some(unlocks), 0.8);
            console.collection_marks_for_shot(Some(crate::shader_marks::Marks::shown_on_this_pc(
                &["saber_void", "saber_frost"],
                Some("saber_sun"),
            )));
            let _ = console.set_cvar(crate::console::collection_panel::SHADER_VIEW_CVAR, "0");
            console.open_profile_hub_page(Tab::Shaders, ReturnTarget::MainMenu);
        }
        gpu.profile_hub_show_for_shot(Tab::Shaders);
        gpu.ui_epoch -= std::time::Duration::from_millis(3_000);
        let _ = frame(&mut gpu, 60);
        // The chip on and off once: the wall's first frames after opening draw no tiles
        // in a shot (the New shot's first picture shows the same), a list rebuilt does.
        if let Some(console) = gpu.console.as_mut() {
            console.collection_favourites_only_for_shot();
        }
        let _ = frame(&mut gpu, 2);
        if let Some(console) = gpu.console.as_mut() {
            console.collection_favourites_only_for_shot();
        }
        let _ = frame(&mut gpu, 2);
        if let Some(console) = gpu.console.as_mut() {
            console.collection_kyber_for_shot("saber_void");
        }
        let name = "duel6-kybers-favourites-off";
        println!("{}", shoot(&mut gpu, 150, name).display());
        assert!(!overflowed(&gpu), "{name}");
        // The Favourites chip on: the stock blade and the two favourites alone.
        if let Some(console) = gpu.console.as_mut() {
            console.collection_favourites_only_for_shot();
        }
        let _ = frame(&mut gpu, 2);
        if let Some(console) = gpu.console.as_mut() {
            console.collection_kyber_for_shot("saber_void");
        }
        let name = "duel6-kybers-favourites-on";
        println!("{}", shoot(&mut gpu, 30, name).display());
        assert!(!overflowed(&gpu), "{name}");
        // The same in the list.
        if let Some(console) = gpu.console.as_mut() {
            let _ = console.set_cvar(crate::console::collection_panel::SHADER_VIEW_CVAR, "1");
        }
        let _ = frame(&mut gpu, 2);
        if let Some(console) = gpu.console.as_mut() {
            console.collection_kyber_for_shot("saber_void");
        }
        let name = "duel6-kybers-favourites-list";
        println!("{}", shoot(&mut gpu, 30, name).display());
        assert!(!overflowed(&gpu), "{name}");
    });
}
