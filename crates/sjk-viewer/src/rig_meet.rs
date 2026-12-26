//! A rig's face kept where the driver's is when an animation brings it to another player's.
//!
//! JA+'s kiss (`amkiss`) is one player's animation leaning its face onto the other's, made
//! for two heads of Kyle's size: with the players' boxes touching, the two faces just meet.
//! A rig copies the lean onto its own head (`docs/rig-models.md`), so a cat's muzzle or a
//! cap's brim goes as far into the other's head as it is longer than Kyle's face. In the
//! animations of [`MEETINGS`] [`Meet::apply`] stands the whole rig back by that much, eased
//! in and out. It only moves what is drawn (bolts follow the rig, as for the planted
//! feet): the player's place, traces and hits stay the driver's.
//!
//! A shorter rig has the opposite trouble: bent as far down as Kyle, its brow meets the
//! other's mouth and its own stays under his chin. Its head first tilts back, until its
//! nose is as high as the driver's ([`Meet::tilt`]).
use glam::{Affine3A, Quat, Vec3A};
use sjk_model::{Gla, Glm};

use super::grip::{about, smoothstep};
use super::{RigModel, affine};

/// The driver's animations that lean the face onto another player's, by their names in
/// the game's table (JA+'s `animation.cfg` has them; without it they never play).
///
/// - `BOTH_KISSER`: `amkiss`, the one who kisses. The one kissed (`BOTH_KISSEE`) leans
///   away instead, so a larger head goes from the other and needs nothing.
/// - `BOTH_KISSER1STOP`: the same player straightening up, leant over at its start.
const MEETINGS: [&str; 2] = ["BOTH_KISSER", "BOTH_KISSER1STOP"];

/// The driver's bone with the face.
const HEAD: &str = "cranium";
/// The face at rest is measured in bands this high (game units), from under the head's
/// joint up (the chin of a head bent down)...
const BAND: f32 = 2.0;
const FROM: f32 = -4.0;
const BANDS: usize = 10;
/// ... within this of its middle, so whiskers and hair at its sides do not count.
const HALF_WIDTH: f32 = 1.5;
/// A band's front is the mean of its foremost vertices: one in this many, at least
/// [`FEWEST`].
const FOREMOST: usize = 10;
const FEWEST: usize = 3;
/// A longer face stops this short of where the driver's is (game units): a wide muzzle or
/// a brim cannot pass beside the other's nose as Kyle's face does.
const CLEARANCE: f32 = 0.5;
/// The rig stands back by no more than this (game units).
const FURTHEST: f32 = 8.0;
/// The nose is found on a profile of bands this high (game units), within this of the
/// middle...
const PROFILE_BAND: f32 = 0.5;
const PROFILE_HALF_WIDTH: f32 = 0.8;
/// ... as the first front from the chin up that the face falls back from by this much
/// above it, before anything (a fringe, a brim) stands further out.
const NOSE_STANDS_OUT: f32 = 0.35;
/// A band this far behind the front under it has no vertex on the face (a coarse mesh).
const GAP: f32 = 2.0;
/// The rig's head tilts back when its nose is lower than the driver's by the first of
/// these (game units), fully from the second.
const LOW: f32 = 0.75;
const TOO_LOW: f32 = 1.75;
/// It tilts by no more than this (radians)...
const MAX_TILT: f32 = 0.8;
/// ... and only while the driver's face looks down: none at the first of these downward
/// parts of its direction, all at the second. Upright, a short player is just short.
const LEVEL: f32 = 0.1;
const BENT: f32 = 0.4;
/// How fast it steps back and tilts, and returns: the time of an exponential ease, seconds.
const EASE: f32 = 0.2;

/// Whether the animation `clip`, numbered as in the game's table, is one of [`MEETINGS`].
pub(crate) fn meets(clip: usize) -> bool {
    sjk_client::legacy_animation_name(clip).is_some_and(|name| MEETINGS.contains(&name))
}

