//! How a player carries a sword: an SJK hilt with a steel blade ([`crate::sjk_hilts`]) while it
//! wears the blade skin the steel is for (Sol, 22/12/2026). Three things a lightsaber does not
//! need, all of them presentation of what the server already says:
//!
//! - **Its edge.** A lightsaber cuts all round. A sword's edge looks ahead of its wearer while
//!   they stand or run, and turns to lead each cut, a backhand's too, as a wrist would do it
//!   ([`Wrist`]). The blade itself stays where the animation puts it.
//! - **Its steel.** It cannot be switched off. What the game calls switching the saber off puts
//!   the sword on the wearer's back; switching it on draws it, and only what the steel is made
//!   to do (a motor, a glow) starts then.
//! - **The back.** Where it rests is laid out on the model as it stands upright, so it fits any
//!   model and follows its back; between back and hand it goes over the shoulder ([`flight`]).

use crate::saber::Attachment;
use glam::{Mat3, Quat, Vec3};

/// Archived: where a sword is put away, [`Rest`]'s word.
pub(crate) const CVAR: &str = "cg_swordCarry";

/// Ahead of a model in its own space (`weapon_view.rs`: a humanoid's bind geometry faces -Y),
/// and its left.
const AHEAD: Vec3 = Vec3::NEG_Y;
const LEFT: Vec3 = Vec3::X;

/// Milliseconds from the back to the hand, and back again.
const DRAWING: f32 = 270.0;
const PUTTING: f32 = 360.0;
/// Milliseconds after which a sword not drawn was out of sight: it is then where it should be.
const UNSEEN: i64 = 250;

/// The tip's speed across the edge (units a second, 40 along the blade) from which a cut turns
/// the wrist, and from which it turns it all the way.
const CUT_BEGINS: f32 = 90.0;
const CUT_FULL: f32 = 300.0;
/// Seconds the wrist takes most of the way into a cut, and back to rest.
const INTO_CUT: f32 = 0.045;
const TO_REST: f32 = 0.13;

/// Where a sword is put away.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Rest {
    /// Across the back, its grip over the right shoulder (a second sword's over the left).
    #[default]
    Back,
    /// Across the back with the grip over the left shoulder.
    BackLeft,
    /// Level across the small of the back.
    Low,
    /// At the left hip, its point behind.
    Hip,
}

impl Rest {
    pub(crate) const ALL: [Self; 4] = [Self::Back, Self::BackLeft, Self::Low, Self::Hip];

    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Back => "back",
            Self::BackLeft => "back_left",
            Self::Low => "low",
            Self::Hip => "hip",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Back => "Over the right shoulder",
            Self::BackLeft => "Over the left shoulder",
            Self::Low => "Low across the back",
            Self::Hip => "At the hip",
        }
    }

    /// A line about it, for the Saber page.
    pub(crate) fn note(self) -> &'static str {
        match self {
            Self::Back => "Across your back, drawn from the right",
            Self::BackLeft => "Across your back, drawn from the left",
            Self::Low => "Level behind your waist",
            Self::Hip => "At your left side, its point behind you",
        }
    }

    pub(crate) fn parse(word: &str) -> Self {
        let word = word.trim();
        Self::ALL
            .into_iter()
            .find(|rest| rest.word().eq_ignore_ascii_case(word))
            .unwrap_or_default()
    }

    /// The hilt's place and turn in the upright model's space, its back at `back` (between the
    /// shoulder blades): the first saber's or the second's (`hand`), which mirrors it.
    fn upright(self, back: Vec3, hand: usize) -> (Vec3, Quat) {
        // Along the blade; where on it the back is, from the grip; how far behind and below.
        let (left, down, ahead, along, behind, below) = match self {
            Self::Back | Self::BackLeft => (0.56, 0.83, 0.0, 12.5, 1.0, 0.0),
            Self::Low => (0.97, 0.22, 0.0, 20.5, -0.6, 10.5),
            Self::Hip => (0.10, 0.50, -0.86, 7.0, -3.0, 14.5),
        };
        // To the left with the grip at the right, unless mirrored.
        let mirrored = (self == Self::BackLeft) != (hand == 1);
        let side = if mirrored { -1.0 } else { 1.0 };
        let blade = (LEFT * left * side - Vec3::Z * down + AHEAD * ahead).normalize();
        let beside = if self == Self::Hip { 8.0 } else { 0.0 };
        // A second sword lies over the first.
        let behind = behind + 1.5 * hand as f32;
        let middle = back - AHEAD * behind - Vec3::Z * below + LEFT * beside * side;
        // Its flat to the body, its edge up and out: X the faces, Y the edges, Z the blade.
        let flat = if self == Self::Hip { LEFT } else { AHEAD };
        let faces = (flat - blade * flat.dot(blade)).normalize();
        let edges = blade.cross(faces);
        let (faces, edges) = if edges.z < 0.0 {
            (-faces, -edges)
        } else {
            (faces, edges)
        };
        (
            middle - blade * along,
            Quat::from_mat3(&Mat3::from_cols(faces, edges, blade)),
        )
    }
}

