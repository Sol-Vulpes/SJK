//! A rig model's saber blade kept out of its own head.
//!
//! A rig copies the driver's turns onto its own bone lengths, and the saber bolt keeps
//! the driver's orientation from the rig's joint (`docs/rig-models.md`). Where the
//! driver's blade passes close beside its head, as in the strong (red) stance's ready
//! pose over the shoulder, a rig with shorter arms or a bigger or more forward head than
//! Kyle's puts the same blade through its head. [`HeadClearance::apply`] measures, after
//! the pose, how near the blade passes to the head's vertices on both skeletons; when the
//! rig's blade is nearer its head than both the driver's is to the driver's and
//! [`CLEARANCE`], the rig's upper arm turns about the shoulder to move the elbow away from
//! the head, across the blade, by the difference, and the forearm and hand slide with the
//! elbow without turning. The saber hangs on the forearm's joint (Kyle's `*r_hand` is on
//! `rradius`) with the driver's orientation, so it slides with them: the hand keeps its
//! grip. A blade further out is left alone, so the other stances
//! keep their pose; traces and hits keep the driver's.
use glam::{Affine3A, Vec3A};
use sjk_model::{GLM_SURFACE_BOLT, GLM_SURFACE_OFF, Gla, Glm};

use glam::Quat;

use super::grip::{Part, about, part};
use super::{RigModel, Scratch, Vertex, affine, dynamics, skin};

/// The bolt surface the saber hangs on.
const HILT_BOLT: &str = "*r_hand";
/// The driver's head bone.
const HEAD_BONE: &str = "cranium";
/// The blade's part checked against the head: from just past the hand along the bolt's
/// +Z (where `CG_AddSaberBlade` draws it) to a single blade's usual length.
const BLADE_FROM: f32 = 2.0;
const BLADE_TO: f32 = 40.0;
/// The grid (game units) a head's vertices are thinned on, one per cell: a few hundred
/// points cover a head, however its meshes are split.
const CELL: f32 = 0.25;
/// Fewer points than this make no head.
const MIN_POINTS: usize = 8;
/// How far (game units) the blade is kept from the head's vertices at most: about the
/// blade's core. The driver's own distance wins when it is less, so a hand the driver
/// itself holds at its head (a gesture) is not pushed off further than the driver's.
const CLEARANCE: f32 = 2.0;
/// The saber's joint moves at most this far, so a pose that cannot clear does not fling
/// the arm.
/// How far a skinned head vertex may sit outside the ball round its bind-pose places (a
/// jaw opened, the neck's blend), for the quick miss.
const SKIN_SLACK: f32 = 2.0;
const MAX_PUSH: f32 = 6.0;
/// Rounds of measure and push a frame: later ones take up what the arm's reach and the
/// head's shape left of the first.
const ROUNDS: usize = 3;

/// A head's vertices, thinned, in the model space of the pose they were measured in (the
/// rig's bind pose, the driver's base pose), and a ball round them for a quick miss. A
/// rig's keeps its vertices too, to skin them as they are drawn (a jaw, eyes, the neck's
/// blend).
#[derive(Clone, Debug)]
struct Head {
    points: Box<[Vec3A]>,
    vertices: Box<[Vertex]>,
    centre: Vec3A,
    reach: f32,
}

impl Head {
    fn new(points: impl Iterator<Item = (Vec3A, Option<Vertex>)>) -> Option<Self> {
        let mut cells = std::collections::HashSet::new();
        let (points, vertices): (Vec<Vec3A>, Vec<Option<Vertex>>) = points
            .filter(|(point, _)| cells.insert((*point / CELL).floor().as_ivec3().to_array()))
            .unzip();
        if points.len() < MIN_POINTS {
            return None;
        }
        let centre = points.iter().copied().sum::<Vec3A>() / points.len() as f32;
        let reach = points
            .iter()
            .map(|point| point.distance(centre))
            .fold(0.0, f32::max);
        Some(Self {
            points: points.into(),
            vertices: vertices
                .into_iter()
                .collect::<Option<_>>()
                .unwrap_or_default(),
            centre,
            reach,
        })
    }

