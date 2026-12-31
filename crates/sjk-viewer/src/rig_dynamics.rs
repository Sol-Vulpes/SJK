//! Dynamic joints: the chains a rig model's manifest names (`dynamic <joint>`, the
//! joints under that one, such as a tail) move on their own. Each simulated joint is
//! a point pulled by a spring towards where the animation puts it, so it lags and
//! bounces when the body moves, held at its bone's length from its parent; a gentle
//! side-to-side wag, growing towards the tip, keeps it alive while the player stands,
//! and gravity, more towards the tip, makes it hang (a tail's rest pose sticks out
//! straight; the game it comes from lets physics pull it down).
//! Then each parent is turned to point at its simulated child. The state is the
//! actor's ([`super::Scratch`]); it all happens in the model's space, so the chain
//! answers the animation (steps, jumps, turns of the hips). A chain with a
//! [`Settings::drag`] also feels the player's movement through the world, as air on
//! it ([`Motion`]), one with a [`Settings::inertia`] its starts, stops, landings and turns,
//! as weight left behind ([`Motion::inertia`]), and one with a [`Settings::breeze`] a
//! gusting breeze, the same for every player ([`breeze`]).
//!
//! Each chain has its own [`Settings`] (a cape: no wag, stiffer), and its points are
//! pushed out of the body's [`Capsule`]s (trunk and legs, measured once from the mesh;
//! the arms and the head too for a chain that asks, [`Settings::arms`] and
//! [`Settings::head`]) so a tail or a cape swings past the legs rather than through them,
//! and hair past the face.

use super::Joint;
use glam::{Affine3A, Mat3A, Quat, Vec3A};

#[path = "rig_sheet.rs"]
mod sheet;
pub(crate) use sheet::Fabric;

/// The spring pulling a joint towards its animated place, per second squared.
pub(super) const STIFFNESS: f32 = 70.0;
/// How fast the swing dies down, per second.
pub(super) const DAMPING: f32 = 7.0;
/// The wag at the chain's tip, game units to each side, and how many a second.
pub(super) const WAG_UNITS: f32 = 2.5;
const WAG_HERTZ: f32 = 0.7;
/// The pull down on a chain's tip, game units per second squared, unless its
/// `dynamic` line gives one: twice the game's (`g_gravity` 800), which only levelled
/// the test model's tail (its rest pose rises 22 degrees); this hangs it about 29 degrees
/// below level, the tip some 12 units under its anchor. Less towards the anchor.
pub(super) const GRAVITY: f32 = 1600.0;
/// A frame step longer than this (a hitch, a teleport, the first frame) starts the
/// chain again at the animated pose.
const MAX_STEP: f32 = 0.1;
/// The longest step a spring takes at once, seconds: a longer frame is cut into as many
/// steps of this or less, so a stiff chain at a low frame rate neither swings wider than at
/// 60 frames a second nor, past about twice its natural period over a step, flies apart.
/// At 60 frames a second and above a frame is one step, as it always was.
const SPRING_STEP: f32 = 1.0 / 60.0;
/// How far out of step, seconds either way, [`Settings::vary`] 1 puts a strand's wag and
/// breeze: as far as the breeze takes to run down a chain ([`BREEZE_TRAVEL`]).
const VARY_LATE: f32 = 0.5;
/// Under water a chain with [`Settings::float`] rises instead of hanging: this many game
/// units per second squared up at the tip, less towards the anchor, whatever its gravity.
const WATER_RISE: f32 = 400.0;
/// The water's damping on a floating chain, per second, on top of its own.
const WATER_DAMPING: f32 = 10.0;
/// The water's drag on a floating chain, as `drag` is the air's: per second squared for
/// each unit per second the player swims, at the tip.
const WATER_DRAG: f32 = 3.0;
/// A bone shorter than this, in game units, has no direction to aim along: some rigs
/// stack joints on one spot, and their offsets are only the bind matrices' rounding.
const MIN_BONE: f32 = 0.01;
/// How fast a limited joint takes up a push from the body or a chain under it, per second.
/// Its short bones would turn far in a frame at the push's full step.
const PUSH_RATE: f32 = 12.0;
/// How fast a limited joint's bone takes up its spring's lag, per second. A change of
/// animation moves the body far in a tenth of a second; at once, every bone down a chain
/// would tilt with it and the tip would jump.
const TILT_RATE: f32 = 14.0;
/// At most this many steps hold a layered joint within its `within` of its bone: each puts
/// it at the bound and back at its bone's length, which leaves it about a tenth as far out
/// as before.
const WITHIN_STEPS: usize = 4;
/// How far past its `within` a joint may stay, game units, ending the steps early.
const WITHIN_SLACK: f32 = 0.01;
/// A [`Settings::limit`] that never holds a bone back.
pub(super) const NO_LIMIT: f32 = 180.0;
/// How far a limited joint's spring lags, game units, to tilt its bone half its limit.
const LIMIT_HALF_LAG: f32 = 2.0;
/// The most movement the air on a chain answers, game units per second: a force jump or
/// a long fall blows a chain as far as this and no further.
const MAX_WIND: f32 = 800.0;
/// The fastest turn the air on a chain answers, radians per second.
const MAX_TURN: f32 = 12.0;
/// How fast [`Motion`] follows the player's movement, per second, so the steps of
/// prediction and the snapshots of other players do not shake the chain.
const MOTION_RATE: f32 = 10.0;
/// Movement faster than this, game units per second, is a teleport or a respawn.
const TELEPORT_SPEED: f32 = 3000.0;
/// The most the player's change of movement pushes a chain with [`Settings::inertia`],
/// game units per second squared: a landing from a long fall stops about 1000 units per
/// second in a few frames, which would throw a chain far past any bone.
const MAX_INERTIA: f32 = 3000.0;
/// The fastest change of turn [`Motion::inertia`] answers, radians per second squared.
const MAX_SPIN: f32 = 120.0;
/// The breeze's heading at the middle of its drift, degrees in the world (the game's yaw:
/// +X at 0); it drifts [`BREEZE_DRIFT`] radians either side.
const BREEZE_HEADING: f32 = 30.0;
/// The most the breeze's heading drifts either side of [`BREEZE_HEADING`], radians.
const BREEZE_DRIFT: f32 = 0.9;
/// The breeze repeats after this many seconds of the game clock, which every frequency in
/// [`breeze`] divides: the clock is taken modulo it, keeping `f32` precise, with no jump.
const BREEZE_PERIOD_MS: i64 = 1_000_000;
/// How far behind the anchor's the gusts reach a chain's tip, seconds: a gust runs down it.
const BREEZE_TRAVEL: f32 = 0.5;
/// How far above the ground a colliding chain's points stay at the least, game units, so
/// a strand lying on the floor does not flicker through it.
pub(super) const GROUND_GAP: f32 = 0.5;

/// One `dynamic` line's chain: how it hangs, swings and wags, and whether the body
/// pushes it away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Settings {
    /// The pull down at the tip, game units per second squared.
    pub(crate) gravity: f32,
    /// The side-to-side wag at the tip, game units (0: none, as for a cape).
    pub(crate) wag: f32,
    /// The spring towards the animated place, per second squared.
    pub(crate) stiffness: f32,
    /// How fast the swing dies down, per second.
    pub(crate) damping: f32,
    /// Whether the body's capsules push the chain's points out.
    pub(crate) collide: bool,
    /// The angle a bone's tilt from its animated direction under its parent approaches,
    /// degrees, never reaching it (the default, [`NO_LIMIT`], lets it swing freely, its
    /// spring's point at its bone's length). The spring's lag is in game units, so a
    /// short bone would otherwise swing far on a small step.
    pub(crate) limit: f32,
    /// How far outside the body's capsules the chain stays, game units: they sit under
    /// the skin, so cloth that should clear it asks for a little more.
    pub(crate) clearance: f32,
    /// How hard the air pushes on the chain as the player moves: its acceleration at the
    /// tip, per second squared, for each game unit per second of movement. 0, the
    /// default, leaves the chain to the animation.
    pub(crate) drag: f32,
    /// Whether the arms' capsules push the chain's points out too.
    pub(crate) arms: bool,
    /// Whether the hands' capsules, fingers and all, push the chain's points out too: hair
    /// a hand reaches into in a two-handed stance or an emote.
    pub(crate) hands: bool,
    /// Whether the head's capsule pushes the chain's points out too: hair kept from
    /// swinging through the face and the skull.
    pub(crate) head: bool,
    /// How far the breeze moves the chain's tip at its strongest gust, game units (0, the
    /// default: no breeze). It blows the same way for every player ([`breeze`]).
    pub(crate) breeze: f32,
    /// Whether the spring holds each joint where its modelled bend puts it under its parent
    /// as the chain draws it, rather than where the animation puts it in the model. Its
    /// gravity is heavier towards the root ([`Chains::load`]), so a styled strand droops as
    /// a whole and keeps its curve instead of being pulled flat.
    pub(crate) shape: bool,
    /// How thick the chain's bones are to other chains that give one, game units: two
    /// such chains keep their bones the sum of their thicknesses apart, as strands of
    /// hair that do not pass through each other. 0, the default, lets others through.
    pub(crate) thickness: f32,
    /// Whether the chain is kept off the ground too, when the body pushes it (`noground`
    /// clears it: hair that should meet the legs but drag over the floor rather than lie
    /// spread on it).
    pub(crate) ground: bool,
    /// The body parts the chain is not kept out of, a bit each ([`Capsule::part`]; 0, the
    /// default: none skipped).
    pub(crate) skip: u32,
    /// The body parts that push each of the chain's points out the side it lies on of them
    /// at rest, rather than the nearest way, a bit each ([`Capsule::part`]; 0, the default:
    /// none): a curtain of hair behind the back is pushed back off it, not round its side.
    pub(crate) keep_side: u32,
    /// Whether a push from the body (or the ground, another strand, a layer) carries the
    /// chain below the pushed joint along without turning it: below, each joint hangs on
    /// from its parent as if nothing had pushed it, so the chain lies close along the body
    /// rather than standing off it like a board turned on the first joint pushed. Its
    /// swing still turns the chain below.
    pub(crate) drape: bool,
    /// How many times stiffer the first joint of each strand is than its tip, the line's
    /// `stiffness` halfway (on a log scale) and the damping as its square root, so the
    /// root holds and the tip flows as hair does. 1, the default, is as stiff all along;
    /// under 1 stiffens the tip instead.
    pub(crate) taper: f32,
    /// How much of the player's change of movement the chain feels, as weight that the
    /// body's start, stop, landing or turn leaves behind ([`Motion::inertia`]): 1 at the tip
    /// as a free weight would, less towards the anchor. 0, the default, leaves the chain to
    /// the animation (and `drag`).
    pub(crate) inertia: f32,
    /// How much the chain's strands differ from one another, 0 to 1: each its own tempo,
    /// between `1 / (1 + vary)` and `1 + vary` times the line's, and its wag and breeze up
    /// to `vary` times [`VARY_LATE`] out of step, so locks set swinging together drift
    /// apart. Where each hangs at rest, in the air or in the breeze stays the same. 0, the
    /// default, moves every strand of the line alike.
    pub(crate) vary: f32,
    /// Whether the chain floats in water: a point under the water's surface ([`State::water`])
    /// rises gently rather than hanging ([`WATER_RISE`]), is damped as in water
    /// ([`WATER_DAMPING`]), trails as the player swims ([`WATER_DRAG`]) and feels neither the
    /// breeze nor its inertia.
    pub(crate) float: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gravity: GRAVITY,
            wag: WAG_UNITS,
            stiffness: STIFFNESS,
            damping: DAMPING,
            collide: true,
            limit: NO_LIMIT,
            clearance: 0.0,
            drag: 0.0,
            arms: false,
            hands: false,
            head: false,
            breeze: 0.0,
            shape: false,
            thickness: 0.0,
            ground: true,
            skip: 0,
            keep_side: 0,
            drape: false,
            taper: 1.0,
            inertia: 0.0,
            vary: 0.0,
            float: false,
        }
    }
}

/// Where an actor's origin comes from: whose it is, and whether it is the local player's
/// presented prediction. The two kinds differ by the ping's worth of movement, and a mesh can
/// pass to another body, so a change of source is no movement.
pub(crate) type MotionSource = (u64, bool);

/// How the player moves through the world, smoothed, as the model's space sees it: what
/// the air on a chain with a [`Settings::drag`] answers. It stays at rest for an actor
/// nobody tells of its movement.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Motion {
    /// Game units per second in the world.
    world: Vec3A,
    /// The same in the model's space (-Y the front, +Z up).
    velocity: Vec3A,
    /// The turn about the up axis, radians per second.
    turn: f32,
    /// Where it last stood: origin, facing (degrees), time (milliseconds) and source.
    last: Option<(Vec3A, f32, i64, MotionSource)>,
    /// How wet the actor is, 0 to 1: a wet chain weighs [`WET_WEIGHT`] more at the most,
    /// and the air and the breeze move it [`WET_STILL`] less.
    pub(super) soak: f32,
    /// The movement [`Self::inertia`] follows, in the world: smoothed as `world` is, but
    /// taken up at once on the first step after a start, so a player already running when
    /// it starts (a respawn, another body on the mesh) is no jolt.
    inertial: Vec3A,
    /// The turn the same way, radians per second.
    spin: f32,
    /// Their changes, smoothed again: per second squared, `accelerating` in the model's space.
    accelerating: Vec3A,
    spinning: f32,
    /// Whether `inertial` and `spin` were taken up since the last start.
    primed: bool,
    /// The air a gust moves round it, in the model's space ([`Self::blow`]).
    gust: Vec3A,
}

/// A soaked chain's extra weight, and how much less the air and the breeze move it.
const WET_WEIGHT: f32 = 0.5;
const WET_STILL: f32 = 0.5;

impl Motion {
    /// The actor stands at `origin` facing `yaw_degrees` (the game's: +X at 0) at
    /// `time_ms`. A repeated time changes nothing, so a paused demo holds its chains. A gap
    /// too long to simulate, time running back, a teleport or a change of `source` starts
    /// again at rest.
    pub(super) fn observe(
        &mut self,
        origin: [f32; 3],
        yaw_degrees: f32,
        time_ms: i64,
        source: MotionSource,
    ) {
        let origin = Vec3A::from_array(origin);
        let now = Some((origin, yaw_degrees, time_ms, source));
        let Some((last_origin, last_yaw, last_time, last_source)) = self.last else {
            self.last = now;
            return;
        };
        if time_ms == last_time && source == last_source {
            return;
        }
        let seconds = (time_ms - last_time) as f32 / 1000.0;
        let moved = (origin - last_origin) / seconds;
        if source != last_source
            || !(0.0..=MAX_STEP).contains(&seconds)
            || moved.length() > TELEPORT_SPEED
        {
            *self = Self {
                last: now,
                ..Self::default()
            };
            return;
        }
        self.last = now;
        let turned = ((yaw_degrees - last_yaw + 180.0).rem_euclid(360.0) - 180.0).to_radians();
        let share = 1.0 - (-seconds * MOTION_RATE).exp();
        self.world += (moved - self.world) * share;
        self.turn += (turned / seconds - self.turn) * share;
        // The model's -Y is the entity's +X (`weapon_view::actor_world_rotation`).
        let to_model = Mat3A::from_rotation_z(-(yaw_degrees + 90.0).to_radians());
        self.velocity = to_model * self.world;
        let spin = turned / seconds;
        if self.primed {
            let inertial = self.inertial + (moved - self.inertial) * share;
            let spun = self.spin + (spin - self.spin) * share;
            let accelerating = to_model * ((inertial - self.inertial) / seconds);
            self.accelerating += (accelerating - self.accelerating) * share;
            self.spinning += ((spun - self.spin) / seconds - self.spinning) * share;
            self.inertial = inertial;
            self.spin = spun;
        } else {
            self.inertial = moved;
            self.spin = spin;
            self.primed = true;
        }
    }

    /// The push `point` (in the model's space) feels from the player's change of movement:
    /// as the model's space speeds up, slows, rises, lands or turns under it, a weight in it
    /// is left behind (`-acceleration`), flung out by the turn (`spin² r`) and left behind by
    /// a turn starting or stopping. Game units per second squared, at most [`MAX_INERTIA`].
    fn inertia(&self, point: Vec3A) -> Vec3A {
        let spin = self.spin.clamp(-MAX_TURN, MAX_TURN);
        let spinning = self.spinning.clamp(-MAX_SPIN, MAX_SPIN);
        let flat = Vec3A::new(point.x, point.y, 0.0);
        // The turn is about +Z: a point fixed in the model moves along (-y, x) * spin, so a
        // starting turn leaves it behind along (y, -x).
        let swung = flat * (spin * spin) + Vec3A::new(point.y, -point.x, 0.0) * spinning;
        (swung - self.accelerating).clamp_length_max(MAX_INERTIA)
    }

    /// How `point` moves through the air, in the model's space: with the player, and
    /// round them as they turn.
    fn wind(&self, point: Vec3A) -> Vec3A {
        let turn = self.turn.clamp(-MAX_TURN, MAX_TURN);
        self.velocity.clamp_length_max(MAX_WIND) + Vec3A::new(-point.y, point.x, 0.0) * turn
            - self.gust
    }

    /// The air a gust moves round the actor this frame, `world` game units per second, turned
    /// into the model's space by its last facing: a chain with `drag` trails along it as it
    /// trails behind a run (`crate::effect_aux::gusts`).
    pub(super) fn blow(&mut self, world: Vec3A) {
        let yaw = self.last.map_or(0.0, |(_, yaw, ..)| yaw);
        // The model's -Y is the entity's +X, as in `observe`.
        self.gust = Mat3A::from_rotation_z(-(yaw + 90.0).to_radians()) * world;
    }

    /// The breeze at a point `lag` seconds behind the anchor's gusts, in the model's space:
    /// its direction scaled by its strength (0 to 1). It follows the game clock and the
    /// facing [`Self::observe`] was last given, so it blows the same way through the world
    /// for every player; an actor nobody tells of either takes `seconds` (its own clock)
    /// and faces +X.
    fn breeze(&self, seconds: f32, lag: f32) -> Vec3A {
        let (time, yaw) = self.last.map_or((seconds, 0.0), |(_, yaw, time_ms, _)| {
            ((time_ms.rem_euclid(BREEZE_PERIOD_MS)) as f32 / 1000.0, yaw)
        });
        let (heading, strength) = breeze(time - lag);
        let world = Vec3A::new(heading.cos(), heading.sin(), 0.0) * strength;
        // As in `observe`: the model's -Y is the entity's +X.
        Mat3A::from_rotation_z(-(yaw + 90.0).to_radians()) * world
    }
}

/// The breeze at `seconds` of the game clock: its heading in the world (radians, the game's
/// yaw) and its strength, 0 to 1. Gusts of a few seconds over a slower swell, and a heading
/// drifting over a minute or so; every frequency is a whole number of cycles in
/// [`BREEZE_PERIOD_MS`], so the clock may wrap there.
pub(super) fn breeze(seconds: f32) -> (f32, f32) {
    let wave = |hertz: f32, phase: f32| (std::f32::consts::TAU * hertz * seconds + phase).sin();
    let strength = 0.55 + 0.25 * wave(0.13, 0.0) + 0.15 * wave(0.31, 1.3) + 0.05 * wave(0.83, 0.4);
    let drift = BREEZE_DRIFT * (0.65 * wave(0.021, 0.0) + 0.35 * wave(0.047, 2.0));
    (
        BREEZE_HEADING.to_radians() + drift,
        strength.clamp(0.0, 1.0),
    )
}

