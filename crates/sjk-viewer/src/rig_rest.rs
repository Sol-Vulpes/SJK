//! A seated rig's hands on what the driver's rest on: its own thighs, or the ground.
//!
//! A rig copies the driver's turns onto its own bone lengths (`docs/rig-models.md`), so in
//! a seated pose its hands land wherever its torso's and arms' proportions take them: a
//! long torso holds them in the air over the knees, or over the floor it should lean on.
//! While the driver sits (pelvis low, torso upright) and its hand touches its own thigh or
//! the ground, [`HandRest::apply`] puts the rig's hand there: as far along its thigh, on
//! the same side and as far off the surface (its trousers, not its bone), or as high
//! above the ground, palm for palm, its fingers laid along the floor. The shoulder, elbow and wrist are solved to reach it as for the hilt
//! ([`grip`]); a torso that holds the shoulders too high for the arms to reach the ground
//! first leans further the way it leans, the head kept level. Hands keep their turn.
//!
//! A hand passes its thigh or the ground in many moves (a flip, a crouched walk, a fall).
//! Only a body that holds still rests its hands, and they ease there and back ([`State`]).
//!
//! [`grip`]: super::grip
use glam::{Affine3A, Quat, Vec3, Vec3A};
use sjk_model::{GLM_SURFACE_BOLT, GLM_SURFACE_OFF, Gla, Glm};

use super::dynamics::closest;
use super::grip::{POLE_WEIGHT, Part, about, bind_pole, part, smoothstep, solve_arm};
use super::{RigModel, affine};

/// Each side's driver bones: upper arm, forearm, hand, first knuckle, thigh, shin.
const SIDES: [[&str; 6]; 2] = [
    [
        "lhumerus", "lradius", "lhand", "l_d2_j1", "lfemurYZ", "ltibia",
    ],
    [
        "rhumerus", "rradius", "rhand", "r_d2_j1", "rfemurYZ", "rtibia",
    ],
];
/// The driver bones whose rig joints lean, from the hips up, and the neck, which turns
/// back so the head stays as it was.
const SPINE: [&str; 3] = ["lower_lumbar", "upper_lumbar", "thoracic"];
const NECK: &str = "cervical";

/// The driver sits with its pelvis below the first of these shares of its standing height;
/// the fit fades out to none at the second.
const SEATED: f32 = 0.7;
const STANDING: f32 = 0.85;
/// The upward part of the pelvis-to-neck direction: lying down (none of the fit) to
/// upright (all of it).
const LYING: f32 = 0.3;
const UPRIGHT: f32 = 0.5;
/// How far (game units) the driver's hand may be from its thigh's surface to rest on it,
/// and from where the fit is none.
const ON_THIGH: f32 = 1.5;
const OFF_THIGH: f32 = 3.0;
/// The same for the hand's lowest point above the driver's soles. A seated animation may
/// sink the soles a unit and more under the ground its hands are on (`BOTH_SIT6`).
const ON_GROUND: f32 = 3.0;
const OFF_GROUND: f32 = 5.0;
/// The palm further than this from the thigh's bone is nowhere near its surface.
const THIGH_REACH: f32 = 14.0;
/// The palm stands off the thigh as the driver's does, but no further than this: its
/// fingers, of another length, find the surface themselves.
const PALM_GAP: f32 = 0.5;
/// How far a hand on the upper side of the driver's thigh comes round to the top of the
/// rig's: thicker legs close the gap between them that the driver's hand hangs into.
const TO_TOP: f32 = 0.7;
/// A vertex further from its bone than this many palm lengths (wrist to knuckle) is no part
/// of the hand: a glow's card hung on the wrist (oldschoolsjk) is several across.
const HAND_SIZE: f32 = 1.0;
/// The arm straightens to this share of its length at most.
const STRAIGHTEST: f32 = 0.985;
/// The torso leans until the arms reach the ground at this share of their length...
const LEANT_REACH: f32 = 0.96;
/// ... but by no more than this (radians).
const MAX_LEAN: f32 = 0.5;
/// The driver holds still while its wrists and ankles move slower than this against its
/// pelvis (game units a second); faster than the second, nothing rests.
const STILL: f32 = 6.0;
const MOVING: f32 = 15.0;
/// How fast hands settle on what they rest on, and leave it: the times of exponential
/// eases, in seconds.
const SETTLE: f32 = 0.15;
const LEAVE: f32 = 0.08;

/// The grid (game units) a hand's vertices are thinned on.
const CELL: f32 = 0.75;

/// Rings along a thigh and sectors round it in [`Profile`].
const RINGS: usize = 6;
const SECTORS: usize = 12;

/// How far a thigh's surface stands from its bone (hip to knee), measured on the mesh at
/// rest, so a hand rests on baggy trousers and not inside them.
#[derive(Clone, Debug)]
struct Profile {
    /// Across the bone, at rest: where the sectors start, and a quarter turn on.
    start: Vec3A,
    quarter: Vec3A,
    radius: [[f32; SECTORS]; RINGS],
}

