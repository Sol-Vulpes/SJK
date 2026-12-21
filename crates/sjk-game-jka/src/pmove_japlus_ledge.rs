//! JA+'s ledge grab (`jp_ledgeGrab`, `jp_cinfo` bit 16, with the new GLA animations of
//! bit 15): a player jumping at a wall whose top is within reach catches the ledge
//! (`BOTH_LEDGE_GRAB`), hangs (`BOTH_LEDGE_HOLD`), shimmies along it with the strafe keys
//! (`BOTH_LEDGE_LEFT`/`RIGHT`), pulls up with forward (`BOTH_LEDGE_MERCPULL`) and lets go
//! with back.
//!
//! JA+ is closed source. This follows VisionJK's rebuild of the JA+ game module
//! (Blackwolf1337/visionjk `codemp/game/bg/bg_pmove.c`: `LedgeTrace`, `PM_CheckGrab`,
//! `PM_SetVelocityforLedgeMove`, `PM_AdjustAngleForWallGrap`, `BG_LetGoofLedge`), which
//! VisionJK says it never saw a human player use. A JA+ server offers the grab to clients
//! whose plugin is 1.3 or later (SJK reports 1.4, so the grab is tried in the wall jump of
//! `PM_CheckJump`) and whose `cp_pluginDisable` leaves bit 10 clear
//! ([`crate::pmove_japlus::JaPlusRules::ledge_grab`]). The moves' timing is their
//! animations' (JA+'s `_humanoid` from `japlus_gla_anims.pk3`); a client without those
//! animations predicts none of it.

use super::{MovementCollision, PMF_STUCK_TO_WALL, Predictor, max_clients};
use crate::pmove_anim::{
    AnimationLengths, SETANIM_BOTH, SETANIM_FLAG_HOLD, SETANIM_FLAG_HOLDLESS,
    SETANIM_FLAG_OVERRIDE, SETANIM_FLAG_RESTART,
};
use glam::Vec3;
use sjk_protocol::UserCommand;

pub(crate) const BOTH_LEDGE_GRAB: u16 = 1_496;
pub(crate) const BOTH_LEDGE_HOLD: u16 = 1_497;
pub(crate) const BOTH_LEDGE_LEFT: u16 = 1_498;
pub(crate) const BOTH_LEDGE_RIGHT: u16 = 1_499;
pub(crate) const BOTH_LEDGE_MERCPULL: u16 = 1_500;
/// `PM_SPECTATOR`.
const PM_SPECTATOR: u8 = 2;
/// `EV_JUMP`, the grab's sound (`PM_GrabWallForJump`).
const EV_JUMP: u16 = 16;
/// The masks of the ledge traces (JA+'s literals).
const LEDGE_MASK: u32 = 0x1011;
const BOX_MASK: u32 = 0x1111;
const WALL_MASK: u32 = 0x1001;
/// `SETANIM_FLAG_NORMAL`.
const SETANIM_FLAG_NORMAL: u8 = 0;

/// `BG_InLedgeMove`: `BOTH_LEDGE_GRAB` to `BOTH_LEDGE_MERCPULL`.
pub(crate) fn in_ledge_move(animation: u16) -> bool {
    (BOTH_LEDGE_GRAB..=BOTH_LEDGE_MERCPULL).contains(&animation)
}

/// Whether the animation table has every ledge move (JA+'s `_humanoid`; the retail one
/// has none), whose lengths time the grab.
pub(crate) fn ledge_animations_known(lengths: Option<&dyn AnimationLengths>) -> bool {
    lengths.is_some_and(|lengths| {
        (BOTH_LEDGE_GRAB..=BOTH_LEDGE_MERCPULL)
            .all(|animation| lengths.length_ms(animation).is_some_and(|ms| ms > 0))
    })
}

/// The pitch `vectoangles` gives a direction (`-pitch`, in `(-360, 0]` or `-90`).
fn pitch_of(direction: [f32; 3]) -> f32 {
    crate::damage::vector_to_angles(direction).0
}

/// `timer / length < limit` as JA+'s x87 build decides it: the quotient in extended
/// precision against the `double` constant, which is an exact comparison of the rational
/// `timer / length` with the constant's exact value (1850 of 2000 is below 0.925).
fn point_below(timer: i32, length: i32, limit: f64) -> bool {
    // limit = mantissa * 2^exponent exactly; compare timer * 2^-exponent with mantissa * length.
    let (mantissa, exponent) = exact(limit);
    let left = i128::from(timer);
    let right = i128::from(mantissa) * i128::from(length);
    if exponent >= 0 {
        left < right << exponent
    } else {
        left << -exponent < right
    }
}