    /// How near the blade of `bolt` passes to this head, its points placed by `place`
    /// (their space to model space) or, for a rig's, skinned with `palette`, and the way
    /// out (model space) for a blade nearer than `wanted`: across the blade, away from the
    /// points nearer than that (weighted by how much nearer), or from the head's middle
    /// when those cancel out (a blade through the middle). `None` for a degenerate bolt.
    /// A blade that misses the head's ball by more than `wanted` gives the ball's
    /// distance, a lower bound.
    fn clearance(
        &self,
        place: &Affine3A,
        palette: Option<&[[[f32; 4]; 3]]>,
        bolt: &Affine3A,
        wanted: f32,
    ) -> Option<(f32, Vec3A)> {
        let axis = bolt.matrix3.z_axis.try_normalize()?;
        let from = bolt.translation + axis * BLADE_FROM;
        let to = bolt.translation + axis * BLADE_TO;
        let across = |point: Vec3A| {
            (dynamics::closest(from, to, point) - point).reject_from_normalized(axis)
        };
        let centre = place.transform_point3a(self.centre);
        let ball = dynamics::closest(from, to, centre).distance(centre) - self.reach - SKIN_SLACK;
        if ball > wanted {
            return Some((ball, Vec3A::ZERO));
        }
        let placed = |index: usize| match palette {
            Some(palette) if !self.vertices.is_empty() => {
                Vec3A::from_array(skin(&self.vertices[index], palette).0)
            }
            _ => place.transform_point3a(self.points[index]),
        };
        // Out of the head when the near points cancel: from its middle to the blade.
        let outward = across(centre);
        let mut nearest = f32::MAX;
        let mut way = Vec3A::ZERO;
        let mut weight = 0.0;
        for index in 0..self.points.len() {
            let point = placed(index);
            let distance = dynamics::closest(from, to, point).distance(point);
            nearest = nearest.min(distance);
            let short = wanted - distance;
            if short > 0.0 {
                if let Some(out) = across(point).try_normalize() {
                    way += out * short * short;
                }
                weight += short * short;
            }
        }
        // Spread round the blade, the pushes cancel: go out from the head's middle.
        let way = if way.length() > 0.3 * weight {
            way.normalize()
        } else {
            outward.try_normalize().unwrap_or(Vec3A::ZERO)
        };
        Some((nearest, way))
    }
}

/// The rig's right arm and both heads, found at load.
#[derive(Clone, Debug)]
pub(super) struct HeadClearance {
    /// The rig's right shoulder and elbow (the forearm's joint).
    shoulder: usize,
    elbow: usize,
    /// The rig's head joint and its head (bind-pose model space).
    head: usize,
    rig_head: Head,
    /// The driver's head bone and its head (base-pose model space).
    head_bone: usize,
    driver_head: Head,
    /// The hilt bolt's surface in the driver's mesh and the bone that carries it.
    hilt_surface: usize,
    hilt_bone: usize,
    /// Which part of the arm each rig joint moves with.
    parts: Box<[Part]>,
}