/// The fronts of a face, band by band, at rest in model space, and the bone or joint
/// that carries them.
#[derive(Clone, Debug)]
struct Face {
    bone: usize,
    fronts: Box<[Vec3A]>,
    /// The joint and the tip of the nose, when the profile shows one.
    joint: Vec3A,
    nose: Option<Vec3A>,
}

/// The tip of the nose in the rest places `points` of a head at `joint`.
fn nose(joint: Vec3A, points: &[Vec3A]) -> Option<Vec3A> {
    let count = (BANDS as f32 * BAND / PROFILE_BAND) as usize;
    let mut profile: Vec<Option<Vec3A>> = vec![None; count];
    for &point in points {
        let band = (point.z - joint.z - FROM) / PROFILE_BAND;
        if (point.x - joint.x).abs() <= PROFILE_HALF_WIDTH
            && band >= 0.0
            && let Some(front) = profile.get_mut(band as usize)
            && front.is_none_or(|front| point.y < front.y)
        {
            *front = Some(point);
        }
    }
    let mut tip: Option<Vec3A> = None;
    // The model faces -Y. The neck and the throat lie behind the joint's front.
    for front in profile.into_iter().flatten().filter(|p| p.y < joint.y) {
        match tip {
            Some(last) if front.y > last.y + GAP => {}
            Some(last) if front.y > last.y + NOSE_STANDS_OUT => return tip,
            Some(last) if front.y >= last.y => {}
            _ => tip = Some(front),
        }
    }
    None
}

impl Face {
    /// From the rest places of the vertices `bone` carries, standing at `joint`. `None`
    /// for a head without a front (a droid's, a mask on another joint).
    fn new(bone: usize, joint: Vec3A, points: impl Iterator<Item = Vec3A>) -> Option<Self> {
        let points: Vec<_> = points.collect();
        let nose = nose(joint, &points);
        let mut bands = [const { Vec::new() }; BANDS];
        for point in points {
            let band = (point.z - joint.z - FROM) / BAND;
            if (point.x - joint.x).abs() <= HALF_WIDTH
                && band >= 0.0
                && let Some(band) = bands.get_mut(band as usize)
            {
                band.push(point);
            }
        }
        let fronts: Box<[_]> = bands
            .iter_mut()
            .filter(|band| band.len() >= FEWEST)
            .map(|band| {
                // The model faces -Y.
                band.sort_by(|a, b| a.y.total_cmp(&b.y));
                let front = &band[..(band.len() / FOREMOST).max(FEWEST)];
                front.iter().copied().sum::<Vec3A>() / front.len() as f32
            })
            .collect();
        (!fronts.is_empty()).then_some(Self {
            bone,
            fronts,
            joint,
            nose,
        })
    }

    /// The `y` of the foremost front, the face `moved` from rest.
    fn foremost(&self, moved: &Affine3A) -> f32 {
        self.fronts
            .iter()
            .map(|&front| moved.transform_point3a(front).y)
            .fold(f32::MAX, f32::min)
    }
}

/// The driver's and the rig's faces, found at load.
#[derive(Clone, Debug)]
pub(super) struct Meet {
    driver: Face,
    rig: Face,
    /// The rig's head joint and all under it (jaw, eyes, hair).
    head: Box<[usize]>,
}

/// What an actor does about a face it meets.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct State {
    /// Its animation is one of [`MEETINGS`].
    pub(super) meeting: bool,
    /// How far it stands back (game units) and its head tilts back (radians).
    pub(super) back: f32,
    pub(super) tilt: f32,
}