/// `timer / length > limit`, as [`point_below`].
fn point_above(timer: i32, length: i32, limit: f64) -> bool {
    let (mantissa, exponent) = exact(limit);
    let left = i128::from(timer);
    let right = i128::from(mantissa) * i128::from(length);
    if exponent >= 0 {
        left > right << exponent
    } else {
        left << -exponent > right
    }
}

/// A positive finite `f64` as `mantissa * 2^exponent` with an integer mantissa.
fn exact(value: f64) -> (i64, i32) {
    let bits = value.to_bits();
    let raw_exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = (bits & ((1 << 52) - 1)) as i64;
    if raw_exponent == 0 {
        (fraction, -1_074)
    } else {
        (fraction | (1 << 52), raw_exponent - 1_075)
    }
}

impl Predictor {
    /// The model scale JA+ uses for the ledge (`iModelScale`, unit when unset).
    fn ledge_scale(&self) -> f32 {
        self.state.lugormod.scale()
    }

    /// Whether this predictor runs JA+'s ledge moves at all: a JA+ server, and the moves'
    /// animations known (their lengths time every part of the grab).
    pub(super) fn ledge_moves_known(&self) -> bool {
        self.config.ja_plus.enabled && ledge_animations_known(self.animation_lengths.as_deref())
    }

    /// `LedgeTrace`: a ledge in `direction` (flat): its height above the player, the
    /// distance to the wall below it and the yaw that faces that wall.
    fn ledge_trace(
        &self,
        direction: Vec3,
        ground_distance: f32,
        collision: &impl MovementCollision,
    ) -> Option<(f32, f32, f32)> {
        let scale = self.ledge_scale();
        let origin = self.state.origin;
        let z_mid = scale * 20.0 - 20.0 + origin[2];
        if self.state.client_num >= max_clients() {
            return None;
        }
        if ground_distance - 20.0 + scale * 20.0 < scale * 20.0 * 2.0 {
            return None;
        }
        if crate::saber_rules::in_attack(self.state.saber_move)
            || crate::saber_rules::in_transition_any(self.state.saber_move)
        {
            return None;
        }
        let start = [origin[0], origin[1], z_mid + scale * 40.0];
        let end = [
            direction.x * scale * 40.0 + origin[0],
            direction.y * scale * 40.0 + origin[1],
            direction.z * scale * 40.0 + z_mid + scale * 40.0,
        ];
        let mut trace = collision.trace(start, [0.0; 3], [0.0; 3], end, LEDGE_MASK);
        if trace.fraction < 1.0 {
            // Something in front of the head: is there a surface on top of it?
            let end = [
                direction.x * 0.5 + trace.end_position[0],
                direction.y * 0.5 + trace.end_position[1],
                direction.z * 0.5 + trace.end_position[2],
            ];
            let start = [end[0], end[1], scale * 30.0 + end[2]];
            trace = collision.trace(start, [0.0; 3], [0.0; 3], end, LEDGE_MASK);
            if trace.fraction == 1.0 || trace.start_solid {
                return None;
            }
        }
        if pitch_of(trace.plane_normal) > -45.0 {
            // Not a floor.
            return None;
        }
        let top = trace.end_position;
        let height = (top[2] - origin[2]) + scale * -52.4;
        let start = [origin[0], origin[1], top[2] - 1.0];
        let end = [top[0], top[1], top[2] - 1.0];
        let trace = collision.trace(start, [0.0; 3], [0.0; 3], end, LEDGE_MASK);
        let pitch = pitch_of(trace.plane_normal);
        if trace.fraction != 1.0 && (-20.0..=20.0).contains(&pitch) {
            // A vertical wall below the ledge.
            let distance = (Vec3::from_array(start) - Vec3::from_array(trace.end_position))
                .length()
                + scale * -22.3;
            let yaw = crate::npc_nav::vector_to_yaw(trace.plane_normal) + 180.0;
            return Some((height, distance, yaw));
        }
        None
    }