impl Profile {
    /// From the rest places of the vertices the thigh carries. `None` without any.
    fn new(hip: Vec3A, knee: Vec3A, points: impl Iterator<Item = Vec3A>) -> Option<Self> {
        let along = knee - hip;
        let axis = along.try_normalize()?;
        let start = Vec3A::from(Vec3::from(axis).any_orthonormal_vector());
        let mut profile = Self {
            start,
            quarter: axis.cross(start),
            radius: [[0.0; SECTORS]; RINGS],
        };
        for point in points {
            let t = (point - hip).dot(along) / along.length_squared();
            if !(0.0..=1.0).contains(&t) {
                continue;
            }
            let off = (point - hip).reject_from_normalized(axis);
            let ring = ((t * RINGS as f32) as usize).min(RINGS - 1);
            let sector = (profile.sector(off) as usize) % SECTORS;
            let cell = &mut profile.radius[ring][sector];
            *cell = cell.max(off.length());
        }
        // A cell no vertex fell in takes the mean of its ring, a ring of none its neighbour's.
        for ring in &mut profile.radius {
            let found = ring.iter().filter(|r| **r > 0.0).count();
            if found > 0 {
                let mean = ring.iter().sum::<f32>() / found as f32;
                for cell in ring.iter_mut().filter(|r| **r == 0.0) {
                    *cell = mean;
                }
            }
        }
        for _ in 0..RINGS {
            for ring in 0..RINGS {
                if profile.radius[ring][0] == 0.0 {
                    let near = [ring.wrapping_sub(1), ring + 1]
                        .into_iter()
                        .filter_map(|near| profile.radius.get(near))
                        .find(|near| near[0] > 0.0);
                    if let Some(near) = near.copied() {
                        profile.radius[ring] = near;
                    }
                }
            }
        }
        (profile.radius[0][0] > 0.0).then_some(profile)
    }

    /// The direction `off` (at rest, across the bone) in sectors, `0..SECTORS`.
    fn sector(&self, off: Vec3A) -> f32 {
        let turn = off.dot(self.quarter).atan2(off.dot(self.start)) / std::f32::consts::TAU;
        turn.rem_euclid(1.0) * SECTORS as f32
    }

    /// The surface's distance from the bone `t` of the way to the knee, towards `off` (at
    /// rest, across the bone), blended between the cells' middles.
    fn at(&self, t: f32, off: Vec3A) -> f32 {
        let split = |value: f32| (value.floor(), value - value.floor());
        let (ring, up) = split(t.clamp(0.0, 1.0) * RINGS as f32 - 0.5);
        let (sector, round) = split(self.sector(off) - 0.5);
        let cell = |ring: f32, sector: f32| {
            let ring = ring.clamp(0.0, (RINGS - 1) as f32) as usize;
            self.radius[ring][(sector + SECTORS as f32) as usize % SECTORS]
        };
        let across =
            |ring: f32| cell(ring, sector) * (1.0 - round) + cell(ring, sector + 1.0) * round;
        across(ring) * (1.0 - up) + across(ring + 1.0) * up
    }
}

/// A thigh as posed: its ends, and how its surface at rest turned.
struct Thigh<'a> {
    hip: Vec3A,
    knee: Vec3A,
    /// Model space back to the rest pose's.
    to_rest: Affine3A,
    profile: &'a Profile,
}

impl Thigh<'_> {
    fn share(&self, point: Vec3A) -> f32 {
        let along = self.knee - self.hip;
        ((point - self.hip).dot(along) / along.length_squared().max(1e-6)).clamp(0.0, 1.0)
    }

    /// How far `point` is off the thigh's surface (negative: inside).
    fn gap(&self, point: Vec3A) -> f32 {
        let off = point - closest(self.hip, self.knee, point);
        let towards = self.to_rest.transform_vector3a(off);
        off.length() - self.profile.at(self.share(point), towards)
    }

    /// The way off the thigh nearest to up, across its bone, and how much the thigh has
    /// one: none of it upright, all of it lying.
    fn top(&self) -> Option<(Vec3A, f32)> {
        let axis = (self.knee - self.hip).try_normalize()?;
        let top = Vec3A::Z.reject_from_normalized(axis);
        Some((top.try_normalize()?, smoothstep(0.5, 0.85, top.length())))
    }

    /// The least gap of a hand's `points`.
    fn nearest(&self, points: impl Iterator<Item = Vec3A>) -> f32 {
        points.map(|point| self.gap(point)).fold(f32::MAX, f32::min)
    }
}

/// A model's hand and thigh: indices into its bones (the driver's) or joints (the rig's).
#[derive(Clone, Debug)]
struct Limbs {
    shoulder: usize,
    elbow: usize,
    wrist: usize,
    knuckle: usize,
    hip: usize,
    knee: usize,
    profile: Profile,
    /// The hand's vertices, thinned: the bone that carries each most, and its rest place.
    hand: Box<[(usize, Vec3A)]>,
    /// Those of the palm alone (the hand's where it has none of its own).
    palm: Box<[(usize, Vec3A)]>,
}

/// One bone of a finger, from its joint to the next or to its tip.
#[derive(Clone, Debug)]
struct Phalanx {
    joint: usize,
    /// Its far end in the joint's frame.
    end: Vec3A,
    /// How thick the finger is round it (to its skin).
    thick: f32,
    /// The joints it carries, itself included.
    carries: Box<[usize]>,
}