/// A part of the body dynamic chains are kept out of: the segment between two
/// joints, thickened to `radius` (game units), measured in the bind pose from the
/// vertices the first joint carries. The head's has no second joint to aim at: its
/// segment is [`Self::head`]'s, moving with `from`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Capsule {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) radius: f32,
    /// An arm's: only a chain that asks ([`Settings::arms`]) is kept out of it.
    pub(super) arm: bool,
    /// A hand's, fingers and all: only a chain that asks ([`Settings::hands`]) is kept out
    /// of it.
    pub(super) hand: bool,
    /// The head's: its segment's ends in `from`'s bind frame (`to` is `from`), along
    /// the head's own vertices. Only a chain that asks ([`Settings::head`]) is kept out
    /// of it.
    pub(super) head: Option<[Vec3A; 2]>,
    /// The body part it is, a bit of its own, so a chain can skip it ([`Settings::skip`]);
    /// 0 for none named.
    pub(super) part: u32,
}

/// At most this many capsules (one bit each in a chain joint's mask).
const MAX_CAPSULES: usize = 64;
/// The share of a capsule's vertices that lie inside it: low, so it stays under the
/// skin (clothes, fur tufts and muscles stick out of a round section).
const RADIUS_PERCENTILE: f32 = 0.25;
/// Fewer vertices than this on a joint make no capsule.
const MIN_SAMPLES: usize = 8;
/// The share of the head's vertices beyond each end of its segment, before the ends
/// are drawn in by the radius: a few far ones (a hat's brim, glasses, a bun) do not
/// lengthen it.
const HEAD_SPAN_OUTSIDE: f32 = 0.02;
/// Steps of the power iteration finding the head's long axis.
const AXIS_STEPS: usize = 32;
/// The grid (game units) the head's vertices are thinned on, one per cell, before it is
/// measured, so it is measured by its surface rather than by how its meshes are split: a
/// dense accessory (a pair of glasses of 8,600 vertices on a head of 3,700) outweighed the
/// skull.
const HEAD_CELL: f32 = 0.5;
/// The share of the head's (thinned) vertices closer to its axis than its radius: more
/// than the trunk's [`RADIUS_PERCENTILE`], as a head holds eyes, teeth and a mouth under
/// its surface (on a measured head the trunk's share gave half its width).
const HEAD_RADIUS_PERCENTILE: f32 = 0.5;

impl Capsule {
    /// The capsule from joint `from` to `to` in the bind pose round `vertices`
    /// (bind-pose positions), `None` when there are too few or it is degenerate.
    pub(super) fn measure(
        joints: &[Joint],
        from: usize,
        to: usize,
        vertices: &[Vec3A],
    ) -> Option<Self> {
        if vertices.len() < MIN_SAMPLES || from == to {
            return None;
        }
        let a = joints[from].bind.translation;
        let b = joints[to].bind.translation;
        let mut distances: Vec<f32> = vertices
            .iter()
            .map(|&point| (point - closest(a, b, point)).length())
            .collect();
        distances.sort_by(f32::total_cmp);
        let at = ((distances.len() - 1) as f32 * RADIUS_PERCENTILE) as usize;
        let radius = distances[at];
        (radius > 0.0).then_some(Self {
            from,
            to,
            radius,
            arm: false,
            hand: false,
            head: None,
            part: 0,
        })
    }

    /// The head's capsule round `vertices` (bind-pose positions) carried by joint `head`,
    /// `None` when there are too few or they are degenerate. They are first thinned to
    /// one per [`HEAD_CELL`]. A head has no joint to aim at, so its segment runs along the
    /// vertices' own long axis through their middle: as far as all but a few of them
    /// reach each way ([`HEAD_SPAN_OUTSIDE`]), less the radius, so its rounded ends stay
    /// inside too (both ends at the middle, a ball, when that leaves no length). The
    /// radius leaves [`HEAD_RADIUS_PERCENTILE`] of them closer to the axis, so it sits
    /// under the skin and the hair on the scalp.
    pub(super) fn head(joints: &[Joint], head: usize, vertices: &[Vec3A]) -> Option<Self> {
        let mut cells = std::collections::HashSet::new();
        let vertices: Vec<Vec3A> = vertices
            .iter()
            .copied()
            .filter(|point| cells.insert((*point / HEAD_CELL).floor().as_ivec3().to_array()))
            .collect();
        if vertices.len() < MIN_SAMPLES {
            return None;
        }
        let middle = vertices.iter().copied().sum::<Vec3A>() / vertices.len() as f32;
        let spread = vertices.iter().fold(Mat3A::ZERO, |sum, &point| {
            let d = point - middle;
            sum + Mat3A::from_cols(d * d.x, d * d.y, d * d.z)
        });
        // The long axis: the spread's largest eigenvector. Nearly up is a fair start, a
        // head being taller than wide in most rigs.
        let mut axis = Vec3A::new(0.1, 0.1, 1.0).normalize();
        for _ in 0..AXIS_STEPS {
            axis = (spread * axis).try_normalize()?;
        }
        let quantile = |mut values: Vec<f32>, share: f32| {
            values.sort_by(f32::total_cmp);
            values[((values.len() - 1) as f32 * share) as usize]
        };
        let radius = quantile(
            vertices
                .iter()
                .map(|&point| (point - middle).reject_from_normalized(axis).length())
                .collect(),
            HEAD_RADIUS_PERCENTILE,
        );
        if radius <= 0.0 {
            return None;
        }
        let along: Vec<f32> = vertices
            .iter()
            .map(|&point| (point - middle).dot(axis))
            .collect();
        let low = quantile(along.clone(), HEAD_SPAN_OUTSIDE) + radius;
        let high = quantile(along, 1.0 - HEAD_SPAN_OUTSIDE) - radius;
        let (low, high) = if low < high {
            (low, high)
        } else {
            let half = (low + high) / 2.0;
            (half, half)
        };
        let frame = joints[head].bind.inverse();
        Some(Self {
            from: head,
            to: head,
            radius,
            arm: false,
            hand: false,
            head: Some([
                frame.transform_point3a(middle + axis * low),
                frame.transform_point3a(middle + axis * high),
            ]),
            part: 0,
        })
    }

    /// Its segment's ends, `from` and `to` being where its joints stand (bind or posed).
    fn ends(&self, from: &Affine3A, to: &Affine3A) -> (Vec3A, Vec3A) {
        match self.head {
            Some([start, end]) => (from.transform_point3a(start), from.transform_point3a(end)),
            None => (from.translation, to.translation),
        }
    }
}

/// The point of segment `a`-`b` nearest `point`.
pub(super) fn closest(a: Vec3A, b: Vec3A, point: Vec3A) -> Vec3A {
    let ab = b - a;
    let length = ab.length_squared();
    if length <= f32::EPSILON {
        return a;
    }
    a + ab * ((point - a).dot(ab) / length).clamp(0.0, 1.0)
}

/// The simulated joints of a rig, parents before children.
#[derive(Clone, Debug, Default)]
pub(super) struct Chains {
    pub(super) joints: Vec<usize>,
    /// How far along its chain each one is, 0 at the anchor to 1 at the tip.
    along: Vec<f32>,
    /// How far along a chain one bone takes it.
    along_step: f32,
    /// How much of its chain hangs from its bone: 1 for the first under the anchor, down to
    /// one bone's share at a tip (the bones from its parent to its farthest tip, over the
    /// bones from the anchor to that tip). A chain that keeps its shape weighs its bones
    /// by this, so it bends most at the root and its curve rides down on it.
    load: Vec<f32>,
    /// Its chain's settings.
    settings: Vec<Settings>,
    /// Its strand's tempo ([`Settings::vary`]): the spring, weight, air and breeze times this,
    /// the damping times its square root, so it swings this much faster or slower with
    /// the same damping and comes to rest in the same place. 1 without `vary`.
    tempo: Vec<f32>,
    /// How many seconds its strand's wag and breeze run behind the line's (0 without
    /// `vary`).
    late: Vec<f32>,
    /// Whether any chain has a [`Settings::drag`] or a [`Settings::breeze`], read each frame
    /// for each actor.
    motion: bool,
    /// Its chain's anchor joint.
    anchor: Vec<usize>,
    /// The capsules each one ignores (a bit per capsule): its anchor's, and those it
    /// already lies in at rest.
    pub(super) ignored: Vec<u64>,
    /// The same for the middle of its bone, on its own: a bone coming out of the hips has
    /// its middle inside them at rest, and its joint must still collide with them.
    ignored_middle: Vec<u64>,
    /// The body's parts the chains are kept out of.
    pub(super) capsules: Vec<Capsule>,
    /// How far out of each capsule each joint stays: a row of [`Self::capsules`] per joint.
    reach: Vec<f32>,
    /// The same for the middle of its bone.
    reach_middle: Vec<f32>,
    /// The side each joint, and the middle of its bone, lies on of each capsule at rest,
    /// across the capsule, in its `from` joint's bind frame (a row of [`Self::capsules`]
    /// per joint): pushed out that way when its chain keeps that part's side
    /// ([`Settings::keep_side`]). Zero for the others, pushed out the nearest way.
    sides: Vec<[Vec3A; 2]>,
    /// For a limited joint with no bone of its own to aim (stacked on its parent, with no
    /// children): from its pivot to the middle of the vertices it carries, in its own
    /// frame. It swings about the pivot along this. A rig's single-joint hair strand.
    levers: Vec<Option<Vec3A>>,
    /// The other chain's bone each joint stays on one side of (`layer` lines).
    layers: Vec<Option<Layer>>,
    /// The strands with a [`Settings::thickness`], which keep off one another
    /// ([`Chains::apart`]).
    strands: Vec<Strand>,
    /// The strand each joint belongs to, when its chain has a thickness.
    strand_of: Vec<Option<usize>>,
    /// The slot of each joint's parent, when that is a chain joint too.
    parent_slot: Vec<Option<usize>>,
    /// Each joint's bone at rest: its parent's bind position and its own.
    rest_bone: Vec<(Vec3A, Vec3A)>,
    /// The joints with a thickness, strand by strand ([`Strand::range`]).
    thick: Vec<usize>,
    /// Each joint's place in [`Self::thick`] (`usize::MAX`: none).
    thick_at: Vec<usize>,
    /// The strands cut into pieces of a few bones, each with a sphere round it
    /// ([`StrandBones::bounds`]), and the piece of each place in [`Self::thick`].
    pieces: Vec<Piece>,
    piece_of: Vec<usize>,
    /// Each joint's children with a thickness, whose bones start where it stands.
    thick_children: Vec<Vec<usize>>,
    /// The chains that move together as sheets of cloth ([`Self::sew`]).
    sheets: Vec<sheet::Sheet>,
    /// Which joints a sheet moves rather than their own springs.
    sheeted: Vec<bool>,
    /// Test only: every joint tries every bone of the other strands, with no sphere and
    /// no quick test, to check that they skip nothing that would push.
    #[cfg(test)]
    pub(super) every_pair: bool,
}

/// One strand of a chain with a thickness: the joints under one joint right below its
/// anchor ([`Chains::apart`]). Strands keep off one another, a strand's own joints never.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Strand {
    /// Its joints' slots, parents first.
    pub(super) slots: Vec<usize>,
    /// Its chain's thickness.
    thickness: f32,
}

/// A few bones of one strand ([`PIECE_BONES`]), next to each other in [`Chains::thick`],
/// with a sphere round them: a joint farther from it passes them all. A head's locks all
/// start at one root, so a sphere round a whole lock would hold every other lock's root
/// and pass little; round a piece, a lock's far end is passed by the joints at the root.
#[derive(Clone, Debug, PartialEq)]
struct Piece {
    range: std::ops::Range<usize>,
    strand: usize,
    /// Its strand's thickness.
    thickness: f32,
}

/// The bones of a [`Piece`].
const PIECE_BONES: usize = 4;

/// A sphere round a strand's bones ([`simulate`]): a joint farther from it than the two
/// thicknesses keeps off none of them.
#[derive(Clone, Copy, Debug, Default)]
struct Bounds {
    centre: Vec3A,
    radius: f32,
}

impl Bounds {
    /// The sphere round `points`: the middle of their box, out to the farthest.
    fn around(points: impl Iterator<Item = Vec3A> + Clone) -> Self {
        let (low, high) = points.clone().fold(
            (Vec3A::splat(f32::MAX), Vec3A::splat(f32::MIN)),
            |(low, high), point| (low.min(point), high.max(point)),
        );
        let centre = (low + high) * 0.5;
        let radius = points
            .map(|point| (point - centre).length_squared())
            .fold(0.0, f32::max)
            .sqrt();
        Self { centre, radius }
    }

    /// Grown to hold `point` too: the smallest sphere holding both.
    fn grow(&mut self, point: Vec3A) {
        let distance = (point - self.centre).length();
        if distance > self.radius {
            let radius = (self.radius + distance) * 0.5;
            self.centre += (point - self.centre) * ((radius - self.radius) / distance);
            self.radius = radius;
        }
    }

    /// Whether `point` lies nearer than `reach` outside the sphere.
    fn near(&self, point: Vec3A, reach: f32) -> bool {
        let within = self.radius + reach;
        (point - self.centre).length_squared() < within * within
    }
}

/// The strands' bones as they stand while the chains move, read for each joint that keeps
/// off them ([`simulate`]); scratch, refilled each frame. Each bone's middle and how far
/// it reaches (half its length and its strand's thickness) lie side by side in
/// [`Chains::thick`]'s order, so a joint passes the far ones with one squared distance
/// each, without the division and the square root of the full test.
#[derive(Clone, Debug, Default)]
struct StrandBones {
    middles: Vec<Vec3A>,
    reaches: Vec<f32>,
    /// Each bone as its start, the way to its end and the inverse of its squared length
    /// (0 for none), so the full test takes no division.
    bones: Vec<(Vec3A, Vec3A, f32)>,
    /// A sphere round each piece's bones ([`Chains::pieces`]).
    bounds: Vec<Bounds>,
    /// The ends of one piece's bones, to put a sphere round.
    ends: Vec<Vec3A>,
}

/// Where a joint lies against a chain it is layered over: the plane through that chain's
/// nearest bone, which it stays outside. A fixed bone and a plane rather than the nearest
/// point each frame, so the push never jumps as the two slide along each other.
#[derive(Clone, Copy, Debug)]
struct Layer {
    /// The bone's parent joint: the plane goes through it, and turns with it.
    from: usize,
    /// The bone's own joint: the joint keeps within [`Self::most`] of the bone.
    to: usize,
    /// The plane it stays outside, when it lies beside the bone at rest (not beyond its
    /// ends, as a lock's tip below a shorter one, or in the corner where two bones meet).
    plane: Option<Plane>,
    /// How far from the bone it may go, any way (`within` on its `layer` line: as far as it
    /// lies at rest and that much more), so chains side by side cannot spread apart. It
    /// needs no plane: beyond the bone's ends it is the distance to the nearer end.
    most: Option<f32>,
}

/// The plane of a [`Layer`].
#[derive(Clone, Copy, Debug)]
struct Plane {
    /// Its normal, towards the joint's side, in the bone's parent joint's frame at rest.
    outward: Vec3A,
    /// How far out it stays: its chain's clearance, or as far as it lies at rest if less.
    gap: f32,
}

impl Chains {
    /// The joints under each of `anchors` (not the anchors: they follow the
    /// animation and hold the chain), in `order`, each anchor with its chain's
    /// settings.
    pub(super) fn under(joints: &[Joint], order: &[usize], anchors: &[(usize, Settings)]) -> Self {
        let below = |mut index: usize| -> Option<(usize, usize, Settings)> {
            let mut depth = 0;
            while let Some(parent) = joints[index].parent {
                depth += 1;
                if let Some((anchor, settings)) =
                    anchors.iter().find(|(anchor, _)| *anchor == parent)
                {
                    return Some((depth, *anchor, *settings));
                }
                index = parent;
            }
            None
        };
        let found: Vec<(usize, usize, usize, Settings)> = order
            .iter()
            .filter_map(|&index| {
                below(index).map(|(depth, anchor, settings)| (index, depth, anchor, settings))
            })
            .collect();
        let deepest = found.iter().map(|(_, depth, ..)| *depth).max().unwrap_or(1) as f32;
        // The depth of the farthest tip under each joint, children before parents.
        let mut tips = vec![0; joints.len()];
        for &(index, depth, ..) in found.iter().rev() {
            let tip = tips[index].max(depth);
            tips[index] = tip;
            if let Some(parent) = joints[index].parent {
                tips[parent] = tips[parent].max(tip);
            }
        }
        let load = found
            .iter()
            .map(|&(index, depth, ..)| (tips[index] - depth + 1) as f32 / tips[index] as f32)
            .collect();
        // Each joint's strand, the joint right under its line's anchor (parents come
        // first), and from it the strand's tempo and lateness.
        let mut strand_root = vec![usize::MAX; joints.len()];
        let (tempo, late): (Vec<f32>, Vec<f32>) = found
            .iter()
            .map(|&(index, depth, _, settings)| {
                let root = match joints[index].parent {
                    Some(parent) if depth > 1 => strand_root[parent],
                    _ => index,
                };
                strand_root[index] = root;
                if settings.vary <= 0.0 {
                    return (1.0, 0.0);
                }
                let (faster, later) = strand_draw(root);
                (
                    (1.0 + settings.vary).powf(faster),
                    settings.vary * VARY_LATE * later,
                )
            })
            .unzip();
        Self {
            joints: found.iter().map(|(index, ..)| *index).collect(),
            along: found
                .iter()
                .map(|(_, depth, ..)| *depth as f32 / deepest)
                .collect(),
            along_step: 1.0 / deepest,
            load,
            settings: found
                .iter()
                .map(|&(index, depth, _, settings)| tapered(settings, depth, tips[index]))
                .collect(),
            tempo,
            late,
            motion: found.iter().any(|(.., settings)| {
                settings.drag > 0.0
                    || settings.breeze > 0.0
                    || settings.inertia > 0.0
                    || settings.float
            }),
            anchor: found.iter().map(|(_, _, anchor, _)| *anchor).collect(),
            ignored: vec![0; found.len()],
            ignored_middle: vec![0; found.len()],
            capsules: Vec::new(),
            reach: Vec::new(),
            reach_middle: Vec::new(),
            sides: Vec::new(),
            levers: vec![None; found.len()],
            layers: vec![None; found.len()],
            strands: Vec::new(),
            strand_of: vec![None; found.len()],
            parent_slot: vec![None; found.len()],
            rest_bone: Vec::new(),
            thick: Vec::new(),
            thick_at: vec![usize::MAX; found.len()],
            pieces: Vec::new(),
            piece_of: Vec::new(),
            thick_children: vec![Vec::new(); found.len()],
            sheets: Vec::new(),
            sheeted: vec![false; found.len()],
            #[cfg(test)]
            every_pair: false,
        }
    }