impl Meet {
    /// `None` when the bone map or a mesh has no face.
    pub(super) fn new(rig: &RigModel, driver: &Gla, mesh: &Glm) -> Option<Self> {
        let bone = driver
            .bones
            .iter()
            .position(|bone| bone.name.eq_ignore_ascii_case(HEAD))?;
        // The topmost joint on that bone: the neck may be mapped to another.
        let joint = rig
            .order
            .iter()
            .copied()
            .find(|&joint| rig.driven[joint].is_some_and(|driven| driven.bone == bone))?;
        let lod = mesh.lods.first()?;
        let drawn = lod.surfaces.iter().filter(|surface| {
            mesh.hierarchy
                .get(surface.hierarchy_index)
                .is_some_and(|h| {
                    h.flags & 0x3 == 0 && !h.name.starts_with('*') && !h.name.contains("_cap_")
                })
        });
        let points = drawn.flat_map(|surface| {
            surface.vertices.iter().filter_map(move |vertex| {
                let strongest = vertex
                    .weights
                    .iter()
                    .max_by(|a, b| a.weight.total_cmp(&b.weight))?;
                let on = *surface.bone_references.get(strongest.bone_reference)?;
                (on == bone).then(|| Vec3A::from_array(vertex.position))
            })
        });
        let base = affine(&driver.bones[bone].base_pose).translation;
        let driver = Face::new(bone, base, points)?;
        let points = rig
            .surfaces
            .iter()
            .flat_map(|surface| &surface.vertices)
            .filter(|vertex| usize::from(vertex.joints[0]) == joint)
            .map(|vertex| Vec3A::from_array(vertex.position));
        let face = Face::new(joint, rig.joints[joint].bind.translation, points)?;
        let mut under = vec![false; rig.joints.len()];
        let mut head = Vec::new();
        // Parents come before their children.
        for &index in &rig.order {
            let parent = rig.joints[index].parent;
            if index == joint || parent.is_some_and(|parent| under[parent]) {
                under[index] = true;
                head.push(index);
            }
        }
        Some(Self {
            driver,
            rig: face,
            head: head.into(),
        })
    }

    /// How much further forward the rig's face is in `pose` than the driver's in `bones`.
    pub(super) fn beyond(&self, rig: &RigModel, bones: &[[[f32; 4]; 3]], pose: &[Affine3A]) -> f32 {
        let Some(driver) = bones.get(self.driver.bone) else {
            return 0.0;
        };
        let joint = self.rig.bone;
        let moved = pose[joint] * rig.joints[joint].inverse_bind;
        // -Y is forward.
        self.driver.foremost(&affine(driver)) - self.rig.foremost(&moved)
    }

    /// The turn that tilts the rig's head in `pose` back, the way it faces, to bring its
    /// nose up to the driver's in `bones`: its axis and angle (radians).
    fn tilt(
        &self,
        rig: &RigModel,
        bones: &[[[f32; 4]; 3]],
        pose: &[Affine3A],
    ) -> Option<(Vec3A, f32)> {
        let driver = affine(bones.get(self.driver.bone)?);
        let joint = self.rig.bone;
        let moved = pose[joint] * rig.joints[joint].inverse_bind;
        let (goal, nose) = (self.driver.nose?, self.rig.nose?);
        // The nose goes up on its circle about the head's joint.
        let reach = moved.transform_vector3a(nose - self.rig.joint);
        let axis = reach.cross(Vec3A::Z).try_normalize()?;
        let low = driver.transform_point3a(goal).z - moved.transform_point3a(nose).z;
        let now = reach.z.atan2(reach.truncate().length());
        let wanted = ((reach.z + low) / reach.length()).clamp(-1.0, 1.0).asin();
        let down = -driver
            .transform_vector3a(Vec3A::NEG_Y)
            .normalize_or_zero()
            .z;
        let share = smoothstep(LOW, TOO_LOW, low) * smoothstep(LEVEL, BENT, down);
        Some((axis, (wanted - now).clamp(0.0, MAX_TILT) * share))
    }

