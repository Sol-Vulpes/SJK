use super::*;
use crate::pmove::{Bounds, MovementConfig, MovementState, MovementTrace};
use crate::pmove_anim::{AnimationLengthTable, AnimationTiming};
use crate::pmove_japlus::JaPlusRules;
use std::sync::Arc;

/// A solid block: the wall's face at x = 40, its top (the ledge) at z = 100.
struct Block;

const BLOCK: ([f32; 3], [f32; 3]) = ([40.0, -1_000.0, -1_000.0], [400.0, 1_000.0, 100.0]);

impl MovementCollision for Block {
    fn trace(
        &self,
        start: [f32; 3],
        minimums: [f32; 3],
        maximums: [f32; 3],
        end: [f32; 3],
        _: u32,
    ) -> MovementTrace {
        // The block grown by the box, against the line from start to end.
        let low: [f32; 3] = std::array::from_fn(|axis| BLOCK.0[axis] - maximums[axis]);
        let high: [f32; 3] = std::array::from_fn(|axis| BLOCK.1[axis] - minimums[axis]);
        let inside = (0..3).all(|axis| start[axis] > low[axis] && start[axis] < high[axis]);
        if inside {
            return MovementTrace {
                fraction: 0.0,
                end_position: start,
                start_solid: true,
                ..MovementTrace::miss(end)
            };
        }
        let (mut enter, mut leave, mut normal) = (0.0f32, 1.0f32, [0.0f32; 3]);
        for axis in 0..3 {
            let delta = end[axis] - start[axis];
            if delta == 0.0 {
                if start[axis] <= low[axis] || start[axis] >= high[axis] {
                    return MovementTrace::miss(end);
                }
                continue;
            }
            let (near, far, side) = if delta > 0.0 {
                (low[axis], high[axis], -1.0)
            } else {
                (high[axis], low[axis], 1.0)
            };
            let t_near = (near - start[axis]) / delta;
            let t_far = (far - start[axis]) / delta;
            if t_near > enter {
                enter = t_near;
                normal = [0.0; 3];
                normal[axis] = side;
            }
            leave = leave.min(t_far);
        }
        if enter >= leave || enter >= 1.0 || normal == [0.0; 3] {
            return MovementTrace::miss(end);
        }
        MovementTrace {
            fraction: enter,
            end_position: std::array::from_fn(|axis| {
                start[axis] + (end[axis] - start[axis]) * enter
            }),
            plane_normal: normal,
            ..MovementTrace::miss(end)
        }
    }

    fn point_contents(&self, _: [f32; 3]) -> u32 {
        0
    }
}

/// JA+'s `_humanoid` timings for the ledge (`japlus_gla_anims.pk3`, 20 frames a second),
/// half a second for everything else.
fn ja_plus_lengths() -> Arc<AnimationLengthTable> {
    let mut timings = vec![
        AnimationTiming {
            frame_count: 10,
            frame_lerp_ms: 50,
        };
        crate::legacy_animation_count()
    ];
    let frames = |count| AnimationTiming {
        frame_count: count,
        frame_lerp_ms: 50,
    };
    timings[usize::from(BOTH_LEDGE_GRAB)] = frames(10);
    timings[usize::from(BOTH_LEDGE_HOLD)] = frames(1);
    timings[usize::from(BOTH_LEDGE_LEFT)] = frames(10);
    timings[usize::from(BOTH_LEDGE_RIGHT)] = frames(10);
    timings[usize::from(BOTH_LEDGE_MERCPULL)] = frames(40);
    Arc::new(AnimationLengthTable::new(timings))
}

fn ja_plus() -> JaPlusRules {
    JaPlusRules {
        enabled: true,
        ledge_grab_allowed: true,
        ..JaPlusRules::default()
    }
}

const BOX: Bounds = Bounds {
    minimums: [-15.0, -15.0, -24.0],
    maximums: [15.0, 15.0, 40.0],
};