    /// Join the chains under each of `cloths`' anchors, from one edge to the other, into a
    /// sheet of cloth ([`sheet`]). Why not, for each that makes none. Call this after
    /// [`Self::layer`], which puts the joints in another order, and before
    /// [`Self::collide_with`].
    pub(super) fn sew(&mut self, joints: &[Joint], cloths: &[(Vec<usize>, Fabric)]) -> Vec<String> {
        let mut problems = Vec::new();
        for (anchors, fabric) in cloths {
            let sheet = match sheet::Sheet::sew(joints, self, anchors, *fabric) {
                Ok(sheet) => sheet,
                Err(problem) => {
                    problems.push(problem);
                    continue;
                }
            };
            let slots: Vec<usize> = sheet.joints().filter_map(|(_, slot)| slot).collect();
            if slots.iter().any(|&slot| self.sheeted[slot]) {
                problems.push("a chain is in two cloths".to_owned());
                continue;
            }
            for slot in slots {
                self.sheeted[slot] = true;
            }
            self.motion = true;
            self.sheets.push(sheet);
        }
        problems
    }

    /// Keep the strands of chains with a [`Settings::thickness`] off one another: each
    /// joint, and the middle of its bone, stays the two thicknesses away from every bone
    /// of another strand, or as far as it lies at rest if that is less, so standing still
    /// moves nothing. A strand is the joints under one joint right below an anchor, so
    /// the locks of one `dynamic` line on a common hair root keep off each other too; a
    /// strand's own joints (a fork's branches among them) never push each other. Call
    /// this after [`Self::layer`], which puts the joints in another order.
    pub(super) fn apart(&mut self, joints: &[Joint]) {
        let count = self.joints.len();
        self.parent_slot = self
            .joints
            .iter()
            .map(|&joint| {
                let parent = joints[joint].parent?;
                self.joints.iter().position(|&other| other == parent)
            })
            .collect();
        self.rest_bone = self
            .joints
            .iter()
            .map(|&joint| {
                let to = joints[joint].bind.translation;
                let from = joints[joint]
                    .parent
                    .map_or(to, |parent| joints[parent].bind.translation);
                (from, to)
            })
            .collect();
        self.strands.clear();
        self.strand_of = vec![None; count];
        // Parents come first, so a strand's first joint is met before the rest of it.
        for slot in 0..count {
            if self.settings[slot].thickness <= 0.0 {
                continue;
            }
            // A joint of its own chain under it: the same strand. (A chain hanging from
            // another chain's joint starts a strand of its own.)
            let above = self.parent_slot[slot]
                .filter(|&parent| self.anchor[parent] == self.anchor[slot])
                .and_then(|parent| self.strand_of[parent]);
            let strand = above.unwrap_or_else(|| {
                self.strands.push(Strand {
                    slots: Vec::new(),
                    thickness: self.settings[slot].thickness,
                });
                self.strands.len() - 1
            });
            self.strands[strand].slots.push(slot);
            self.strand_of[slot] = Some(strand);
        }
        self.thick.clear();
        self.thick_at = vec![usize::MAX; count];
        self.pieces.clear();
        self.piece_of.clear();
        for (number, strand) in self.strands.iter().enumerate() {
            for piece in strand.slots.chunks(PIECE_BONES) {
                let start = self.thick.len();
                for &slot in piece {
                    self.thick_at[slot] = self.thick.len();
                    self.thick.push(slot);
                    self.piece_of.push(self.pieces.len());
                }
                self.pieces.push(Piece {
                    range: start..self.thick.len(),
                    strand: number,
                    thickness: strand.thickness,
                });
            }
        }
        self.thick_children = vec![Vec::new(); count];
        for &slot in &self.thick {
            if let Some(parent) = self.parent_slot[slot] {
                self.thick_children[parent].push(slot);
            }
        }
    }

    /// How far joint `slot` and the middle of its bone keep off the bone of joint `other`
    /// when `wanted` apart: `wanted`, or as far as each lies from it at rest if that is
    /// less (0: not at all, as it lies right on it).
    fn rest_reach(&self, slot: usize, other: usize, wanted: f32) -> (f32, f32) {
        let (from, to) = self.rest_bone[other];
        let (parent, point) = self.rest_bone[slot];
        let held = |at: Vec3A| {
            let distance = (at - closest(from, to, at)).length();
            if distance < MIN_BONE {
                0.0
            } else {
                wanted.min(distance)
            }
        };
        (held(point), held((parent + point) * 0.5))
    }

    /// The strands with a thickness.
    #[cfg(test)]
    pub(super) fn strands(&self) -> &[Strand] {
        &self.strands
    }

    /// Keep the chains under each pair's first anchor outside those under its second, as
    /// hair lying over a cape: `(outer, inner, within)`. Several pairs with one outer anchor
    /// make one sheet of the inner chains, side by side. With a `within`, the outer chain
    /// also stays no more than that beyond where it lies at rest (the least of its pairs'),
    /// as the columns of a curtain of hair held together. The inner chains move first, so
    /// the outer ones meet them where they are drawn. Call this before the other steps.
    pub(super) fn layer(&mut self, joints: &[Joint], pairs: &[(usize, usize, Option<f32>)]) {
        let is_inner = |anchor: usize| pairs.iter().any(|(_, inner, _)| *inner == anchor);
        let mut slots: Vec<usize> = (0..self.joints.len()).collect();
        // A stable sort: each chain stays parents first.
        slots.sort_by_key(|slot| !is_inner(self.anchor[*slot]));
        self.joints = slots.iter().map(|slot| self.joints[*slot]).collect();
        self.along = slots.iter().map(|slot| self.along[*slot]).collect();
        self.load = slots.iter().map(|slot| self.load[*slot]).collect();
        self.settings = slots.iter().map(|slot| self.settings[*slot]).collect();
        self.anchor = slots.iter().map(|slot| self.anchor[*slot]).collect();
        for slot in 0..self.joints.len() {
            let lines = || {
                pairs
                    .iter()
                    .filter(|(outer, ..)| *outer == self.anchor[slot])
            };
            let inners: Vec<usize> = lines().map(|(_, inner, _)| *inner).collect();
            let within = lines().filter_map(|(.., within)| *within).reduce(f32::min);
            self.layers[slot] = self.layer_of(joints, slot, &inners, within);
        }
    }

    /// The layer of `slot` over the chains under `inners`, on the side it lies at rest, no
    /// further out than `within` more; `None` when it lies beyond their ends or right on
    /// them.
    fn layer_of(
        &self,
        joints: &[Joint],
        slot: usize,
        inners: &[usize],
        within: Option<f32>,
    ) -> Option<Layer> {
        let columns: Vec<Vec<usize>> = inners
            .iter()
            .map(|inner| {
                (0..self.joints.len())
                    .filter(|other| self.anchor[*other] == *inner)
                    .map(|other| self.joints[other])
                    .filter(|joint| {
                        joints[*joint].parent.is_some_and(|parent| {
                            let bone =
                                joints[*joint].bind.translation - joints[parent].bind.translation;
                            bone.length() >= MIN_BONE
                        })
                    })
                    .collect()
            })
            .collect();
        let point = joints[self.joints[slot]].bind.translation;
        let mut nearest: Option<(f32, usize, usize)> = None;
        for (column, bones) in columns.iter().enumerate() {
            for row in 0..bones.len() {
                let to = joints[bones[row]].bind.translation;
                let from = joints[joints[bones[row]].parent?].bind.translation;
                let distance = (point - closest(from, to, point)).length();
                if nearest.is_none_or(|(best, ..)| distance < best) {
                    nearest = Some((distance, column, row));
                }
            }
        }
        let (rest, column, row) = nearest?;
        let joint = columns[column][row];
        let from = joints[joint].parent?;
        let start = joints[from].bind.translation;
        let along = joints[joint].bind.translation - start;
        let share = (point - start).dot(along) / along.length_squared();
        let plane = (0.0..=1.0)
            .contains(&share)
            .then(|| {
                // Across the sheet where it has a width; otherwise straight at the joint.
                let across = columns
                    .first()
                    .zip(columns.last())
                    .filter(|(first, last)| {
                        first.len() > row && last.len() > row && columns.len() > 1
                    })
                    .and_then(|(first, last)| {
                        let side = joints[last[row]].bind.translation
                            - joints[first[row]].bind.translation;
                        along.cross(side).try_normalize()
                    })
                    .or_else(|| (point - (start + along * share)).try_normalize())?;
                let depth = (point - start).dot(across);
                let (outward, depth) = if depth >= 0.0 {
                    (across, depth)
                } else {
                    (-across, -depth)
                };
                (depth >= MIN_BONE).then(|| Plane {
                    outward: joints[from].inverse_bind.matrix3 * outward,
                    gap: self.settings[slot].clearance.min(depth),
                })
            })
            .flatten();
        let most = within.map(|within| rest + within);
        (plane.is_some() || most.is_some()).then_some(Layer {
            from,
            to: joint,
            plane,
            most,
        })
    }

    /// The joints that swing on a lever, with it.
    #[cfg(test)]
    pub(super) fn swings(&self) -> Vec<(usize, Vec3A)> {
        self.joints
            .iter()
            .zip(&self.levers)
            .filter_map(|(&joint, lever)| Some((joint, (*lever)?)))
            .collect()
    }

    /// Find the levers of the limited joints that have no bone of their own, from each
    /// skin weight's joint, bind-pose position and share.
    pub(super) fn swing_from(
        &mut self,
        joints: &[Joint],
        vertices: impl Iterator<Item = (usize, Vec3A, f32)>,
    ) {
        // Only limited chains swing, so a rig without any does not walk its vertices.
        if self
            .settings
            .iter()
            .all(|settings| settings.limit >= NO_LIMIT)
        {
            return;
        }
        let mut slot_of = vec![None; joints.len()];
        for (slot, &joint) in self.joints.iter().enumerate() {
            slot_of[joint] = Some(slot);
        }
        let mut carried = vec![(Vec3A::ZERO, 0.0f32); self.joints.len()];
        for (joint, position, weight) in vertices {
            if let Some(slot) = slot_of.get(joint).copied().flatten() {
                carried[slot].0 += position * weight;
                carried[slot].1 += weight;
            }
        }
        for (slot, &(sum, count)) in carried.iter().enumerate() {
            let index = self.joints[slot];
            let joint = &joints[index];
            let stacked = joint.parent.is_some_and(|parent| {
                (joint.bind.translation - joints[parent].bind.translation).length() < MIN_BONE
            });
            let leaf = !joints.iter().any(|other| other.parent == Some(index));
            self.levers[slot] =
                (self.settings[slot].limit < NO_LIMIT && stacked && leaf && count > 0.0)
                    .then(|| sum / count - joint.bind.translation)
                    .filter(|lever| lever.length() >= MIN_BONE)
                    .map(|lever| joint.inverse_bind.matrix3 * lever);
        }
    }

    /// Gravity on `slot`'s point: more towards the tip, or for a chain that keeps its shape,
    /// more towards the root ([`Self::load`]).
    fn weight(&self, slot: usize) -> Vec3A {
        Vec3A::NEG_Z * self.settings[slot].gravity * self.share(slot)
    }

    /// How much of the chain's weight `slot` takes: by how much of its chain hangs from it
    /// if it keeps its shape, else by how far along it is.
    fn share(&self, slot: usize) -> f32 {
        if self.settings[slot].shape {
            self.load[slot]
        } else {
            self.along[slot]
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.joints.is_empty()
    }

    /// Whether a chain is kept out of the body, and so off the ground unless it says
    /// `noground`, so the ground under the actor is worth finding.
    pub(super) fn wants_ground(&self) -> bool {
        self.settings
            .iter()
            .any(|settings| settings.collide && settings.ground)
    }

    /// Whether a chain floats in water, so the water's surface needs finding at all.
    pub(super) fn wants_water(&self) -> bool {
        self.settings.iter().any(|settings| settings.float)
    }

    /// Whether a chain feels the air, the breeze, its inertia or the water, so the actor's
    /// movement and facing need following at all.
    pub(super) fn wants_motion(&self) -> bool {
        self.motion
    }

    /// Whether a chain is kept out of the arms, so they need capsules at all.
    pub(super) fn wants_arms(&self) -> bool {
        self.settings
            .iter()
            .any(|settings| settings.collide && settings.arms)
    }

    /// Whether a chain is kept out of the hands, so they need capsules at all.
    pub(super) fn wants_hands(&self) -> bool {
        self.settings
            .iter()
            .any(|settings| settings.collide && settings.hands)
    }

    /// Whether a chain is kept out of the head, so it needs a capsule at all.
    pub(super) fn wants_head(&self) -> bool {
        self.settings
            .iter()
            .any(|settings| settings.collide && settings.head)
    }

    /// How far each layered joint stands outside its plane in `pose`, less its gap:
    /// below zero when it has got through.
    #[cfg(test)]
    pub(super) fn layer_margins(&self, pose: &[Affine3A]) -> Vec<f32> {
        self.joints
            .iter()
            .zip(&self.layers)
            .filter_map(|(joint, layer)| {
                let layer = (*layer)?;
                let plane = layer.plane?;
                let outward = (pose[layer.from].matrix3 * plane.outward).normalize_or_zero();
                let offset = pose[*joint].translation - pose[layer.from].translation;
                Some(offset.dot(outward) - plane.gap)
            })
            .collect()
    }

    /// Keep the chains out of `capsules` (the first [`MAX_CAPSULES`]; those touching
    /// a chain's joints are dropped). Each joint ignores its anchor's capsules and
    /// those it already lies in at rest, so a cape hanging from the back is not
    /// shoved off it; the middle of its bone does the same on its own account.
    pub(super) fn collide_with(&mut self, joints: &[Joint], capsules: Vec<Capsule>) {
        self.capsules = capsules
            .into_iter()
            .filter(|capsule| {
                !self.joints.contains(&capsule.from) && !self.joints.contains(&capsule.to)
            })
            .take(MAX_CAPSULES)
            .collect();
        self.reach.clear();
        self.reach_middle.clear();
        self.sides.clear();
        for slot in 0..self.joints.len() {
            let joint = &joints[self.joints[slot]];
            let point = joint.bind.translation;
            let middle = joint.parent.map_or(point, |parent| {
                (joints[parent].bind.translation + point) / 2.0
            });
            let mut ignored = 0u64;
            let mut ignored_middle = 0u64;
            for (bit, capsule) in self.capsules.iter().enumerate() {
                let (a, b) = capsule.ends(&joints[capsule.from].bind, &joints[capsule.to].bind);
                let away = |point: Vec3A| (point - closest(a, b, point)).length();
                let (tip, halfway) = (away(point), away(middle));
                let anchored = capsule.from == self.anchor[slot];
                let unasked = capsule.arm && !self.settings[slot].arms
                    || capsule.hand && !self.settings[slot].hands
                    || capsule.head.is_some() && !self.settings[slot].head
                    || capsule.part & self.settings[slot].skip != 0;
                if anchored || unasked || tip < capsule.radius {
                    ignored |= 1 << bit;
                }
                if anchored || unasked || halfway < capsule.radius {
                    ignored_middle |= 1 << bit;
                }
                // Out by the clearance, but no further than it lies at rest: standing
                // still should not move it.
                let wanted = capsule.radius + self.settings[slot].clearance;
                self.reach.push(wanted.min(tip.max(capsule.radius)));
                self.reach_middle
                    .push(wanted.min(halfway.max(capsule.radius)));
                let kept = capsule.part & self.settings[slot].keep_side != 0;
                let side = |point: Vec3A| {
                    if !kept {
                        return Vec3A::ZERO;
                    }
                    let along = b - a;
                    let squared = along.length_squared();
                    let off = point - closest(a, b, point);
                    let across = if squared <= f32::EPSILON {
                        off
                    } else {
                        off - along * (off.dot(along) / squared)
                    };
                    joints[capsule.from].inverse_bind.matrix3 * across.normalize_or_zero()
                };
                self.sides.push([side(point), side(middle)]);
            }
            self.ignored[slot] = ignored;
            self.ignored_middle[slot] = ignored_middle;
        }
        let mut sheets = std::mem::take(&mut self.sheets);
        for sheet in &mut sheets {
            sheet.collide_with(joints, self);
        }
        self.sheets = sheets;
    }
}

/// One actor's chain state.
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    points: Vec<Vec3A>,
    velocities: Vec<Vec3A>,
    /// The push each limited joint has taken up so far.
    pushes: Vec<Vec3A>,
    /// How far each limited joint's spring lags, as its bone has taken it up so far.
    lags: Vec<Vec3A>,
    /// Seconds simulated, for the wag.
    time: f32,
    /// How the player moves through the world, for the air on the chains.
    pub(super) motion: Motion,
    /// The ground under the player in the model's space, a point on it and its upward
    /// normal: colliding chains stay above it.
    pub(super) ground: Option<(Vec3A, Vec3A)>,
    /// The height of the water's surface over the player in the model's space (`f32::MAX`
    /// when it is over the head): floating chains below it are in water.
    pub(super) water: Option<f32>,
    /// Where each chain joint was drawn last frame: the bones of chains not yet moved this
    /// frame, which others keep off ([`Chains::apart`]).
    drawn: Vec<Vec3A>,
    /// The strands' bones as they stand this frame (scratch).
    strand_bones: StrandBones,
    /// The animated pose before the chain moved it (scratch).
    animated: Vec<Affine3A>,
    aimed: Vec<bool>,
    /// Each joint's frame as its chain would hang with nothing pushing it, the turns of its
    /// swing only, for chains that drape ([`Settings::drape`]; scratch).
    hung: Vec<Mat3A>,
    /// The sheets of cloth, as in [`Chains::sheets`].
    sheets: Vec<sheet::State>,
}