/// The rig's fingers on the hand `wrist`, each from its first joint: those following the
/// driver's finger bones.
fn fingers(
    rig: &RigModel,
    driver: &Gla,
    wrist: usize,
    size: f32,
    vertices: &[(usize, Vec3A)],
) -> Box<[Box<[Phalanx]>]> {
    let size = size * HAND_SIZE;
    let is_finger = |joint: usize| {
        rig.driven[joint].is_some_and(|driven| driver.bones[driven.bone].name.contains("_d"))
    };
    let under = |mut joint: usize, top: usize| loop {
        if joint == top {
            return true;
        }
        match rig.joints[joint].parent {
            Some(parent) => joint = parent,
            None => return false,
        }
    };
    let next = |joint: usize| {
        (0..rig.joints.len()).find(|&j| rig.joints[j].parent == Some(joint) && is_finger(j))
    };
    let first = |joint: usize| {
        is_finger(joint)
            && under(joint, wrist)
            && rig.joints[joint].parent.is_none_or(|up| !is_finger(up))
    };
    (0..rig.joints.len())
        .filter(|&joint| first(joint))
        .map(|joint| {
            std::iter::successors(Some(joint), |&joint| next(joint))
                .filter_map(|joint| {
                    let bind = rig.joints[joint].bind;
                    let start = bind.translation;
                    let own = || {
                        vertices
                            .iter()
                            .filter(|(j, at)| *j == joint && at.distance(start) <= size)
                            .map(|v| v.1)
                    };
                    let end = match next(joint) {
                        Some(next) => rig.joints[next].bind.translation,
                        None => own().max_by(|a, b| {
                            a.distance_squared(start)
                                .total_cmp(&b.distance_squared(start))
                        })?,
                    };
                    let round = own().count().max(1) as f32;
                    let thick = own()
                        .map(|point| point.distance(closest(start, end, point)))
                        .sum::<f32>()
                        / round;
                    Some(Phalanx {
                        joint,
                        end: bind.inverse().transform_point3a(end),
                        // A fingertip's end is already its skin.
                        thick: if next(joint).is_some() { thick } else { 0.0 },
                        carries: (0..rig.joints.len()).filter(|&j| under(j, joint)).collect(),
                    })
                })
                .collect()
        })
        .collect()
}

impl Limbs {
    /// `vertices`: the strongest bone and rest place of each drawn vertex.
    fn new(
        bones: [usize; 6],
        rest: &dyn Fn(usize) -> Vec3A,
        parent: &dyn Fn(usize) -> Option<usize>,
        vertices: &[(usize, Vec3A)],
    ) -> Option<Self> {
        let [shoulder, elbow, wrist, knuckle, hip, knee] = bones;
        // Whether `bone` hangs under `top` and not under `end`.
        let between = |mut bone: usize, top: usize, end: Option<usize>| {
            for _ in 0..256 {
                if Some(bone) == end {
                    return false;
                }
                if bone == top {
                    return true;
                }
                let Some(up) = parent(bone) else {
                    return false;
                };
                bone = up;
            }
            false
        };
        let mut cells = std::collections::HashSet::new();
        let size = rest(wrist).distance(rest(knuckle)) * HAND_SIZE;
        let hand: Box<[_]> = vertices
            .iter()
            .copied()
            .filter(|&(bone, _)| between(bone, wrist, None))
            .filter(|&(bone, at)| {
                let from = if bone == wrist {
                    closest(rest(wrist), rest(knuckle), at)
                } else {
                    rest(bone)
                };
                at.distance(from) <= size
            })
            .filter(|(_, at)| cells.insert((*at / CELL).floor().as_ivec3().to_array()))
            .collect();
        let palm: Box<[_]> = hand.iter().copied().filter(|v| v.0 == wrist).collect();
        let palm = if palm.is_empty() { hand.clone() } else { palm };
        let thigh = vertices
            .iter()
            .filter(|&&(bone, _)| between(bone, hip, Some(knee)))
            .map(|&(_, at)| at);
        let profile = Profile::new(rest(hip), rest(knee), thigh)?;
        (!hand.is_empty()).then_some(Self {
            shoulder,
            elbow,
            wrist,
            knuckle,
            hip,
            knee,
            profile,
            hand,
            palm,
        })
    }

    /// `at`: where a bone stands; `moved`: how it moved from rest.
    fn thigh(&self, at: &dyn Fn(usize) -> Vec3A, moved: &dyn Fn(usize) -> Affine3A) -> Thigh<'_> {
        Thigh {
            hip: at(self.hip),
            knee: at(self.knee),
            to_rest: moved(self.hip).inverse(),
            profile: &self.profile,
        }
    }

    fn hand_points<'a>(
        &'a self,
        moved: &'a dyn Fn(usize) -> Affine3A,
    ) -> impl Iterator<Item = Vec3A> + 'a {
        self.hand
            .iter()
            .map(|&(bone, at)| moved(bone).transform_point3a(at))
    }

    /// The lowest of `points` (the hand's or the palm's) as posed.
    fn lowest(points: &[(usize, Vec3A)], moved: &dyn Fn(usize) -> Affine3A) -> f32 {
        points
            .iter()
            .map(|&(bone, at)| moved(bone).transform_point3a(at).z)
            .fold(f32::MAX, f32::min)
    }

    fn palm(&self, at: &dyn Fn(usize) -> Vec3A) -> Vec3A {
        (at(self.wrist) + at(self.knuckle)) * 0.5
    }
}

/// Which leaning joint (an index into [`Torso::joints`]) each rig joint hangs under.
#[derive(Clone, Debug)]
struct Torso {
    /// The rig's joints that lean, hips first, then the neck.
    joints: [usize; 4],
    under: Box<[Option<usize>]>,
}

/// One side of [`HandRest`].
#[derive(Clone, Debug)]
struct Side {
    driver: Limbs,
    rig: Limbs,
    /// The elbow's side in the bind pose, in the shoulder joint's frame.
    pole: Vec3A,
    /// Which part of the arm each rig joint moves with.
    parts: Box<[Part]>,
    /// The driver's bone with the bolt a saber in this hand hangs on, and the rig's joint
    /// that anchors it: Kyle's is the forearm's, which turns away from the hand.
    held: Option<(usize, usize)>,
    fingers: Box<[Box<[Phalanx]>]>,
}