/// A player 30 units from the wall, jumping at it, the ledge 55 above the feet.
fn jumper(rules: JaPlusRules, lengths: bool) -> Predictor {
    let mut predictor = Predictor::from_state(
        MovementState {
            origin: [10.0, 0.0, 45.0],
            velocity: [100.0, 0.0, 200.0],
            ..MovementState::default()
        },
        MovementConfig {
            ja_plus: rules,
            ..MovementConfig::default()
        },
    );
    if lengths {
        predictor.set_animation_lengths(ja_plus_lengths());
    }
    predictor
}

#[test]
fn the_ledge_animations_are_ja_plus_ordinals() {
    for (name, number) in [
        ("BOTH_LEDGE_GRAB", BOTH_LEDGE_GRAB),
        ("BOTH_LEDGE_HOLD", BOTH_LEDGE_HOLD),
        ("BOTH_LEDGE_LEFT", BOTH_LEDGE_LEFT),
        ("BOTH_LEDGE_RIGHT", BOTH_LEDGE_RIGHT),
        ("BOTH_LEDGE_MERCPULL", BOTH_LEDGE_MERCPULL),
    ] {
        assert_eq!(
            crate::legacy_animation_index(name),
            Some(usize::from(number)),
            "{name}"
        );
    }
}

#[test]
fn the_animation_point_compares_as_ja_plus_x87_does() {
    // 1850 of 2000 is exactly 0.925, below the double 0.925.
    assert!(point_below(1_850, 2_000, 0.925));
    assert!(!point_above(1_850, 2_000, 0.925));
    assert!(point_above(1_700, 2_000, 0.8) && point_below(1_700, 2_000, 0.925));
    assert!(!point_below(1_900, 2_000, 0.925));
    assert!(point_below(0, 1, 0.375) && !point_above(0, 1, 0.333));
}

#[test]
fn a_jump_at_a_wall_catches_its_ledge() {
    let mut predictor = jumper(ja_plus(), true);
    let mut command = UserCommand {
        forward_move: 127,
        ..UserCommand::default()
    };
    assert!(predictor.check_ledge_grab(&mut command, BOX, &Block));
    let state = &predictor.state;
    assert_eq!(state.legs_anim, BOTH_LEDGE_GRAB);
    assert_eq!(state.torso_anim, BOTH_LEDGE_GRAB);
    assert_ne!(state.movement_flags & PMF_STUCK_TO_WALL, 0);
    assert_eq!(state.velocity, [0.0; 3]);
    assert_eq!(state.saber_holstered, 2);
    assert_eq!(state.weapon_time, state.legs_timer);
    // Lifted to the ledge's height less 52.4, against the wall less 22.3, facing it.
    assert!((state.origin[2] - 47.6).abs() < 1e-3, "{:?}", state.origin);
    assert!((state.origin[0] - 17.7).abs() < 1e-3, "{:?}", state.origin);
    assert_eq!(state.view_angles[1].rem_euclid(360.0), 0.0);
}

#[test]
fn no_grab_without_the_server_the_player_or_the_animations() {
    let command = UserCommand {
        forward_move: 127,
        ..UserCommand::default()
    };
    let refused = |rules: JaPlusRules, lengths: bool| {
        let mut predictor = jumper(rules, lengths);
        !predictor.check_ledge_grab(&mut command.clone(), BOX, &Block)
            && predictor.state.legs_anim != BOTH_LEDGE_GRAB
    };
    assert!(refused(JaPlusRules::default(), true), "a stock server");
    assert!(
        refused(
            JaPlusRules {
                ledge_grab_allowed: false,
                ..ja_plus()
            },
            true
        ),
        "jp_ledgeGrab off"
    );
    assert!(
        refused(
            JaPlusRules {
                player_no_ledge_grab: true,
                ..ja_plus()
            },
            true
        ),
        "plugin 10 set"
    );
    assert!(refused(ja_plus(), false), "the retail animations");
}