/// Move `chains` in `pose` by `step` seconds (`None`: start again at the animated
/// pose).
pub(super) fn simulate(
    joints: &[Joint],
    chains: &Chains,
    pose: &mut [Affine3A],
    state: &mut State,
    step: Option<f32>,
) {
    let count = chains.joints.len();
    let step = step.filter(|step| *step > 0.0 && *step <= MAX_STEP);
    let restart = step.is_none() || state.points.len() != count;
    let step = step.unwrap_or(0.0);
    state.time += step;
    let phase = std::f32::consts::TAU * WAG_HERTZ * state.time;
    // Model space: +X is the player's side (-Y the front, +Z up). The tip trails the base
    // a little, so the wag runs down the chain.
    let wag_at = |slot: usize, along: f32| {
        let behind = std::f32::consts::TAU * WAG_HERTZ * chains.late[slot];
        Vec3A::X * chains.settings[slot].wag * along.max(0.0) * (phase - along * 0.6 - behind).sin()
    };
    let wag = |slot: usize| wag_at(slot, chains.along[slot]);
    // A chain that keeps its shape already carries each joint on its parent's wag, and
    // turned with its parent's bone: it adds only the change of that turn (the second
    // difference down the chain), so its tip wags as far as another chain's.
    let shaped_wag = |slot: usize| {
        let along = chains.along[slot];
        let step = chains.along_step;
        wag_at(slot, along) - wag_at(slot, along - step) * 2.0 + wag_at(slot, along - step * 2.0)
    };
    let target = |slot: usize, pose: &[Affine3A]| pose[chains.joints[slot]].translation + wag(slot);
    if restart {
        // Already hanging: where the spring holds the weight. A chain that keeps its shape
        // starts again below, as each joint's parent is placed.
        state.points = (0..count)
            .map(|slot| target(slot, pose) + chains.weight(slot) / chains.settings[slot].stiffness)
            .collect();
        state.velocities = vec![Vec3A::ZERO; count];
        state.pushes = vec![Vec3A::ZERO; count];
        state.lags = vec![Vec3A::ZERO; count];
        state.drawn = vec![Vec3A::ZERO; count];
    } else {
        for slot in (0..count).filter(|&slot| !chains.settings[slot].shape && !chains.sheeted[slot])
        {
            spring(
                chains,
                slot,
                (&state.motion, state.water),
                state.time,
                target(slot, pose),
                (&mut state.points[slot], &mut state.velocities[slot]),
                step,
            );
        }
    }
    state.animated.clear();
    state.animated.extend_from_slice(pose);
    state.aimed.clear();
    state.aimed.resize(pose.len(), false);
    let draping = chains.settings.iter().any(|settings| settings.drape);
    if draping {
        state.hung.clear();
        state.hung.extend(pose.iter().map(|joint| joint.matrix3));
    }
    // The sheets first, whole: other chains may hang from their joints or lie over them.
    state
        .sheets
        .resize_with(chains.sheets.len(), Default::default);
    for (sheet, sheet_state) in chains.sheets.iter().zip(&mut state.sheets) {
        let around = sheet::Around {
            motion: &state.motion,
            ground: state.ground,
            water: state.water,
            time: state.time,
        };
        let step = (!restart).then_some(step);
        sheet.simulate(joints, chains, pose, sheet_state, &around, step);
        for (joint, _) in sheet.joints() {
            state.aimed[joint] = true;
            if draping {
                state.hung[joint] = pose[joint].matrix3;
            }
        }
    }
    // A strand joint's bone while the chains move, `moved` joints in: its ends already
    // moved where they now stand, the rest where they were drawn last frame (on a restart,
    // animated). A first bone starts at its anchor, which the chains do not move.
    let bone = |moved: usize, at: usize, pose: &[Affine3A], drawn: &[Vec3A]| {
        let stands = |at: usize| {
            if restart || at < moved {
                pose[chains.joints[at]].translation
            } else {
                drawn[at]
            }
        };
        let to = stands(at);
        let from = match chains.parent_slot[at] {
            Some(parent) => stands(parent),
            None => joints[chains.joints[at]]
                .parent
                .map_or(to, |parent| pose[parent].translation),
        };
        (from, to)
    };
    if !chains.thick.is_empty() {
        let bones = &mut state.strand_bones;
        bones.middles.clear();
        bones.reaches.clear();
        bones.bones.clear();
        bones.bounds.clear();
        for piece in &chains.pieces {
            let thickness = piece.thickness;
            bones.ends.clear();
            for &at in &chains.thick[piece.range.clone()] {
                let (from, to) = bone(0, at, pose, &state.drawn);
                bones.middles.push((from + to) * 0.5);
                bones.reaches.push((to - from).length() * 0.5 + thickness);
                bones.bones.push(segment(from, to));
                bones.ends.push(from);
                bones.ends.push(to);
            }
            bones
                .bounds
                .push(Bounds::around(bones.ends.iter().copied()));
        }
    }
    // Parents first, so each joint's parent already stands where it will be drawn.
    for slot in 0..count {
        let index = chains.joints[slot];
        if chains.sheeted[slot] {
            state.points[slot] = pose[index].translation;
            state.drawn[slot] = pose[index].translation;
            continue;
        }
        let Some(parent) = joints[index].parent else {
            continue;
        };
        let local = state.animated[parent].inverse() * state.animated[index];
        let length = local.translation.length();
        let origin = pose[parent].translation;
        // Each point at its bone's length from where its parent stands, pushed out of
        // the body, then at its length again.
        let animated = (pose[parent] * local).translation - origin;
        // Where it hangs from there: as its parent is drawn, or for a chain that drapes as
        // its parent would hang unpushed, so a push turns nothing below it.
        let draped = chains.settings[slot].drape;
        let hang = if draped {
            state.hung[parent] * local.translation
        } else {
            animated
        };
        let at_length = |point: Vec3A| {
            let towards = (point - origin)
                .try_normalize()
                .or_else(|| hang.try_normalize())
                .unwrap_or(Vec3A::Z);
            origin + towards * length
        };
        // A chain that keeps its shape pulls each joint towards its modelled bend under
        // its parent as drawn, so its parent must be placed first.
        let shaped = chains.settings[slot].shape;
        let held = if shaped {
            let held = origin + hang;
            if restart {
                state.points[slot] =
                    held + shaped_wag(slot) + chains.weight(slot) / chains.settings[slot].stiffness;
            } else {
                spring(
                    chains,
                    slot,
                    (&state.motion, state.water),
                    state.time,
                    held + shaped_wag(slot),
                    (&mut state.points[slot], &mut state.velocities[slot]),
                    step,
                );
            }
            held
        } else {
            state.animated[index].translation
        };
        // A limited joint's spring runs free of the bone: the bone only tilts by how far
        // the spring lags, so it cannot snap from side to side as the lag turns round.
        let limit = chains.settings[slot].limit;
        let limited = limit < NO_LIMIT;
        let lag = if limited {
            let raw = state.points[slot] - held;
            let share = if restart {
                1.0
            } else {
                1.0 - (-step * TILT_RATE).exp()
            };
            let taken = &mut state.lags[slot];
            *taken += (raw - *taken) * share;
            *taken
        } else {
            Vec3A::ZERO
        };
        let mut point = if limited {
            origin + tilted(hang, lag, limit)
        } else {
            at_length(state.points[slot])
        };
        let free = point;
        if chains.settings[slot].collide
            && push_out(
                chains,
                slot,
                pose,
                origin,
                &mut point,
                &mut state.velocities[slot],
            )
        {
            point = at_length(point);
        }
        // Off the other strands' bones. Both of this joint's points (it and the middle of
        // its bone) lie a quarter of its bone from the middle between them, so a piece of a
        // strand whose sphere is farther than that and the two thicknesses from there is
        // passed whole, and a bone whose middle is farther than that, half its length and
        // the thicknesses, with one squared distance.
        if let Some(own) = chains.strand_of[slot] {
            let thickness = chains.settings[slot].thickness;
            #[cfg(test)]
            let every = chains.every_pair;
            #[cfg(not(test))]
            let every = false;
            let mut moved = false;
            let mut between = (origin + point * 3.0) * 0.25;
            let mut quarter = (point - origin).length() * 0.25;
            for (number, piece) in chains.pieces.iter().enumerate() {
                if piece.strand == own
                    || !every
                        && !state.strand_bones.bounds[number]
                            .near(between, thickness + piece.thickness + quarter)
                {
                    continue;
                }
                for at in piece.range.clone() {
                    let reach = state.strand_bones.reaches[at] + thickness + quarter;
                    if !every
                        && (between - state.strand_bones.middles[at]).length_squared()
                            >= reach * reach
                    {
                        continue;
                    }
                    if keep_off_bone(
                        chains,
                        (slot, chains.thick[at]),
                        origin,
                        &mut point,
                        &mut state.velocities[slot],
                        state.strand_bones.bones[at],
                        thickness + piece.thickness,
                    ) {
                        moved = true;
                        between = (origin + point * 3.0) * 0.25;
                        quarter = (point - origin).length() * 0.25;
                    }
                }
            }
            if moved {
                point = at_length(point);
            }
        }
        if let Some(layer) = chains.layers[slot]
            && let Some(plane) = layer.plane
        {
            let outward = (pose[layer.from].matrix3 * plane.outward).normalize_or_zero();
            let depth = (point - pose[layer.from].translation).dot(outward);
            if depth < plane.gap {
                point = at_length(point + outward * (plane.gap - depth));
                let velocity = &mut state.velocities[slot];
                let into = velocity.dot(outward);
                if into < 0.0 {
                    *velocity -= outward * into;
                }
            }
        }
        if chains.settings[slot].collide
            && chains.settings[slot].ground
            && let Some((ground, up)) = state.ground
        {
            let gap = chains.settings[slot].clearance.max(GROUND_GAP);
            if (point - ground).dot(up) < gap
                && let Some(onto) =
                    on_the_ground(origin, length, point, hang, ground + up * gap, up)
            {
                point = onto;
                let velocity = &mut state.velocities[slot];
                let into = velocity.dot(up);
                if into < 0.0 {
                    *velocity -= up * into;
                }
            }
        }
        if limited {
            // At once on a restart; otherwise eased in, so a short bone does not jump.
            let share = if restart {
                1.0
            } else {
                1.0 - (-step * PUSH_RATE).exp()
            };
            let push = &mut state.pushes[slot];
            *push += (point - free - *push) * share;
            point = at_length(free + *push);
        }
        // Not too far from the bone either, any way, so the sheet between two columns does
        // not stretch: at once, even on a limited chain, whose other pushes are eased in, as
        // a bound that lagged would let it stretch on just the fast moves it is there for.
        // Back at its bone's length it lies a little further out again, so a few steps.
        if let Some(layer) = chains.layers[slot]
            && let Some(most) = layer.most
        {
            for _ in 0..WITHIN_STEPS {
                let near = closest(
                    pose[layer.from].translation,
                    pose[layer.to].translation,
                    point,
                );
                let off = point - near;
                let far = off.length();
                if far <= most + WITHIN_SLACK {
                    break;
                }
                let back = off / far;
                point = at_length(near + back * most);
                let velocity = &mut state.velocities[slot];
                let away = velocity.dot(back);
                if away > 0.0 {
                    *velocity -= back * away;
                }
            }
        }
        // The parent turned to point at its first real child. A bone with no length
        // gives no direction, only rounding noise, so it turns nothing and leaves the
        // parent to the next child.
        if length >= MIN_BONE && !state.aimed[parent] {
            let now = animated.try_normalize();
            let wanted = (point - origin).try_normalize();
            if let (Some(now), Some(wanted)) = (now, wanted) {
                let turn = Mat3A::from_quat(Quat::from_rotation_arc(now.into(), wanted.into()));
                pose[parent].matrix3 = turn * pose[parent].matrix3;
            }
            // As it would hang: turned to where its joint swung, before any push.
            if draped
                && let (Some(now), Some(wanted)) =
                    (hang.try_normalize(), (free - origin).try_normalize())
            {
                let turn = Mat3A::from_quat(Quat::from_rotation_arc(now.into(), wanted.into()));
                state.hung[parent] = turn * state.hung[parent];
            }
            state.aimed[parent] = true;
        }
        pose[index] = pose[parent] * local;
        if draping {
            state.hung[index] = if draped {
                state.hung[parent] * local.matrix3
            } else {
                pose[index].matrix3
            };
        }
        // Its bone, and its children's, which start where it now stands, as they now
        // stand, their pieces' spheres grown to hold them.
        let own = chains.strand_of[slot].map(|_| slot);
        for &at in own.iter().chain(&chains.thick_children[slot]) {
            let (from, to) = bone(slot + 1, at, pose, &state.drawn);
            let place = chains.thick_at[at];
            let bones = &mut state.strand_bones;
            bones.middles[place] = (from + to) * 0.5;
            bones.bones[place] = segment(from, to);
            if let Some(strand) = chains.strand_of[at] {
                bones.reaches[place] =
                    (to - from).length() * 0.5 + chains.strands[strand].thickness;
                let piece = chains.piece_of[place];
                bones.bounds[piece].grow(from);
                bones.bounds[piece].grow(to);
            }
        }
        // A joint with no bone to aim swings itself about its pivot.
        if let Some(lever) = chains.levers[slot] {
            let now = pose[index].matrix3 * lever;
            let wanted = tilted(now, lag, limit);
            if let (Some(now), Some(wanted)) = (now.try_normalize(), wanted.try_normalize()) {
                let turn = Mat3A::from_quat(Quat::from_rotation_arc(now.into(), wanted.into()));
                pose[index].matrix3 = turn * pose[index].matrix3;
            }
        }
        // The joint's point is where it now stands: another branch of a fork follows
        // its parent's turn, and its own chain goes on from there. A chain that drapes
        // keeps its spring free of the pushes, as a limited one does: otherwise the next
        // frame's swing would start where the push left it, and the chain below would
        // hang on turned by it after all.
        if !limited && !draped {
            state.points[slot] = pose[index].translation;
        }
        state.drawn[slot] = pose[index].translation;
    }
}

/// `settings` for a joint `depth` joints under its line's anchor on a strand whose farthest
/// tip is `tip` deep: with a [`Settings::taper`], its stiffness `taper^(1/2 - t)` times the
/// line's, `t` 0 at the strand's first joint and 1 at its tip (a lone joint halfway), and its
/// damping the square root of that times the line's, so it swings faster or slower as damped.
fn tapered(settings: Settings, depth: usize, tip: usize) -> Settings {
    if settings.taper == 1.0 {
        return settings;
    }
    let along = if tip > 1 {
        (depth - 1) as f32 / (tip - 1) as f32
    } else {
        0.5
    };
    let stiffer = settings.taper.powf(0.5 - along);
    Settings {
        stiffness: settings.stiffness * stiffer,
        damping: settings.damping * stiffer.sqrt(),
        ..settings
    }
}

/// Two numbers from -1 to 1 for the strand under `root`, the same on every client and
/// every load of the model, and unalike for joints next to one another: how much faster
/// ([`Chains::tempo`]) and how late ([`Chains::late`]) the strand moves.
fn strand_draw(root: usize) -> (f32, f32) {
    // The 32-bit finish of MurmurHash3.
    let mix = |mut x: u32| {
        x ^= x >> 16;
        x = x.wrapping_mul(0x85eb_ca6b);
        x ^= x >> 13;
        x = x.wrapping_mul(0xc2b2_ae35);
        x ^ (x >> 16)
    };
    let unit = |x: u32| x as f32 / u32::MAX as f32 * 2.0 - 1.0;
    let seed = mix(mix(u32::try_from(root).unwrap_or(u32::MAX)).wrapping_add(0x9e37_79b9));
    (unit(mix(seed)), unit(mix(seed ^ 0x5bd1_e995)))
}

/// Move `slot`'s point and velocity by `step` seconds, in steps of at most [`SPRING_STEP`]:
/// its spring towards `target`, its damping, its weight, the air and the breeze on it, and its
/// inertia, at its strand's tempo. A step that starts under `water` (the surface's height)
/// lifts, damps and trails a floating chain's point as in water instead.
fn spring(
    chains: &Chains,
    slot: usize,
    (motion, water): (&Motion, Option<f32>),
    time: f32,
    target: Vec3A,
    (point, velocity): (&mut Vec3A, &mut Vec3A),
    step: f32,
) {
    let Settings {
        stiffness,
        damping,
        drag,
        breeze,
        inertia,
        float,
        ..
    } = chains.settings[slot];
    let along = chains.along[slot];
    let tempo = chains.tempo[slot];
    let damping = damping * tempo.sqrt();
    // The breeze holds the tip `breeze` units out at its strongest, as the spring
    // balances it, less towards the anchor.
    let blown = if breeze > 0.0 {
        motion.breeze(time, along * BREEZE_TRAVEL + chains.late[slot]) * breeze * stiffness * along
    } else {
        Vec3A::ZERO
    };
    let weight = chains.weight(slot) * (1.0 + WET_WEIGHT * motion.soak);
    let still = 1.0 - WET_STILL * motion.soak;
    // A hair under a whole number of steps is that many: 60 frames a second is one.
    let steps = (step / SPRING_STEP - 1e-3).ceil().max(1.0);
    let step = step / steps;
    for _ in 0..steps as usize {
        let pull = target - *point;
        let wet = float && water.is_some_and(|surface| point.z < surface);
        let (pushed, damping) = if wet {
            let rise = Vec3A::Z * WATER_RISE * chains.share(slot);
            let flow = motion.wind(*point) * -WATER_DRAG * along;
            (rise + flow, damping + WATER_DAMPING)
        } else {
            let air = if drag > 0.0 {
                motion.wind(*point) * -drag * along
            } else {
                Vec3A::ZERO
            };
            let left = if inertia > 0.0 {
                motion.inertia(*point) * inertia * along
            } else {
                Vec3A::ZERO
            };
            (weight + air * still + blown * still + left, damping)
        };
        *velocity += ((pull * stiffness + pushed) * tempo - *velocity * damping) * step;
        *point += *velocity * step;
    }
}

/// Where a point under the plane through `level` facing `up` stands on it, `length` from
/// `origin` (its bone's start): turned up about `origin` on the side it already leans to
/// across the plane (`point`'s, else the bone's `animated` one, else the model's back, +Y).
/// Pushing it straight up would leave a bone hanging straight down where it was, at its
/// length again. `None` when the plane is out of the bone's reach above `origin`.
fn on_the_ground(
    origin: Vec3A,
    length: f32,
    point: Vec3A,
    animated: Vec3A,
    level: Vec3A,
    up: Vec3A,
) -> Option<Vec3A> {
    // How far the bone's start is above the plane.
    let height = (origin - level).dot(up);
    if height < -length {
        return None;
    }
    let across = |v: Vec3A| (v - up * v.dot(up)).try_normalize();
    let side = across(point - origin)
        .or_else(|| across(animated))
        .or_else(|| across(Vec3A::Y))
        .unwrap_or(Vec3A::X);
    let height = height.min(length);
    Some(origin - up * height + side * (length * length - height * height).max(0.0).sqrt())
}

/// The bone `animated` tilted towards `lag`, at its length. The tilt grows smoothly with
/// the lag across the bone, from none to nearly `limit` degrees, so it passes through no
/// jump as the lag changes direction.
fn tilted(animated: Vec3A, lag: Vec3A, limit: f32) -> Vec3A {
    let Some(along) = animated.try_normalize() else {
        return animated;
    };
    let across = lag - along * lag.dot(along);
    let Some(side) = across.try_normalize() else {
        return animated;
    };
    let lagging = across.length();
    let angle = limit.to_radians() * lagging / (lagging + LIMIT_HALF_LAG);
    let (sin, cos) = angle.sin_cos();
    (along * cos + side * sin) * animated.length()
}

/// Push `point`, and the middle of its bone from `origin`, out of the capsules `slot` does
/// not ignore, in `pose` (out the side it lies on at rest of those its chain keeps the side
/// of), and stop its `velocity` going further in. Whether it moved.
fn push_out(
    chains: &Chains,
    slot: usize,
    pose: &[Affine3A],
    origin: Vec3A,
    point: &mut Vec3A,
    velocity: &mut Vec3A,
) -> bool {
    let count = chains.capsules.len();
    let reach = &chains.reach[slot * count..(slot + 1) * count];
    let reach_middle = &chains.reach_middle[slot * count..(slot + 1) * count];
    let (ignored, ignored_middle) = (chains.ignored[slot], chains.ignored_middle[slot]);
    let mut moved = false;
    for (bit, capsule) in chains.capsules.iter().enumerate() {
        let mask = 1u64 << bit;
        let (tip, middle) = (ignored & mask == 0, ignored_middle & mask == 0);
        if !tip && !middle {
            continue;
        }
        moved |= push_off_bone(
            origin,
            point,
            velocity,
            capsule.ends(&pose[capsule.from], &pose[capsule.to]),
            if tip { reach[bit] } else { 0.0 },
            if middle { reach_middle[bit] } else { 0.0 },
            (
                &pose[capsule.from].matrix3,
                chains.sides[slot * count + bit],
            ),
        );
    }
    moved
}

