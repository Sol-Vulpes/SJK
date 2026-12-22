//! A rig model's left hand on a two-handed hilt.
//!
//! A rig copies the driver's turns onto its own bone lengths and aims each bone at the
//! next joint (`docs/rig-models.md`), so its left hand lands wherever its arm's
//! proportions take it, not on the hilt its right hand holds; moving its joints or mesh
//! in the model does not help (the aims undo it). While the driver's left wrist grips
//! the hilt, [`LeftGrip::apply`] fits the rig's own arm after the pose: the rig's wrist
//! goes where the driver's sits from the hilt, carried onto the rig's right hand as the
//! saber is (scaled by the hand's size), and the shoulder, elbow and wrist are solved to
//! reach it (two bones, the elbow kept on its side); the hand and the fingers move with
//! the wrist without turning. The saber, on the right hand, stays where the pose put
//! it, and traces and hits keep the driver's pose; bolts and Force points on the left
//! arm are read from the rig's pose, so they follow the fitted hand.
use glam::{Affine3A, Quat, Vec3A};
use sjk_model::{Gla, Glm};

use super::{RigModel, Scratch, affine};

/// The bolt surface the saber hangs on.
const HILT_BOLT: &str = "*r_hand";
/// The driver's left wrist counts as on the hilt within this distance of its line; the
/// fit fades out between it and [`OFF_HILT`] so a hand letting go does not jump. A
/// gripping wrist sits 3.0 to 3.4 units off the line in the stock stances (the fist,
/// not the wrist, is around the hilt).
const ON_HILT: f32 = 3.5;
const OFF_HILT: f32 = 5.0;
/// How far along the hilt from the right hand's bolt the left wrist may sit for the
/// hands to share one hilt: the fit is full between [`NEAR_ON`] and [`FAR_ON`] and
/// fades out to none at [`NEAR_OFF`] (the right hand itself) and [`FAR_OFF`] (a staff's
/// far end lies beyond), so a hand sliding past either end does not snap back.
const NEAR_OFF: f32 = 1.0;
const NEAR_ON: f32 = 2.0;
const FAR_ON: f32 = 8.0;
const FAR_OFF: f32 = 10.0;
/// The bind pose's elbow side counts this much (in upper arm lengths) against the
/// elbow's own offset from the shoulder-to-wrist line: a bent arm keeps the side it
/// bends to, a nearly straight one (whose offset is too small to trust) takes the
/// bind pose's.
pub(super) const POLE_WEIGHT: f32 = 0.05;
/// A bind pose whose elbow sits less than this far (in upper arm lengths) off the
/// shoulder-to-wrist line is straight: its bend says nothing, and the elbow points back.
const BIND_BENT: f32 = 0.05;

/// The rig's left arm joints and the driver bones and bolt they follow, found at load.
#[derive(Clone, Debug)]
pub(super) struct LeftGrip {
    shoulder: usize,
    elbow: usize,
    wrist: usize,
    /// The driver's left hand bone and its base position (the wrist).
    wrist_bone: usize,
    wrist_base: Vec3A,
    /// The hilt bolt's surface in the driver's mesh and the bone that carries it.
    hilt_surface: usize,
    hilt_bone: usize,
    /// The side the elbow points to in the bind pose, in the shoulder joint's frame
    /// (it turns and twists with the upper arm). `None` when the bind pose gives none.
    pole: Option<Vec3A>,
    /// Which part of the arm each rig joint moves with.
    parts: Box<[Part]>,
}