#[test]
fn the_server_bits_and_the_players_select_the_grab() {
    let rules = |cinfo: u32| {
        let info = sjk_protocol::InfoString::parse(&format!(
            "\\gamename\\JA+ Mod v2.5 B0\\jp_cinfo\\{cinfo}"
        ))
        .unwrap();
        JaPlusRules::from_dialect(&sjk_protocol::ServerProfile::from_server_info(&info).dialect)
    };
    // The JoF server's jp_cinfo (13/12/2026): ledge grab and the GLA animations.
    let mut jof = rules(118_227);
    assert!(jof.ledge_grab());
    jof.player_no_ledge_grab = true;
    assert!(!jof.ledge_grab());
    // Ledge grab without the animations, and the reverse.
    assert!(!rules(1 << 16).ledge_grab());
    assert!(!rules(1 << 15).ledge_grab());
    assert!(rules((1 << 16) | (1 << 15)).ledge_grab());
}

/// A player hanging on the block's ledge, as the grab left them.
fn hanging(legs: u16, timer: i32) -> Predictor {
    let mut predictor = jumper(ja_plus(), true);
    predictor.state.origin = [17.7, 0.0, 47.6];
    predictor.state.velocity = [0.0; 3];
    predictor.state.legs_anim = legs;
    predictor.state.torso_anim = legs;
    predictor.state.legs_timer = timer;
    predictor.state.torso_timer = timer;
    predictor.state.movement_flags |= PMF_STUCK_TO_WALL;
    predictor
}

#[test]
fn hanging_forward_climbs_back_drops_and_strafing_shimmies() {
    let keys = |forward_move: i8, right_move: i8| UserCommand {
        forward_move,
        right_move,
        up_move: 127,
        ..UserCommand::default()
    };
    // Nothing pressed: keep hanging, the keys used up.
    let mut hold = hanging(BOTH_LEDGE_HOLD, 50);
    let mut command = keys(0, 0);
    hold.hold_ledge(&mut command, &Block);
    assert_eq!(hold.state.legs_anim, BOTH_LEDGE_HOLD);
    assert_eq!((hold.state.legs_timer, hold.state.weapon_time), (100, 100));
    assert_eq!(
        (command.forward_move, command.right_move, command.up_move),
        (0, 0, 0)
    );
    assert_ne!(hold.state.movement_flags & PMF_STUCK_TO_WALL, 0);
    // Forward: the climb.
    let mut climb = hanging(BOTH_LEDGE_HOLD, 50);
    climb.hold_ledge(&mut keys(127, 0), &Block);
    assert_eq!(climb.state.legs_anim, BOTH_LEDGE_MERCPULL);
    assert_eq!(climb.state.weapon_time, climb.state.legs_timer);
    // Back: let go.
    let mut drop = hanging(BOTH_LEDGE_HOLD, 50);
    drop.hold_ledge(&mut keys(-127, 0), &Block);
    assert_eq!(drop.state.movement_flags & PMF_STUCK_TO_WALL, 0);
    assert_eq!(drop.state.legs_timer, 0);
    // Strafing: the shimmy that way.
    let mut left = hanging(BOTH_LEDGE_HOLD, 50);
    left.hold_ledge(&mut keys(0, -127), &Block);
    assert_eq!(left.state.legs_anim, BOTH_LEDGE_LEFT);
    let mut right = hanging(BOTH_LEDGE_HOLD, 50);
    right.hold_ledge(&mut keys(0, 127), &Block);
    assert_eq!(right.state.legs_anim, BOTH_LEDGE_RIGHT);
}

#[test]
fn the_grab_ends_in_the_hang_and_a_missing_wall_lets_go() {
    let mut grab = hanging(BOTH_LEDGE_GRAB, 0);
    grab.hold_ledge(&mut UserCommand::default(), &Block);
    assert_eq!(grab.state.legs_anim, BOTH_LEDGE_HOLD);
    assert_eq!(grab.state.legs_timer, 100);
    // Away from the wall: nothing to hold.
    let mut away = hanging(BOTH_LEDGE_HOLD, 50);
    away.state.origin[0] = -100.0;
    away.hold_ledge(&mut UserCommand::default(), &Block);
    assert_eq!(away.state.movement_flags & PMF_STUCK_TO_WALL, 0);
    // The climb's end leaves the wall.
    let mut up = hanging(BOTH_LEDGE_MERCPULL, 0);
    up.hold_ledge(&mut UserCommand::default(), &Block);
    assert_eq!(up.state.movement_flags & PMF_STUCK_TO_WALL, 0);
}