/// Push `point`, and the middle of its bone from `origin`, `reach` and `reach_middle` out
/// from the segment `bone` (0: that one is not pushed), and stop its `velocity` going
/// further in. Each goes out the nearest way, or along its side (turned by `turn`, then
/// across the segment as it now stands) when that is not zero: the way it lies at rest,
/// so a point pushed round the side of a body part, or one gone through it, is not shoved
/// off sideways or out of the wrong side. Whether it moved.
fn push_off_bone(
    origin: Vec3A,
    point: &mut Vec3A,
    velocity: &mut Vec3A,
    (from, to): (Vec3A, Vec3A),
    reach: f32,
    reach_middle: f32,
    (turn, sides): (&Mat3A, [Vec3A; 2]),
) -> bool {
    let along = to - from;
    let squared = along.length_squared();
    let per_squared = if squared <= f32::EPSILON {
        0.0
    } else {
        squared.recip()
    };
    // As [`closest`], with the division shared. This runs for most pairs of joint and
    // bone, and most of them are far apart, so they take no square root.
    let mut push = |share: f32, leverage: f32, radius: f32, side: Vec3A| {
        let sample = origin + (*point - origin) * share;
        let from_start = sample - from;
        let offset = from_start - along * (from_start.dot(along) * per_squared).clamp(0.0, 1.0);
        let apart = offset.length_squared();
        if apart >= radius * radius {
            return false;
        }
        // Its side, across the segment as it now stands: as far along it as leaves the
        // radius (the farther root of |offset + side t| = radius, so from either side of
        // the axis it comes out on its own).
        let side = if side == Vec3A::ZERO {
            None
        } else {
            let side = *turn * side;
            (side - along * (side.dot(along) * per_squared)).try_normalize()
        };
        let (normal, depth) = match side {
            Some(side) => {
                let ahead = offset.dot(side);
                (
                    side,
                    (ahead * ahead + radius * radius - apart).sqrt() - ahead,
                )
            }
            None if apart > 1e-8 => {
                let distance = apart.sqrt();
                (offset / distance, radius - distance)
            }
            None => return false,
        };
        *point += normal * depth * leverage;
        let into = velocity.dot(normal);
        if into < 0.0 {
            *velocity -= normal * into;
        }
        true
    };
    // The tip, then the middle: moving the tip moves the middle half as far, so the
    // middle's way out asks for twice its depth. A reach of 0 never pushes.
    let tip = push(1.0, 1.0, reach, sides[0]);
    let middle = push(0.5, 2.0, reach_middle, sides[1]);
    tip || middle
}

/// A bone from `from` to `to` as [`StrandBones::bones`] keeps it.
fn segment(from: Vec3A, to: Vec3A) -> (Vec3A, Vec3A, f32) {
    let along = to - from;
    let squared = along.length_squared();
    (
        from,
        along,
        if squared <= f32::EPSILON {
            0.0
        } else {
            squared.recip()
        },
    )
}

/// Keep joint `slot`'s `point`, and the middle of its bone from `origin`, `wanted` off
/// the bone of joint `other` of another strand (a [`segment`]), or as far as each lies
/// from it at rest if that is less ([`Chains::rest_reach`]), and stop its `velocity` going
/// further in. The test takes two squared distances and no division or square root; the
/// rest is measured only for a bone within reach. Whether it moved.
fn keep_off_bone(
    chains: &Chains,
    (slot, other): (usize, usize),
    origin: Vec3A,
    point: &mut Vec3A,
    velocity: &mut Vec3A,
    (from, along, per_squared): (Vec3A, Vec3A, f32),
    wanted: f32,
) -> bool {
    let near = |sample: Vec3A| {
        let from_start = sample - from;
        let offset = from_start - along * (from_start.dot(along) * per_squared).clamp(0.0, 1.0);
        offset.length_squared() < wanted * wanted
    };
    let tip = near(*point);
    let middle = near((origin + *point) * 0.5);
    if !tip && !middle {
        return false;
    }
    let (reach, reach_middle) = chains.rest_reach(slot, other, wanted);
    push_off_bone(
        origin,
        point,
        velocity,
        (from, from + along),
        if tip { reach } else { 0.0 },
        if middle { reach_middle } else { 0.0 },
        (&Mat3A::IDENTITY, [Vec3A::ZERO; 2]),
    )
}

#[cfg(test)]
mod tests {
    use super::super::clips::Rest;
    use super::*;

    /// A joint at `at` under `parent` (whose bind is `above`).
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

    /// A leg from a hip 40 units up to a knee on the ground, and a 20-unit pendulum
    /// hanging 12 units to its side from a hip-held anchor.
    fn leg_and_pendulum() -> Vec<Joint> {
        let hip = Vec3A::new(0.0, 0.0, 40.0);
        let anchor = Vec3A::new(12.0, 0.0, 40.0);
        vec![
            joint(None, Vec3A::ZERO, hip),
            joint(Some(0), hip, Vec3A::ZERO),
            joint(Some(0), hip, anchor),
            joint(Some(2), anchor, Vec3A::new(12.0, 0.0, 20.0)),
        ]
    }

    fn ring(centre: Vec3A, radius: f32) -> Vec<Vec3A> {
        (0..12)
            .map(|step| {
                let angle = step as f32 * std::f32::consts::TAU / 12.0;
                centre + Vec3A::new(angle.cos(), angle.sin(), 0.0) * radius
            })
            .collect()
    }

    #[test]
    fn a_capsule_sits_inside_the_vertices_round_its_joint() {
        let joints = leg_and_pendulum();
        let mut around = ring(Vec3A::new(0.0, 0.0, 30.0), 6.0);
        around.extend(ring(Vec3A::new(0.0, 0.0, 10.0), 6.0));
        let capsule = Capsule::measure(&joints, 0, 1, &around).expect("a capsule");
        assert!((capsule.radius - 6.0).abs() < 1e-3, "{capsule:?}");
        assert!(Capsule::measure(&joints, 0, 1, &around[..3]).is_none());
    }

    /// The leg's part bit in [`tip_after_the_leg_swings`].
    const LEG: u32 = 1 << 4;

    /// The pendulum's tip after the knee swings out under it, with `settings`.
    fn tip_after_the_leg_swings(settings: Settings) -> (Vec3A, Vec3A, Vec3A) {
        let joints = leg_and_pendulum();
        let order = [0, 1, 2, 3];
        let mut chains = Chains::under(&joints, &order, &[(2, settings)]);
        chains.collide_with(
            &joints,
            vec![Capsule {
                from: 0,
                to: 1,
                radius: 6.0,
                arm: false,
                hand: false,
                head: None,
                part: LEG,
            }],
        );
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        // The knee kicks out sideways: the leg now runs through the pendulum's tip.
        let mut kicked = rest.clone();
        kicked[1].translation = Vec3A::new(12.0, 0.0, 10.0);
        for _ in 0..30 {
            pose.clone_from(&kicked);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        (
            pose[3].translation,
            kicked[0].translation,
            kicked[1].translation,
        )
    }

    /// A head 60 units up, its vertices rings of radius 4 from 54 to 66 units, and a
    /// 14-unit strand hanging 8 units to its side from an anchor on it.
    fn head_and_strand() -> (Vec<Joint>, Vec<Vec3A>) {
        let head = Vec3A::new(0.0, 0.0, 60.0);
        let anchor = Vec3A::new(8.0, 0.0, 72.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, head),
            joint(Some(0), head, anchor),
            joint(Some(1), anchor, Vec3A::new(8.0, 0.0, 58.0)),
        ];
        let vertices = (0..7)
            .flat_map(|level| ring(Vec3A::new(0.0, 0.0, 54.0 + 2.0 * level as f32), 4.0))
            .collect();
        (joints, vertices)
    }

    #[test]
    fn the_heads_capsule_runs_along_its_vertices_inside_them() {
        let (joints, vertices) = head_and_strand();
        let capsule = Capsule::head(&joints, 0, &vertices).expect("a capsule");
        assert_eq!((capsule.from, capsule.to), (0, 0));
        assert!((capsule.radius - 4.0).abs() < 1e-3, "{capsule:?}");
        // From 54 to 66, less the radius each end, in the head's frame (60 up).
        let [start, end] = capsule.head.expect("the head's ends");
        let (low, high) = if start.z < end.z {
            (start, end)
        } else {
            (end, start)
        };
        assert!(
            (low - Vec3A::new(0.0, 0.0, -2.0)).length() < 1e-3,
            "{low:?}"
        );
        assert!(
            (high - Vec3A::new(0.0, 0.0, 2.0)).length() < 1e-3,
            "{high:?}"
        );
        assert!(Capsule::head(&joints, 0, &vertices[..3]).is_none());
    }