/// How a model's back stands now against how it stands upright: the turn and the move that take
/// a place on the one to the other.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Back {
    upright: Vec3,
    now: Vec3,
    turn: Quat,
}

impl Back {
    /// From one bolt on the back in both poses (columns three axes and the place).
    pub(crate) fn new(
        upright: crate::bolt::BoltMatrix,
        now: crate::bolt::BoltMatrix,
    ) -> Option<Self> {
        let frame = |bolt: crate::bolt::BoltMatrix| {
            let axis = |at| Vec3::from_array(crate::bolt::column(&bolt, at)).normalize_or_zero();
            let (x, y) = (axis(0), axis(1));
            let y = (y - x * x.dot(y)).normalize_or_zero();
            let z = x.cross(y);
            (z.length_squared() > 0.5).then(|| Quat::from_mat3(&Mat3::from_cols(x, y, z)))
        };
        Some(Self {
            upright: Vec3::from_array(crate::bolt::column(&upright, 3)),
            now: Vec3::from_array(crate::bolt::column(&now, 3)),
            turn: (frame(now)? * frame(upright)?.inverse()).normalize(),
        })
    }

    /// Where the sword of `hand` rests, in the model's space.
    pub(crate) fn place(self, rest: Rest, hand: usize) -> Attachment {
        let (grip, turn) = rest.upright(self.upright, hand);
        Attachment {
            grip: (self.now + self.turn * (grip - self.upright)).to_array(),
            rotation: (self.turn * turn).normalize().to_array(),
        }
    }
}

/// Between the back (`from`, at 0) and the hand (`to`, at 1), in the world: up over the shoulder
/// and down into the palm.
pub(crate) fn flight(from: (Vec3, Quat), to: (Vec3, Quat), way: f32) -> (Vec3, Quat) {
    let t = way.clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let over = from.0.max(to.0).z.max(from.0.z + 10.0);
    let top = ((from.0 + to.0) * 0.5).with_z(over + 6.0);
    let place = from.0 * (1.0 - t) * (1.0 - t) + top * 2.0 * t * (1.0 - t) + to.0 * t * t;
    (place, from.1.slerp(to.1, t).normalize())
}

fn wrap(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

fn ease(seconds: f32, most_of_the_way: f32) -> f32 {
    1.0 - (-seconds / most_of_the_way).exp()
}

/// Where an actor's swords go this frame when they are not in the hand.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Carry {
    /// Each saber's resting place in the world; `None` leaves it in the hand (no tag on the
    /// model's back, or stowed sabers not wanted).
    pub(crate) places: [Option<(Vec3, Quat)>; 2],
    /// Dead, a sword stays where it was: the hand does not put it away.
    pub(crate) dead: bool,
    /// Which views a sword drawn beside another weapon is for.
    pub(crate) view_flags: u32,
}