#[test]
fn the_climb_and_the_shimmy_move_at_their_animation_points() {
    let velocity = |legs: u16, timer: i32| {
        let mut predictor = hanging(legs, timer);
        predictor.hold_ledge(&mut UserCommand::default(), &Block);
        predictor.state.velocity
    };
    // The climb (2000 ms): up 77, 13, 70, then forward 70; still between.
    assert_eq!(velocity(BOTH_LEDGE_MERCPULL, 1_700), [0.0, 0.0, 77.0]);
    assert_eq!(velocity(BOTH_LEDGE_MERCPULL, 1_850), [0.0, 0.0, 77.0]);
    assert_eq!(velocity(BOTH_LEDGE_MERCPULL, 1_900), [0.0; 3]);
    assert_eq!(velocity(BOTH_LEDGE_MERCPULL, 1_550), [0.0; 3]);
    assert_eq!(velocity(BOTH_LEDGE_MERCPULL, 1_450), [0.0, 0.0, 13.0]);
    assert_eq!(velocity(BOTH_LEDGE_MERCPULL, 1_000), [0.0, 0.0, 70.0]);
    let forward = velocity(BOTH_LEDGE_MERCPULL, 600);
    assert!(
        (forward[0] - 70.0).abs() < 1e-3 && forward[2] == 0.0,
        "{forward:?}"
    );
    // The shimmy (500 ms) steps 30 aside in its middle third.
    let right = velocity(BOTH_LEDGE_RIGHT, 250);
    assert!((right[1] + 30.0).abs() < 1e-3, "{right:?}");
    assert_eq!(velocity(BOTH_LEDGE_RIGHT, 100), [0.0; 3]);
}

/// A player Force jumping at the block, as the wall jump wants them.
fn force_jumper(rules: JaPlusRules) -> Predictor {
    let mut predictor = jumper(rules, true);
    predictor.state.health = 100;
    predictor.state.gravity = 800.0;
    predictor.state.weapon = 3;
    predictor.state.levitation_level = 3;
    predictor.state.force_power = 100;
    predictor.state.ground_entity_number = sjk_protocol::ENTITY_NUMBER_NONE;
    predictor.state.legs_anim = 1_139;
    predictor.state.torso_anim = 1_139;
    predictor.state.force_jump_start_height = 45.0;
    predictor
}

/// Commands of `step` milliseconds for `millis`, from `clock` on.
fn run(
    predictor: &mut Predictor,
    clock: &mut i32,
    step: i32,
    millis: i32,
    forward_move: i8,
    up_move: i8,
) {
    let end = *clock + millis;
    while *clock < end {
        *clock += step;
        predictor.predict_command(
            UserCommand {
                server_time: *clock,
                forward_move,
                up_move,
                weapon: 3,
                ..UserCommand::default()
            },
            &Block,
        );
    }
}

