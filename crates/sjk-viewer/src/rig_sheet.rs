//! Cloth sheets: the columns of a cape a rig model's manifest names together
//! (`cloth <joint> <joint>...`, each a `dynamic` line's joint, from one edge to the other)
//! move as one piece of cloth rather than each on its own.
//!
//! Every joint of the columns is a point with a weight. A step moves the points by what
//! acts on them (gravity, the air by how squarely the cloth faces it, the player's change of
//! movement), then puts the cloth right: bones keep their length, the cloth between two
//! columns stretches and narrows only a little, a square does not shear flat and the cloth
//! does not fold back on itself. The body's capsules push out the points and the cloth
//! between them. What the points did, corrections and all, is their speed for the next step
//! (position based dynamics), so a push on one column carries its neighbours along and the
//! hem follows in waves.
//!
//! Each joint is then turned with the cloth round it: along its bone and across to the
//! columns beside it. A chain on its own knows only the first, so where neighbours part the
//! mesh between them creases.

use super::{
    Capsule, Chains, GROUND_GAP, Joint, MIN_BONE, Motion, WATER_DAMPING, WATER_RISE, WET_STILL,
    WET_WEIGHT, closest,
};
use glam::{Affine3A, Mat3A, Vec3A};

/// The longest step the cloth takes, seconds: a longer frame is several.
const STEP: f32 = 1.0 / 120.0;
/// Rounds of corrections in a step.
const ROUNDS: usize = 6;
/// Steps a sheet settles for as it starts, so it does not drop from its modelled pose in
/// view, and how long and how damped (per second) each is.
const SETTLE_STEPS: usize = 40;
const SETTLE_STEP: f32 = 1.0 / 60.0;
const SETTLE_DAMPING: f32 = 5.0;
/// No point moves faster than this in the model's space, game units per second.
const MAX_SPEED: f32 = 1200.0;
/// How much the cloth between two columns narrows and stretches, as shares of its width at
/// rest: it narrows further by folding, and the folds are in the mesh.
const ACROSS: (f32, f32) = (0.9, 1.04);
/// The same for the diagonals of its squares.
const SHEAR: (f32, f32) = (0.86, 1.1);
/// How far two bones in line may fold together, by the distance between their far ends.
const FOLD_DOWN: f32 = 0.45;
const FOLD_ACROSS: f32 = 0.86;
/// The air's push along the cloth, as a share of its push square on.
const SKIN_DRAG: f32 = 0.2;
/// The length of the ripples the air sends down the cloth: game units of air for one to
/// pass, and radians between two rows and two columns.
const RIPPLE_AIR: f32 = 95.0;
const RIPPLE_ROW: f32 = 0.75;
const RIPPLE_COLUMN: f32 = 0.9;
/// The furthest a round of corrections pushes the cloth out of a part of the body, game
/// units, on top of how far they moved together: a point found deep inside comes out over a few
/// steps rather than in one jump.
const MOST_PUSH: f32 = 0.6;
/// How far in front of where it hangs at rest the cloth may come before the hips hold it
/// back, and how far behind the hips that is at the most ([`Behind`]), game units.
const BEHIND_SLACK: f32 = 3.0;
const BEHIND_MOST: f32 = 2.0;
/// How a seated player's cape is laid out behind them ([`Sheet::hold_behind`]): how far,
/// as a share of how far it reaches pulled taut from the shoulders, and how fast, per second.
const LAID: f32 = 0.88;
const LAID_RATE: f32 = 2.5;
/// The length on the floor over which the laying takes hold, game units.
const LAID_OVER: f32 = 6.0;
/// The hips' height over the ground, as shares of that at rest, at which the cape is laid
/// out wholly and not at all: sitting or kneeling, and a deep stance.
const SEATED: (f32, f32) = (0.35, 0.6);
/// How far the hips lean (the sine) before the laying lets go, and where it has.
const LEANING: f32 = 0.8;
const LYING: f32 = 0.95;
/// How far a capsule may be from a spot at a step's start to push it in the step's rounds.
const NEAR: f32 = 3.0;
/// How much of [`Fabric::hold`] each joint keeps of that of the one above.
const HOLD_FADE: f32 = 0.2;
/// Of a push, how much holds the cloth from sliding along what it touches.
const FRICTION: f32 = 0.35;

/// A `cloth` line's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fabric {
    /// Its weight, game units per second squared, the same all over.
    pub(crate) gravity: f32,
    /// The air's push square on, per second squared for each unit per second.
    pub(crate) drag: f32,
    /// How much of the player's change of movement it feels, 1 as a free weight would.
    pub(crate) inertia: f32,
    /// How fast its movement dies down on its own, per second (the air damps it too).
    pub(crate) damping: f32,
    /// The breeze at its strongest, game units per second.
    pub(crate) breeze: f32,
    /// How strongly passing air ripples it, as a share of the air's speed.
    pub(crate) ripple: f32,
    /// How stiffly it keeps its modelled bend, per second.
    pub(crate) bend: f32,
    /// How stiffly its top leaves the anchors as modelled, per second at the first joint
    /// and much less at each one below ([`HOLD_FADE`]).
    pub(crate) hold: f32,
}

impl Default for Fabric {
    fn default() -> Self {
        Self {
            gravity: 450.0,
            drag: 3.0,
            inertia: 0.6,
            damping: 1.0,
            breeze: 25.0,
            ripple: 0.15,
            bend: 20.0,
            hold: 25.0,
        }
    }
}