/// An actor's hands between frames.
#[derive(Clone, Debug, Default)]
pub(super) struct State {
    moves: [Move; SIDES.len()],
    /// How much further each wrist went than the joint its saber hangs on ([`Side::held`]).
    held: [Vec3A; SIDES.len()],
    /// How far each hand is drawn in under its shoulder to reach the ground.
    inward: [Vec3A; SIDES.len()],
    /// The driver's wrists and ankles from its pelvis at the last pose.
    last: Option<[Vec3A; 4]>,
}

/// Where a hand goes, from where the pose put it.
#[derive(Clone, Copy, Debug, Default)]
struct Move {
    by: Vec3A,
    /// How much of `by` is for the ground.
    ground: f32,
    /// The ground's height where it leans on it.
    floor: f32,
    /// How much of `by` is for the thigh, and the way off it under the palm.
    thigh: f32,
    out: Vec3A,
}

/// The rig's and the driver's arms, thighs and torso, found at load.
#[derive(Clone, Debug)]
pub(super) struct HandRest {
    sides: Box<[Side]>,
    torso: Option<Torso>,
    /// The driver's bones' rest places.
    base: Box<[Vec3A]>,
    pelvis: usize,
    neck: usize,
    /// The driver's bones whose stillness says it holds a pose: wrists and ankles.
    ends: [usize; 4],
    /// The driver's pelvis above its soles, at rest.
    standing: f32,
}

impl Move {
    /// Towards `target`, `step` seconds on; at once without one.
    fn ease(&mut self, target: Self, step: Option<f32>) {
        let Some(step) = step else {
            *self = target;
            return;
        };
        let leaving = target.by.length() < self.by.length();
        let left = (-step.max(0.0) / if leaving { LEAVE } else { SETTLE }).exp();
        self.by = target.by + (self.by - target.by) * left;
        self.ground = target.ground + (self.ground - target.ground) * left;
        if target.ground > 0.0 {
            self.floor = target.floor;
        }
        self.thigh = target.thigh + (self.thigh - target.thigh) * left;
        if target.thigh > 0.0 {
            self.out = target.out;
        }
        if target.by == Vec3A::ZERO && self.by.length() < 0.01 {
            *self = Self::default();
        }
    }
}

impl HandRest {
    /// `None` when the driver or the rig lacks an arm or a leg on both sides.
    pub(super) fn new(rig: &RigModel, driver: &Gla, mesh: &Glm) -> Option<Self> {
        let bone = |name: &str| driver.bones.iter().position(|b| b.name == name);
        // The topmost joint following `bone` (`order` lists parents first).
        let joint = |bone: usize| {
            rig.order
                .iter()
                .copied()
                .find(|&joint| rig.driven[joint].is_some_and(|driven| driven.bone == bone))
        };
        let base: Box<[Vec3A]> = driver
            .bones
            .iter()
            .map(|bone| affine(&bone.base_pose).translation)
            .collect();
        let driver_vertices = driver_vertices(mesh);
        let rig_vertices: Vec<(usize, Vec3A)> = rig
            .surfaces
            .iter()
            .flat_map(|surface| &surface.vertices)
            .map(|v| (usize::from(v.joints[0]), Vec3A::from_array(v.position)))
            .filter(|(joint, _)| !rig.chains.joints.contains(joint))
            .collect();
        let side = |names: &[&str; 6]| {
            let mut bones = [0; 6];
            let mut joints = [0; 6];
            for (index, name) in names.iter().enumerate() {
                bones[index] = bone(name)?;
                joints[index] = joint(bones[index])?;
            }
            let bind = |joint: usize| rig.joints[joint].bind;
            let [shoulder, elbow, wrist, ..] = joints;
            let pole = bind_pole(
                bind(shoulder).translation,
                bind(elbow).translation,
                bind(wrist).translation,
            )
            .map_or(Vec3A::ZERO, |pole| bind(shoulder).matrix3.inverse() * pole);
            let bolt = if names[2] == "lhand" {
                "*l_hand"
            } else {
                "*r_hand"
            };
            let held = mesh
                .surface_bolt_bone(bolt, 0)
                .and_then(|bone| Some((bone, (*rig.anchors.get(bone)?)?.joint)));
            Some(Side {
                held,
                driver: Limbs::new(
                    bones,
                    &|bone| base[bone],
                    &|bone| driver.bones[bone].parent,
                    &driver_vertices,
                )?,
                rig: Limbs::new(
                    joints,
                    &|joint| bind(joint).translation,
                    &|joint| rig.joints[joint].parent,
                    &rig_vertices,
                )?,
                pole,
                parts: (0..rig.joints.len())
                    .map(|joint| part(rig, joint, shoulder, elbow, wrist))
                    .collect(),
                fingers: fingers(
                    rig,
                    driver,
                    wrist,
                    bind(wrist)
                        .translation
                        .distance(bind(joints[3]).translation),
                    &rig_vertices,
                ),
            })
        };
        let sides: Box<[Side]> = SIDES.iter().filter_map(side).collect();
        if sides.is_empty() {
            return None;
        }
        let torso = || {
            let mut joints = [0; 4];
            for (slot, name) in joints.iter_mut().zip(SPINE.iter().chain([&NECK])) {
                *slot = joint(bone(name)?)?;
            }
            let under = (0..rig.joints.len())
                .map(|mut at| {
                    loop {
                        if let Some(found) = joints.iter().position(|&joint| joint == at) {
                            break Some(found);
                        }
                        at = rig.joints[at].parent?;
                    }
                })
                .collect();
            Some(Torso { joints, under })
        };
        let pelvis = bone("pelvis")?;
        let sole = driver_vertices
            .iter()
            .map(|(_, at)| at.z)
            .fold(f32::MAX, f32::min);
        let standing = base[pelvis].z - sole;
        (standing > 1.0).then_some(Self {
            sides,
            torso: torso(),
            pelvis,
            neck: bone(NECK)?,
            ends: [
                bone("lhand")?,
                bone("rhand")?,
                bone("ltalus")?,
                bone("rtalus")?,
            ],
            base,
            standing,
        })
    }