    /// Tilt the head of the rig in `pose` and stand it back while it meets a face; `state`
    /// is what it did at the last pose, `step` seconds ago (`None`: the first).
    pub(super) fn apply(
        &self,
        rig: &RigModel,
        bones: &[[[f32; 4]; 3]],
        pose: &mut [Affine3A],
        state: &mut State,
        step: Option<f32>,
    ) {
        let State {
            meeting,
            back,
            tilt,
        } = state;
        let ease = |last: f32, target: f32| {
            let next = step.map_or(target, |step| {
                target + (last - target) * (-step.max(0.0) / EASE).exp()
            });
            if target == 0.0 && next < 1e-3 {
                0.0
            } else {
                next
            }
        };
        // The axis is asked for on the way back too, when the target is none.
        if (*meeting || *tilt != 0.0)
            && let Some((axis, target)) = self.tilt(rig, bones, pose)
        {
            *tilt = ease(*tilt, if *meeting { target } else { 0.0 });
            let turn = about(
                pose[self.rig.bone].translation,
                Quat::from_axis_angle(axis.into(), *tilt),
            );
            for &joint in &self.head {
                pose[joint] = turn * pose[joint];
            }
        } else {
            *tilt = 0.0;
        }
        let target = if *meeting {
            let beyond = self.beyond(rig, bones, pose);
            // The clearance grows with the need for it, so nothing jumps where it starts.
            (beyond + beyond.clamp(0.0, CLEARANCE)).clamp(0.0, FURTHEST)
        } else {
            0.0
        };
        *back = ease(*back, target);
        if *back != 0.0 {
            for joint in pose.iter_mut() {
                joint.translation.y += *back;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat face `ahead` of the joint at the origin, a whisker at its side further on.
    fn face(ahead: f32) -> Face {
        let points = (0..40)
            .map(move |i| Vec3A::new((i % 3) as f32 - 1.0, -ahead, i as f32 * 0.1))
            .chain((0..9).map(|i| Vec3A::new(3.0, -20.0, i as f32 * 0.1)));
        Face::new(0, Vec3A::ZERO, points).unwrap()
    }

    #[test]
    fn only_the_one_who_kisses_steps_back() {
        let number = |name| sjk_game_jka::legacy_animation_index(name).unwrap();
        for name in MEETINGS {
            assert!(meets(number(name)), "{name}");
        }
        assert!(!meets(number("BOTH_KISSEE")) && !meets(number("BOTH_STAND1")));
        // As a JA+ server numbers the kiss, whose line in `animation.cfg` is another.
        assert!(meets(usize::from(
            sjk_mod_japlus::anti_kiss::KISSER_ANIMATION
        )));
    }

    #[test]
    fn a_nose_is_found_under_a_brim_and_over_a_chin() {
        // From the chin up: half a unit a band, how far each stands out.
        let find = |outs: &[f32]| {
            let points: Vec<_> = outs
                .iter()
                .enumerate()
                .map(|(i, out)| Vec3A::new(0.0, -out, i as f32 * 0.5 + 0.1))
                .collect();
            nose(Vec3A::ZERO, &points).map(|tip| -tip.y)
        };
        let brimmed = [3.0, 4.0, 4.2, 5.0, 4.4, 4.1, 4.0, 8.0, 2.0];
        assert_eq!(find(&brimmed), Some(5.0));
        // A band without a vertex on the face is no end of the chin.
        assert_eq!(find(&[3.3, 0.5, 3.5, 3.6, 3.3, 3.0]), Some(3.6));
        assert_eq!(find(&[3.0, 3.0, 3.0]), None);
    }

    #[test]
    fn a_face_is_measured_by_its_middle() {
        assert!((face(8.0).foremost(&Affine3A::IDENTITY) + 8.0).abs() < 1e-4);
        let moved = Affine3A::from_translation(glam::Vec3::new(0.0, -2.0, 0.0));
        assert!((face(8.0).foremost(&moved) + 10.0).abs() < 1e-4);
        assert!(Face::new(0, Vec3A::ZERO, std::iter::empty()).is_none());
    }
}