    /// The strand's tip after the head moves 6 units towards it (its anchor held still),
    /// with `settings`, and its distance from the head's segment then.
    fn strand_tip_from_the_moved_head(settings: Settings) -> f32 {
        let (joints, vertices) = head_and_strand();
        let order = [0, 1, 2];
        let mut chains = Chains::under(&joints, &order, &[(1, settings)]);
        let head = Capsule::head(&joints, 0, &vertices).expect("a capsule");
        chains.collide_with(&joints, vec![head]);
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        let mut moved = rest.clone();
        moved[0].translation += Vec3A::new(6.0, 0.0, 0.0);
        for _ in 0..30 {
            pose.clone_from(&moved);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        let (a, b) = head.ends(&moved[0], &moved[0]);
        let tip = pose[2].translation;
        (tip - closest(a, b, tip)).length()
    }

    #[test]
    fn the_head_pushes_only_a_chain_that_asks() {
        let still = Settings {
            gravity: 0.0,
            wag: 0.0,
            ..Settings::default()
        };
        let asked = strand_tip_from_the_moved_head(Settings {
            head: true,
            ..still
        });
        assert!(asked > 3.9, "pushed out: {asked}");
        let unasked = strand_tip_from_the_moved_head(still);
        assert!(unasked < 2.5, "left inside: {unasked}");
        let passing = strand_tip_from_the_moved_head(Settings {
            head: true,
            collide: false,
            ..still
        });
        assert!(passing < 2.5, "nocollide: {passing}");
    }

    #[test]
    fn the_body_pushes_a_chain_out_unless_it_says_nocollide() {
        let still = Settings {
            gravity: 0.0,
            wag: 0.0,
            ..Settings::default()
        };
        let (tip, hip, knee) = tip_after_the_leg_swings(still);
        let distance = (tip - closest(hip, knee, tip)).length();
        assert!(distance > 5.5, "pushed out: {distance} {tip:?}");
        // The bone keeps its length.
        assert!(((tip - Vec3A::new(12.0, 0.0, 40.0)).length() - 20.0).abs() < 1e-3);
        let (tip, hip, knee) = tip_after_the_leg_swings(Settings {
            collide: false,
            ..still
        });
        let distance = (tip - closest(hip, knee, tip)).length();
        assert!(distance < 4.5, "left inside: {distance} {tip:?}");
    }

    /// The spine's part bit in [`tip_after_the_spine_moves`].
    const SPINE: u32 = 1 << 3;

    /// A 20-unit strand's tip, hanging 10 units behind a spine 40 units tall (+Y: -Y is
    /// the front) from an anchor at its top, after the spine moves under it to stand
    /// straight up from `foot`, with `settings`.
    fn tip_after_the_spine_moves(settings: Settings, foot: Vec3A) -> Vec3A {
        let chest = Vec3A::new(0.0, 0.0, 40.0);
        let anchor = Vec3A::new(0.0, 10.0, 40.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, Vec3A::ZERO),
            joint(Some(0), Vec3A::ZERO, chest),
            joint(Some(1), chest, anchor),
            joint(Some(2), anchor, Vec3A::new(0.0, 10.0, 20.0)),
        ];
        let mut chains = Chains::under(&joints, &[0, 1, 2, 3], &[(2, settings)]);
        chains.collide_with(
            &joints,
            vec![Capsule {
                from: 0,
                to: 1,
                radius: 6.0,
                arm: false,
                hand: false,
                head: None,
                part: SPINE,
            }],
        );
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        let mut moved = rest;
        moved[0].translation = foot;
        moved[1].translation = foot + chest;
        for _ in 0..60 {
            pose.clone_from(&moved);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        let tip = pose[3].translation;
        assert!(((tip - anchor).length() - 20.0).abs() < 1e-3, "{tip:?}");
        tip
    }

    #[test]
    fn a_part_whose_side_a_chain_keeps_pushes_it_out_that_way() {
        let still = Settings {
            gravity: 0.0,
            wag: 0.0,
            ..Settings::default()
        };
        let kept = Settings {
            keep_side: SPINE,
            ..still
        };
        // The spine 3 units beside the strand: the nearest way out is sideways, its own
        // side straight behind.
        let beside = Vec3A::new(-3.0, 10.0, 0.0);
        let tip = tip_after_the_spine_moves(still, beside);
        assert!(tip.x > 3.0, "sideways: {tip:?}");
        let tip = tip_after_the_spine_moves(kept, beside);
        assert!(tip.x.abs() < 0.5 && tip.y > 14.0, "behind: {tip:?}");
        // The spine 3 units behind it, as if the strand went through: out in front the
        // nearest way, back through to its own side when kept.
        let behind = Vec3A::new(0.0, 13.0, 0.0);
        let tip = tip_after_the_spine_moves(still, behind);
        assert!(tip.y < 8.0, "in front: {tip:?}");
        let tip = tip_after_the_spine_moves(kept, behind);
        assert!(tip.y > 18.0, "behind: {tip:?}");
        // Another part's side kept changes nothing here.
        let other = Settings {
            keep_side: SPINE << 1,
            ..still
        };
        let tip = tip_after_the_spine_moves(other, behind);
        assert!(tip.y < 8.0, "another part: {tip:?}");
    }

    /// The first joint and the tip of a 38-unit strand hanging straight down 10 units
    /// behind the top of a spine (the part `SPINE`, from 36 to 44 units up), after the
    /// spine leans 5 units back into the first joint, with `settings`.
    fn strand_after_the_back_rises(settings: Settings) -> (Vec3A, Vec3A) {
        let (low, high) = (Vec3A::new(0.0, 0.0, 36.0), Vec3A::new(0.0, 0.0, 44.0));
        let anchor = Vec3A::new(0.0, 10.0, 48.0);
        let at = |height: f32| Vec3A::new(0.0, 10.0, height);
        let joints = vec![
            joint(None, Vec3A::ZERO, Vec3A::ZERO),
            joint(Some(0), Vec3A::ZERO, low),
            joint(Some(1), low, high),
            joint(Some(2), high, anchor),
            joint(Some(3), anchor, at(40.0)),
            joint(Some(4), at(40.0), at(30.0)),
            joint(Some(5), at(30.0), at(20.0)),
            joint(Some(6), at(20.0), at(10.0)),
        ];
        let order: Vec<usize> = (0..joints.len()).collect();
        let mut chains = Chains::under(&joints, &order, &[(3, settings)]);
        chains.collide_with(
            &joints,
            vec![Capsule {
                from: 1,
                to: 2,
                radius: 6.0,
                arm: false,
                hand: false,
                head: None,
                part: SPINE,
            }],
        );
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        let mut moved = rest;
        moved[1].translation = low + Vec3A::Y * 5.0;
        moved[2].translation = high + Vec3A::Y * 5.0;
        for _ in 0..180 {
            pose.clone_from(&moved);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        // Each bone keeps its length.
        for (joint, length) in [(4, 8.0), (5, 10.0), (6, 10.0), (7, 10.0)] {
            let bone = pose[joint].translation - pose[joint - 1].translation;
            assert!((bone.length() - length).abs() < 1e-3, "{joint}: {bone:?}");
        }
        (pose[4].translation, pose[7].translation)
    }

    #[test]
    fn a_draped_chain_hangs_on_below_a_push_rather_than_turning_out() {
        for limit in [NO_LIMIT, 25.0] {
            let still = Settings {
                gravity: 0.0,
                wag: 0.0,
                shape: true,
                limit,
                ..Settings::default()
            };
            // Its first joint pushed out about 2 units, the strand below turns with it and
            // its tip stands off the back by several times that.
            let (first, tip) = strand_after_the_back_rises(still);
            assert!(first.y > 11.0, "{limit}: {first:?}");
            assert!(tip.y > 17.0, "{limit}: turned out: {tip:?}");
            // Draped, the strand below hangs straight on from the pushed joint.
            let (first, tip) = strand_after_the_back_rises(Settings {
                drape: true,
                ..still
            });
            assert!(first.y > 11.0, "{limit}: {first:?}");
            assert!(
                (tip.y - first.y).abs() < 1.0,
                "{limit}: hangs on: {first:?} {tip:?}"
            );
        }
    }

    #[test]
    fn a_chain_passes_through_a_part_it_skips_and_no_other() {
        let still = Settings {
            gravity: 0.0,
            wag: 0.0,
            ..Settings::default()
        };
        let (tip, hip, knee) = tip_after_the_leg_swings(Settings { skip: LEG, ..still });
        let distance = (tip - closest(hip, knee, tip)).length();
        assert!(distance < 4.5, "skipped: {distance} {tip:?}");
        let (tip, hip, knee) = tip_after_the_leg_swings(Settings {
            skip: LEG << 1,
            ..still
        });
        let distance = (tip - closest(hip, knee, tip)).length();
        assert!(distance > 5.5, "another part skipped: {distance} {tip:?}");
    }

    #[test]
    fn a_chains_clearance_holds_it_further_from_the_body() {
        let (tip, hip, knee) = tip_after_the_leg_swings(Settings {
            gravity: 0.0,
            wag: 0.0,
            clearance: 3.0,
            ..Settings::default()
        });
        let distance = (tip - closest(hip, knee, tip)).length();
        assert!(distance > 8.5, "kept out: {distance} {tip:?}");
    }

    #[test]
    fn a_chains_clearance_does_not_move_it_at_rest() {
        let joints = leg_and_pendulum();
        let mut chains = Chains::under(
            &joints,
            &[0, 1, 2, 3],
            &[(
                2,
                Settings {
                    gravity: 0.0,
                    wag: 0.0,
                    clearance: 5.0,
                    ..Settings::default()
                },
            )],
        );
        // The pendulum hangs 12 units from the leg: inside radius and clearance.
        let capsule = Capsule {
            from: 0,
            to: 1,
            radius: 10.0,
            arm: false,
            hand: false,
            head: None,
            part: 0,
        };
        chains.collide_with(&joints, vec![capsule]);
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        for _ in 0..30 {
            pose.clone_from(&rest);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        assert!((pose[3].translation - rest[3].translation).length() < 1e-2);
    }

    #[test]
    fn a_long_bones_middle_stays_out_of_a_capsule_its_ends_miss() {
        // A rod across the pendulum's middle: both its ends lie well clear of it.
        let anchor = Vec3A::new(12.0, 0.0, 40.0);
        let tip = Vec3A::new(12.0, 0.0, 20.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, Vec3A::new(0.0, -10.0, 30.0)),
            joint(
                Some(0),
                Vec3A::new(0.0, -10.0, 30.0),
                Vec3A::new(0.0, 10.0, 30.0),
            ),
            joint(Some(0), Vec3A::new(0.0, -10.0, 30.0), anchor),
            joint(Some(2), anchor, tip),
        ];
        let mut chains = Chains::under(
            &joints,
            &[0, 1, 2, 3],
            &[(
                2,
                Settings {
                    gravity: 0.0,
                    wag: 0.0,
                    ..Settings::default()
                },
            )],
        );
        let capsule = Capsule {
            from: 0,
            to: 1,
            radius: 3.0,
            arm: false,
            hand: false,
            head: None,
            part: 0,
        };
        chains.collide_with(&joints, vec![capsule]);
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        let mut moved = rest;
        moved[0].translation.x = 13.0;
        moved[1].translation.x = 13.0;
        for _ in 0..60 {
            pose.clone_from(&moved);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        let middle = (pose[2].translation + pose[3].translation) / 2.0;
        let near = closest(pose[0].translation, pose[1].translation, middle);
        assert!((middle - near).length() > 2.5, "{middle:?}");
    }

    #[test]
    fn a_chain_layered_over_another_stays_on_its_side() {
        let inner = Vec3A::new(0.0, 0.0, 40.0);
        let outer = Vec3A::new(0.0, 3.0, 40.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, Vec3A::ZERO),
            joint(Some(0), Vec3A::ZERO, inner),
            joint(Some(1), inner, Vec3A::new(0.0, 0.0, 20.0)),
            joint(Some(0), Vec3A::ZERO, outer),
            joint(Some(3), outer, Vec3A::new(0.0, 3.0, 20.0)),
        ];
        let still = Settings {
            gravity: 0.0,
            wag: 0.0,
            collide: false,
            clearance: 2.0,
            ..Settings::default()
        };
        let mut chains = Chains::under(&joints, &[0, 1, 2, 3, 4], &[(3, still), (1, still)]);
        chains.layer(&joints, &[(3, 1, None)]);
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        // The inner chain's anchor steps past the outer's.
        let mut moved = rest;
        moved[1].translation.y = 8.0;
        moved[2].translation.y = 8.0;
        for _ in 0..120 {
            pose.clone_from(&moved);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        let gap = pose[4].translation.y - pose[2].translation.y;
        assert!(gap > 1.9, "{gap} {:?}", pose[4].translation);
        // Its length held.
        let length = (pose[4].translation - pose[3].translation).length();
        assert!((length - 20.0).abs() < 1e-2, "{length}");
    }

    /// Two 20-unit chains hanging 3 units apart, the second layered over the first with
    /// `within` (and `limit`); then the first's anchor steps 8 units away from the second's.
    /// How far the second's tip ends from the first's bone, at the first frame and after two
    /// seconds, and its bone's length.
    fn layered_tip_after_the_inner_steps_away(within: Option<f32>, limit: f32) -> (f32, f32, f32) {
        let inner = Vec3A::new(0.0, 0.0, 40.0);
        let outer = Vec3A::new(0.0, 3.0, 40.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, Vec3A::ZERO),
            joint(Some(0), Vec3A::ZERO, inner),
            joint(Some(1), inner, Vec3A::new(0.0, 0.0, 20.0)),
            joint(Some(0), Vec3A::ZERO, outer),
            joint(Some(3), outer, Vec3A::new(0.0, 3.0, 20.0)),
        ];
        let still = Settings {
            gravity: 0.0,
            wag: 0.0,
            collide: false,
            limit,
            ..Settings::default()
        };
        let mut chains = Chains::under(&joints, &[0, 1, 2, 3, 4], &[(3, still), (1, still)]);
        chains.layer(&joints, &[(3, 1, within)]);
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        let mut moved = rest;
        moved[1].translation.y = -8.0;
        moved[2].translation.y = -8.0;
        let away = |pose: &[Affine3A]| {
            let tip = pose[4].translation;
            (tip - closest(pose[1].translation, pose[2].translation, tip)).length()
        };
        pose.clone_from(&moved);
        simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        let first = away(&pose);
        for _ in 0..120 {
            pose.clone_from(&moved);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        let length = (pose[4].translation - pose[3].translation).length();
        (first, away(&pose), length)
    }

    #[test]
    fn a_tip_beyond_its_neighbours_end_is_still_held_within_reach() {
        // The inner chain ends 10 units up; the outer one hangs 3 to its side down to 20,
        // its tip below the inner one's end, where no plane is laid.
        let inner = Vec3A::new(0.0, 0.0, 40.0);
        let outer = Vec3A::new(0.0, 3.0, 40.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, Vec3A::ZERO),
            joint(Some(0), Vec3A::ZERO, inner),
            joint(Some(1), inner, Vec3A::new(0.0, 0.0, 30.0)),
            joint(Some(0), Vec3A::ZERO, outer),
            joint(Some(3), outer, Vec3A::new(0.0, 3.0, 20.0)),
        ];
        let still = Settings {
            gravity: 0.0,
            wag: 0.0,
            collide: false,
            ..Settings::default()
        };
        let reach = |within: Option<f32>| {
            let mut chains = Chains::under(&joints, &[0, 1, 2, 3, 4], &[(3, still), (1, still)]);
            chains.layer(&joints, &[(3, 1, within)]);
            let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
            let mut state = State::default();
            let mut pose = rest.clone();
            simulate(&joints, &chains, &mut pose, &mut state, None);
            let mut moved = rest;
            moved[1].translation.y = -8.0;
            moved[2].translation.y = -8.0;
            for _ in 0..120 {
                pose.clone_from(&moved);
                simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
            }
            let tip = pose[4].translation;
            (tip - closest(pose[1].translation, pose[2].translation, tip)).length()
        };
        // At rest it lies sqrt(3^2 + 10^2) from the inner end: held 1 more than that.
        let at_rest = (3.0f32 * 3.0 + 10.0 * 10.0).sqrt();
        let held = reach(Some(1.0));
        assert!(held < at_rest + 1.05, "{held}");
        let free = reach(None);
        assert!(free > at_rest + 3.0, "{free}");
    }

    #[test]
    fn a_layered_chain_stays_within_reach_of_its_neighbour() {
        // Held: 3 apart at rest, 1 more allowed, from the first frame, and its bone keeps
        // its length; a limited chain, whose other pushes are eased in, too.
        for limit in [NO_LIMIT, 25.0] {
            let (first, away, length) = layered_tip_after_the_inner_steps_away(Some(1.0), limit);
            assert!(first < 4.05, "{limit}: {first}");
            assert!(away < 4.05, "{limit}: {away}");
            assert!((length - 20.0).abs() < 1e-2, "{limit}: {length}");
        }
        // Without `within` it stays where its own anchor holds it.
        let (_, away, _) = layered_tip_after_the_inner_steps_away(None, NO_LIMIT);
        assert!(away > 10.0, "{away}");
    }

    /// Two 20-unit strands hanging 10 units apart, each with `thickness`; then the
    /// second's anchor steps to 1 unit from the first's. Their tips at rest, then after
    /// two seconds.
    fn strands_brought_together(thickness: f32) -> ([Vec3A; 2], [Vec3A; 2]) {
        let first = Vec3A::new(0.0, 0.0, 40.0);
        let second = Vec3A::new(10.0, 0.0, 40.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, Vec3A::ZERO),
            joint(Some(0), Vec3A::ZERO, first),
            joint(Some(1), first, Vec3A::new(0.0, 0.0, 20.0)),
            joint(Some(0), Vec3A::ZERO, second),
            joint(Some(3), second, Vec3A::new(10.0, 0.0, 20.0)),
        ];
        let strand = Settings {
            gravity: 0.0,
            wag: 0.0,
            collide: false,
            thickness,
            ..Settings::default()
        };
        let mut chains = Chains::under(&joints, &[0, 1, 2, 3, 4], &[(1, strand), (3, strand)]);
        chains.apart(&joints);
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        for _ in 0..30 {
            pose.clone_from(&rest);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        let at_rest = [pose[2].translation, pose[4].translation];
        let mut moved = rest;
        moved[3].translation.x = 1.0;
        moved[4].translation.x = 1.0;
        for _ in 0..120 {
            pose.clone_from(&moved);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        (at_rest, [pose[2].translation, pose[4].translation])
    }

    #[test]
    fn strands_with_a_thickness_keep_off_each_other() {
        let (at_rest, [first, second]) = strands_brought_together(1.5);
        // Standing still nothing moves.
        assert!((at_rest[0] - Vec3A::new(0.0, 0.0, 20.0)).length() < 1e-3);
        assert!((at_rest[1] - Vec3A::new(10.0, 0.0, 20.0)).length() < 1e-3);
        // Brought together, the tips stay about the two thicknesses apart.
        let gap = second.x - first.x;
        assert!(gap > 2.5, "{gap} {first:?} {second:?}");
        // Each bone keeps its length.
        let length = (second - Vec3A::new(1.0, 0.0, 40.0)).length();
        assert!((length - 20.0).abs() < 1e-2, "{length}");
        // Without a thickness they pass as close as their anchors.
        let (_, [first, second]) = strands_brought_together(0.0);
        assert!(
            (second.x - first.x - 1.0).abs() < 0.05,
            "{first:?} {second:?}"
        );
    }

    #[test]
    fn a_strand_keeps_off_only_other_chains_and_not_more_than_at_rest() {
        let top = Vec3A::new(0.0, 0.0, 40.0);
        let near = Vec3A::new(1.0, 0.0, 40.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, Vec3A::ZERO),
            joint(Some(0), Vec3A::ZERO, top),
            joint(Some(1), top, Vec3A::new(0.0, 0.0, 30.0)),
            joint(
                Some(2),
                Vec3A::new(0.0, 0.0, 30.0),
                Vec3A::new(0.0, 0.0, 20.0),
            ),
            joint(Some(0), Vec3A::ZERO, near),
            joint(Some(4), near, Vec3A::new(1.0, 0.0, 30.0)),
            joint(Some(0), Vec3A::ZERO, Vec3A::new(30.0, 0.0, 40.0)),
            joint(
                Some(6),
                Vec3A::new(30.0, 0.0, 40.0),
                Vec3A::new(30.0, 0.0, 30.0),
            ),
        ];
        let thick = Settings {
            thickness: 2.0,
            ..Settings::default()
        };
        let mut chains = Chains::under(
            &joints,
            &[0, 1, 2, 3, 4, 5, 6, 7],
            &[(1, thick), (4, thick), (6, Settings::default())],
        );
        chains.apart(&joints);
        // Two strands: the first chain's joints (which never push each other) and the
        // second's; the chain without a thickness keeps off nothing.
        assert_eq!(chains.joints, [2, 3, 5, 7]);
        let slots: Vec<&[usize]> = chains
            .strands()
            .iter()
            .map(|strand| strand.slots.as_slice())
            .collect();
        assert_eq!(slots, [&[0, 1][..], &[2][..]]);
        // Lying 1 unit off the second's bone at rest, the first joint and the middle of
        // its bone are held no further than that.
        let (reach, middle) = chains.rest_reach(0, 2, 4.0);
        assert!((reach - 1.0).abs() < 1e-4 && (middle - 1.0).abs() < 1e-4);
        // The lower joint is 10 units below its end: the full four.
        let (reach, _) = chains.rest_reach(1, 2, 4.0);
        assert!((reach - 4.0).abs() < 1e-4, "{reach}");
    }

    /// One `dynamic` line over a hair root with two locks, one of them forked: two
    /// strands, a lock's branches in one.
    #[test]
    fn the_locks_on_one_hair_root_are_strands_of_their_own() {
        let root = Vec3A::new(0.0, 0.0, 40.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, Vec3A::ZERO),
            joint(Some(0), Vec3A::ZERO, root),
            joint(Some(1), root, Vec3A::new(0.0, 0.0, 30.0)),
            joint(
                Some(2),
                Vec3A::new(0.0, 0.0, 30.0),
                Vec3A::new(0.0, 0.0, 20.0),
            ),
            joint(Some(1), root, Vec3A::new(5.0, 0.0, 30.0)),
            joint(
                Some(4),
                Vec3A::new(5.0, 0.0, 30.0),
                Vec3A::new(5.0, 0.0, 20.0),
            ),
            joint(
                Some(4),
                Vec3A::new(5.0, 0.0, 30.0),
                Vec3A::new(8.0, 0.0, 20.0),
            ),
        ];
        let thick = Settings {
            thickness: 1.0,
            ..Settings::default()
        };
        let mut chains = Chains::under(&joints, &[0, 1, 2, 3, 4, 5, 6], &[(1, thick)]);
        chains.apart(&joints);
        assert_eq!(chains.joints, [2, 3, 4, 5, 6]);
        let slots: Vec<&[usize]> = chains
            .strands()
            .iter()
            .map(|strand| strand.slots.as_slice())
            .collect();
        assert_eq!(slots, [&[0, 1][..], &[2, 3, 4][..]]);
        // Both locks start at the root: the first's joint lies 4.5 off the second's first
        // bone at rest and gets the full two, the middle of its bone, 2.2 off, no more.
        let (reach, middle) = chains.rest_reach(0, 2, 2.0);
        assert!((reach - 2.0).abs() < 1e-4, "{reach}");
        assert!(middle <= 2.0 + 1e-4, "{middle}");
    }

    /// A head of hair: `locks` strands of `length` joints round a root 40 units up, about
    /// `gap` apart at the top, all under one `dynamic` line of `thickness`.
    fn head_of_hair(locks: usize, length: usize, gap: f32, thickness: f32) -> (Vec<Joint>, Chains) {
        let root = Vec3A::new(0.0, 0.0, 40.0);
        let mut joints = vec![
            joint(None, Vec3A::ZERO, Vec3A::ZERO),
            joint(Some(0), Vec3A::ZERO, root),
        ];
        let ring = gap * locks as f32 / std::f32::consts::TAU;
        for lock in 0..locks {
            let angle = std::f32::consts::TAU * lock as f32 / locks as f32;
            let out = Vec3A::new(angle.cos(), angle.sin(), 0.0) * ring;
            let mut above = (1, root);
            for step in 0..length {
                let at =
                    root + out * (1.0 + step as f32 * 0.1) - Vec3A::Z * (3.0 * step as f32 + 2.0);
                joints.push(joint(Some(above.0), above.1, at));
                above = (joints.len() - 1, at);
            }
        }
        let settings = Settings {
            thickness,
            collide: false,
            ..Settings::default()
        };
        let order: Vec<usize> = (0..joints.len()).collect();
        let mut chains = Chains::under(&joints, &order, &[(1, settings)]);
        chains.apart(&joints);
        (joints, chains)
    }

    /// The hair swung hard about its root and carried sideways for `frames` frames at 142
    /// a second: where each joint ends up.
    fn swung(joints: &[Joint], chains: &Chains, frames: usize) -> Vec<Vec3A> {
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(joints, chains, &mut pose, &mut state, None);
        let step = 1.0 / 142.0;
        for frame in 0..frames {
            let time = frame as f32 * step;
            let sway =
                Affine3A::from_translation(glam::Vec3::new(30.0 * (time * 3.0).sin(), 0.0, 0.0))
                    * Affine3A::from_rotation_y(1.2 * (time * 5.0).sin());
            for (posed, rest) in pose.iter_mut().zip(&rest) {
                *posed = sway * *rest;
            }
            simulate(joints, chains, &mut pose, &mut state, Some(step));
        }
        chains
            .joints
            .iter()
            .map(|&joint| pose[joint].translation)
            .collect()
    }

    /// The pieces' spheres and the quick test skip no bone that would push: swung hard,
    /// the hair ends exactly where trying every bone of every other strand in full puts
    /// it, and the thickness does keep the locks apart (the hair ends elsewhere without
    /// it).
    #[test]
    fn strand_culling_skips_nothing_that_would_push() {
        let (joints, mut chains) = head_of_hair(12, 6, 1.5, 1.0);
        assert_eq!(chains.strands().len(), 12);
        let fast = swung(&joints, &chains, 400);
        chains.every_pair = true;
        let every = swung(&joints, &chains, 400);
        for (fast, every) in fast.iter().zip(&every) {
            assert!((*fast - *every).length() < 1e-4, "{fast:?} {every:?}");
        }
        let (joints, chains) = head_of_hair(12, 6, 1.5, 0.0);
        let loose = swung(&joints, &chains, 400);
        let apart = fast
            .iter()
            .zip(&loose)
            .map(|(a, b)| (*a - *b).length())
            .fold(0.0, f32::max);
        assert!(apart > 0.1, "{apart}");
    }

    /// The cost of the strands keeping off one another on a big head of hair (30 locks of
    /// 10 joints): microseconds a frame with no thickness, with it, and trying
    /// every pair. Run in release: `cargo test --release -p sjk-viewer strand_cost --
    /// --ignored --nocapture`.
    #[test]
    #[ignore = "a timing, for a release build"]
    fn strand_cost() {
        let frames = 142 * 20;
        let time = |thickness: f32, every: bool| {
            let (joints, mut chains) = head_of_hair(30, 10, 1.0, thickness);
            chains.every_pair = every;
            swung(&joints, &chains, 142);
            let start = std::time::Instant::now();
            std::hint::black_box(swung(&joints, &chains, frames));
            start.elapsed().as_secs_f64() * 1e6 / frames as f64
        };
        let none = time(0.0, false);
        let culled = time(0.5, false);
        let every = time(0.5, true);
        println!(
            "30 locks x 10 joints, a frame: no thickness {none:.1} us, thickness {culled:.1} us \
             (+{:.1}), every pair {every:.1} us (+{:.1})",
            culled - none,
            every - none,
        );
    }

    /// A strand stacked on its anchor with its vertices 10 units below, the anchor
    /// stepped sideways: the strand's angle from straight down, in degrees.
    fn strand_tilt(limit: f32) -> f32 {
        let anchor = Vec3A::new(0.0, 0.0, 40.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, anchor),
            joint(Some(0), anchor, anchor),
        ];
        let settings = Settings {
            gravity: 0.0,
            wag: 0.0,
            limit,
            ..Settings::default()
        };
        let mut chains = Chains::under(&joints, &[0, 1], &[(0, settings)]);
        chains.swing_from(&joints, std::iter::once((1, anchor - Vec3A::Z * 10.0, 1.0)));
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        let mut moved = rest;
        for joint in &mut moved {
            joint.translation.x += 5.0;
        }
        pose.clone_from(&moved);
        simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        let down = (pose[1].matrix3 * Vec3A::NEG_Z).normalize();
        down.dot(Vec3A::NEG_Z).clamp(-1.0, 1.0).acos().to_degrees()
    }

    #[test]
    fn a_limited_strand_with_no_bone_swings_about_its_pivot_within_its_limit() {
        let tilt = strand_tilt(12.0);
        assert!(tilt > 3.0 && tilt < 12.0, "{tilt}");
        // Without a limit it stays as it was.
        assert!(strand_tilt(NO_LIMIT) < 0.01);
    }

