//! Eyelids: the joints a rig model's manifest names on its `lid` lines shut its eyes, when
//! the game blinks them (`CG_G2PlayerHeadAnims`, [`sjk_client::head_anims`]) and for as long
//! as the player is dead. The stock head turns its `leye` and `reye` bones by a fixed angle
//! for this; a rig's lids are its own, so each line says how its joint shuts: turned about
//! the model's left-right axis at the joint (its front down when positive), then slid down
//! and forward if a turn alone does not cover the eye.
//!
//! The timers decide only when the eyes are shut; the lids ease there ([`BLINK_SECONDS`],
//! [`DEATH_SECONDS`]) rather than snap. The joints under a lid (lashes) go along with it.
//! It happens after the animation, any clip and the eyes' turn, before the dynamic chains.

use super::Joint;
use glam::{Affine3A, Quat, Vec3A};

/// How long a lid takes to shut or open in a blink: `CG_G2SetHeadBlink`'s blend time,
/// which the stock game passes along but never plays.
const BLINK_SECONDS: f32 = sjk_client::head_anims::BLINK_BLEND_MILLIS as f32 / 1_000.0;
/// How long a dying player's eyes take to fall shut.
const DEATH_SECONDS: f32 = 0.5;
/// A step longer than this (a hitch, the first pose) sets the lids at once.
const MAX_STEP: f32 = 0.1;

/// A manifest's `lid` line.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub(crate) joint: String,
    /// The turn that shuts it, degrees, its front down when positive.
    pub(crate) degrees: f32,
    /// The slide that goes with it, game units.
    pub(crate) down: f32,
    pub(crate) forward: f32,
}

/// Read a `lid` line's words after the key: `<joint> <degrees> [<down> [<forward>]]`.
pub(super) fn parse(words: &[&str]) -> Option<Line> {
    let [joint, numbers @ ..] = words else {
        return None;
    };
    if numbers.is_empty() || numbers.len() > 3 {
        return None;
    }
    let mut values = [0.0_f32; 3];
    for (value, word) in values.iter_mut().zip(numbers) {
        *value = word.parse().ok().filter(|n: &f32| n.is_finite())?;
    }
    let [degrees, down, forward] = values;
    (degrees.abs() <= 180.0).then(|| Line {
        joint: (*joint).to_owned(),
        degrees,
        down,
        forward,
    })
}

/// A rig's lids, read once at load.
#[derive(Clone, Debug, Default)]
pub(super) struct Lids {
    lids: Vec<Lid>,
}

#[derive(Clone, Debug)]
struct Lid {
    joint: usize,
    /// The joints anywhere under it, which it carries.
    under: Vec<usize>,
    /// On her left (+X in the bind pose): the eye a wink shuts.
    left: bool,
    turn: f32,
    slide: Vec3A,
}

/// One actor's lids: what the game wants of them, and how far shut they are.
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    /// The left and the right eye are to be shut.
    wanted: [bool; 2],
    /// By death, not a blink.
    dead: bool,
    /// How far shut each is, 0 to 1.
    shut: [f32; 2],
}

impl State {
    pub(super) fn want(&mut self, shut: [bool; 2], dead: bool) {
        self.wanted = shut;
        self.dead = dead;
    }

    /// Ease the lids on by `step` seconds (`None`: the first pose).
    fn ease(&mut self, step: Option<f32>) {
        let seconds = if self.dead {
            DEATH_SECONDS
        } else {
            BLINK_SECONDS
        };
        let most = match step {
            Some(step) if (0.0..=MAX_STEP).contains(&step) => step / seconds,
            _ => 1.0,
        };
        for (shut, wanted) in self.shut.iter_mut().zip(self.wanted) {
            *shut += (f32::from(u8::from(wanted)) - *shut).clamp(-most, most);
        }
    }
}