/// A point of the cloth: a joint of one of its columns.
#[derive(Clone, Debug)]
struct Point {
    joint: usize,
    /// Its place in [`Chains::joints`]; `None` for a column's anchor, which the animation
    /// moves.
    slot: Option<usize>,
    /// The points above and below it in its column, and beside it in its row.
    above: Option<usize>,
    below: Option<usize>,
    left: Option<usize>,
    right: Option<usize>,
    column: usize,
    row: usize,
    /// Its column's anchor, and how far down the column it hangs from it.
    anchor: usize,
    hangs: f32,
    /// How the cloth lies round it at rest ([`frame`]), turned back.
    unturn: Mat3A,
}

/// Two points kept between two distances, and eased towards the one at rest.
#[derive(Clone, Copy, Debug)]
struct Link {
    ends: [usize; 2],
    rest: f32,
    least: f32,
    most: f32,
    eased: bool,
}

/// A spot on the cloth the body pushes: a point, or the middle of two or four.
#[derive(Clone, Debug)]
struct Spot {
    points: [usize; 4],
    count: usize,
    /// For each capsule: how far out it stays (0: it is not pushed), and the side it goes
    /// out of (zero: the nearest), in the capsule's joint's frame.
    reach: Vec<f32>,
    side: Vec<Vec3A>,
}

impl Spot {
    /// Where it is, its points standing at `at`.
    fn middle(&self, at: &[Vec3A]) -> Vec3A {
        let own = &self.points[..self.count];
        own.iter().map(|&point| at[point]).sum::<Vec3A>() / self.count as f32
    }
}

/// One `cloth` line's sheet.
#[derive(Clone, Debug)]
pub(super) struct Sheet {
    fabric: Fabric,
    points: Vec<Point>,
    links: Vec<Link>,
    spots: Vec<Spot>,
    behind: Option<Behind>,
}

/// Keeps a cape behind the hips, legs and all, when its columns keep the pelvis's side: a
/// player who sits, kneels or kicks would else have it between the legs or under them.
#[derive(Clone, Debug)]
struct Behind {
    joint: usize,
    /// The way the cloth lies of the hips at rest, in the joint's frame.
    side: Vec3A,
    /// Its height over the feet at rest.
    height: f32,
    /// How far that way of the joint each point stays; `None` for one that is not kept.
    least: Vec<Option<f32>>,
    /// How far to the side of its column's top each hangs at rest.
    aside: Vec<f32>,
}

/// One actor's sheet.
#[derive(Clone, Debug, Default)]
pub(super) struct State {
    at: Vec<Vec3A>,
    speed: Vec<Vec3A>,
    /// Where each stood before the step (scratch).
    before: Vec<Vec3A>,
    /// Where the animation put each point, and the capsules' ends, last frame: a frame of
    /// several steps moves them there evenly, so a fast leg does not jump through.
    held: Vec<Vec3A>,
    ends: Vec<(Vec3A, Vec3A)>,
    /// How far the ripples have run, radians.
    ripple: f32,
    /// The capsules and the spots near each this step (scratch).
    near: Vec<(usize, usize)>,
}

/// What a sheet meets this frame, in the model's space.
pub(super) struct Around<'a> {
    pub(super) motion: &'a Motion,
    pub(super) ground: Option<(Vec3A, Vec3A)>,
    pub(super) water: Option<f32>,
    pub(super) time: f32,
}

/// The way the cloth lies round point `index` when its points stand at `at`: down its bone,
/// out of the cloth and across it. `None` where it has no direction.
fn frame(points: &[Point], index: usize, at: impl Fn(usize) -> Vec3A) -> Option<Mat3A> {
    let point = &points[index];
    let (from, to) = match (point.below, point.above) {
        (Some(below), _) => (index, below),
        (None, Some(above)) => (above, index),
        (None, None) => return None,
    };
    let down = (at(to) - at(from)).try_normalize()?;
    let across = [from, to]
        .into_iter()
        .map(|row| {
            let left = points[row].left.unwrap_or(row);
            let right = points[row].right.unwrap_or(row);
            (at(right) - at(left)).normalize_or_zero()
        })
        .sum::<Vec3A>();
    let out = down.cross(across).try_normalize()?;
    Some(Mat3A::from_cols(down, out, down.cross(out)))
}