impl LeftGrip {
    /// `None` when the driver or the rig lacks the left arm, or the driver's mesh
    /// (`mesh`, which every actor wearing the rig draws) lacks the hilt bolt.
    pub(super) fn new(rig: &RigModel, driver: &Gla, mesh: &Glm) -> Option<Self> {
        let bone = |name: &str| driver.bones.iter().position(|b| b.name == name);
        let joint = |bone: usize| {
            rig.order
                .iter()
                .copied()
                .find(|&joint| rig.driven[joint].is_some_and(|driven| driven.bone == bone))
        };
        let (shoulder_bone, elbow_bone, wrist_bone) =
            (bone("lhumerus")?, bone("lradius")?, bone("lhand")?);
        let (shoulder, elbow, wrist) = (
            joint(shoulder_bone)?,
            joint(elbow_bone)?,
            joint(wrist_bone)?,
        );
        let hilt_surface = mesh
            .hierarchy
            .iter()
            .position(|surface| surface.name.eq_ignore_ascii_case(HILT_BOLT))?;
        let hilt_bone = mesh.surface_bolt_bone(HILT_BOLT, 0)?;
        let bind = |joint: usize| rig.joints[joint].bind;
        let pole = bind_pole(
            bind(shoulder).translation,
            bind(elbow).translation,
            bind(wrist).translation,
        )
        .map(|pole| bind(shoulder).matrix3.inverse() * pole);
        let parts = (0..rig.joints.len())
            .map(|joint| part(rig, joint, shoulder, elbow, wrist))
            .collect();
        Some(Self {
            shoulder,
            elbow,
            wrist,
            wrist_bone,
            wrist_base: affine(&driver.bones[wrist_bone].base_pose).translation,
            hilt_surface,
            hilt_bone,
            pole,
            parts,
        })
    }

    /// Fit `scratch`'s pose (posed from `bones`, the driver's, whose mesh `mesh` holds
    /// the hilt bolt). `false` (the pose untouched) off the hilt, during a rig clip, or
    /// when the arm cannot reach.
    pub(super) fn apply(
        &self,
        rig: &RigModel,
        mesh: &Glm,
        bones: &[[[f32; 4]; 3]],
        scratch: &mut Scratch,
    ) -> bool {
        if scratch.blended
            || scratch.pose.len() != rig.joints.len()
            || self.parts.len() != rig.joints.len()
        {
            return false;
        }
        let Ok(Some(bolt)) = mesh.surface_bolt_matrix_at(self.hilt_surface, 0, bones) else {
            return false;
        };
        let Some(wrist_matrix) = bones.get(self.wrist_bone) else {
            return false;
        };
        let hilt = affine(&bolt);
        let driver_wrist = affine(wrist_matrix).transform_point3a(self.wrist_base);
        let Some(fade) = on_hilt(hilt.matrix3.z_axis, hilt.translation, driver_wrist) else {
            return false;
        };
        // Where the driver's wrist sits from the hilt, carried onto the rig's right hand.
        let grip = rig.retarget_point(self.hilt_bone, bones, Some(scratch), driver_wrist);
        let at = |joint: usize| scratch.pose[joint].translation;
        let (shoulder, elbow, wrist) = (at(self.shoulder), at(self.elbow), at(self.wrist));
        let target = wrist + (grip - wrist) * fade;
        // The bind pose's elbow side, turned with the upper arm; it counts as much as
        // the fit does, so a fit fading in starts from the pose as it is.
        let pole = self.pole.map_or(Vec3A::ZERO, |pole| {
            (scratch.pose[self.shoulder].matrix3 * pole).normalize_or_zero() * POLE_WEIGHT * fade
        });
        let Some(solved) = solve_arm(shoulder, elbow, wrist, target, pole) else {
            return false;
        };
        let hand = Affine3A::from_translation((solved.wrist - wrist).into());
        let fore = solved.fore * solved.upper;
        for (pose, part) in scratch.pose.iter_mut().zip(&self.parts) {
            let moved = match part {
                Part::Other => continue,
                Part::Upper => solved.upper,
                Part::Fore => fore,
                Part::Hand => hand,
            };
            *pose = moved * *pose;
        }
        let Scratch { pose, palette, .. } = scratch;
        rig.fill_palette(pose, palette);
        true
    }
}

