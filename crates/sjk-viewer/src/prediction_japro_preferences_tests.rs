use super::*;

#[test]
fn japro_player_bhop_preference_survives_switches_without_enabling_foreign_rules() {
    let mut prediction = LocalPrediction::new(None, None, None, &VirtualFileSystem::new());
    let mut game = GameState::empty_local(0);
    let mask = sjk_game_jka::pmove_japro::PLUGIN_BHOP;
    prediction.set_ja_pro_plugin_disable(mask, 1.4);
    assert!(prediction.movement_config.ja_pro.player_bhop);
    assert!(!prediction.movement_config.ja_pro.enabled);
    for (name, enabled) in [
        ("japro", true),
        ("basejka", false),
        ("JA+ Mod", false),
        ("lugormod", false),
        ("TaystJK", true),
    ] {
        game.replace_config_string(
            0,
            format!("\\gamename\\{name}\\jcinfo\\67108864").into_bytes(),
        )
        .unwrap();
        prediction.refresh_roll_rules(&game);
        assert_eq!(prediction.movement_config.ja_pro.enabled, enabled, "{name}");
        assert!(prediction.movement_config.ja_pro.player_bhop, "{name}");
    }
    prediction.set_ja_pro_plugin_disable(0, 1.4);
    assert!(!prediction.movement_config.ja_pro.player_bhop);
    prediction.refresh_roll_rules(&game);
    assert!(!prediction.movement_config.ja_pro.player_bhop);
}

#[test]
fn japlus_cartwheel_attacks_and_plugin_version_survive_switches() {
    let mut prediction = LocalPrediction::new(None, None, None, &VirtualFileSystem::new());
    let mut game = GameState::empty_local(0);
    let mask =
        sjk_client::PLUGIN_DISABLE_DEFAULT | sjk_game_jka::pmove_japlus::PLUGIN_CARTWHEEL_ATTACKS;
    prediction.set_ja_pro_plugin_disable(mask, 1.6);
    let ja_plus = prediction.movement_config.ja_plus;
    assert!(ja_plus.player_cartwheel_attacks && !ja_plus.enabled);
    assert_eq!(ja_plus.player_plugin_version, 1.6);
    for (name, enabled) in [
        ("JA+ Mod v2.5 B0", true),
        ("basejka", false),
        ("japro", false),
        ("JA+ Mod v2.4 B7", true),
    ] {
        game.replace_config_string(
            0,
            format!("\\gamename\\{name}\\jp_cinfo\\118227").into_bytes(),
        )
        .unwrap();
        prediction.refresh_roll_rules(&game);
        let ja_plus = prediction.movement_config.ja_plus;
        assert_eq!(ja_plus.enabled, enabled, "{name}");
        assert!(ja_plus.player_cartwheel_attacks, "{name}");
        assert!(ja_plus.player_no_ledge_grab, "the default's bit 10, {name}");
        assert_eq!(ja_plus.player_plugin_version, 1.6, "{name}");
    }
    // The default mask leaves bit 13 clear.
    prediction.set_ja_pro_plugin_disable(sjk_client::PLUGIN_DISABLE_DEFAULT, 1.4);
    prediction.refresh_roll_rules(&game);
    assert!(!prediction.movement_config.ja_plus.player_cartwheel_attacks);
    assert_eq!(
        prediction.movement_config.ja_plus.player_plugin_version,
        1.4
    );
    // Ledge grab switched on clears bit 10, and that survives a refresh too.
    let ledge =
        sjk_client::PLUGIN_DISABLE_DEFAULT & !sjk_game_jka::pmove_japlus::PLUGIN_NO_LEDGE_GRAB;
    prediction.set_ja_pro_plugin_disable(ledge, 1.4);
    prediction.refresh_roll_rules(&game);
    assert!(!prediction.movement_config.ja_plus.player_no_ledge_grab);
    assert!(prediction.movement_config.ja_plus.ledge_grab_allowed);
}