impl Sheet {
    /// The sheet of the chains under `anchors`, from one edge to the other; why not, when
    /// they make none.
    pub(super) fn sew(
        joints: &[Joint],
        chains: &Chains,
        anchors: &[usize],
        fabric: Fabric,
    ) -> Result<Self, String> {
        if anchors.len() < 2 {
            return Err("a cloth needs two chains or more".to_owned());
        }
        let slot_of = |joint: usize| chains.joints.iter().position(|&other| other == joint);
        let mut points: Vec<Point> = Vec::new();
        let mut columns: Vec<Vec<usize>> = Vec::new();
        for (column, &anchor) in anchors.iter().enumerate() {
            let name = &joints[anchor].name;
            if slot_of(anchor).is_some() {
                return Err(format!("{name:?} hangs from another chain"));
            }
            if points.iter().any(|point| point.joint == anchor) {
                return Err(format!("{name:?} is in it twice"));
            }
            let top = points.len();
            let mut down = vec![top];
            points.push(Point {
                joint: anchor,
                slot: None,
                above: None,
                below: None,
                left: None,
                right: None,
                column,
                row: 0,
                anchor: top,
                hangs: 0.0,
                unturn: Mat3A::IDENTITY,
            });
            let mut last = anchor;
            // On down the first child with a bone, as a chain is drawn.
            while let Some((joint, length)) = (0..joints.len())
                .filter(|&joint| joints[joint].parent == Some(last))
                .map(|joint| {
                    let bone = joints[joint].bind.translation - joints[last].bind.translation;
                    (joint, bone.length())
                })
                .find(|(_, length)| *length >= MIN_BONE)
            {
                let Some(slot) = slot_of(joint) else {
                    return Err(format!("{name:?} has no dynamic line"));
                };
                let above = points.len() - 1;
                points[above].below = Some(above + 1);
                down.push(above + 1);
                points.push(Point {
                    joint,
                    slot: Some(slot),
                    above: Some(above),
                    below: None,
                    left: None,
                    right: None,
                    column,
                    row: points[above].row + 1,
                    anchor: top,
                    hangs: points[above].hangs + length,
                    unturn: Mat3A::IDENTITY,
                });
                last = joint;
            }
            if down.len() < 2 {
                return Err(format!("{name:?} has no chain under it"));
            }
            columns.push(down);
        }
        let rest: Vec<Vec3A> = points
            .iter()
            .map(|point| joints[point.joint].bind.translation)
            .collect();
        for pair in columns.windows(2) {
            for (&left, &right) in pair[0].iter().zip(&pair[1]) {
                points[left].right = Some(right);
                points[right].left = Some(left);
            }
        }
        for index in 0..points.len() {
            if let Some(turned) = frame(&points, index, |at| rest[at]) {
                points[index].unturn = turned.transpose();
            }
        }
        // From the top down, so a round of corrections carries the weight to the anchors.
        let mut order: Vec<usize> = (0..points.len()).collect();
        order.sort_by_key(|&index| (points[index].row, points[index].column));
        let mut links = Vec::new();
        let mut spots = Vec::new();
        let mut link = |a: usize, b: usize, (least, most): (f32, f32), eased: bool| {
            let length = rest[a].distance(rest[b]);
            if length >= MIN_BONE && (points[a].slot.is_some() || points[b].slot.is_some()) {
                links.push(Link {
                    ends: [a, b],
                    rest: length,
                    least: length * least,
                    most: length * most,
                    eased,
                });
            }
        };
        let mut spot = |ends: &[usize]| {
            if ends.iter().any(|&end| points[end].slot.is_some()) {
                let mut own = [0; 4];
                own[..ends.len()].copy_from_slice(ends);
                spots.push(Spot {
                    points: own,
                    count: ends.len(),
                    reach: Vec::new(),
                    side: Vec::new(),
                });
            }
        };
        for &index in &order {
            let point = &points[index];
            spot(&[index]);
            if let Some(right) = point.right {
                link(index, right, ACROSS, true);
                spot(&[index, right]);
                if let Some(far) = points[right].right {
                    link(index, far, (FOLD_ACROSS, f32::MAX), true);
                }
            }
            if let Some(above) = point.above {
                spot(&[index, above]);
                for beside in [points[above].left, points[above].right]
                    .into_iter()
                    .flatten()
                {
                    link(index, beside, SHEAR, false);
                }
                if let Some(right) = point.right
                    && let Some(corner) = points[right].above
                {
                    spot(&[index, right, above, corner]);
                }
                if let Some(far) = points[above].above {
                    link(index, far, (FOLD_DOWN, f32::MAX), true);
                }
                // Last, so a round leaves the bones at their length.
                link(index, above, (1.0, 1.0), false);
            }
        }
        Ok(Self {
            fabric,
            points,
            links,
            spots,
            behind: None,
        })
    }