    /// How fully the driver sits: its pelvis low over `ground` (its soles) and its torso
    /// upright.
    fn seated(&self, at: &dyn Fn(usize) -> Vec3A, ground: f32) -> f32 {
        let pelvis = at(self.pelvis);
        let low = 1.0 - smoothstep(SEATED, STANDING, (pelvis.z - ground) / self.standing);
        let up = (at(self.neck) - pelvis).normalize_or_zero().z;
        low * smoothstep(LYING, UPRIGHT, up)
    }

    /// How still the driver holds since `state`'s last pose, `step` seconds ago: 1 when
    /// that is unknown (a first pose, or a lone one).
    fn still(&self, at: &dyn Fn(usize) -> Vec3A, state: &mut State, step: Option<f32>) -> f32 {
        let pelvis = at(self.pelvis);
        let ends = self.ends.map(|bone| at(bone) - pelvis);
        let last = state.last.replace(ends);
        let (Some(last), Some(step)) = (last, step.filter(|step| *step > 1e-4)) else {
            return 1.0;
        };
        let moved = ends
            .iter()
            .zip(last)
            .map(|(now, last)| now.distance(last))
            .fold(0.0, f32::max);
        1.0 - smoothstep(STILL, MOVING, moved / step)
    }

    /// Rest the hands of `pose` (posed from `bones`, the driver's, and planted on its
    /// ground), `step` seconds after `state`'s last pose. `heights`: the driver's soles,
    /// and how much the rig is still to rise. `false`: the pose is untouched.
    pub(super) fn apply(
        &self,
        rig: &RigModel,
        bones: &[[[f32; 4]; 3]],
        heights: (f32, f32),
        pose: &mut [Affine3A],
        state: &mut State,
        step: Option<f32>,
    ) -> bool {
        if pose.len() != rig.joints.len() || bones.len() < self.base.len() {
            return false;
        }
        let driver_moved = |bone: usize| affine(&bones[bone]);
        let driver_at = |bone: usize| driver_moved(bone).transform_point3a(self.base[bone]);
        let still = self.still(&driver_at, state, step);
        let seated = still * self.seated(&driver_at, heights.0);
        let mut hands = [Move::default(); SIDES.len()];
        if seated > 1e-3 {
            let moved = |joint: usize| pose[joint] * rig.joints[joint].inverse_bind;
            let at = |joint: usize| pose[joint].translation;
            for (hand, side) in hands.iter_mut().zip(&self.sides) {
                *hand = side.rest(&driver_at, &driver_moved, &at, &moved, heights, seated);
            }
        }
        // Both hands lean on one floor: the lower one's. The other may be held up by what it
        // holds (a hilt under the palm); its fingers still reach down to the floor.
        let floor = hands
            .iter()
            .filter(|hand| hand.ground > 0.0)
            .map(|hand| hand.floor)
            .fold(f32::MAX, f32::min);
        for (last, hand) in state.moves.iter_mut().zip(hands) {
            last.ease(Move { floor, ..hand }, step);
        }
        let moves = state.moves;
        state.held = Default::default();
        if moves.iter().all(|hand| hand.by == Vec3A::ZERO) {
            state.inward = Default::default();
            return false;
        }
        // Where each wrist goes; hands' turns are kept from here on.
        let wrists: [Affine3A; SIDES.len()] = std::array::from_fn(|index| {
            self.sides
                .get(index)
                .map_or(Affine3A::IDENTITY, |side| pose[side.rig.wrist])
        });
        // From each saber's anchor to the wrist.
        let holds = |pose: &[Affine3A]| -> [Vec3A; SIDES.len()] {
            std::array::from_fn(|index| {
                self.sides
                    .get(index)
                    .and_then(|side| Some((side, side.held?)))
                    .map_or(Vec3A::ZERO, |(side, (_, anchor))| {
                        pose[side.rig.wrist].translation - pose[anchor].translation
                    })
            })
        };
        let held = holds(pose);
        self.lean(&moves, pose);
        // A hand at the end of its reach is drawn in fast: eased, it does not jump.
        let left = step.map_or(0.0, |step| (-step.max(0.0) / SETTLE).exp());
        for (index, side) in self.sides.iter().enumerate() {
            let (hand, before) = (moves[index], wrists[index]);
            let inward = side.inward(hand, before, pose);
            let eased = inward + (state.inward[index] - inward) * left;
            state.inward[index] = eased;
            side.reach(rig, hand, before, eased, pose);
        }
        let now = holds(pose);
        state.held = std::array::from_fn(|index| now[index] - held[index]);
        true
    }