    /// `PM_CheckGrab`: catch a ledge ahead, or in the direction of the keys, moving the
    /// player up to it and against its wall, facing it. Tried in `PM_CheckJump`'s wall
    /// jump before the wall grab (a 1.4 plugin's order).
    pub(super) fn check_ledge_grab(
        &mut self,
        command: &mut UserCommand,
        bounds: super::Bounds,
        collision: &impl MovementCollision,
    ) -> bool {
        let scale = self.ledge_scale();
        if self.state.client_num >= max_clients() {
            return false;
        }
        let legs = self.state.legs_anim;
        if in_ledge_move(legs)
            || self.state.movement_type == PM_SPECTATOR
            || crate::pmove_roll_anim::special_jump(legs)
        {
            return false;
        }
        if !self.config.ja_plus.ledge_grab() || !self.ledge_moves_known() {
            return false;
        }
        let ground_distance = self.ground_distance(bounds, collision);
        let head_z = scale * 20.0 - 20.0 + self.state.origin[2];
        let (forward, right) = super::wall_moves::yaw_axes(self.state.view_angles[1]);
        let mut direction = vector_flat(forward);
        let still = self.state.velocity == [0.0; 3];
        let mut found = if still {
            None
        } else {
            self.ledge_trace(direction, ground_distance, collision)
        };
        if found.is_none() {
            // Not moving into a ledge: look in the direction of the keys.
            if command.right_move == 0 && command.forward_move == 0 {
                return false;
            }
            if command.right_move == 0 {
                if command.forward_move > 0 {
                    return false;
                }
                direction = vector_flat(forward * -1.0);
            } else {
                direction = right.normalize_or_zero();
                if command.right_move < 0 {
                    direction *= -1.0;
                }
            }
            found = self.ledge_trace(direction, ground_distance, collision);
        }
        let Some((height, distance, yaw)) = found else {
            return false;
        };
        // Up to the height of the ledge.
        let origin = self.state.origin;
        let trace = collision.trace(
            [origin[0], origin[1], head_z],
            bounds.minimums,
            bounds.maximums,
            [origin[0], origin[1], origin[2] + height],
            BOX_MASK,
        );
        let mut hold = trace.end_position;
        hold[2] = scale * -20.0 + 20.0 + trace.end_position[2];
        self.state.saber_holstered = 2;
        self.state.origin = hold;
        self.state.velocity = [0.0; 3];
        // `PM_GrabWallForJump(BOTH_LEDGE_GRAB)`.
        self.wall_animation(
            SETANIM_BOTH,
            BOTH_LEDGE_GRAB,
            SETANIM_FLAG_RESTART | SETANIM_FLAG_OVERRIDE | SETANIM_FLAG_HOLD,
        );
        self.add_event(EV_JUMP, 0);
        self.state.movement_flags |= PMF_STUCK_TO_WALL;
        self.state.weapon_time = self.state.legs_timer;
        // To the wall.
        let end = Vec3::from_array(self.state.origin) + direction * distance;
        let trace = collision.trace(
            self.state.origin,
            bounds.minimums,
            bounds.maximums,
            end.to_array(),
            BOX_MASK,
        );
        self.state.origin = trace.end_position;
        super::wall_moves::face(&mut self.state, command, yaw);
        true
    }

    /// `BG_LetGoofLedge`.
    fn let_go_of_ledge(&mut self) {
        self.state.movement_flags &= !PMF_STUCK_TO_WALL;
        self.state.torso_timer = 0;
        self.state.legs_timer = 0;
    }

