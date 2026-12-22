//! World shots of what the HUD shows for a moment, on a recorded match (the demo
//! `SJK_TEST_DEMO` names): the Force and item selectors, the feats' medals, a vote and
//! another player's card, at 1080p and 4K. Each is lit by `hud_light`, and none shows in
//! the other shots. Ignored like the other world shots; skipped when `SJK_TEST_DEMO` is
//! not set.

use super::*;

#[test]
#[ignore = "renders with the GPU, the installed game data and the demo SJK_TEST_DEMO names"]
fn hud_moments_on_a_demo() {
    on_big_stack(|| {
        let Some(demo) = std::env::var_os("SJK_TEST_DEMO").map(PathBuf::from) else {
            println!("SJK_TEST_DEMO is not set: skipped");
            return;
        };
        let probe = demo_playback::Session::open(&demo, demo_playback::Camera::FirstPerson, 60)
            .expect("the demo");
        let own = probe.latest_snapshot().player.client_num();
        let other = probe
            .latest_snapshot()
            .entities
            .iter()
            .map(|entity| entity.number())
            .find(|number| sjk_protocol::is_player_number(usize::from(*number)) && *number != own);
        for (size, tag) in [([1920, 1080], "1080"), ([3840, 2160], "4k")] {
            let Some(mut gpu) =
                card_outline_shots::open_demo(&demo, demo_playback::Camera::FirstPerson, size)
            else {
                return;
            };
            if let Some(console) = gpu.console.as_mut() {
                console.set_cvar("ui_menuStyle", "sjk");
            }
            let _ = frame(&mut gpu, 30);
            for (inventory, name) in [(false, "force"), (true, "items")] {
                if let Some(session) = gpu.demo_session.as_ref() {
                    // A little before: what is drawn runs behind the newest snapshot.
                    let time = session.current_server_time() as i32 - 200;
                    let player = session.latest_snapshot().player.clone();
                    let selection = &mut gpu.gameplay_input.selection;
                    selection.cycle(Some(&player), time, inventory, 1, false);
                }
                let path = shoot(&mut gpu, 6, &format!("hud-selector-{name}-{tag}"));
                println!("{}", path.display());
            }
            gpu.debug_feat_command(&["all".to_owned()])
                .expect("the feats");
            // Past the third medal's arrival (one every `LINE_GAP_MS`).
            for _ in 0..40 {
                let _ = frame(&mut gpu, 6);
            }
            println!(
                "{}",
                shoot(&mut gpu, 1, &format!("hud-feats-{tag}")).display()
            );
            gpu.hud.preview_vote_command(&[]).expect("a vote");
            println!(
                "{}",
                shoot(&mut gpu, 20, &format!("hud-vote-{tag}")).display()
            );
            drop(gpu);
            let Some(target) = other else {
                continue;
            };
            let camera = demo_playback::Camera::Orbit(target);
            let Some(mut gpu) = card_outline_shots::open_demo(&demo, camera, size) else {
                return;
            };
            let _ = frame(&mut gpu, 20);
            gpu.hud.card.pin_for_shot(target);
            println!(
                "{}",
                shoot(&mut gpu, 40, &format!("hud-player-card-{tag}")).display()
            );
        }
    });
}