    #[test]
    fn a_joint_ignores_its_anchors_capsule_and_those_it_starts_in() {
        let joints = leg_and_pendulum();
        let mut chains = Chains::under(&joints, &[0, 1, 2, 3], &[(2, Settings::default())]);
        let capsule = |from, to, radius| Capsule {
            from,
            to,
            radius,
            arm: false,
            hand: false,
            head: None,
            part: 0,
        };
        chains.collide_with(
            &joints,
            vec![capsule(0, 1, 6.0), capsule(2, 0, 2.0), capsule(0, 1, 15.0)],
        );
        // The second is the anchor's, the third already holds the tip at rest.
        assert_eq!(chains.ignored, [0b110]);
        // A capsule on a chain joint is dropped.
        chains.collide_with(&joints, vec![capsule(3, 1, 6.0)]);
        assert!(chains.capsules.is_empty());
    }

    /// A 20-unit strand hanging from the anchor at 40 units, after `seconds` of `motion`.
    fn strand_tip_in(settings: Settings, motion: Motion, seconds: usize) -> Vec3A {
        let top = Vec3A::new(0.0, 0.0, 40.0);
        let middle = Vec3A::new(0.0, 0.0, 30.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, top),
            joint(Some(0), top, middle),
            joint(Some(1), middle, Vec3A::new(0.0, 0.0, 20.0)),
        ];
        let chains = Chains::under(&joints, &[0, 1, 2], &[(0, settings)]);
        let mut state = State {
            motion,
            ..State::default()
        };
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        for _ in 0..seconds * 60 {
            pose.clone_from(&rest);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        pose[2].translation
    }

