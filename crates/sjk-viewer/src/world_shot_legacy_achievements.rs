//! World shots of the achievements board for a player who holds every retired one (the
//! removed toys', Surveyor and the Toy Master's cat), page by page
//! (`legacy-achievements-<page>`), then the hover card of a retired one
//! (`legacy-achievements-hover`): since 10/12/2026 they stand on the Legacy page, under
//! one Legacy heading. On the made-up profile of [`super::preview`].

use super::*;

#[test]
#[ignore = "renders with the GPU and the installed game data named by JKA_GAME_DATA"]
fn duel6_sjk_legacy_achievements() {
    on_big_stack(|| {
        let cvars = [
            ("ui_menuStyle", "sjk"),
            (crate::settings::quick::HIDE_CVAR, "1"),
            ("name", "^1Sol^7Vulpes"),
            (crate::discord_presence::CVAR, "0"),
        ];
        let mut preview = preview();
        let mut held: Vec<sjk_identity::Achievement> = preview
            .standings
            .iter()
            .map(|standing| sjk_identity::Achievement {
                id: standing.kind.id.to_owned(),
                progress: if standing.kind.retired {
                    standing.kind.goal
                } else {
                    standing.progress
                },
                goal: standing.kind.goal,
                unlocked: if standing.kind.retired {
                    1_791_336_225
                } else {
                    standing.unlocked.unwrap_or(0)
                },
                reward: None,
                name: None,
                description: None,
                group: None,
                retired: false,
            })
            .collect();
        held.push(sjk_identity::Achievement {
            id: "secret_cat".to_owned(),
            progress: 1,
            goal: 1,
            unlocked: 1_791_336_225,
            reward: None,
            name: Some("OIIA OIIA".to_owned()),
            description: Some("You found the Toy Master's spinning cat.".to_owned()),
            group: Some(sjk_identity::wire::TOY_MASTER.to_owned()),
            retired: true,
        });
        preview.standings = crate::achievements::Record::default().standings(&held);
        let Some((mut gpu, _profile)) = open(
            "maps/mp/duel6.bsp",
            [1920, 1080],
            Some(menu::ClientMenu::new(true, String::new())),
            &cvars,
        ) else {
            return;
        };
        let _ = frame(&mut gpu, 10);
        if let Some(console) = gpu.console.as_mut() {
            console.preview_profile(preview);
            console.preview_collection(Some(vec![sun()]), 0.8);
            console.open_profile_hub_page(Tab::Achievements, ReturnTarget::MainMenu);
        }
        for page in crate::achievements::Page::ALL {
            if let Some(console) = gpu.console.as_mut() {
                console.achievement_page_for_shot(page);
            }
            let name = format!("legacy-achievements-{}", page.name().to_lowercase());
            let path = shoot(&mut gpu, 8, &name);
            println!("{}", path.display());
            assert!(!overflowed(&gpu), "{name}");
        }
        // A retired one's hover card, on the last page with something (Legacy's).
        let index = crate::achievements::ALL
            .iter()
            .position(|kind| kind.id == "order66_kill")
            .expect("an achievement");
        if let Some(console) = gpu.console.as_mut() {
            console.collection_hover_for_shot(Some(index));
        }
        let path = shoot(&mut gpu, 8, "legacy-achievements-hover");
        println!("{}", path.display());
        assert!(!overflowed(&gpu));
    });
}