/// Which of the arm's three joints `joint` moves with: the nearest it hangs under.
pub(super) fn part(
    rig: &RigModel,
    joint: usize,
    shoulder: usize,
    elbow: usize,
    wrist: usize,
) -> Part {
    let mut at = Some(joint);
    while let Some(current) = at {
        if current == wrist {
            return Part::Hand;
        }
        if current == elbow {
            return Part::Fore;
        }
        if current == shoulder {
            return Part::Upper;
        }
        at = rig.joints[current].parent;
    }
    Part::Other
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Other,
    Upper,
    Fore,
    Hand,
}

/// The side the elbow points to in the bind pose (driver model space, -Y the front):
/// its offset from the shoulder-to-wrist line when the arm is bent, otherwise back
/// (+Y) across the upper arm. `None` for an upper arm along Y or no length.
pub(super) fn bind_pole(shoulder: Vec3A, elbow: Vec3A, wrist: Vec3A) -> Option<Vec3A> {
    let upper = elbow - shoulder;
    let bent = (wrist - shoulder)
        .try_normalize()
        .map(|toward| upper - toward * upper.dot(toward))
        .filter(|bend| bend.length() > BIND_BENT * upper.length());
    bent.or_else(|| {
        let along = upper.try_normalize()?;
        let back = Vec3A::Y - along * along.y;
        (back.length() > 0.1).then_some(back)
    })?
    .try_normalize()
}

/// How fully the wrist grips the hilt (`axis` from `origin`, the right hand's bolt): 1
/// on the line between [`NEAR_ON`] and [`FAR_ON`] along it, fading to 0 [`OFF_HILT`]
/// away from it and at [`NEAR_OFF`] and [`FAR_OFF`] along it. `None` off the hilt.
fn on_hilt(axis: Vec3A, origin: Vec3A, wrist: Vec3A) -> Option<f32> {
    let axis = axis.try_normalize()?;
    let offset = wrist - origin;
    let along = offset.dot(axis);
    let radial = (offset - axis * along).length();
    let along = along.abs();
    let fade = (1.0 - smoothstep(ON_HILT, OFF_HILT, radial))
        * smoothstep(NEAR_OFF, NEAR_ON, along)
        * (1.0 - smoothstep(FAR_ON, FAR_OFF, along));
    (fade > 1e-3).then_some(fade)
}

pub(super) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The two-bone solve: the upper arm turned about the shoulder, then the forearm about
/// the new elbow, keeping both lengths and the elbow's side.
#[derive(Debug)]
pub(super) struct SolvedArm {
    pub(super) upper: Affine3A,
    pub(super) fore: Affine3A,
    /// The wrist where the solve put it (the target, or as near as the arm reaches).
    pub(super) wrist: Vec3A,
}

/// A turn by `rotation` about `centre`.
pub(super) fn about(centre: Vec3A, rotation: Quat) -> Affine3A {
    Affine3A::from_translation(centre.into())
        * Affine3A::from_quat(rotation)
        * Affine3A::from_translation((-centre).into())
}