/// How far the wrist is turned round the blade.
#[derive(Clone, Copy, Debug, Default)]
struct Wrist {
    /// Where ahead lies round the hilt (radians from its X), followed smoothly.
    rest: f32,
    /// How far from there the cut has turned it.
    cut: f32,
    /// Which way the blade pointed, in its wearer's space.
    blade: Option<Vec3>,
}

impl Wrist {
    /// The hilt held at `hold` in its wearer's space, `seconds` after the last time: the turn
    /// (radians round the blade) from the animation's hold to the sword's. `edges` is 1 or 2.
    fn turn(&mut self, hold: Quat, edges: u8, cutting: bool, seconds: f32) -> f32 {
        let own = hold.inverse();
        let (ahead, down) = (own * AHEAD, own * Vec3::NEG_Z);
        // The more the blade points ahead itself, the more its edge looks down instead.
        let across = ahead.truncate();
        let toward = across + down.truncate() * (1.0 - across.length()).max(0.0);
        let rest = if toward.length_squared() > 1e-4 {
            toward.to_angle()
        } else {
            self.rest
        };
        let blade = hold * Vec3::Z;
        let Some(before) = self.blade.replace(blade) else {
            (self.rest, self.cut) = (rest, 0.0);
            return self.angle(edges);
        };
        self.rest = wrap(self.rest + wrap(rest - self.rest) * ease(seconds, TO_REST));
        let way = (own * ((blade - before) * (40.0 / seconds.max(0.001)))).truncate();
        let speed = ((way.length() - CUT_BEGINS) / (CUT_FULL - CUT_BEGINS)).clamp(0.0, 1.0);
        if cutting && speed > 0.0 {
            let mut lead = wrap(way.to_angle() - self.rest);
            if edges > 1 {
                // The nearer of its two edges leads.
                lead = wrap(lead * 2.0) * 0.5;
            } else if lead.abs() > 2.4 && lead * self.cut < 0.0 {
                // All the way over is the same both ways round: on the way it already took.
                lead -= std::f32::consts::TAU.copysign(lead);
            }
            self.cut += (lead - self.cut) * speed * ease(seconds, INTO_CUT);
        } else if !cutting {
            self.cut -= self.cut * ease(seconds, TO_REST);
        }
        self.angle(edges)
    }

    /// From the hilt's own edge, which is modelled along its Y ([`crate::hilt_glb`]).
    fn angle(&self, edges: u8) -> f32 {
        let turn = wrap(self.rest + self.cut - std::f32::consts::FRAC_PI_2);
        if edges > 1 {
            wrap(turn * 2.0) * 0.5
        } else {
            turn
        }
    }
}

/// One sword of one player.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Sword {
    wrist: Wrist,
    turned: i64,
    /// 0 on the back, 1 in the hand.
    way: f32,
    moved: i64,
}

impl Sword {
    /// The hilt's turn in the world for a sword held at `rotation` by a body at `body`.
    pub(crate) fn held(
        &mut self,
        body: Quat,
        rotation: Quat,
        edges: u8,
        cutting: bool,
        now: i64,
    ) -> Quat {
        let gap = now - self.turned;
        if !(0..=UNSEEN).contains(&gap) {
            self.wrist = Wrist::default();
        }
        let hold = body.inverse() * rotation;
        // A second view of the same frame changes nothing.
        let turn = if gap == 0 && self.wrist.blade.is_some() {
            self.wrist.angle(edges)
        } else {
            self.wrist.turn(hold, edges, cutting, gap as f32 * 0.001)
        };
        self.turned = now;
        rotation * Quat::from_rotation_z(turn)
    }

    /// Whether it was last in the hand, or nearly.
    pub(crate) fn in_hand(&self) -> bool {
        self.way > 0.5
    }