impl Lids {
    /// The lids of `lines`, each with its joint's index.
    pub(super) fn new(joints: &[Joint], lines: &[(usize, &Line)]) -> Self {
        let is_under = |mut joint: usize, lid: usize| {
            while let Some(parent) = joints[joint].parent {
                if parent == lid {
                    return true;
                }
                joint = parent;
            }
            false
        };
        Self {
            lids: lines
                .iter()
                .map(|&(joint, line)| Lid {
                    joint,
                    under: (0..joints.len())
                        .filter(|&other| is_under(other, joint))
                        .collect(),
                    left: joints[joint].bind.translation.x > 0.0,
                    turn: line.degrees.to_radians(),
                    // The model faces -Y.
                    slide: Vec3A::new(0.0, -line.forward, -line.down),
                })
                .collect(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.lids.is_empty()
    }

    /// Shut the lids in `pose` (model space) as far as `state` has them, `step` seconds
    /// after the last pose. `share` (0 to 1) is how much of the pose is the driver's: a
    /// clip that plays moves the face its own way.
    pub(super) fn shut(
        &self,
        joints: &[Joint],
        pose: &mut [Affine3A],
        state: &mut State,
        share: f32,
        step: Option<f32>,
    ) {
        state.ease(step);
        for lid in &self.lids {
            let shut = state.shut[usize::from(!lid.left)] * share;
            if shut <= 0.0 {
                continue;
            }
            // The move in the bind pose's model space, brought along by the joint.
            let joint = &joints[lid.joint];
            let at = joint.bind.translation;
            let moved = Affine3A::from_translation((at + lid.slide * shut).into())
                * Affine3A::from_quat(Quat::from_rotation_x(lid.turn * shut))
                * Affine3A::from_translation((-at).into());
            let skin = pose[lid.joint] * joint.inverse_bind;
            let carry = skin * moved * skin.inverse();
            pose[lid.joint] = carry * pose[lid.joint];
            for &under in &lid.under {
                pose[under] = carry * pose[under];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::clips::Rest;
    use super::*;

    const LEFT: usize = 1;
    const RIGHT: usize = 2;
    const LASH: usize = 3;

    fn joint(parent: Option<usize>, above: Vec3A, at: Vec3A) -> Joint {
        let bind = Affine3A::from_translation(at.into());
        let local = Affine3A::from_translation((at - above).into());
        Joint {
            name: String::new(),
            parent,
            bind,
            inverse_bind: bind.inverse(),
            local,
            rest: Rest::of(&local),
            above: Affine3A::IDENTITY,
        }
    }

    /// A head, a lid on each side of it, and a lash 1 unit in front of the left lid.
    fn face(line: &str) -> (Vec<Joint>, Lids) {
        let head = Vec3A::new(0.0, 0.0, 60.0);
        let left = Vec3A::new(1.5, -3.0, 62.0);
        let right = Vec3A::new(-1.5, -3.0, 62.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, head),
            joint(Some(0), head, left),
            joint(Some(0), head, right),
            joint(Some(LEFT), left, left - Vec3A::Y),
        ];
        let words: Vec<&str> = line.split_whitespace().collect();
        let line = parse(&words).expect("the line");
        let lids = Lids::new(&joints, &[(LEFT, &line), (RIGHT, &line)]);
        (joints, lids)
    }

    fn rest(joints: &[Joint]) -> Vec<Affine3A> {
        joints.iter().map(|joint| joint.bind).collect()
    }

    #[test]
    fn a_lid_line_gives_a_turn_and_perhaps_a_slide() {
        let line = parse(&["lid_l", "25"]).unwrap();
        assert_eq!(
            (line.degrees, line.down, line.forward),
            (25.0, 0.0, 0.0),
            "{line:?}"
        );
        let line = parse(&["lid_l", "-6", "0.4", "0.1"]).unwrap();
        assert_eq!((line.degrees, line.down, line.forward), (-6.0, 0.4, 0.1));
        let bad: [&[&str]; 6] = [
            &[],
            &["lid_l"],
            &["lid_l", "shut"],
            &["lid_l", "NaN"],
            &["lid_l", "200"],
            &["lid_l", "1", "2", "3", "4"],
        ];
        for bad in bad {
            assert!(parse(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn a_shut_lid_turns_its_front_down_and_carries_what_hangs_from_it() {
        let (joints, lids) = face("lid 90 0.5 0.25");
        let mut state = State::default();
        state.want([true; 2], false);
        // The head turned a quarter to its left: the lids shut the same way in it.
        let turn = Affine3A::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let mut pose: Vec<Affine3A> = rest(&joints).iter().map(|joint| turn * *joint).collect();
        lids.shut(&joints, &mut pose, &mut state, 1.0, None);
        let back = turn.inverse();
        let lid = back.transform_point3a(pose[LEFT].translation);
        let lash = back.transform_point3a(pose[LASH].translation);
        assert!(
            (lid - Vec3A::new(1.5, -3.25, 61.5)).length() < 1e-3,
            "{lid:?}"
        );
        // From a unit in front of the lid to a unit under it.
        assert!(
            (lash - Vec3A::new(1.5, -3.25, 60.5)).length() < 1e-3,
            "{lash:?}"
        );
        assert!((back * pose[0]).abs_diff_eq(joints[0].bind, 1e-4));
    }

    #[test]
    fn a_blink_eases_shut_and_open_and_a_wink_is_the_left_eye_alone() {
        let (joints, lids) = face("lid 20");
        let mut state = State::default();
        let frame = |wanted, state: &mut State| {
            state.want(wanted, false);
            let mut pose = rest(&joints);
            lids.shut(&joints, &mut pose, state, 1.0, Some(BLINK_SECONDS / 2.0));
            state.shut
        };
        assert_eq!(frame([false; 2], &mut state), [0.0; 2]);
        for shut in [[0.5, 0.0], [1.0, 0.0], [1.0, 0.0]] {
            assert_eq!(frame([true, false], &mut state), shut);
        }
        assert_eq!(frame([false; 2], &mut state), [0.5, 0.0]);
        assert_eq!(frame([false; 2], &mut state), [0.0; 2]);
        assert_eq!(frame([true; 2], &mut state), [0.5; 2]);
    }

    #[test]
    fn the_dead_keep_their_eyes_shut_and_open_them_alive_again() {
        let (joints, lids) = face("lid 20");
        let mut state = State::default();
        let frame = |dead, seconds, state: &mut State| {
            state.want([dead; 2], dead);
            let mut pose = rest(&joints);
            lids.shut(&joints, &mut pose, state, 1.0, seconds);
            state.shut[0]
        };
        assert_eq!(frame(false, None, &mut state), 0.0);
        let falling = frame(true, Some(0.05), &mut state);
        assert!((falling - 0.1).abs() < 1e-5, "{falling}");
        for _ in 0..100 {
            frame(true, Some(0.05), &mut state);
        }
        assert_eq!(state.shut, [1.0; 2]);
        assert_eq!(frame(false, Some(0.1), &mut state), 0.0);
        // A body first drawn when dead has them shut at once.
        assert_eq!(frame(true, None, &mut State::default()), 1.0);
    }

    #[test]
    fn a_clip_playing_keeps_its_own_face() {
        let (joints, lids) = face("lid 20");
        let mut state = State::default();
        state.want([true; 2], false);
        let mut pose = rest(&joints);
        lids.shut(&joints, &mut pose, &mut state, 0.0, None);
        assert_eq!(pose, rest(&joints));
    }
}