    /// What a bolt on the driver's `bone` moves by to stay in the hand as `state` has it.
    pub(super) fn held(&self, bone: usize, state: &State) -> Vec3A {
        self.sides
            .iter()
            .zip(&state.held)
            .find(|(side, _)| side.held.is_some_and(|(bolt, _)| bolt == bone))
            .map_or(Vec3A::ZERO, |(_, by)| *by)
    }

    /// Lean the torso the way it leans until the arms reach down to the ground.
    fn lean(&self, moves: &[Move], pose: &mut [Affine3A]) {
        let Some(torso) = &self.torso else {
            return;
        };
        let ground = moves.iter().map(|hand| hand.ground).fold(0.0, f32::max);
        let pivots = torso.joints.map(|joint| pose[joint].translation);
        let up = pivots[3] - pivots[0];
        let flat = Vec3A::new(up.x, up.y, 0.0);
        // Straight up, it leans no way, and leaning would hardly lower the shoulders.
        let ground = ground * smoothstep(0.1, 0.25, flat.length() / up.length().max(1e-3));
        let Some(axis) = flat.try_normalize().map(|flat| Vec3A::Z.cross(flat)) else {
            return;
        };
        if ground <= 1e-3 {
            return;
        }
        // What each leaning joint adds to all it carries, the neck turning back.
        let turns = |angle: f32| {
            let step = angle / SPINE.len() as f32;
            let mut whole = Affine3A::IDENTITY;
            std::array::from_fn::<_, 4, _>(|index| {
                let turn = if index < SPINE.len() { step } else { -angle };
                whole *= about(pivots[index], Quat::from_axis_angle(axis.into(), turn));
                whole
            })
        };
        let short = |angle: f32| {
            let carried = turns(angle);
            self.sides
                .iter()
                .zip(moves)
                .filter(|(_, hand)| hand.ground > 1e-3)
                .map(|(side, hand)| {
                    let at = |joint: usize| pose[joint].translation;
                    let shoulder = at(side.rig.shoulder);
                    let turn = torso.under[side.rig.shoulder]
                        .map_or(Affine3A::IDENTITY, |index| carried[index]);
                    let height =
                        turn.transform_point3a(shoulder).z - (at(side.rig.wrist).z + hand.by.z);
                    height - side.length(pose) * LEANT_REACH
                })
                .fold(f32::MIN, f32::max)
        };
        if short(0.0) <= 0.0 {
            return;
        }
        let (mut low, mut high) = (0.0, MAX_LEAN);
        for _ in 0..8 {
            let middle = (low + high) * 0.5;
            if short(middle) > 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        let carried = turns(high * ground);
        for (joint, under) in pose.iter_mut().zip(&torso.under) {
            if let Some(index) = under {
                *joint = carried[*index] * *joint;
            }
        }
    }
}

#[cfg(test)]
impl HandRest {
    /// Per side, the hand's gap off its own thigh and its lowest point's height, of the
    /// driver posed by `bones` and of the rig in `pose`.
    pub(super) fn contacts(
        &self,
        rig: &RigModel,
        bones: &[[[f32; 4]; 3]],
        pose: &[Affine3A],
    ) -> Vec<[(f32, f32); 2]> {
        let measure =
            |limbs: &Limbs, at: &dyn Fn(usize) -> Vec3A, moved: &dyn Fn(usize) -> Affine3A| {
                let low = limbs
                    .hand_points(moved)
                    .map(|point| point.z)
                    .fold(f32::MAX, f32::min);
                let gap = limbs.thigh(at, moved).nearest(limbs.hand_points(moved));
                (gap, low)
            };
        self.sides
            .iter()
            .map(|side| {
                let moved = |bone: usize| affine(&bones[bone]);
                let at = |bone: usize| moved(bone).transform_point3a(self.base[bone]);
                let rig_moved = |joint: usize| pose[joint] * rig.joints[joint].inverse_bind;
                let rig_at = |joint: usize| pose[joint].translation;
                [
                    measure(&side.driver, &at, &moved),
                    measure(&side.rig, &rig_at, &rig_moved),
                ]
            })
            .collect()
    }
}

impl Side {
    fn length(&self, pose: &[Affine3A]) -> f32 {
        let at = |joint: usize| pose[joint].translation;
        at(self.rig.shoulder).distance(at(self.rig.elbow))
            + at(self.rig.elbow).distance(at(self.rig.wrist))
    }