    /// A 20-unit strand's tip, hanging from the anchor at 40 units, after `seconds` of frames
    /// `step` seconds long.
    fn strand_tip_stepped(settings: Settings, step: f32, seconds: f32) -> Vec3A {
        let top = Vec3A::new(0.0, 0.0, 40.0);
        let middle = Vec3A::new(0.0, 0.0, 30.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, top),
            joint(Some(0), top, middle),
            joint(Some(1), middle, Vec3A::new(0.0, 0.0, 20.0)),
        ];
        let chains = Chains::under(&joints, &[0, 1, 2], &[(0, settings)]);
        let mut state = State::default();
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        // Started off to the side, so the spring has a swing to settle.
        state.points.iter_mut().for_each(|point| point.x += 3.0);
        for _ in 0..(seconds / step).round() as usize {
            pose.clone_from(&rest);
            simulate(&joints, &chains, &mut pose, &mut state, Some(step));
        }
        pose[2].translation
    }

    #[test]
    fn a_stiff_chain_at_a_low_frame_rate_settles_as_at_sixty() {
        // Stiff enough that one step of a 15 frames a second frame would fly apart: its
        // natural period is 0.14 s.
        let stiff = Settings {
            stiffness: 2000.0,
            damping: 20.0,
            wag: 0.0,
            ..Settings::default()
        };
        let sixty = strand_tip_stepped(stiff, 1.0 / 60.0, 2.0);
        let fifteen = strand_tip_stepped(stiff, 1.0 / 15.0, 2.0);
        assert!(fifteen.is_finite(), "{fifteen:?}");
        assert!((fifteen - sixty).length() < 0.05, "{fifteen:?} {sixty:?}");
        // Partway, a swing at 30 frames a second follows 60's closely too.
        let early = |step| strand_tip_stepped(stiff, step, 0.1);
        let (thirty, sixty) = (early(1.0 / 30.0), early(1.0 / 60.0));
        assert!((thirty - sixty).length() < 0.5, "{thirty:?} {sixty:?}");
    }

    /// A hanging strand's tip after a second over the ground at `ground` (facing up).
    fn strand_tip_over(settings: Settings, ground: Option<(Vec3A, Vec3A)>) -> (Vec3A, Vec3A) {
        let top = Vec3A::new(0.0, 0.0, 40.0);
        let middle = Vec3A::new(0.0, 0.0, 30.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, top),
            joint(Some(0), top, middle),
            joint(Some(1), middle, Vec3A::new(0.0, 0.0, 20.0)),
        ];
        let chains = Chains::under(&joints, &[0, 1, 2], &[(0, settings)]);
        assert_eq!(chains.wants_ground(), settings.collide && settings.ground);
        let mut state = State {
            ground,
            ..State::default()
        };
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        for _ in 0..60 {
            pose.clone_from(&rest);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        (pose[1].translation, pose[2].translation)
    }

    #[test]
    fn a_strand_hanging_into_the_ground_lies_on_it() {
        let settings = Settings {
            wag: 0.0,
            ..Settings::default()
        };
        let floor = Some((Vec3A::new(0.0, 0.0, 25.0), Vec3A::Z));
        let (middle, tip) = strand_tip_over(settings, floor);
        // On the ground, its bone's length from the middle, laid out behind the model.
        assert!((tip.z - 25.0 - GROUND_GAP).abs() < 1e-3, "{tip:?}");
        assert!(((tip - middle).length() - 10.0).abs() < 1e-3, "{tip:?}");
        assert!(tip.y > 8.0, "{tip:?}");
        // A sloping ground: still above it.
        let slope = Vec3A::new(0.0, -0.3, 1.0).normalize();
        let (_, tip) = strand_tip_over(settings, Some((Vec3A::new(0.0, 0.0, 25.0), slope)));
        let above = (tip - Vec3A::new(0.0, 0.0, 25.0)).dot(slope);
        assert!((above - GROUND_GAP).abs() < 1e-3, "{tip:?}");
        // A strand that clears it, one that says nocollide or noground, or no ground:
        // hanging straight.
        let low = Some((Vec3A::new(0.0, 0.0, 10.0), Vec3A::Z));
        for (settings, ground) in [
            (settings, low),
            (
                Settings {
                    collide: false,
                    ..settings
                },
                floor,
            ),
            (
                Settings {
                    ground: false,
                    ..settings
                },
                floor,
            ),
            (settings, None),
        ] {
            let (_, tip) = strand_tip_over(settings, ground);
            assert!(tip.z < 20.0 + 1e-3 && tip.y.abs() < 1e-3, "{tip:?}");
        }
    }

    #[test]
    fn a_bone_reaching_the_ground_keeps_its_lean() {
        let origin = Vec3A::new(0.0, 0.0, 5.0);
        let level = Vec3A::ZERO;
        // Leaning to +X, 10 long, its start 5 above: on the plane at 8.66 out.
        let onto = on_the_ground(
            origin,
            10.0,
            Vec3A::new(3.0, 0.0, -4.0),
            Vec3A::NEG_Z,
            level,
            Vec3A::Z,
        )
        .expect("in reach");
        assert!(
            (onto - Vec3A::new(75f32.sqrt(), 0.0, 0.0)).length() < 1e-4,
            "{onto:?}"
        );
        // A bone whose start is under the plane by more than its length: left alone.
        assert!(
            on_the_ground(
                Vec3A::new(0.0, 0.0, -11.0),
                10.0,
                Vec3A::ZERO,
                Vec3A::NEG_Z,
                level,
                Vec3A::Z
            )
            .is_none()
        );
    }

    fn in_air(drag: f32) -> Settings {
        Settings {
            gravity: 0.0,
            wag: 0.0,
            drag,
            ..Settings::default()
        }
    }

    /// A source for tests.
    const BODY: MotionSource = (1, false);

    /// The motion after running at `speed` along the entity's facing, `yaw_degrees`.
    fn running(speed: f32, yaw_degrees: f32) -> Motion {
        let mut motion = Motion::default();
        let along = Mat3A::from_rotation_z(yaw_degrees.to_radians()) * Vec3A::X * speed;
        for tick in 0..200i32 {
            let at = along * (tick as f32 * 0.008);
            motion.observe(at.to_array(), yaw_degrees, i64::from(tick) * 8, BODY);
        }
        motion
    }

    #[test]
    fn running_is_towards_the_models_front_whatever_the_facing() {
        for yaw in [0.0, 37.0, 180.0, -90.0] {
            let velocity = running(250.0, yaw).velocity;
            assert!(
                (velocity - Vec3A::NEG_Y * 250.0).length() < 3.0,
                "{yaw}: {velocity:?}"
            );
        }
    }

    #[test]
    fn a_chain_with_drag_trails_behind_a_running_player() {
        let tip = strand_tip_in(in_air(1.0), running(250.0, 30.0), 3);
        // The model's front is -Y, so behind is +Y.
        assert!(tip.y > 2.0, "{tip:?}");
        assert!(tip.x.abs() < 0.05, "{tip:?}");
    }

    #[test]
    fn a_chain_without_drag_does_not_feel_the_movement() {
        let still = strand_tip_in(in_air(0.0), Motion::default(), 3);
        let run = strand_tip_in(in_air(0.0), running(250.0, 30.0), 3);
        assert_eq!(still, run);
    }

    #[test]
    fn a_limited_chain_with_drag_stays_under_its_limit() {
        let settings = Settings {
            limit: 10.0,
            ..in_air(4.0)
        };
        let tip = strand_tip_in(settings, running(800.0, 0.0), 3);
        // Two bones of 10 units, each under 10 degrees more than the one above.
        let most = 10.0 * (10.0f32.to_radians().sin() + 20.0f32.to_radians().sin());
        assert!(tip.y > 0.5 && tip.y < most, "{tip:?}");
    }

    #[test]
    fn the_breeze_gusts_and_drifts_within_its_ranges_and_repeats() {
        let period = BREEZE_PERIOD_MS as f32 / 1000.0;
        let (mut weakest, mut strongest) = (1.0f32, 0.0f32);
        for tenth in 0..20_000 {
            let seconds = tenth as f32 * 0.1;
            let (heading, strength) = breeze(seconds);
            weakest = weakest.min(strength);
            strongest = strongest.max(strength);
            let drift = (heading - BREEZE_HEADING.to_radians()).abs();
            assert!(drift <= BREEZE_DRIFT + 1e-4, "{seconds}: {drift}");
            if seconds < period {
                let (later_heading, later) = breeze(seconds + period);
                assert!((later - strength).abs() < 0.01, "{seconds}");
                assert!((later_heading - heading).abs() < 0.01, "{seconds}");
            }
        }
        // Gusts and lulls, never dead calm.
        assert!(weakest > 0.05 && weakest < 0.3, "{weakest}");
        assert!(strongest > 0.85, "{strongest}");
    }

    #[test]
    fn a_chain_in_the_breeze_leans_the_same_way_through_the_world_whatever_the_facing() {
        let settings = Settings {
            breeze: 3.0,
            ..in_air(0.0)
        };
        assert!(Chains::under(&leg_and_pendulum(), &[0, 1, 2, 3], &[(2, settings)]).wants_motion());
        let mut directions = Vec::new();
        for yaw in [0.0f32, 90.0, 200.0] {
            // Standing still, facing `yaw`.
            let tip = strand_tip_in(settings, running(0.0, yaw), 3);
            let offset = tip - Vec3A::new(0.0, 0.0, 20.0);
            // Back to the world (the inverse of `Motion::observe`'s turn).
            let world = Mat3A::from_rotation_z((yaw + 90.0).to_radians()) * offset;
            let sideways = world.truncate().length();
            assert!(sideways > 0.5 && sideways < 3.5, "{yaw}: {world:?}");
            directions.push(world.truncate() / sideways);
        }
        for direction in &directions[1..] {
            assert!(direction.dot(directions[0]) > 0.999, "{directions:?}");
        }
        // Without it the strand hangs straight.
        let still = strand_tip_in(in_air(0.0), running(0.0, 0.0), 3);
        assert!(
            (still - Vec3A::new(0.0, 0.0, 20.0)).length() < 1e-4,
            "{still:?}"
        );
    }

    /// Two 20-unit strands hanging 10 units apart from one anchor at 40 units.
    fn two_strands() -> Vec<Joint> {
        let top = Vec3A::new(0.0, 0.0, 40.0);
        let (left, right) = (Vec3A::new(-5.0, 0.0, 30.0), Vec3A::new(5.0, 0.0, 30.0));
        vec![
            joint(None, Vec3A::ZERO, top),
            joint(Some(0), top, left),
            joint(Some(1), left, Vec3A::new(-5.0, 0.0, 20.0)),
            joint(Some(0), top, right),
            joint(Some(3), right, Vec3A::new(5.0, 0.0, 20.0)),
        ]
    }

    #[test]
    fn each_strand_of_a_line_with_vary_takes_its_own_tempo_and_lateness() {
        let joints = two_strands();
        let order = [0, 1, 2, 3, 4];
        let alike = Chains::under(&joints, &order, &[(0, Settings::default())]);
        assert_eq!(alike.tempo, [1.0; 4]);
        assert_eq!(alike.late, [0.0; 4]);
        let vary = 0.6;
        let settings = Settings {
            vary,
            ..Settings::default()
        };
        let chains = Chains::under(&joints, &order, &[(0, settings)]);
        // A strand's joints move alike: slots 0 and 1 are one strand, 2 and 3 the other.
        assert_eq!(chains.tempo[0], chains.tempo[1]);
        assert_eq!(chains.tempo[2], chains.tempo[3]);
        assert_eq!(chains.late[0], chains.late[1]);
        assert_eq!(chains.late[2], chains.late[3]);
        assert!(
            (chains.tempo[0] - chains.tempo[2]).abs() > 0.05,
            "{:?}",
            chains.tempo
        );
        for (&tempo, &late) in chains.tempo.iter().zip(&chains.late) {
            assert!(
                tempo >= 1.0 / (1.0 + vary) && tempo <= 1.0 + vary,
                "{tempo}"
            );
            assert!(late.abs() <= vary * VARY_LATE, "{late}");
        }
        // The same model draws the same again.
        let again = Chains::under(&joints, &order, &[(0, settings)]);
        assert_eq!((again.tempo, again.late), (chains.tempo, chains.late));
    }

    #[test]
    fn a_chain_with_vary_hangs_in_the_air_where_it_would_without() {
        // Its weight and the air of a run hold it where they would; only how fast it gets
        // there changes.
        let hanging = |vary| Settings {
            wag: 0.0,
            drag: 1.0,
            vary,
            ..Settings::default()
        };
        let alike = strand_tip_in(hanging(0.0), running(250.0, 30.0), 4);
        let varied = strand_tip_in(hanging(1.0), running(250.0, 30.0), 4);
        assert!((alike - varied).length() < 0.05, "{alike:?} {varied:?}");
    }

    /// Two 20-unit strands each from an anchor of its own, 10 units apart at 40 units: on one
    /// anchor the anchor turns towards its first strand and takes the other with it.
    fn two_anchored_strands() -> Vec<Joint> {
        let (left, right) = (Vec3A::new(-5.0, 0.0, 40.0), Vec3A::new(5.0, 0.0, 40.0));
        let below = |top: Vec3A, units: f32| top - Vec3A::Z * units;
        vec![
            joint(None, Vec3A::ZERO, Vec3A::new(0.0, 0.0, 40.0)),
            joint(Some(0), Vec3A::new(0.0, 0.0, 40.0), left),
            joint(Some(1), left, below(left, 10.0)),
            joint(Some(2), below(left, 10.0), below(left, 20.0)),
            joint(Some(0), Vec3A::new(0.0, 0.0, 40.0), right),
            joint(Some(4), right, below(right, 10.0)),
            joint(Some(5), below(right, 10.0), below(right, 20.0)),
        ]
    }

    #[test]
    fn strands_with_vary_swing_out_of_step() {
        let joints = two_anchored_strands();
        let order = [0, 1, 2, 3, 4, 5, 6];
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        // The anchors carried 5 units to the side: each tip's lag behind its own place, the
        // most the two lags differ by over a second.
        let unlike = |settings: Settings| {
            let chains = Chains::under(&joints, &order, &[(1, settings), (4, settings)]);
            let mut state = State::default();
            let mut pose = rest.clone();
            simulate(&joints, &chains, &mut pose, &mut state, None);
            let mut most = 0.0f32;
            for _ in 0..60 {
                pose.clone_from(&rest);
                for joint in &mut pose {
                    joint.translation.x += 5.0;
                }
                simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
                let left = pose[3].translation.x;
                let right = pose[6].translation.x - 10.0;
                most = most.max((left - right).abs());
            }
            most
        };
        let still = Settings {
            wag: 0.0,
            ..Settings::default()
        };
        assert!(unlike(still) < 1e-3, "{}", unlike(still));
        let varied = unlike(Settings { vary: 1.0, ..still });
        assert!(varied > 0.3, "{varied}");
    }

    #[test]
    fn a_tapered_strand_is_stiffer_at_its_root_than_at_its_tip() {
        // The strand of `strand_tip_in`: two joints under the anchor.
        let top = Vec3A::new(0.0, 0.0, 40.0);
        let middle = Vec3A::new(0.0, 0.0, 30.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, top),
            joint(Some(0), top, middle),
            joint(Some(1), middle, Vec3A::new(0.0, 0.0, 20.0)),
        ];
        let line = Settings {
            taper: 4.0,
            ..Settings::default()
        };
        let chains = Chains::under(&joints, &[0, 1, 2], &[(0, line)]);
        let [root, tip] = [chains.settings[0], chains.settings[1]];
        assert!((root.stiffness - STIFFNESS * 2.0).abs() < 1e-3, "{root:?}");
        assert!((tip.stiffness - STIFFNESS / 2.0).abs() < 1e-3, "{tip:?}");
        assert!(
            (root.damping - DAMPING * 2.0f32.sqrt()).abs() < 1e-3,
            "{root:?}"
        );
        assert!(
            (tip.damping - DAMPING / 2.0f32.sqrt()).abs() < 1e-3,
            "{tip:?}"
        );
        // A lone joint keeps the line's; without the word every joint does.
        assert_eq!(tapered(line, 1, 1).stiffness, STIFFNESS);
        let plain = Chains::under(&joints, &[0, 1, 2], &[(0, Settings::default())]);
        assert_eq!(plain.settings, [Settings::default(); 2]);
        // Under the anchor moving off to the side, the tapered tip trails further behind its
        // root than the plain one.
        let trail = |settings: Settings| {
            let chains = Chains::under(&joints, &[0, 1, 2], &[(0, settings)]);
            let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
            let mut state = State::default();
            let mut pose = rest.clone();
            simulate(&joints, &chains, &mut pose, &mut state, None);
            for _ in 0..6 {
                pose.clone_from(&rest);
                for joint in &mut pose {
                    joint.translation.x += 5.0;
                }
                simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
            }
            pose[1].translation.x - pose[2].translation.x
        };
        let still = Settings {
            wag: 0.0,
            ..Settings::default()
        };
        let (plain, tapered) = (
            trail(still),
            trail(Settings {
                taper: 4.0,
                ..still
            }),
        );
        assert!(tapered > plain + 0.1, "{tapered} {plain}");
    }

    /// The tip of a 20-unit strand standing straight out along +X from the anchor at 40
    /// units, after two seconds with the water's surface at `water`.
    fn level_strand_tip(settings: Settings, water: Option<f32>) -> Vec3A {
        level_strand_tip_stepped(settings, water, 1.0 / 60.0)
    }

    /// [`level_strand_tip`] in frames `step` seconds long.
    fn level_strand_tip_stepped(settings: Settings, water: Option<f32>, step: f32) -> Vec3A {
        let top = Vec3A::new(0.0, 0.0, 40.0);
        let middle = Vec3A::new(10.0, 0.0, 40.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, top),
            joint(Some(0), top, middle),
            joint(Some(1), middle, Vec3A::new(20.0, 0.0, 40.0)),
        ];
        let chains = Chains::under(&joints, &[0, 1, 2], &[(0, settings)]);
        assert_eq!(chains.wants_water(), settings.float);
        let mut state = State {
            water,
            ..State::default()
        };
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        for _ in 0..(2.0 / step).round() as usize {
            pose.clone_from(&rest);
            simulate(&joints, &chains, &mut pose, &mut state, Some(step));
        }
        pose[2].translation
    }

    #[test]
    fn a_floating_chain_rises_under_water_and_hangs_above_it() {
        let still = Settings {
            wag: 0.0,
            ..Settings::default()
        };
        let floats = Settings {
            float: true,
            ..still
        };
        let dry = level_strand_tip(still, None);
        // Its weight hangs it below level in the air.
        assert!(dry.z < 35.0, "{dry:?}");
        // Under water it rises above level, though its gravity is the same.
        let wet = level_strand_tip(floats, Some(f32::MAX));
        assert!(wet.z > 41.0, "{wet:?}");
        // With no word, or water below it, the water changes nothing.
        assert_eq!(level_strand_tip(still, Some(f32::MAX)), dry);
        let shallow = level_strand_tip(floats, Some(0.0));
        assert!((shallow - dry).length() < 1e-4, "{shallow:?} {dry:?}");
        // A chain with no gravity still rises.
        let weightless = level_strand_tip(
            Settings {
                gravity: 0.0,
                ..floats
            },
            Some(f32::MAX),
        );
        assert!(weightless.z > 41.0, "{weightless:?}");
        assert!(Chains::under(&leg_and_pendulum(), &[0, 1, 2, 3], &[(2, floats)]).wants_motion());
    }

    #[test]
    fn a_stiff_floating_chain_at_a_low_frame_rate_settles_as_at_sixty() {
        // Under water the spring is cut into the same steps as in the air: one step of a 15
        // frames a second frame would throw this one apart.
        let stiff = Settings {
            stiffness: 2000.0,
            damping: 20.0,
            wag: 0.0,
            float: true,
            ..Settings::default()
        };
        let under = Some(f32::MAX);
        let sixty = level_strand_tip_stepped(stiff, under, 1.0 / 60.0);
        let fifteen = level_strand_tip_stepped(stiff, under, 1.0 / 15.0);
        assert!(fifteen.is_finite(), "{fifteen:?}");
        assert!((fifteen - sixty).length() < 0.05, "{fifteen:?} {sixty:?}");
    }

    #[test]
    fn a_teleport_a_paused_clock_or_a_long_gap_is_not_movement() {
        let mut motion = Motion::default();
        motion.observe([0.0; 3], 0.0, 0, BODY);
        motion.observe([4000.0, 0.0, 0.0], 0.0, 8, BODY);
        assert_eq!(motion.velocity, Vec3A::ZERO);
        motion.observe([9000.0, 0.0, 0.0], 0.0, 8, BODY);
        assert_eq!(motion.velocity, Vec3A::ZERO);
        let mut motion = running(250.0, 0.0);
        motion.observe([0.0; 3], 0.0, 60_000, BODY);
        assert_eq!(motion.velocity, Vec3A::ZERO);
    }

    #[test]
    fn a_teleport_that_snaps_the_facing_is_no_turn_and_drops_the_wind() {
        let mut motion = running(250.0, 0.0);
        let time = 200 * 8;
        motion.observe([9000.0, 0.0, 0.0], 180.0, time, BODY);
        assert_eq!(motion.turn, 0.0);
        assert_eq!(motion.velocity, Vec3A::ZERO);
        // And the next step starts from the new place.
        motion.observe([9002.0, 0.0, 0.0], 180.0, time + 8, BODY);
        assert!(motion.velocity.length() < 250.0, "{:?}", motion.velocity);
        assert_eq!(motion.turn, 0.0);
    }

    #[test]
    fn a_change_of_source_is_no_movement() {
        // The local player's prediction against the interpolated origin, a ping's worth of
        // running apart, well under a teleport's speed.
        let mut motion = running(0.0, 0.0);
        let time = 200 * 8;
        motion.observe([20.0, 0.0, 0.0], 0.0, time, (1, true));
        assert_eq!(motion.velocity, Vec3A::ZERO);
        // Another body on the same mesh, at the same time.
        let mut motion = running(250.0, 0.0);
        motion.observe([5.0, 0.0, 0.0], 40.0, 199 * 8, (2, false));
        assert_eq!(motion.velocity, Vec3A::ZERO);
        assert_eq!(motion.turn, 0.0);
    }

    #[test]
    fn a_soaked_chain_trails_less_behind_a_run() {
        let mut soaked = running(300.0, 0.0);
        soaked.soak = 1.0;
        let dry = strand_tip_in(in_air(1.0), running(300.0, 0.0), 1);
        let wet = strand_tip_in(in_air(1.0), soaked, 1);
        assert!(wet.length() > 0.0 && dry.y.abs() > 1.0, "{dry:?}");
        // Trailing behind the run: the soaked tip less far out from its rest straight down.
        let out = |tip: Vec3A| (tip.x * tip.x + tip.y * tip.y).sqrt();
        assert!(out(wet) < out(dry), "{wet:?} {dry:?}");
        // A dry actor's chain is as before.
        let mut dry_again = running(300.0, 0.0);
        dry_again.soak = 0.0;
        assert_eq!(strand_tip_in(in_air(1.0), dry_again, 1), dry);
    }

    #[test]
    fn a_gust_blows_a_chain_with_drag_along_it_and_no_other() {
        // Standing facing +X (yaw 0), a gust along the world's +X blows towards the model's
        // front (-Y).
        let mut motion = running(0.0, 0.0);
        motion.blow(Vec3A::X * 300.0);
        let tip = strand_tip_in(in_air(1.0), motion, 1);
        assert!(tip.y < -2.0 && tip.x.abs() < 0.05, "{tip:?}");
        let still = strand_tip_in(in_air(0.0), motion, 1);
        assert_eq!(still, strand_tip_in(in_air(0.0), Motion::default(), 1));
        // Facing the other way, the same gust blows towards the back.
        let mut turned = running(0.0, 180.0);
        turned.blow(Vec3A::X * 300.0);
        assert!(strand_tip_in(in_air(1.0), turned, 1).y > 2.0);
    }

    #[test]
    fn only_chains_with_drag_ask_for_the_movement() {
        let joints = leg_and_pendulum();
        let order = [0, 1, 2, 3];
        assert!(!Chains::under(&joints, &order, &[(2, Settings::default())]).wants_motion());
        let air = Settings {
            drag: 1.0,
            ..Settings::default()
        };
        assert!(Chains::under(&joints, &order, &[(2, air)]).wants_motion());
        let heavy = Settings {
            inertia: 0.5,
            ..Settings::default()
        };
        assert!(Chains::under(&joints, &order, &[(2, heavy)]).wants_motion());
    }

    /// A 20-unit strand's tip each 8 ms tick, hanging from the anchor at 40 units, as the
    /// actor stands at `path(tick)` (origin, facing).
    fn strand_tips_along(
        settings: Settings,
        path: impl Fn(usize) -> (Vec3A, f32),
        ticks: usize,
    ) -> Vec<Vec3A> {
        let top = Vec3A::new(0.0, 0.0, 40.0);
        let middle = Vec3A::new(0.0, 0.0, 30.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, top),
            joint(Some(0), top, middle),
            joint(Some(1), middle, Vec3A::new(0.0, 0.0, 20.0)),
        ];
        let chains = Chains::under(&joints, &[0, 1, 2], &[(0, settings)]);
        let mut state = State::default();
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut pose = rest.clone();
        (0..ticks)
            .map(|tick| {
                let (at, yaw) = path(tick);
                let time = i64::try_from(tick).unwrap() * 8;
                state.motion.observe(at.to_array(), yaw, time, BODY);
                pose.clone_from(&rest);
                let step = (tick > 0).then_some(0.008);
                simulate(&joints, &chains, &mut pose, &mut state, step);
                pose[2].translation
            })
            .collect()
    }

    /// Running along +X (the facing at yaw 0) at 250 units a second for a second, then
    /// standing.
    fn run_and_stop(tick: usize) -> (Vec3A, f32) {
        let stop = 125;
        (Vec3A::X * 250.0 * tick.min(stop) as f32 * 0.008, 0.0)
    }

    #[test]
    fn a_chain_with_inertia_swings_on_when_the_player_stops() {
        let heavy = Settings {
            inertia: 1.0,
            ..in_air(0.0)
        };
        let tips = strand_tips_along(heavy, run_and_stop, 250);
        // Running steadily it hangs as at rest.
        assert!(tips[124].y.abs() < 0.5, "{:?}", tips[124]);
        // Stopping, it swings on forward (-Y, the model's front), and then back.
        let forward = tips[125..].iter().map(|tip| tip.y).fold(f32::MAX, f32::min);
        assert!(forward < -2.0, "{forward}");
        assert!(tips[249].y.abs() < forward.abs() * 0.5, "{:?}", tips[249]);
        // Without inertia (and no drag) the movement does not reach it at all.
        let still = strand_tips_along(in_air(0.0), run_and_stop, 250);
        let rest = Vec3A::new(0.0, 0.0, 20.0);
        assert!(still.iter().all(|tip| (*tip - rest).length() < 1e-4));
    }

    #[test]
    fn a_player_already_running_when_followed_is_no_jolt() {
        // Followed from the first step at a steady 250 (a respawn on the move, another body):
        // the air takes the speed up gradually, the inertia takes it as it is.
        let mut motion = Motion::default();
        let mut most = 0.0f32;
        for tick in 0..100i32 {
            let at = Vec3A::X * 250.0 * tick as f32 * 0.008;
            motion.observe(at.to_array(), 0.0, i64::from(tick) * 8, BODY);
            most = most.max(motion.inertia(Vec3A::new(0.0, 5.0, 30.0)).length());
        }
        assert!(most < 1.0, "{most}");
    }

    #[test]
    fn a_turn_flings_a_point_out_and_its_start_leaves_it_behind() {
        let point = Vec3A::new(10.0, 0.0, 30.0);
        // Standing on the spot for 50 ticks, then turning left (yaw up) at 180 degrees a
        // second.
        let mut motion = Motion::default();
        let mut starting = Vec3A::ZERO;
        for tick in 0..200i32 {
            let yaw = 180.0 * (tick - 50).max(0) as f32 * 0.008;
            motion.observe([0.0; 3], yaw, i64::from(tick) * 8, BODY);
            if tick == 60 {
                starting = motion.inertia(point);
            }
        }
        // As it starts, the point is left behind the turn: the model turns it along +Y.
        assert!(starting.y < -1.0, "{starting:?}");
        // Turning steadily, it is flung straight out, by about spin squared times its reach.
        let steady = motion.inertia(point);
        let pi = std::f32::consts::PI;
        assert!((steady.x - pi * pi * 10.0).abs() < 5.0, "{steady:?}");
        assert!(steady.y.abs() < 1.0 && steady.z.abs() < 1e-4, "{steady:?}");
    }

    #[test]
    fn turning_across_the_wrap_is_the_short_way_round() {
        let mut motion = Motion::default();
        for tick in 0..200i32 {
            // A turn of 60 degrees a second, through 180.
            let yaw = (170.0 + tick as f32 * 0.48 + 180.0).rem_euclid(360.0) - 180.0;
            motion.observe([0.0; 3], yaw, i64::from(tick) * 8, BODY);
        }
        assert!(
            (motion.turn - 60.0f32.to_radians()).abs() < 0.02,
            "{}",
            motion.turn
        );
    }

    #[test]
    fn only_a_chain_that_asks_is_kept_out_of_the_arms() {
        let joints = leg_and_pendulum();
        let order = [0, 1, 2, 3];
        let arm = Capsule {
            from: 0,
            to: 1,
            radius: 1.0,
            arm: true,
            hand: false,
            head: None,
            part: 0,
        };
        let mut chains = Chains::under(&joints, &order, &[(2, Settings::default())]);
        assert!(!chains.wants_arms());
        chains.collide_with(&joints, vec![arm]);
        assert_eq!(chains.ignored, [1]);
        assert_eq!(chains.ignored_middle, [1]);
        let asks = Settings {
            arms: true,
            ..Settings::default()
        };
        let mut chains = Chains::under(&joints, &order, &[(2, asks)]);
        assert!(chains.wants_arms());
        chains.collide_with(&joints, vec![arm]);
        assert_eq!(chains.ignored, [0]);
        assert_eq!(chains.ignored_middle, [0]);
        // A hand the same way, by its own word.
        let hand = Capsule {
            arm: false,
            hand: true,
            ..arm
        };
        assert!(!chains.wants_hands());
        chains.collide_with(&joints, vec![hand]);
        assert_eq!(chains.ignored, [1]);
        let asks = Settings {
            hands: true,
            ..Settings::default()
        };
        let mut chains = Chains::under(&joints, &order, &[(2, asks)]);
        assert!(chains.wants_hands() && !chains.wants_arms());
        chains.collide_with(&joints, vec![hand, arm]);
        assert_eq!(chains.ignored, [0b10]);
        assert_eq!(chains.ignored_middle, [0b10]);
    }

    #[test]
    fn a_joint_outside_a_capsule_collides_though_its_bones_middle_starts_inside() {
        // A bone coming out of a body along +X: its middle lies inside the capsule at rest,
        // its joint outside.
        let hip = Vec3A::new(0.0, 0.0, 40.0);
        let anchor = Vec3A::new(1.0, 0.0, 30.0);
        let tip = Vec3A::new(11.0, 0.0, 30.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, hip),
            joint(Some(0), hip, Vec3A::ZERO),
            joint(Some(0), hip, anchor),
            joint(Some(2), anchor, tip),
        ];
        let still = Settings {
            gravity: 0.0,
            wag: 0.0,
            ..Settings::default()
        };
        let mut chains = Chains::under(&joints, &[0, 1, 2, 3], &[(2, still)]);
        let capsule = Capsule {
            from: 0,
            to: 1,
            radius: 7.0,
            arm: false,
            hand: false,
            head: None,
            part: 0,
        };
        chains.collide_with(&joints, vec![capsule]);
        assert_eq!(chains.ignored, [0]);
        assert_eq!(chains.ignored_middle, [1]);
        // Standing still it stays where it is: the capsule holds only its own side.
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        for _ in 0..30 {
            pose.clone_from(&rest);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        assert!((pose[3].translation - tip).length() < 1e-2);
        // The body swings onto the joint, and it is pushed out.
        let mut moved = rest;
        for joint in &mut moved[..2] {
            joint.translation += Vec3A::new(8.0, 4.0, 0.0);
        }
        for _ in 0..60 {
            pose.clone_from(&moved);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        let at = pose[3].translation;
        let near = closest(pose[0].translation, pose[1].translation, at);
        assert!((at - near).length() > 6.5, "{at:?}");
    }

    /// A strand out to the side from an anchor, two 10-unit bones and a hook of 45
    /// degrees up at their end: after it settles, how far its tip drops and the hook's
    /// bend, degrees.
    fn hooked_strand(settings: Settings) -> (f32, f32) {
        let anchor = Vec3A::new(0.0, 0.0, 40.0);
        let bend = Vec3A::new(10.0, 0.0, 40.0);
        let middle = Vec3A::new(20.0, 0.0, 40.0);
        let tip = middle + Vec3A::new(7.0, 0.0, 7.0);
        let joints = vec![
            joint(None, Vec3A::ZERO, anchor),
            joint(Some(0), anchor, bend),
            joint(Some(1), bend, middle),
            joint(Some(2), middle, tip),
        ];
        let chains = Chains::under(&joints, &[0, 1, 2, 3], &[(0, settings)]);
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        for _ in 0..180 {
            pose.clone_from(&rest);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
        }
        let second = pose[2].translation - pose[1].translation;
        let last = pose[3].translation - pose[2].translation;
        (
            tip.z - pose[3].translation.z,
            second.angle_between(last).to_degrees(),
        )
    }

    fn hanging(gravity: f32, shape: bool) -> Settings {
        Settings {
            gravity,
            wag: 0.0,
            collide: false,
            shape,
            ..Settings::default()
        }
    }

    #[test]
    fn a_chain_that_keeps_its_shape_droops_with_its_curve() {
        // No gravity: as modelled, either way.
        for shape in [false, true] {
            let (drop, hook) = hooked_strand(hanging(0.0, shape));
            assert!(
                drop.abs() < 0.01 && (hook - 45.0).abs() < 0.01,
                "{drop} {hook}"
            );
        }
        // About as far down at the tip, the hook flattened, or kept.
        let (drop, hook) = hooked_strand(hanging(1600.0, false));
        assert!(drop > 18.0 && hook < 25.0, "{drop} {hook}");
        let (drop, hook) = hooked_strand(hanging(400.0, true));
        assert!(drop > 18.0 && hook > 32.0, "{drop} {hook}");
        // A gentle pull: a gentle droop.
        let (drop, hook) = hooked_strand(hanging(50.0, true));
        assert!((1.0..5.0).contains(&drop) && hook > 42.0, "{drop} {hook}");
    }

    /// How far a 4-bone strand hanging from an anchor wags at its tip over 10 seconds.
    fn wagging_tip(settings: Settings) -> f32 {
        let anchor = Vec3A::new(0.0, 0.0, 40.0);
        let place = |at: usize| anchor + Vec3A::NEG_Z * 5.0 * at as f32;
        let joints: Vec<Joint> = (0..5)
            .map(|at: usize| joint(at.checked_sub(1), place(at.max(1) - 1), place(at)))
            .collect();
        let chains = Chains::under(&joints, &[0, 1, 2, 3, 4], &[(0, settings)]);
        let rest: Vec<Affine3A> = joints.iter().map(|joint| joint.bind).collect();
        let mut state = State::default();
        let mut pose = rest.clone();
        simulate(&joints, &chains, &mut pose, &mut state, None);
        let mut most = 0.0f32;
        for _ in 0..600 {
            pose.clone_from(&rest);
            simulate(&joints, &chains, &mut pose, &mut state, Some(1.0 / 60.0));
            most = most.max(pose[4].translation.x.abs());
        }
        most
    }

    #[test]
    fn a_chain_that_keeps_its_shape_adds_no_wag_of_its_own() {
        // A stiff spring, so the wag is what it aims at: the bends do not add the parents'
        // wag up again.
        let stiff = |shape| Settings {
            gravity: 0.0,
            stiffness: 1000.0,
            damping: 60.0,
            collide: false,
            shape,
            ..Settings::default()
        };
        let plain = wagging_tip(stiff(false));
        let shaped = wagging_tip(stiff(true));
        assert!(
            plain > 2.0 && (shaped - plain).abs() < plain * 0.2,
            "{plain} {shaped}"
        );
    }
}
