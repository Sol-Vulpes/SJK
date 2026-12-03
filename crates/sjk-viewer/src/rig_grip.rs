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
//! the wrist without turning. Bolts, sabers, traces and hits keep the driver's pose.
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
/// Nearest and farthest the left wrist may sit along the hilt from the right hand's
/// bolt for the hands to share one hilt (a staff's far end lies beyond).
const ALONG_MIN: f32 = 1.0;
const ALONG_MAX: f32 = 10.0;

/// The rig's left arm joints and the driver bones they follow, found at load.
#[derive(Clone, Copy, Debug)]
pub(super) struct LeftGrip {
    shoulder: usize,
    elbow: usize,
    wrist: usize,
    /// The driver's left hand bone and its base position (the wrist).
    wrist_bone: usize,
    wrist_base: Vec3A,
}

impl LeftGrip {
    /// `None` when the driver or the rig lacks the left arm.
    pub(super) fn new(rig: &RigModel, driver: &Gla) -> Option<Self> {
        let bone = |name: &str| driver.bones.iter().position(|b| b.name == name);
        let joint = |bone: usize| {
            rig.order
                .iter()
                .copied()
                .find(|&joint| rig.driven[joint].is_some_and(|driven| driven.bone == bone))
        };
        let (shoulder_bone, elbow_bone, wrist_bone) =
            (bone("lhumerus")?, bone("lradius")?, bone("lhand")?);
        Some(Self {
            shoulder: joint(shoulder_bone)?,
            elbow: joint(elbow_bone)?,
            wrist: joint(wrist_bone)?,
            wrist_bone,
            wrist_base: affine(&driver.bones[wrist_bone].base_pose).translation,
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
        if scratch.blended || scratch.pose.len() != rig.joints.len() {
            return false;
        }
        let (Ok(Some(bolt)), Some(hilt_bone)) = (
            mesh.surface_bolt_matrix(HILT_BOLT, 0, bones),
            mesh.surface_bolt_bone(HILT_BOLT, 0),
        ) else {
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
        let grip = rig.retarget_point(hilt_bone, bones, Some(scratch), driver_wrist);
        let at = |joint: usize| scratch.pose[joint].translation;
        let (shoulder, elbow, wrist) = (at(self.shoulder), at(self.elbow), at(self.wrist));
        let target = wrist + (grip - wrist) * fade;
        let Some(solved) = solve_arm(shoulder, elbow, wrist, target) else {
            return false;
        };
        let hand = Affine3A::from_translation((solved.wrist - wrist).into());
        let fore = solved.fore * solved.upper;
        for (joint, pose) in scratch.pose.iter_mut().enumerate() {
            let moved = match self.part(rig, joint) {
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

    /// Which of the arm's three joints `joint` moves with: the nearest it hangs under.
    fn part(&self, rig: &RigModel, joint: usize) -> Part {
        let mut at = Some(joint);
        while let Some(current) = at {
            if current == self.wrist {
                return Part::Hand;
            }
            if current == self.elbow {
                return Part::Fore;
            }
            if current == self.shoulder {
                return Part::Upper;
            }
            at = rig.joints[current].parent;
        }
        Part::Other
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Other,
    Upper,
    Fore,
    Hand,
}

/// How fully the wrist grips the hilt (`axis` from `origin`, the right hand's bolt): 1
/// on the line, fading to 0 [`OFF_HILT`] away. `None` off the hilt.
fn on_hilt(axis: Vec3A, origin: Vec3A, wrist: Vec3A) -> Option<f32> {
    let axis = axis.try_normalize()?;
    let offset = wrist - origin;
    let along = offset.dot(axis);
    let radial = (offset - axis * along).length();
    if !(ALONG_MIN..=ALONG_MAX).contains(&along.abs()) {
        return None;
    }
    let fade = 1.0 - smoothstep(ON_HILT, OFF_HILT, radial);
    (fade > 1e-3).then_some(fade)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The two-bone solve: the upper arm turned about the shoulder, then the forearm about
/// the new elbow, keeping both lengths and the elbow's side.
#[derive(Debug)]
struct SolvedArm {
    upper: Affine3A,
    fore: Affine3A,
    /// The wrist where the solve put it (the target, or as near as the arm reaches).
    wrist: Vec3A,
}

/// A turn by `rotation` about `centre`.
fn about(centre: Vec3A, rotation: Quat) -> Affine3A {
    Affine3A::from_translation(centre.into())
        * Affine3A::from_quat(rotation)
        * Affine3A::from_translation((-centre).into())
}

fn solve_arm(shoulder: Vec3A, elbow: Vec3A, wrist: Vec3A, target: Vec3A) -> Option<SolvedArm> {
    let upper_length = (elbow - shoulder).length();
    let fore_length = (wrist - elbow).length();
    let reach = target - shoulder;
    let distance = reach.length();
    // A NaN joint passes the length checks below and would panic in `clamp`.
    if !(upper_length + fore_length + distance).is_finite() {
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
    // The elbow stays on the side it bends to now.
    let bend = (elbow - shoulder) - toward * (elbow - shoulder).dot(toward);
    let bend = bend.try_normalize()?;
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
        let solved = solve_arm(shoulder, elbow, wrist, target).expect("solvable");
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
}