    /// Where the rig's hand goes to rest as the driver's does.
    fn rest(
        &self,
        driver_at: &dyn Fn(usize) -> Vec3A,
        driver_moved: &dyn Fn(usize) -> Affine3A,
        at: &dyn Fn(usize) -> Vec3A,
        moved: &dyn Fn(usize) -> Affine3A,
        (ground, lift): (f32, f32),
        seated: f32,
    ) -> Move {
        let mut on_thigh = 0.0;
        let mut to_thigh = Vec3A::ZERO;
        let mut way = Vec3A::Z;
        let driver = self.driver.thigh(driver_at, driver_moved);
        let palm = self.driver.palm(driver_at);
        let off = palm - closest(driver.hip, driver.knee, palm);
        if off.length() < THIGH_REACH {
            let gap = driver.nearest(self.driver.hand_points(driver_moved));
            on_thigh = seated * (1.0 - smoothstep(ON_THIGH, OFF_THIGH, gap));
            if on_thigh > 1e-3 {
                let thigh = self.rig.thigh(at, moved);
                // The driver's side of its thigh, on the rig's.
                let turn = Quat::from_rotation_arc(
                    (driver.knee - driver.hip).normalize_or(Vec3A::X).into(),
                    (thigh.knee - thigh.hip).normalize_or(Vec3A::X).into(),
                );
                let mut out = (turn * off).normalize_or(Vec3A::Z);
                if let Some((top, lying)) = thigh.top() {
                    let round = smoothstep(0.2, 0.6, out.dot(top)) * TO_TOP * lying;
                    out = out.lerp(top, round).normalize_or(top);
                }
                way = out;
                let bone = thigh.hip.lerp(thigh.knee, driver.share(palm));
                let surface = thigh
                    .profile
                    .at(driver.share(palm), thigh.to_rest.transform_vector3a(out));
                to_thigh = bone + out * surface - self.rig.palm(at);
                // The palm as far off the surface as the driver's.
                let placed = |limbs: &Limbs, moved: &dyn Fn(usize) -> Affine3A| -> Vec<Vec3A> {
                    let points = limbs.palm.iter();
                    points
                        .map(|&(b, p)| moved(b).transform_point3a(p))
                        .collect()
                };
                let spare = driver
                    .nearest(placed(&self.driver, driver_moved).into_iter())
                    .min(PALM_GAP);
                let points = placed(&self.rig, moved);
                for _ in 0..3 {
                    let near = thigh.nearest(points.iter().map(|point| *point + to_thigh));
                    to_thigh += out * (spare - near);
                }
            }
        }
        let low = Limbs::lowest(&self.driver.hand, driver_moved);
        let on_ground =
            seated * (1.0 - smoothstep(ON_GROUND, OFF_GROUND, low - ground)) * (1.0 - on_thigh);
        let mut by = to_thigh * on_thigh;
        if on_ground > 1e-3 {
            let palm = Limbs::lowest(&self.driver.palm, driver_moved);
            by.z += (palm - lift - Limbs::lowest(&self.rig.palm, moved)) * on_ground;
        }
        Move {
            by,
            ground: on_ground,
            floor: low - lift,
            thigh: on_thigh,
            out: way,
        }
    }

    /// How far a wrist at `before`, moved by `hand`, is to be drawn in under the shoulder
    /// for the arm to reach the ground.
    fn inward(&self, hand: Move, before: Affine3A, pose: &[Affine3A]) -> Vec3A {
        if hand.ground <= 1e-3 {
            return Vec3A::ZERO;
        }
        let length = self.length(pose) * STRAIGHTEST;
        let out = before.translation + hand.by - pose[self.rig.shoulder].translation;
        let room = (length * length - out.z * out.z).max(0.0).sqrt();
        let out = Vec3A::new(out.x, out.y, 0.0);
        (out - out.clamp_length_max(room)) * hand.ground
    }

    /// Move the wrist by `hand` from `before`, where the pose had it before the torso
    /// leant, bending the arm.
    fn reach(
        &self,
        rig: &RigModel,
        hand: Move,
        before: Affine3A,
        inward: Vec3A,
        pose: &mut [Affine3A],
    ) {
        if hand.by == Vec3A::ZERO {
            return;
        }
        let at = |joint: usize| pose[joint].translation;
        let (shoulder, elbow, wrist) = (
            at(self.rig.shoulder),
            at(self.rig.elbow),
            at(self.rig.wrist),
        );
        let target = before.translation + hand.by - inward;
        let pole = (pose[self.rig.shoulder].matrix3 * self.pole).normalize_or_zero() * POLE_WEIGHT;
        let Some(solved) = solve_arm(shoulder, elbow, wrist, target, pole) else {
            return;
        };
        // The hand as it was turned before the lean, at the solved wrist.
        let mut turned = before;
        turned.translation = solved.wrist;
        let moved = turned * pose[self.rig.wrist].inverse();
        let fore = solved.fore * solved.upper;
        for (pose, part) in pose.iter_mut().zip(&self.parts) {
            let by = match part {
                Part::Other => continue,
                Part::Upper => solved.upper,
                Part::Fore => fore,
                Part::Hand => moved,
            };
            *pose = by * *pose;
        }
        if hand.ground > hand.thigh {
            self.lay_fingers(pose, hand.ground, Vec3A::Z, &|point| point.z - hand.floor);
        } else if hand.thigh > 1e-3 {
            // The thigh stands still while the arm moves.
            let at = |joint: usize| pose[joint].translation;
            let moved = |joint: usize| pose[joint] * rig.joints[joint].inverse_bind;
            let thigh = self.rig.thigh(&at, &moved);
            self.lay_fingers(pose, hand.thigh, hand.out, &|point| thigh.gap(point));
        }
    }