impl HeadClearance {
    /// `None` when the driver or the rig lacks the right arm or the head, or the driver's
    /// mesh (`mesh`, which every actor wearing the rig draws) lacks the hilt bolt.
    pub(super) fn new(rig: &RigModel, driver: &Gla, mesh: &Glm) -> Option<Self> {
        let bone = |name: &str| driver.bones.iter().position(|b| b.name == name);
        // The topmost joint following `bone` (`order` lists parents first).
        let joint = |bone: usize| {
            rig.order
                .iter()
                .copied()
                .find(|&joint| rig.driven[joint].is_some_and(|driven| driven.bone == bone))
        };
        let (shoulder, elbow, wrist) = (
            joint(bone("rhumerus")?)?,
            joint(bone("rradius")?)?,
            joint(bone("rhand")?)?,
        );
        let head_bone = bone(HEAD_BONE)?;
        let head = joint(head_bone)?;
        let hilt_surface = mesh
            .hierarchy
            .iter()
            .position(|surface| surface.name.eq_ignore_ascii_case(HILT_BOLT))?;
        let hilt_bone = mesh.surface_bolt_bone(HILT_BOLT, 0)?;

        // The rig's head: the vertices whose strongest joint is the head joint or under it
        // (face, eyes, a hat), dynamic chains (hair locks) left out.
        let under_head = |mut joint: usize| {
            for _ in 0..rig.joints.len() {
                if rig.chains.joints.contains(&joint) {
                    return false;
                }
                if joint == head {
                    return true;
                }
                let Some(parent) = rig.joints[joint].parent else {
                    return false;
                };
                joint = parent;
            }
            false
        };
        let rig_head = Head::new(
            rig.surfaces
                .iter()
                .flat_map(|surface| &surface.vertices)
                .filter(|vertex| under_head(usize::from(vertex.joints[0])))
                .map(|vertex| (Vec3A::from_array(vertex.position), Some(*vertex))),
        )?;

        // The driver's head: its drawn vertices whose strongest bone is the head bone or
        // under it.
        let under_head_bone = |mut bone: usize| {
            for _ in 0..driver.bones.len() {
                if bone == head_bone {
                    return true;
                }
                let Some(parent) = driver.bones[bone].parent else {
                    return false;
                };
                bone = parent;
            }
            false
        };
        let driver_head = Head::new(
            mesh.lods
                .first()?
                .surfaces
                .iter()
                .filter(|surface| {
                    mesh.hierarchy
                        .get(surface.hierarchy_index)
                        .is_some_and(|h| {
                            h.flags & (GLM_SURFACE_BOLT | GLM_SURFACE_OFF) == 0
                                && !h.name.starts_with('*')
                                && !h.name.contains("_cap_")
                        })
                })
                .flat_map(|surface| {
                    surface.vertices.iter().filter_map(|vertex| {
                        let strongest = vertex
                            .weights
                            .iter()
                            .max_by(|a, b| a.weight.total_cmp(&b.weight))?;
                        let bone = *surface.bone_references.get(strongest.bone_reference)?;
                        under_head_bone(bone).then(|| (Vec3A::from_array(vertex.position), None))
                    })
                }),
        )?;

        let parts: Box<[Part]> = (0..rig.joints.len())
            .map(|joint| part(rig, joint, shoulder, elbow, wrist))
            .collect();
        // The saber hangs on its bolt bone's anchor ([`RigModel::retarget_bolt`]): it moves with
        // the forearm and hand only if that is on them (the forearm's, for Kyle's `*r_hand`).
        let anchor = rig.anchors.get(hilt_bone).copied().flatten()?.joint;
        if !matches!(parts[anchor], Part::Fore | Part::Hand) {
            return None;
        }
        Some(Self {
            shoulder,
            elbow,
            head,
            rig_head,
            head_bone,
            driver_head,
            hilt_surface,
            hilt_bone,
            parts,
        })
    }