/// The whole move through `predict_command` at 8, 7, 4 and 3 ms commands: a Force jump
/// at the wall with jump pressed again catches the ledge (`PM_CheckJump`), the grab
/// settles into the hang, and forward climbs onto the top; the climb's speed windows are
/// sampled per command.
#[test]
fn predicted_commands_grab_hang_and_climb_at_every_step() {
    for step in [8, 7, 4, 3] {
        let mut predictor = force_jumper(ja_plus());
        let mut clock = 0;
        run(&mut predictor, &mut clock, step, step, 127, 127);
        assert_eq!(predictor.state().legs_anim, BOTH_LEDGE_GRAB, "{step} ms");
        assert_ne!(predictor.state().movement_flags & PMF_STUCK_TO_WALL, 0);
        let caught = predictor.state().origin;
        // Over half a second of the grab, then hanging: still on the wall, not sinking.
        run(&mut predictor, &mut clock, step, 640, 0, 0);
        assert_eq!(predictor.state().legs_anim, BOTH_LEDGE_HOLD, "{step} ms");
        assert_ne!(predictor.state().movement_flags & PMF_STUCK_TO_WALL, 0);
        let hanging = predictor.state().origin;
        assert!(
            (hanging[2] - caught[2]).abs() < 0.5,
            "{step} ms: {hanging:?}"
        );
        // Forward: the climb, two seconds, onto the top.
        run(&mut predictor, &mut clock, step, step, 127, 0);
        assert_eq!(
            predictor.state().legs_anim,
            BOTH_LEDGE_MERCPULL,
            "{step} ms"
        );
        run(&mut predictor, &mut clock, step, 2_080, 0, 0);
        assert_eq!(
            predictor.state().movement_flags & PMF_STUCK_TO_WALL,
            0,
            "{step} ms"
        );
        let top = predictor.state().origin;
        assert!(top[2] > 100.0 && top[0] > 40.0, "{step} ms: {top:?}");
    }
}

/// The plugin version the player reports: none before 1.3; at 1.3 JA+ tries the grab after
/// every air move's jump check, jump pressed or not; from 1.4 only in the wall jump.
#[test]
fn the_plugin_version_picks_where_the_grab_is_tried() {
    let version = |player_plugin_version| JaPlusRules {
        player_plugin_version,
        ..ja_plus()
    };
    for step in [8, 7, 4, 3] {
        let caught = |rules: JaPlusRules, up_move: i8| {
            let mut predictor = force_jumper(rules);
            let mut clock = 0;
            run(&mut predictor, &mut clock, step, step, 127, up_move);
            predictor.state().legs_anim == BOTH_LEDGE_GRAB
        };
        assert!(!caught(version(1.2), 127), "1.2 at {step} ms");
        assert!(caught(version(1.3), 0), "1.3 without jump at {step} ms");
        assert!(caught(version(1.3), 127), "1.3 at {step} ms");
        assert!(!caught(version(1.4), 0), "1.4 without jump at {step} ms");
        assert!(caught(version(1.4), 127), "1.4 at {step} ms");
    }
}

/// JA+ 2.4 restarts the shimmy only once it has finished: a torso still in it keeps its
/// timer, a finished one starts again.
#[test]
fn the_shimmy_restarts_only_once_finished() {
    let strafe = |torso_timer: i32| {
        let mut predictor = hanging(BOTH_LEDGE_HOLD, 50);
        predictor.state.torso_anim = BOTH_LEDGE_LEFT;
        predictor.state.torso_timer = torso_timer;
        predictor.hold_ledge(
            &mut UserCommand {
                right_move: -127,
                ..UserCommand::default()
            },
            &Block,
        );
        (predictor.state.legs_anim, predictor.state.torso_timer)
    };
    assert_eq!(strafe(200), (BOTH_LEDGE_LEFT, 200));
    // Started again, to its length less the hold-less part.
    let (legs, timer) = strafe(0);
    assert!(legs == BOTH_LEDGE_LEFT && timer > 400, "{timer}");
}

/// On JA+, the stock wall hold leaves any ledge animation alone, even without the
/// animations to predict the ledge with; elsewhere it is the stock hold.
#[test]
fn the_wall_hold_leaves_a_ledge_alone_on_ja_plus() {
    for (rules, kept) in [(ja_plus(), true), (JaPlusRules::default(), false)] {
        let mut predictor = hanging(BOTH_LEDGE_HOLD, 50);
        predictor.config.ja_plus = rules;
        predictor.animation_lengths = None;
        predictor.hold_wall(&mut UserCommand::default(), &Block);
        assert_eq!(
            predictor.state.movement_flags & PMF_STUCK_TO_WALL != 0,
            kept,
            "{rules:?}"
        );
    }
}