/// `pole` is the side the elbow should bend to, its length how much it counts (in upper
/// arm lengths) against the elbow's own offset from the shoulder-to-target line.
pub(super) fn solve_arm(
    shoulder: Vec3A,
    elbow: Vec3A,
    wrist: Vec3A,
    target: Vec3A,
    pole: Vec3A,
) -> Option<SolvedArm> {
    let upper_length = (elbow - shoulder).length();
    let fore_length = (wrist - elbow).length();
    let reach = target - shoulder;
    let distance = reach.length();
    // A NaN joint passes the length checks below and would panic in `clamp`.
    if !(upper_length + fore_length + distance).is_finite() || !pole.is_finite() {
        return None;
    }
    if upper_length < 1e-3 || fore_length < 1e-3 || distance < 1e-3 {
        return None;
    }
    let distance = distance.clamp(
        (upper_length - fore_length).abs() + 1e-3,
        upper_length + fore_length - 1e-3,
    );
    let toward = reach.normalize();
    let across = |v: Vec3A| v - toward * v.dot(toward);
    // The elbow stays on the side it bends to now; the pole decides when the arm is
    // (nearly) straight and that side is noise.
    let pole = across(pole) * upper_length;
    let bend = (across(elbow - shoulder) + pole)
        .try_normalize()
        .or_else(|| pole.try_normalize())?;
    let cos = ((upper_length * upper_length + distance * distance - fore_length * fore_length)
        / (2.0 * upper_length * distance))
        .clamp(-1.0, 1.0);
    let new_elbow = shoulder + (toward * cos + bend * (1.0 - cos * cos).sqrt()) * upper_length;
    let new_wrist = shoulder + toward * distance;
    let upper = about(
        shoulder,
        Quat::from_rotation_arc(
            (elbow - shoulder).normalize().into(),
            (new_elbow - shoulder).normalize().into(),
        ),
    );
    let turned_wrist = upper.transform_point3a(wrist);
    let fore = about(
        new_elbow,
        Quat::from_rotation_arc(
            (turned_wrist - new_elbow).try_normalize()?.into(),
            (new_wrist - new_elbow).try_normalize()?.into(),
        ),
    );
    Some(SolvedArm {
        upper,
        fore,
        wrist: fore.transform_point3a(turned_wrist),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arm_keeps_its_lengths_and_the_wrist_reaches_the_target() {
        let shoulder = Vec3A::new(6.0, 1.0, 54.0);
        let elbow = Vec3A::new(10.0, -3.0, 46.0);
        let wrist = Vec3A::new(4.0, -9.0, 42.0);
        let target = wrist + Vec3A::new(0.3, 0.9, -0.4);
        for pole in [Vec3A::ZERO, Vec3A::Y * POLE_WEIGHT] {
            let solved = solve_arm(shoulder, elbow, wrist, target, pole).expect("solvable");
            let new_elbow = solved.upper.transform_point3a(elbow);
            assert!(((new_elbow - shoulder).length() - (elbow - shoulder).length()).abs() < 1e-3);
            assert!(((solved.wrist - new_elbow).length() - (wrist - elbow).length()).abs() < 1e-3);
            assert!((solved.wrist - target).length() < 1e-3);
            // The forearm's own transform carries the wrist there too.
            let carried = solved
                .fore
                .transform_point3a(solved.upper.transform_point3a(wrist));
            assert!((carried - target).length() < 1e-3);
        }
    }

    #[test]
    fn a_straight_arm_bends_to_the_pole_side() {
        // A straight arm hanging down, its elbow a hair in front of the line (-Y): the
        // target pulls the wrist up, and the pole (back, +Y) decides the side.
        let shoulder = Vec3A::new(0.0, 0.0, 50.0);
        let elbow = Vec3A::new(0.0, -0.01, 40.0);
        let wrist = Vec3A::new(0.0, 0.0, 30.0);
        let target = Vec3A::new(0.0, 0.0, 36.0);
        let bend_side = |pole: Vec3A| {
            let solved = solve_arm(shoulder, elbow, wrist, target, pole).expect("solvable");
            solved.upper.transform_point3a(elbow).y
        };
        // Without a pole the noise picks the front; with one it bends back, either way
        // the noise lies.
        assert!(bend_side(Vec3A::ZERO) < -1.0);
        assert!(bend_side(Vec3A::Y * POLE_WEIGHT) > 1.0);
        let behind = Vec3A::new(0.0, 0.01, 40.0);
        let solved =
            solve_arm(shoulder, behind, wrist, target, Vec3A::Y * POLE_WEIGHT).expect("solvable");
        assert!(solved.upper.transform_point3a(behind).y > 1.0);
        // A clearly bent arm keeps its own side against the pole.
        let bent = Vec3A::new(0.0, -4.0, 40.0);
        let solved =
            solve_arm(shoulder, bent, wrist, target, Vec3A::Y * POLE_WEIGHT).expect("solvable");
        assert!(solved.upper.transform_point3a(bent).y < -1.0);
    }

    #[test]
    fn the_bind_pole_is_the_bend_or_else_back() {
        let shoulder = Vec3A::new(0.0, 0.0, 50.0);
        let wrist = Vec3A::new(20.0, 0.0, 50.0);
        // A T-pose arm with its elbow out behind the line: that side.
        let pole = bind_pole(shoulder, Vec3A::new(10.0, 2.0, 50.0), wrist).unwrap();
        assert!((pole - Vec3A::Y).length() < 1e-4);
        // Bent forward: forward.
        let pole = bind_pole(shoulder, Vec3A::new(10.0, -2.0, 51.0), wrist).unwrap();
        assert!(pole.y < -0.8);
        // Straight (a hair off): back across the upper arm.
        let pole = bind_pole(shoulder, Vec3A::new(10.0, -0.1, 50.0), wrist).unwrap();
        assert!((pole - Vec3A::Y).length() < 0.02);
        // Straight along Y: no side to give.
        assert_eq!(
            bind_pole(
                shoulder,
                Vec3A::new(0.0, 10.0, 50.0),
                Vec3A::new(0.0, 20.0, 50.0)
            ),
            None
        );
    }

    #[test]
    fn the_hilt_check_says_how_fully_the_hand_grips() {
        let axis = Vec3A::Z;
        // On the line, below the right hand or above it: fully.
        assert_eq!(
            on_hilt(axis, Vec3A::ZERO, Vec3A::new(1.0, 0.0, -5.0)),
            Some(1.0)
        );
        assert_eq!(
            on_hilt(axis, Vec3A::ZERO, Vec3A::new(0.0, 1.0, 5.0)),
            Some(1.0)
        );
        // Half way between on and off: half the fit.
        let fade = on_hilt(axis, Vec3A::ZERO, Vec3A::new(4.25, 0.0, -5.0)).unwrap();
        assert!((fade - 0.5).abs() < 1e-4);
        // Off the hilt (a dual saber's hand), at the right hand itself, or no hilt axis.
        assert_eq!(on_hilt(axis, Vec3A::ZERO, Vec3A::new(8.0, 0.0, -5.0)), None);
        assert_eq!(on_hilt(axis, Vec3A::ZERO, Vec3A::new(0.0, 0.0, -0.5)), None);
        assert_eq!(
            on_hilt(Vec3A::ZERO, Vec3A::ZERO, Vec3A::new(0.0, 0.0, -5.0)),
            None
        );
    }

    #[test]
    fn the_fit_fades_out_towards_both_ends_of_the_hilt() {
        let axis = Vec3A::Z;
        let along = |z: f32| on_hilt(axis, Vec3A::ZERO, Vec3A::new(1.0, 0.0, z)).unwrap_or(0.0);
        // Half way through each end's ramp: half the fit, on either side of the hand.
        let near_half = (NEAR_OFF + NEAR_ON) / 2.0;
        let far_half = (FAR_ON + FAR_OFF) / 2.0;
        for sign in [-1.0, 1.0] {
            assert!((along(sign * near_half) - 0.5).abs() < 1e-4);
            assert!((along(sign * far_half) - 0.5).abs() < 1e-4);
            assert_eq!(along(sign * NEAR_ON), 1.0);
            assert_eq!(along(sign * FAR_ON), 1.0);
            assert_eq!(along(sign * NEAR_OFF), 0.0);
            assert_eq!(along(sign * FAR_OFF), 0.0);
        }
        // A hand sliding along the hilt and past either end: the fit never jumps.
        let steps = 4000;
        let mut last = along(0.0);
        for step in 1..=steps {
            let z = 12.0 * step as f32 / steps as f32;
            let now = along(z);
            assert!((now - last).abs() < 0.01, "jump at {z}: {last} to {now}");
            last = now;
        }
        // Fading along and off the line multiply.
        let both = on_hilt(axis, Vec3A::ZERO, Vec3A::new(4.25, 0.0, far_half)).unwrap();
        assert!((both - 0.25).abs() < 1e-4);
    }
}