    /// The joints it moves (and those it hangs from, which it turns).
    pub(super) fn joints(&self) -> impl Iterator<Item = (usize, Option<usize>)> + '_ {
        self.points.iter().map(|point| (point.joint, point.slot))
    }

    /// How far each spot of the cloth stays out of `chains`' capsules: by their radius and
    /// its columns' clearance, but no further than it lies at rest, and not at all out of
    /// one it lies in at rest or its columns do not meet.
    pub(super) fn collide_with(&mut self, joints: &[Joint], chains: &Chains) {
        self.behind = chains
            .capsules
            .iter()
            .find(|capsule| {
                capsule.part != 0 && Some(capsule.part) == super::super::part_bit("pelvis")
            })
            .and_then(|hips| self.behind(joints, chains, hips));
        for spot in &mut self.spots {
            let own = &spot.points[..spot.count];
            let rest = own
                .iter()
                .map(|&point| joints[self.points[point].joint].bind.translation)
                .sum::<Vec3A>()
                / spot.count as f32;
            let settings: Vec<_> = own
                .iter()
                .filter_map(|&point| self.points[point].slot)
                .map(|slot| &chains.settings[slot])
                .collect();
            let clearance = settings
                .iter()
                .map(|settings| settings.clearance)
                .fold(f32::MAX, f32::min);
            spot.reach.clear();
            spot.side.clear();
            for capsule in &chains.capsules {
                let (a, b) = capsule.ends(&joints[capsule.from].bind, &joints[capsule.to].bind);
                let off = rest - closest(a, b, rest);
                let away = off.length();
                let met = settings.iter().all(|settings| {
                    settings.collide
                        && (settings.arms || !capsule.arm)
                        && (settings.hands || !capsule.hand)
                        && (settings.head || capsule.head.is_none())
                        && capsule.part & settings.skip == 0
                });
                spot.reach.push(if met && away >= capsule.radius {
                    (capsule.radius + clearance).min(away)
                } else {
                    0.0
                });
                let kept = settings
                    .iter()
                    .all(|settings| capsule.part & settings.keep_side != 0);
                spot.side.push(if kept {
                    let along = (b - a).normalize_or_zero();
                    let across = off - along * off.dot(along);
                    joints[capsule.from].inverse_bind.matrix3 * across.normalize_or_zero()
                } else {
                    Vec3A::ZERO
                });
            }
        }
    }

    /// The cloth's hold behind `hips`, if any of its columns keep their side.
    fn behind(&self, joints: &[Joint], chains: &Chains, hips: &Capsule) -> Option<Behind> {
        let from = joints[hips.from].bind.translation;
        let kept = |point: &Point| {
            point.slot.is_some_and(|slot| {
                chains.settings[slot].collide && chains.settings[slot].keep_side & hips.part != 0
            })
        };
        let rest = |point: &Point| joints[point.joint].bind.translation;
        let own = self.points.iter().filter(|point| kept(point));
        let lies = own.map(|point| rest(point) - from).sum::<Vec3A>();
        let side = Vec3A::new(lies.x, lies.y, 0.0).try_normalize()?;
        Some(Behind {
            joint: hips.from,
            side: joints[hips.from].inverse_bind.matrix3 * side,
            height: from.z
                - joints
                    .iter()
                    .map(|joint| joint.bind.translation.z)
                    .fold(f32::MAX, f32::min),
            least: self
                .points
                .iter()
                .map(|point| {
                    kept(point)
                        .then(|| ((rest(point) - from).dot(side) - BEHIND_SLACK).min(BEHIND_MOST))
                })
                .collect(),
            aside: self
                .points
                .iter()
                .map(|point| {
                    let top = rest(&self.points[point.anchor]);
                    (rest(point) - top).dot(Vec3A::Z.cross(side))
                })
                .collect(),
        })
    }

    /// Move the cloth by `step` seconds (`None`: start again, hanging) and draw it in
    /// `pose`, which holds the animation.
    pub(super) fn simulate(
        &self,
        joints: &[Joint],
        chains: &Chains,
        pose: &mut [Affine3A],
        state: &mut State,
        around: &Around,
        step: Option<f32>,
    ) {
        let held = |point: &Point| pose[point.joint].translation;
        let ends = |capsule: &Capsule| capsule.ends(&pose[capsule.from], &pose[capsule.to]);
        let restart = step.is_none()
            || state.at.len() != self.points.len()
            || state.ends.len() != chains.capsules.len();
        if restart {
            state.at = self.points.iter().map(held).collect();
            state.speed = vec![Vec3A::ZERO; self.points.len()];
            state.held.clone_from(&state.at);
            state.ends = chains.capsules.iter().map(ends).collect();
            state.ripple = 0.0;
        }
        let now = Now {
            held: self.points.iter().map(held).collect(),
            ends: chains.capsules.iter().map(ends).collect(),
        };
        let (steps, length) = match step {
            Some(step) if !restart => {
                // A hair over a whole number of steps is that many.
                let steps = (step / STEP - 1e-2).ceil().max(1.0);
                (steps as usize, step / steps)
            }
            _ => (SETTLE_STEPS, SETTLE_STEP),
        };
        let damping = if restart {
            SETTLE_DAMPING
        } else {
            self.fabric.damping
        };
        for number in 0..steps {
            let share = |number: usize| number as f32 / steps as f32;
            self.advance(
                chains,
                pose,
                state,
                around,
                &now,
                &Step {
                    share: (share(number), share(number + 1)),
                    length,
                    damping,
                },
            );
        }
        // A pose with no place (a broken animation) must not stay in the cloth: hang again.
        if state.at.iter().any(|at| !at.is_finite()) {
            *state = State::default();
            return;
        }
        state.held = now.held;
        state.ends = now.ends;
        for (index, point) in self.points.iter().enumerate() {
            let placed = &mut pose[point.joint];
            if let Some(turned) = frame(&self.points, index, |at| state.at[at]) {
                placed.matrix3 = turned * point.unturn * joints[point.joint].bind.matrix3;
            }
            placed.translation = state.at[index];
        }
    }

    /// One step.
    fn advance(
        &self,
        chains: &Chains,
        pose: &[Affine3A],
        state: &mut State,
        around: &Around,
        now: &Now,
        step: &Step,
    ) {
        let &Step {
            share,
            length,
            damping,
        } = step;
        let fabric = &self.fabric;
        let motion = around.motion;
        let still = 1.0 - WET_STILL * motion.soak;
        let weight = Vec3A::NEG_Z * fabric.gravity * (1.0 + WET_WEIGHT * motion.soak);
        state.before.clone_from(&state.at);
        let State {
            at,
            speed,
            before,
            held,
            ends,
            ripple,
            near,
        } = state;
        let wind = motion.wind(Vec3A::ZERO).length();
        *ripple = (*ripple + wind / RIPPLE_AIR * std::f32::consts::TAU * length)
            .rem_euclid(std::f32::consts::TAU * 2.0);
        for (index, point) in self.points.iter().enumerate() {
            let Some(slot) = point.slot else {
                at[index] = held[index].lerp(now.held[index], share.1);
                continue;
            };
            let place = before[index];
            let wet = chains.settings[slot].float
                && around.water.is_some_and(|surface| place.z < surface);
            // The air past the cloth: the player's run and turn, the gusts, the breeze and
            // its own swing.
            let mut air = motion.wind(place);
            if !wet && fabric.breeze > 0.0 {
                air -= motion.breeze(around.time, chains.along[slot] * super::BREEZE_TRAVEL)
                    * fabric.breeze;
            }
            let passing = air.length();
            air += speed[index];
            let out = frame(&self.points, index, |at| before[at]).map(|turned| turned.y_axis);
            let mut push = air * SKIN_DRAG;
            if let Some(out) = out {
                let phase = *ripple
                    - point.row as f32 * RIPPLE_ROW
                    - point.column as f32 * RIPPLE_COLUMN * 0.5;
                let wave =
                    phase.sin() + 0.6 * (phase * 0.5 + point.column as f32 * RIPPLE_COLUMN).sin();
                let square = air.dot(out) + passing * fabric.ripple * wave * chains.along[slot];
                push += out * square * (1.0 - SKIN_DRAG);
            }
            let mut change = push * -fabric.drag * still;
            if wet {
                change += Vec3A::Z * WATER_RISE - speed[index] * WATER_DAMPING;
            } else {
                change += weight + motion.inertia(place) * fabric.inertia;
            }
            speed[index] = (speed[index] + change * length) * (-damping * length).exp();
            at[index] = place + speed[index] * length;
            // The top leaves its anchors as modelled.
            let hold = fabric.hold * HOLD_FADE.powi(point.row as i32 - 1);
            let modelled = held[index].lerp(now.held[index], share.1);
            at[index] = at[index].lerp(modelled, 1.0 - (-hold * length).exp());
        }
        let ease = 1.0 - (-fabric.bend * length).exp();
        let body = Body {
            chains,
            pose,
            was: ends,
            now: &now.ends,
        };
        self.approach(&body, at, share.1, near);
        for round in 0..ROUNDS {
            for link in &self.links {
                self.keep(link, at, if round == 0 { ease } else { 0.0 });
            }
            for (index, point) in self.points.iter().enumerate() {
                // No further from its anchor than its column is long.
                if point.slot.is_some() {
                    let from = at[point.anchor];
                    at[index] = from + (at[index] - from).clamp_length_max(point.hangs);
                }
            }
            if round % 2 == 1 {
                self.collide(&body, at, before, share, near);
                self.hold_behind(pose, at, around, length);
                self.stand(chains, at, before, around, length);
            }
        }
        for (index, point) in self.points.iter().enumerate() {
            speed[index] = if point.slot.is_some() {
                ((at[index] - before[index]) / length).clamp_length_max(MAX_SPEED)
            } else {
                Vec3A::ZERO
            };
        }
    }

    /// Put `link`'s two points back between its distances, and `ease` of the way to the one
    /// at rest.
    fn keep(&self, link: &Link, at: &mut [Vec3A], ease: f32) {
        let [a, b] = link.ends;
        let (free_a, free_b) = (self.points[a].slot.is_some(), self.points[b].slot.is_some());
        let apart = at[b] - at[a];
        let length = apart.length();
        if length < 1e-4 {
            return;
        }
        let mut wanted = length.clamp(link.least, link.most);
        if link.eased {
            wanted += (link.rest - wanted) * ease;
        }
        if wanted == length {
            return;
        }
        let move_by = apart * ((wanted - length) / length);
        match (free_a, free_b) {
            (true, true) => {
                at[a] -= move_by * 0.5;
                at[b] += move_by * 0.5;
            }
            (true, false) => at[a] -= move_by,
            (false, true) => at[b] += move_by,
            (false, false) => {}
        }
    }

    /// Move `spot` by `by`, its free points sharing it.
    fn shift(&self, spot: &Spot, at: &mut [Vec3A], by: Vec3A) {
        let own = &spot.points[..spot.count];
        let free = own
            .iter()
            .filter(|&&point| self.points[point].slot.is_some())
            .count();
        // Each moves the spot by its share of it, 1/count.
        let each = by * (spot.count as f32 / free as f32);
        for &point in own {
            if self.points[point].slot.is_some() {
                at[point] += each;
            }
        }
    }

    /// Find the capsules and spots close enough to meet this step, by capsule.
    fn approach(&self, body: &Body, at: &[Vec3A], share: f32, near: &mut Vec<(usize, usize)>) {
        near.clear();
        for number in 0..body.chains.capsules.len() {
            let (from, to) = body.ends(number, share);
            for (index, spot) in self.spots.iter().enumerate() {
                let reach = spot.reach[number];
                if reach <= 0.0 {
                    continue;
                }
                let sample = spot.middle(at);
                if (sample - closest(from, to, sample)).length_squared()
                    < (reach + NEAR) * (reach + NEAR)
                {
                    near.push((number, index));
                }
            }
        }
    }

    /// Keep the cloth behind the hips ([`Behind`]), and as the player sits or kneels, lay
    /// what reaches the floor out behind them, as one sweeps a cape back to sit down:
    /// dropped straight down it would heap up under them.
    fn hold_behind(&self, pose: &[Affine3A], at: &mut [Vec3A], around: &Around, length: f32) {
        let Some(behind) = &self.behind else { return };
        let hips = &pose[behind.joint];
        let side = (hips.matrix3 * behind.side).normalize_or_zero();
        for (at, least) in at.iter_mut().zip(&behind.least) {
            if let Some(least) = least {
                let short = least - (*at - hips.translation).dot(side);
                if short > 0.0 {
                    *at += side * short.min(MOST_PUSH);
                }
            }
        }
        let Some((ground, up)) = around.ground else {
            return;
        };
        let height = (hips.translation - ground).dot(up) / behind.height;
        let (low, high) = SEATED;
        let seated = ((high - height) / (high - low)).clamp(0.0, 1.0);
        let Some(back) = (side - up * side.dot(up)).try_normalize() else {
            return;
        };
        // Lying down or upside down there is no behind to lay it.
        let upright = ((LYING - side.dot(up).abs()) / (LYING - LEANING)).clamp(0.0, 1.0);
        let share = seated * upright * (1.0 - (-LAID_RATE * length).exp());
        if share <= 0.0 {
            return;
        }
        for (index, least) in behind.least.iter().enumerate() {
            if least.is_none() {
                continue;
            }
            let point = &self.points[index];
            let top = at[point.anchor];
            // A roll puts the shoulders in the floor.
            let drop = (top - ground).dot(up).max(0.0);
            let over = point.hangs - drop;
            if over > 0.0 {
                let laid = top - up * (drop - GROUND_GAP - LIES)
                    + back * (point.hangs * point.hangs - drop * drop).sqrt() * LAID
                    + up.cross(back) * behind.aside[index];
                let on = share * (over / LAID_OVER).min(1.0);
                at[index] = at[index].lerp(laid, on);
            }
        }
    }

    /// Push the cloth out of the body.
    fn collide(
        &self,
        body: &Body,
        at: &mut [Vec3A],
        before: &[Vec3A],
        share: (f32, f32),
        near: &[(usize, usize)],
    ) {
        for group in near.chunk_by(|a, b| a.0 == b.0) {
            let number = group[0].0;
            let capsule = &body.chains.capsules[number];
            let (from, to) = body.ends(number, share.1);
            let (last_from, last_to) = body.ends(number, share.0);
            let along = to - from;
            let per_squared = if along.length_squared() <= f32::EPSILON {
                0.0
            } else {
                along.length_squared().recip()
            };
            for &(_, index) in group {
                let spot = &self.spots[index];
                let reach = spot.reach[number];
                let sample = spot.middle(at);
                let down = ((sample - from).dot(along) * per_squared).clamp(0.0, 1.0);
                let off = sample - (from + along * down);
                let apart = off.length_squared();
                if apart >= reach * reach {
                    continue;
                }
                let side = body.pose[capsule.from].matrix3 * spot.side[number];
                let side = (side - along * (side.dot(along) * per_squared)).try_normalize();
                let moved = from.lerp(to, down) - last_from.lerp(last_to, down);
                let last = spot.middle(before);
                // Gone through its middle in this step: back out the way it came.
                let came = last - last_from.lerp(last_to, down);
                let side = side.or_else(|| (came.dot(off) < 0.0).then(|| came.try_normalize())?);
                let (out, depth) = match side {
                    Some(side) => {
                        let ahead = off.dot(side);
                        (side, (ahead * ahead + reach * reach - apart).sqrt() - ahead)
                    }
                    None if apart > 1e-8 => {
                        let distance = apart.sqrt();
                        (off / distance, reach - distance)
                    }
                    None => continue,
                };
                // Held a little from sliding over what pushes it, which moves too.
                let depth = depth.min(MOST_PUSH + (sample - last - moved).length());
                let slid = sample + out * depth - last - moved;
                let slid = slid - out * slid.dot(out);
                let grip = slid.length().max(1e-4);
                self.shift(
                    spot,
                    at,
                    out * depth - slid * (FRICTION * depth / grip).min(1.0),
                );
            }
        }
    }

    /// Keep the cloth on the ground, which holds it as it lies there.
    fn stand(
        &self,
        chains: &Chains,
        at: &mut [Vec3A],
        before: &[Vec3A],
        around: &Around,
        length: f32,
    ) {
        let Some((ground, up)) = around.ground else {
            return;
        };
        // The ground passes under the model as the player moves over it.
        let passed = around.motion.velocity * -length;
        for (index, point) in self.points.iter().enumerate() {
            let Some(slot) = point.slot else { continue };
            let settings = &chains.settings[slot];
            if !settings.collide || !settings.ground {
                continue;
            }
            let depth = GROUND_GAP + LIES - (at[index] - ground).dot(up);
            if depth <= 0.0 {
                continue;
            }
            at[index] += up * depth;
            let slid = at[index] - before[index] - passed;
            let slid = slid - up * slid.dot(up);
            let grip = (FRICTION * depth / slid.length().max(1e-4)).min(1.0);
            at[index] -= slid * grip;
        }
    }
}