    /// `PM_AdjustAngleForWallGrap`, every command while on a ledge: face the wall (letting
    /// go once it is gone), hang, shimmy, climb or drop as the keys say, at the move's
    /// speed for the point of its animation; the keys themselves do nothing else.
    pub(super) fn hold_ledge(
        &mut self,
        command: &mut UserCommand,
        collision: &impl MovementCollision,
    ) {
        if self.state.movement_flags & PMF_STUCK_TO_WALL == 0
            || !in_ledge_move(self.state.legs_anim)
            || !self.ledge_moves_known()
        {
            return;
        }
        if self.state.legs_anim == BOTH_LEDGE_MERCPULL {
            command.angles[1] = crate::npc_think::angle_to_short(self.state.view_angles[1])
                .wrapping_sub(self.state.delta_angles[1]);
        } else {
            let scale = self.ledge_scale();
            let (forward, _) = super::wall_moves::yaw_axes(self.state.view_angles[1]);
            let forward = forward.normalize_or_zero();
            let origin = self.state.origin;
            let start = [
                origin[0],
                origin[1],
                52.4 * scale + (scale * 20.0 - 20.0) + origin[2] - 1.0,
            ];
            let end = [
                forward.x * scale * 40.0 + origin[0],
                forward.y * scale * 40.0 + origin[1],
                forward.z * scale * 40.0 + start[2],
            ];
            let trace = collision.trace(start, [0.0; 3], [0.0; 3], end, WALL_MASK);
            if trace.fraction == 1.0 {
                // The wall is gone.
                self.let_go_of_ledge();
                return;
            }
            self.state.view_angles[1] = crate::npc_nav::vector_to_yaw(trace.plane_normal) + 180.0;
            command.angles[1] = crate::npc_think::angle_to_short(self.state.view_angles[1])
                .wrapping_sub(self.state.delta_angles[1]);
        }
        if self.state.legs_timer < 1 {
            if self.state.legs_anim == BOTH_LEDGE_MERCPULL {
                // Climbed up.
                self.state.movement_flags &= !PMF_STUCK_TO_WALL;
            } else {
                // Hang on the ledge.
                self.wall_animation(SETANIM_BOTH, BOTH_LEDGE_HOLD, SETANIM_FLAG_NORMAL);
                self.state.legs_timer = 100;
                self.state.torso_timer = 100;
                self.state.weapon_time = 100;
            }
        } else if self.state.legs_anim == BOTH_LEDGE_HOLD {
            if command.right_move == 0 {
                if command.forward_move < 0 {
                    self.let_go_of_ledge();
                } else if command.forward_move == 0 {
                    self.state.legs_timer = 100;
                    self.state.torso_timer = 100;
                    self.state.weapon_time = 100;
                } else {
                    self.wall_animation(
                        SETANIM_BOTH,
                        BOTH_LEDGE_MERCPULL,
                        SETANIM_FLAG_OVERRIDE | SETANIM_FLAG_HOLD | SETANIM_FLAG_HOLDLESS,
                    );
                    self.state.weapon_time = self.state.legs_timer;
                }
            } else {
                let shimmy = if command.right_move < 0 {
                    BOTH_LEDGE_LEFT
                } else {
                    BOTH_LEDGE_RIGHT
                };
                // VisionJK restarts the shimmy outright; JA+ 2.4 restarts it only once it
                // has finished (its own pace flag, Sol's review of #508). The legs come
                // from the hang, so only a torso still in the shimmy can differ.
                let restart = if self.state.torso_timer <= 0 {
                    SETANIM_FLAG_RESTART
                } else {
                    0
                };
                self.wall_animation(
                    SETANIM_BOTH,
                    shimmy,
                    SETANIM_FLAG_OVERRIDE | SETANIM_FLAG_HOLD | SETANIM_FLAG_HOLDLESS | restart,
                );
                self.state.weapon_time = self.state.legs_timer;
            }
        }
        self.state.velocity = self.ledge_move_velocity();
        (command.forward_move, command.right_move, command.up_move) = (0, 0, 0);
    }

    /// `PM_SetVelocityforLedgeMove`: the shimmy steps aside 30 a second in the middle
    /// third of its animation; the climb rises in three bursts, then steps forward; the
    /// grab and the hang keep still.
    fn ledge_move_velocity(&self) -> [f32; 3] {
        let length = self
            .animation_lengths
            .as_deref()
            .and_then(|lengths| lengths.length_ms(self.state.legs_anim))
            .unwrap_or(0);
        // `length > 0 ? timer / length : 0`.
        let (timer, length) = if length > 0 {
            (self.state.legs_timer, length)
        } else {
            (0, 1)
        };
        let above = |limit: f64| point_above(timer, length, limit);
        let below = |limit: f64| point_below(timer, length, limit);
        let scale = self.ledge_scale();
        let (forward, right) = super::wall_moves::yaw_axes(self.state.view_angles[1]);
        match self.state.legs_anim {
            BOTH_LEDGE_LEFT | BOTH_LEDGE_RIGHT => {
                let speed = if self.state.legs_anim == BOTH_LEDGE_LEFT {
                    -30.0
                } else {
                    30.0
                };
                if above(0.333) && below(0.666) {
                    (right * speed).to_array()
                } else {
                    [0.0; 3]
                }
            }
            BOTH_LEDGE_MERCPULL => {
                if above(0.8) && below(0.925) {
                    [0.0, 0.0, scale * 77.0]
                } else if above(0.7) && below(0.75) {
                    [0.0, 0.0, scale * 13.0]
                } else if above(0.375) && below(0.7) {
                    [0.0, 0.0, scale * 70.0]
                } else if below(0.375) {
                    (forward * (scale * 70.0)).to_array()
                } else {
                    [0.0; 3]
                }
            }
            _ => [0.0; 3],
        }
    }
}

/// `fwd[2] = 0; VectorNormalize(fwd)`.
fn vector_flat(mut vector: Vec3) -> Vec3 {
    vector.z = 0.0;
    vector.normalize_or_zero()
}

#[cfg(test)]
#[path = "pmove_japlus_ledge_tests.rs"]
mod tests;
