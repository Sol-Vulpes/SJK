//! JA+'s `cp_pluginDisable` bit 13 through the whole prediction: set, a player attacks
//! out of aerials and cartwheels (VisionJK `PM_JPSpecialJumpFree`).

use crate::pmove::{MovementCollision, MovementConfig, MovementState, MovementTrace, Predictor};
use crate::pmove_anim::{AnimationLengthTable, AnimationTiming};
use crate::pmove_japlus::JaPlusRules;
use sjk_protocol::UserCommand;
use std::sync::Arc;

struct Void;

impl MovementCollision for Void {
    fn trace(&self, _: [f32; 3], _: [f32; 3], _: [f32; 3], end: [f32; 3], _: u32) -> MovementTrace {
        MovementTrace::miss(end)
    }
}

const WP_SABER: u8 = 3;
const BUTTON_ATTACK: u16 = 1;

fn animation(name: &str) -> u16 {
    u16::try_from(crate::legacy_animation_index(name).unwrap()).unwrap()
}

/// A player one tenth of a second into a side jump attack's aerial, in the air.
fn mid_aerial(rules: JaPlusRules, legs: &str) -> Predictor {
    let legs = animation(legs);
    let mut predictor = Predictor::from_state(
        MovementState {
            health: 100,
            weapon: WP_SABER,
            gravity: 800.0,
            origin: [0.0, 0.0, 200.0],
            velocity: [0.0, 0.0, 100.0],
            ground_entity_number: sjk_protocol::ENTITY_NUMBER_NONE,
            legs_anim: legs,
            torso_anim: legs,
            legs_timer: 900,
            torso_timer: 900,
            saber_move: 1,
            ..MovementState::default()
        },
        MovementConfig {
            ja_plus: rules,
            ..MovementConfig::default()
        },
    );
    predictor.set_animation_lengths(Arc::new(AnimationLengthTable::new(vec![
        AnimationTiming {
            frame_count: 20,
            frame_lerp_ms: 50,
        };
        crate::legacy_animation_count()
    ])));
    predictor
}

fn ja_plus(cartwheel_attacks: bool, version: f32) -> JaPlusRules {
    JaPlusRules {
        enabled: true,
        player_cartwheel_attacks: cartwheel_attacks,
        player_plugin_version: version,
        ..JaPlusRules::default()
    }
}

fn run(predictor: &mut Predictor, step: i32, buttons: u16) {
    predictor.predict_command(
        UserCommand {
            server_time: step,
            buttons,
            weapon: WP_SABER,
            ..UserCommand::default()
        },
        &Void,
    );
}

#[test]
fn bit_13_frees_the_weapon_in_aerials_and_cartwheels_at_every_step() {
    for step in [8, 7, 4, 3] {
        for legs in [
            "BOTH_ARIAL_LEFT",
            "BOTH_ARIAL_RIGHT",
            "BOTH_ARIAL_F1",
            "BOTH_CARTWHEEL_LEFT",
            "BOTH_CARTWHEEL_RIGHT",
        ] {
            // Clear (the default): the special jump holds the weapon as long as the legs.
            let mut held = mid_aerial(ja_plus(false, 1.4), legs);
            run(&mut held, step, 0);
            assert!(
                held.state().weapon_time > 800,
                "{legs} at {step} ms: {}",
                held.state().weapon_time
            );
            // Set: the weapon is free, and an attack starts.
            let mut free = mid_aerial(ja_plus(true, 1.4), legs);
            run(&mut free, step, 0);
            assert_eq!(free.state().weapon_time, 0, "{legs} at {step} ms");
            let mut swing = mid_aerial(ja_plus(true, 1.4), legs);
            run(&mut swing, step, BUTTON_ATTACK);
            assert_ne!(
                swing.state().saber_move,
                1,
                "{legs} at {step} ms: no attack"
            );
            // A plugin before 1.3 is held as the default is.
            let mut old = mid_aerial(ja_plus(true, 1.2), legs);
            run(&mut old, step, 0);
            assert!(
                old.state().weapon_time > 800,
                "{legs} at {step} ms, plugin 1.2"
            );
        }
    }
}

#[test]
fn bit_13_leaves_other_special_jumps_and_other_servers_alone() {
    for step in [8, 7, 4, 3] {
        // A flip off the wall is no cartwheel: still held with the bit set.
        let mut flip = mid_aerial(ja_plus(true, 1.4), "BOTH_WALL_FLIP_LEFT");
        run(&mut flip, step, 0);
        assert!(flip.state().weapon_time > 800, "wall flip at {step} ms");
        // Off JA+, the bit is no rule at all.
        let mut stock = mid_aerial(
            JaPlusRules {
                player_cartwheel_attacks: true,
                ..JaPlusRules::default()
            },
            "BOTH_ARIAL_LEFT",
        );
        run(&mut stock, step, 0);
        assert!(stock.state().weapon_time > 800, "stock server at {step} ms");
    }
}