/// How much further over the ground the points stay than a chain's: the cloth's folds hang
/// below them.
const LIES: f32 = 1.0;

/// One step of a frame: seconds long, the body going from `share.0` to `share.1` of its way
/// from last frame's place to this one's, and the cloth's damping.
struct Step {
    share: (f32, f32),
    length: f32,
    damping: f32,
}

/// The capsules as the cloth meets them, on their way from last frame's place to this one's.
struct Body<'a> {
    chains: &'a Chains,
    pose: &'a [Affine3A],
    was: &'a [(Vec3A, Vec3A)],
    now: &'a [(Vec3A, Vec3A)],
}

impl Body<'_> {
    /// The ends of capsule `number`, `share` of the way.
    fn ends(&self, number: usize, share: f32) -> (Vec3A, Vec3A) {
        let (was, now) = (self.was[number], self.now[number]);
        (was.0.lerp(now.0, share), was.1.lerp(now.1, share))
    }
}

/// The body this frame.
struct Now {
    held: Vec<Vec3A>,
    ends: Vec<(Vec3A, Vec3A)>,
}

#[cfg(test)]
mod tests {
    use super::super::super::clips::Rest;
    use super::super::{Settings, State as ChainState, simulate};
    use super::*;

    const COLUMNS: usize = 4;
    const ROWS: usize = 5;
    const APART: f32 = 5.0;
    const BONE: f32 = 8.0;