    /// How far the sword is on its way to the hand (1) or the back (0), `wanted` in the hand.
    pub(crate) fn way(&mut self, wanted: bool, now: i64) -> f32 {
        let gap = now - self.moved;
        self.moved = now;
        let end = if wanted { 1.0 } else { 0.0 };
        if !(0..=UNSEEN).contains(&gap) {
            self.way = end;
        } else if wanted {
            self.way = (self.way + gap as f32 / DRAWING).min(1.0);
        } else {
            self.way = (self.way - gap as f32 / PUTTING).max(0.0);
        }
        self.way
    }
}

/// The turn of a sword held still, for the menus' model: its edge ahead of `body`.
pub(crate) fn at_rest(body: Quat, rotation: Quat, edges: u8) -> Quat {
    let turn = Wrist::default().turn(body.inverse() * rotation, edges, false, 0.0);
    rotation * Quat::from_rotation_z(turn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

    /// Which way the edge looks for a hilt turned `rotation`.
    fn edge(rotation: Quat) -> Vec3 {
        rotation * Vec3::Y
    }

    #[test]
    fn at_rest_the_edge_looks_ahead_whatever_the_hand_does() {
        for roll in 0..12 {
            // Upright, and leaning to a side.
            for lean in [0.0, 0.5, -0.7] {
                let hold = Quat::from_rotation_y(lean) * Quat::from_rotation_z(roll as f32 * 0.55);
                let body = Quat::from_rotation_z(1.1);
                let held = at_rest(body, body * hold, 1);
                let ahead = body * AHEAD;
                assert!(
                    edge(held).dot(ahead) > 0.95,
                    "{roll} {lean}: {}",
                    edge(held)
                );
                // The blade stays where it was.
                assert!((held * Vec3::Z - body * hold * Vec3::Z).length() < 1e-4);
            }
        }
        // Pointing ahead itself, its edge looks down.
        let hold = Quat::from_rotation_arc(Vec3::Z, AHEAD) * Quat::from_rotation_z(2.0);
        assert!(edge(at_rest(Quat::IDENTITY, hold, 1)).z < -0.95);
    }

    #[test]
    fn the_edge_leads_forehand_and_backhand_cuts_and_comes_back() {
        for way in [1.0f32, -1.0] {
            let mut sword = Sword::default();
            let mut held = Quat::IDENTITY;
            let hold = |ms: i64| {
                // A cut from side to side before the wearer: 2.6 radians in 260 ms.
                let t = (ms as f32 / 260.0).min(1.0);
                Quat::from_rotation_y(way * (-1.3 + 2.6 * t)) * Quat::from_rotation_z(0.4)
            };
            for ms in (0..=200).step_by(8) {
                held = sword.held(Quat::IDENTITY, hold(ms), 1, true, 1_000 + ms);
            }
            let moving = (hold(208) * Vec3::Z - hold(200) * Vec3::Z).normalize();
            assert!(
                edge(held).dot(moving) > 0.8,
                "{way}: {}",
                edge(held).dot(moving)
            );
            for ms in (264..=1_400).step_by(8) {
                held = sword.held(Quat::IDENTITY, Quat::IDENTITY, 1, false, 1_000 + ms);
            }
            assert!(edge(held).dot(AHEAD) > 0.98, "{}", edge(held));
        }
    }

    #[test]
    fn a_sword_with_two_edges_never_turns_more_than_a_quarter() {
        for roll in 0..40 {
            let mut wrist = Wrist::default();
            let hold = Quat::from_rotation_z(roll as f32 * 0.16);
            let turn = wrist.turn(hold, 2, false, 0.0);
            assert!(turn.abs() <= FRAC_PI_2 + 1e-4, "{turn}");
            let held = hold * Quat::from_rotation_z(turn);
            assert!(edge(held).dot(AHEAD).abs() > 0.99);
        }
    }

    #[test]
    fn a_second_view_of_a_frame_changes_nothing_and_a_gap_starts_anew() {
        let mut sword = Sword::default();
        let hold = Quat::from_rotation_z(0.3);
        let first = sword.held(Quat::IDENTITY, hold, 1, false, 500);
        assert_eq!(sword.held(Quat::IDENTITY, hold, 1, false, 500), first);
        assert_eq!(sword.way(true, 500), 1.0, "first seen in the hand");
        assert!(sword.way(false, 516) < 1.0);
        assert_eq!(sword.way(false, 516 + 200), 1.0 - 216.0 / PUTTING);
        assert_eq!(sword.way(false, 5_000), 0.0, "out of sight, put away");
        let drawn = sword.way(true, 5_100);
        assert!(drawn > 0.0 && drawn < 1.0);
        assert_eq!(sword.way(true, 5_300), 1.0);
    }

    #[test]
    fn every_rest_is_behind_or_beside_the_body_and_the_second_sword_mirrors_it() {
        let back = Vec3::new(0.0, 4.0, 18.0);
        for rest in Rest::ALL {
            assert_eq!(Rest::parse(rest.word()), rest);
            let (grip, turn) = rest.upright(back, 0);
            let (other, mirrored) = rest.upright(back, 1);
            let blade = turn * Vec3::Z;
            assert!((turn.length() - 1.0).abs() < 1e-4);
            assert!(edge(turn).z >= 0.0, "{rest:?}");
            assert!((blade.x + (mirrored * Vec3::Z).x).abs() < 1e-4, "{rest:?}");
            assert!((grip.x + other.x).abs() < 1.0, "{rest:?} {grip} {other}");
            if rest != Rest::Hip {
                // All along it lies against the back, no part of it in the body or off it.
                for along in [-8.0, 0.0, 20.0, 44.0] {
                    let ahead = (grip + blade * along - back).dot(AHEAD);
                    assert!((-1.5..1.0).contains(&ahead), "{rest:?} {ahead}");
                }
            }
        }
        assert_eq!(Rest::parse("nonsense"), Rest::Back);
        let (grip, _) = Rest::Back.upright(back, 0);
        assert!(
            grip.x < 0.0 && grip.z > back.z,
            "over the right shoulder: {grip}"
        );
    }

    #[test]
    fn the_resting_place_follows_the_back() {
        let bolt = |turn: Quat, at: Vec3| {
            let m = Mat3::from_quat(turn);
            std::array::from_fn(|row| [m.x_axis[row], m.y_axis[row], m.z_axis[row], at[row]])
        };
        let own = Quat::from_rotation_x(0.7);
        let upright = Vec3::new(0.0, 4.0, 18.0);
        let still = Back::new(bolt(own, upright), bolt(own, upright)).unwrap();
        let bow = Quat::from_rotation_x(0.5);
        let bowed = Back::new(bolt(own, upright), bolt(bow * own, bow * upright)).unwrap();
        for rest in Rest::ALL {
            let (a, b) = (still.place(rest, 0), bowed.place(rest, 0));
            assert!((bow * Vec3::from_array(a.grip) - Vec3::from_array(b.grip)).length() < 1e-3);
            let turned = bow * Quat::from_array(a.rotation);
            assert!(turned.dot(Quat::from_array(b.rotation)).abs() > 0.9999);
        }
        assert!(Back::new([[0.0; 4]; 3], bolt(own, upright)).is_none());
    }

    #[test]
    fn the_flight_starts_on_the_back_ends_in_the_hand_and_goes_over() {
        let back = (Vec3::new(-8.0, 6.0, 30.0), Quat::from_rotation_x(PI * 0.8));
        let hand = (Vec3::new(-10.0, -12.0, 8.0), Quat::from_rotation_y(0.3));
        assert!((flight(back, hand, 0.0).0 - back.0).length() < 1e-4);
        assert!((flight(back, hand, 1.0).0 - hand.0).length() < 1e-4);
        assert!(flight(back, hand, 0.4).0.z > back.0.z);
    }
}