    /// Open the fingers that the driver's curl pushes into what the hand rests on (a paw's,
    /// or long nails, reach further than its), each as one, just far enough to lie on it:
    /// `height` is a point's over the surface, `up` the way off it under the palm.
    fn lay_fingers(
        &self,
        pose: &mut [Affine3A],
        weight: f32,
        up: Vec3A,
        height: &dyn Fn(Vec3A) -> f32,
    ) {
        let wrist = pose[self.rig.wrist].translation;
        for finger in &self.fingers {
            let (Some(first), Some(last)) = (finger.first(), finger.last()) else {
                continue;
            };
            let start = pose[first.joint].translation;
            let Some(ahead) = (start - wrist).reject_from(up).try_normalize() else {
                continue;
            };
            // Each bone's vector as posed, and the finger straight, its tip on the surface.
            let bones: Vec<(Vec3A, f32)> = finger
                .iter()
                .map(|bone| {
                    let from = pose[bone.joint].translation;
                    (
                        pose[bone.joint].transform_point3a(bone.end) - from,
                        bone.thick,
                    )
                })
                .collect();
            let length: f32 = bones.iter().map(|(along, _)| along.length()).sum();
            if length < 1e-3 || bones.iter().any(|(along, _)| along.length() < 1e-4) {
                continue;
            }
            let heading = bones[0]
                .0
                .reject_from(up)
                .try_normalize()
                .filter(|heading| heading.dot(ahead) > 0.5)
                .unwrap_or(ahead);
            let rise = ((last.thick - height(start)) / length).clamp(-0.7, 0.7);
            let straight = heading * (1.0 - rise * rise).sqrt() + up * rise;
            let turn = |along: Vec3A, open: f32| {
                let whole = Quat::from_rotation_arc(along.normalize().into(), straight.into());
                Quat::IDENTITY.slerp(whole, open)
            };
            let clear = |open: f32| {
                let mut at = start;
                bones.iter().all(|&(along, thick)| {
                    at += turn(along, open) * along;
                    height(at) >= thick - 0.02
                })
            };
            if clear(0.0) {
                continue;
            }
            let (mut shut, mut open) = (0.0, 1.0);
            for _ in 0..7 {
                let middle = (shut + open) * 0.5;
                if clear(middle) {
                    open = middle;
                } else {
                    shut = middle;
                }
            }
            for (bone, &(along, _)) in finger.iter().zip(&bones) {
                // What the bones before it have not already turned.
                let from = pose[bone.joint].translation;
                let now = pose[bone.joint].transform_point3a(bone.end) - from;
                let wanted = turn(along, open * weight.min(1.0)) * along;
                let by = about(
                    from,
                    Quat::from_rotation_arc(now.normalize().into(), wanted.normalize().into()),
                );
                for &joint in &bone.carries {
                    pose[joint] = by * pose[joint];
                }
            }
        }
    }
}

/// The strongest bone and base-pose place of each vertex `mesh` draws.
fn driver_vertices(mesh: &Glm) -> Vec<(usize, Vec3A)> {
    let drawn = |index: usize| {
        mesh.hierarchy.get(index).is_some_and(|h| {
            h.flags & (GLM_SURFACE_BOLT | GLM_SURFACE_OFF) == 0
                && !h.name.starts_with('*')
                && !h.name.contains("_cap_")
        })
    };
    let Some(lod) = mesh.lods.first() else {
        return Vec::new();
    };
    lod.surfaces
        .iter()
        .filter(|surface| drawn(surface.hierarchy_index))
        .flat_map(|surface| {
            surface.vertices.iter().filter_map(|vertex| {
                let strongest = vertex
                    .weights
                    .iter()
                    .max_by(|a, b| a.weight.total_cmp(&b.weight))?;
                let bone = *surface.bone_references.get(strongest.bone_reference)?;
                Some((bone, Vec3A::from_array(vertex.position)))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thigh along X, its upper side (+Z) 3 units from the bone, the lower 1.
    fn profile() -> Profile {
        let points = (0..60).flat_map(|along| {
            (0..48).map(move |round| {
                let angle = std::f32::consts::TAU * (round as f32 + 0.5) / 48.0;
                let radius = if angle.sin() > 0.0 { 3.0 } else { 1.0 };
                Vec3A::new(
                    along as f32 * 0.2,
                    radius * angle.cos(),
                    radius * angle.sin(),
                )
            })
        });
        Profile::new(Vec3A::ZERO, Vec3A::X * 12.0, points).unwrap()
    }

    #[test]
    fn a_thighs_surface_is_where_its_vertices_are() {
        let profile = profile();
        for t in [0.0, 0.3, 1.0] {
            assert!((profile.at(t, Vec3A::Z) - 3.0).abs() < 1e-3);
            assert!((profile.at(t, Vec3A::NEG_Z) - 1.0).abs() < 1e-3);
        }
        assert!(Profile::new(Vec3A::ZERO, Vec3A::X, std::iter::empty()).is_none());
    }

    #[test]
    fn a_hand_eases_to_its_rest_and_back() {
        let rest = Move {
            by: Vec3A::NEG_Z * 4.0,
            ground: 1.0,
            ..Move::default()
        };
        let mut hand = Move::default();
        hand.ease(rest, Some(0.008));
        assert!(hand.by.length() < 0.5, "a frame's touch hardly moves it");
        for _ in 0..125 {
            hand.ease(rest, Some(0.008));
        }
        assert!(hand.by.distance(rest.by) < 0.05);
        for _ in 0..125 {
            hand.ease(Move::default(), Some(0.008));
        }
        assert_eq!(hand.by, Vec3A::ZERO);
        // A first pose is at rest at once.
        hand.ease(rest, None);
        assert_eq!(hand.by, rest.by);
    }

    #[test]
    fn the_gap_is_off_the_surface_as_the_thigh_turns() {
        let profile = profile();
        // The thigh swung a quarter turn about its own bone: the thick side faces -Y.
        let moved = Affine3A::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let thigh = Thigh {
            hip: Vec3A::ZERO,
            knee: Vec3A::X * 12.0,
            to_rest: moved.inverse(),
            profile: &profile,
        };
        assert!((thigh.gap(Vec3A::new(6.0, -5.0, 0.0)) - 2.0).abs() < 1e-3);
        assert!((thigh.gap(Vec3A::new(6.0, 5.0, 0.0)) - 4.0).abs() < 1e-3);
        assert!(thigh.gap(Vec3A::new(6.0, -2.0, 0.0)) < 0.0);
    }
}