    fn joint(name: String, parent: Option<usize>, above: Vec3A, at: Vec3A) -> Joint {
        let bind = Affine3A::from_translation(at.into());
        let local = Affine3A::from_translation((at - above).into());
        Joint {
            name,
            parent,
            bind,
            inverse_bind: bind.inverse(),
            local,
            rest: Rest::of(&local),
            above: Affine3A::IDENTITY,
        }
    }

    /// Hips 40 units up and a knee under them, and behind them (+Y) a cape of four columns
    /// of five joints from anchors 60 units up. Its joints follow the two, column by column.
    fn caped() -> Vec<Joint> {
        let hips = Vec3A::new(0.0, 0.0, 40.0);
        let mut joints = vec![
            joint("hips".to_owned(), None, Vec3A::ZERO, hips),
            joint("knee".to_owned(), Some(0), hips, Vec3A::new(0.0, 0.0, 20.0)),
        ];
        for column in 0..COLUMNS {
            let across = (column as f32 - 1.5) * APART;
            for row in 0..=ROWS {
                let at = Vec3A::new(across, 10.0, 60.0 - BONE * row as f32);
                let (parent, above) = if row == 0 {
                    (0, hips)
                } else {
                    (joints.len() - 1, at + Vec3A::Z * BONE)
                };
                joints.push(joint(
                    format!("cape_{column}_{row}"),
                    Some(parent),
                    above,
                    at,
                ));
            }
        }
        joints
    }