    /// Keep the blade out of the head in `scratch`'s pose, posed from `bones` (the
    /// driver's, whose mesh `mesh` holds the hilt bolt). `false` (the pose untouched)
    /// when the blade is clear or during a rig clip.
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
        let Some(head_matrix) = bones.get(self.head_bone) else {
            return false;
        };
        // How near the driver's blade passes to the driver's head.
        let Some((driver_clear, _)) =
            self.driver_head
                .clearance(&affine(head_matrix), None, &affine(&bolt), CLEARANCE)
        else {
            return false;
        };
        let wanted = driver_clear.min(CLEARANCE);
        let place = scratch.pose[self.head] * rig.joints[self.head].inverse_bind;
        let mut pushed = 0.0;
        let mut changed = false;
        for _ in 0..ROUNDS {
            let hilt = rig.retarget_bolt(self.hilt_bone, bones, Some(scratch), bolt);
            let Some((rig_clear, away)) =
                self.rig_head
                    .clearance(&place, Some(&scratch.palette), &affine(&hilt), wanted)
            else {
                break;
            };
            let need = (wanted - rig_clear).min(MAX_PUSH - pushed);
            if need <= 1e-2 || away == Vec3A::ZERO {
                break;
            }
            // Turn the upper arm about the shoulder to move the elbow across the blade,
            // away from the head, and carry the forearm and hand (the saber's joint among
            // them) along with the elbow without turning them: the hand keeps its grip
            // on the hilt, which keeps the driver's orientation.
            let shoulder = scratch.pose[self.shoulder].translation;
            let elbow = scratch.pose[self.elbow].translation;
            let reach = elbow - shoulder;
            let (Some(now), Some(then)) =
                (reach.try_normalize(), (reach + away * need).try_normalize())
            else {
                break;
            };
            let swing = about(shoulder, Quat::from_rotation_arc(now.into(), then.into()));
            let carry = Affine3A::from_translation((swing.transform_point3a(elbow) - elbow).into());
            for (pose, part) in scratch.pose.iter_mut().zip(&self.parts) {
                match part {
                    Part::Other => {}
                    Part::Upper => *pose = swing * *pose,
                    Part::Fore | Part::Hand => *pose = carry * *pose,
                }
            }
            pushed += need;
            changed = true;
        }
        if changed {
            let Scratch { pose, palette, .. } = scratch;
            rig.fill_palette(pose, palette);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ball of points of radius 4 round (0, 0, 10).
    fn ball() -> Head {
        let mut points = Vec::new();
        for i in 0..20 {
            for j in 0..40 {
                let (theta, phi) = (
                    std::f32::consts::PI * (i as f32 + 0.5) / 20.0,
                    std::f32::consts::TAU * j as f32 / 40.0,
                );
                points.push(
                    Vec3A::new(0.0, 0.0, 10.0)
                        + 4.0
                            * Vec3A::new(
                                theta.sin() * phi.cos(),
                                theta.sin() * phi.sin(),
                                theta.cos(),
                            ),
                );
            }
        }
        Head {
            points: points.into(),
            vertices: Box::default(),
            centre: Vec3A::new(0.0, 0.0, 10.0),
            reach: 4.0,
        }
    }

    #[test]
    fn the_blade_clearance_is_to_the_head_and_the_way_out_across_the_blade() {
        let head = ball();
        // A blade straight up from a bolt 5 units beside the ball: a unit clear.
        let bolt = Affine3A::from_translation(glam::Vec3::new(5.0, 0.0, 0.0));
        let (clear, away) = head
            .clearance(&Affine3A::IDENTITY, None, &bolt, 2.0)
            .unwrap();
        assert!((clear - 1.0).abs() < 0.05, "{clear}");
        assert!(away.distance(Vec3A::X) < 0.05, "{away}");
        // Grazing it: still out the side the blade lies on.
        let bolt = Affine3A::from_translation(glam::Vec3::new(3.0, 0.0, 0.0));
        let (clear, away) = head
            .clearance(&Affine3A::IDENTITY, None, &bolt, 2.0)
            .unwrap();
        assert!(clear < 1.0);
        assert!(away.distance(Vec3A::X) < 0.05, "{away}");
        // Through the middle, a little to one side: out from the middle.
        let bolt = Affine3A::from_translation(glam::Vec3::new(0.0, -0.2, 0.0));
        let (_, away) = head
            .clearance(&Affine3A::IDENTITY, None, &bolt, 2.0)
            .unwrap();
        assert!(away.distance(-Vec3A::Y) < 0.05, "{away}");
        // Far off: the distance from its ball (and the slack), no way out wanted.
        let bolt = Affine3A::from_translation(glam::Vec3::new(20.0, 0.0, 0.0));
        let (clear, away) = head
            .clearance(&Affine3A::IDENTITY, None, &bolt, 2.0)
            .unwrap();
        assert!((clear - (16.0 - SKIN_SLACK)).abs() < 1e-3);
        assert_eq!(away, Vec3A::ZERO);
    }

    #[test]
    fn the_head_is_placed_by_its_joint() {
        let head = ball();
        // The head moved 10 units along +X: a blade at x = 15 is a unit clear of it.
        let place = Affine3A::from_translation(glam::Vec3::new(10.0, 0.0, 0.0));
        let bolt = Affine3A::from_translation(glam::Vec3::new(15.0, 0.0, 0.0));
        let (clear, away) = head.clearance(&place, None, &bolt, 2.0).unwrap();
        assert!((clear - 1.0).abs() < 0.05, "{clear}");
        assert!(away.distance(Vec3A::X) < 0.05, "{away}");
    }
}