    fn at(column: usize, row: usize) -> usize {
        2 + column * (ROWS + 1) + row
    }

    fn leg(radius: f32) -> Capsule {
        Capsule {
            from: 0,
            to: 1,
            radius,
            arm: false,
            hand: false,
            head: None,
            part: 1 << 4,
        }
    }

    /// `caped`'s chains, sewn into a sheet or each on its own, round `capsules`.
    fn chains(joints: &[Joint], sewn: bool, capsules: Vec<Capsule>) -> Chains {
        let anchors: Vec<usize> = (0..COLUMNS).map(|column| at(column, 0)).collect();
        let lines: Vec<(usize, Settings)> = anchors
            .iter()
            .map(|&anchor| (anchor, Settings::default()))
            .collect();
        let order: Vec<usize> = (0..joints.len()).collect();
        let mut chains = Chains::under(joints, &order, &lines);
        if sewn {
            let problems = chains.sew(joints, &[(anchors, Fabric::default())]);
            assert!(problems.is_empty(), "{problems:?}");
        }
        chains.collide_with(joints, capsules);
        chains
    }

    fn rest(joints: &[Joint]) -> Vec<Affine3A> {
        joints.iter().map(|joint| joint.bind).collect()
    }

    /// The cape after `seconds` at `rate` frames a second, the knee swinging from its rest
    /// back through one inner column in the first fifth of a second and staying there.
    fn kicked(sewn: bool, rate: f32, seconds: f32) -> Vec<Affine3A> {
        let joints = caped();
        let chains = chains(&joints, sewn, vec![leg(4.0)]);
        let mut state = ChainState::default();
        let mut pose = rest(&joints);
        simulate(&joints, &chains, &mut pose, &mut state, None);
        for frame in 1..=(seconds * rate) as usize {
            pose = rest(&joints);
            let swung = (frame as f32 / rate / 0.2).min(1.0);
            pose[1].translation += Vec3A::new(APART * 0.5, 20.0, 6.0) * swung;
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / rate));
        }
        pose
    }

    /// The narrowest and widest the cloth is between two columns, as shares of its rest.
    fn widths(pose: &[Affine3A]) -> (f32, f32) {
        let mut found = (f32::MAX, 0.0_f32);
        for column in 1..COLUMNS {
            for row in 1..=ROWS {
                let [a, b] = [at(column - 1, row), at(column, row)].map(|of| pose[of].translation);
                let share = a.distance(b) / APART;
                found = (found.0.min(share), found.1.max(share));
            }
        }
        found
    }

    #[test]
    fn a_sheet_left_alone_hangs_as_modelled() {
        let joints = caped();
        let chains = chains(&joints, true, Vec::new());
        let mut state = ChainState::default();
        let mut pose = rest(&joints);
        simulate(&joints, &chains, &mut pose, &mut state, None);
        for _ in 0..240 {
            pose = rest(&joints);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 120.0));
        }
        for (joint, placed) in joints.iter().zip(&pose) {
            let off = placed.translation.distance(joint.bind.translation);
            // The breeze stirs it.
            assert!(off < 4.0, "{} is {off} away", joint.name);
        }
    }

    #[test]
    fn a_leg_through_a_sheet_neither_parts_nor_crushes_it() {
        let pose = kicked(true, 120.0, 0.5);
        let (narrowest, widest) = widths(&pose);
        assert!(narrowest > 0.7 && widest < 1.2, "{narrowest} to {widest}");
        // And it is out of the leg, and its bones are as long as they were.
        let (from, to) = (pose[0].translation, pose[1].translation);
        for column in 0..COLUMNS {
            for row in 1..=ROWS {
                let point = pose[at(column, row)].translation;
                let off = point.distance(closest(from, to, point));
                assert!(
                    off > 3.0,
                    "cape_{column}_{row} is {off} from the leg's middle"
                );
                let bone = point.distance(pose[at(column, row - 1)].translation);
                assert!(
                    (bone / BONE - 1.0).abs() < 0.1,
                    "cape_{column}_{row}: {bone}"
                );
            }
        }
        // The same chains each on their own do part.
        let (narrowest, widest) = widths(&kicked(false, 120.0, 0.5));
        assert!(narrowest < 0.7 || widest > 1.2, "{narrowest} to {widest}");
    }

    #[test]
    fn a_sheet_moves_the_same_at_any_frame_rate() {
        let fast = kicked(true, 240.0, 1.0);
        for rate in [125.0, 60.0, 30.0, 15.0] {
            let slow = kicked(true, rate, 1.0);
            for (index, (fast, slow)) in fast.iter().zip(&slow).enumerate() {
                let off = fast.translation.distance(slow.translation);
                assert!(off < 5.0, "joint {index} at {rate} fps: {off} away");
            }
        }
    }

    #[test]
    fn a_sheet_survives_a_body_upside_down_in_the_floor() {
        let joints = caped();
        let mut chains = chains(&joints, true, vec![leg(4.0)]);
        let pelvis = super::super::super::part_bit("pelvis").unwrap();
        for settings in &mut chains.settings {
            settings.keep_side = pelvis;
        }
        let mut hips = leg(4.0);
        hips.part = pelvis;
        chains.collide_with(&joints, vec![hips]);
        let mut state = ChainState {
            ground: Some((Vec3A::ZERO, Vec3A::Z)),
            ..Default::default()
        };
        let mut pose = rest(&joints);
        simulate(&joints, &chains, &mut pose, &mut state, None);
        for frame in 0..240 {
            // Over and over, the shoulders passing under the floor.
            let turn = Affine3A::from_translation(glam::Vec3::Z * 12.0)
                * Affine3A::from_rotation_x(frame as f32 * 0.1)
                * Affine3A::from_translation(glam::Vec3::Z * -40.0);
            pose = joints.iter().map(|joint| turn * joint.bind).collect();
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
            assert!(pose.iter().all(|joint| joint.is_finite()), "frame {frame}");
        }
        // A broken pose is not kept.
        pose = rest(&joints);
        pose[at(1, 0)].translation = Vec3A::NAN;
        simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        for _ in 0..2 {
            pose = rest(&joints);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        assert!(pose.iter().all(|joint| joint.is_finite()));
    }

    #[test]
    fn a_sheet_starts_again_on_a_body_with_other_parts() {
        let joints = caped();
        let one = chains(&joints, true, vec![leg(4.0)]);
        let two = chains(&joints, true, vec![leg(4.0), leg(3.0)]);
        let mut state = ChainState::default();
        for chains in [&one, &two, &one] {
            for _ in 0..3 {
                let mut pose = rest(&joints);
                simulate(&joints, chains, &mut pose, &mut state, Some(1.0 / 60.0));
                assert!(pose.iter().all(|joint| joint.is_finite()));
            }
        }
    }

    #[test]
    fn cloths_that_make_no_sheet_say_why() {
        let joints = caped();
        let mut chains = chains(&joints, false, Vec::new());
        let mut sew = |cloths: &[&[usize]]| {
            let cloths: Vec<_> = cloths
                .iter()
                .map(|anchors| (anchors.to_vec(), Fabric::default()))
                .collect();
            chains.sew(&joints, &cloths)
        };
        assert_eq!(sew(&[&[at(0, 0)]]), ["a cloth needs two chains or more"]);
        assert_eq!(
            sew(&[&[at(0, 0), at(0, 0)]]),
            ["\"cape_0_0\" is in it twice"]
        );
        assert_eq!(
            sew(&[&[at(0, 1), at(1, 0)]]),
            ["\"cape_0_1\" hangs from another chain"]
        );
        assert_eq!(sew(&[&[0, at(1, 0)]]), ["\"hips\" has no dynamic line"]);
        assert_eq!(
            sew(&[&[at(0, 0), at(1, 0)], &[at(1, 0), at(2, 0)]]),
            ["a chain is in two cloths"]
        );
    }
}
