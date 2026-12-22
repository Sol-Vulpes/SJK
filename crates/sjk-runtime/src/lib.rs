//! Engine-native world and presentation state.
//!
//! This crate deliberately knows nothing about JKA entity numbers, snapshots,
//! BSP globals, or protocol limits. Compatibility layers translate external
//! state into these owned worlds.

use std::collections::BTreeMap;

mod pose;
pub use pose::{PoseAngleState, PoseState};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct WorldId(u64);

impl WorldId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct EntityId(u64);

impl EntityId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntityKind {
    Actor,
    Corpse,
    Item,
    Projectile,
    Mover,
    Effect,
    Other,
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Appearance {
    pub model: String,
    pub variant: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnimationTrackInput {
    pub clip: usize,
    pub revision: u64,
    /// Fixed-point playback multiplier where 1000 is normal speed.
    pub speed_milli: u16,
    /// Ghoul2 transition duration selected by the compatibility layer.
    pub blend_millis: u16,
    pub forced_frame: Option<usize>,
    /// Optional phase inherited from another synchronized bone track.
    pub resume_phase_millis: Option<i64>,
}

impl AnimationTrackInput {
    pub const fn normal(clip: usize, revision: u64) -> Self {
        Self {
            clip,
            revision,
            speed_milli: 1_000,
            blend_millis: 100,
            forced_frame: None,
            resume_phase_millis: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnimationTrackState {
    pub clip: usize,
    pub revision: u64,
    pub started_at_millis: i64,
    pub phase_millis: i64,
    pub speed_milli: u16,
    pub forced_frame: Option<usize>,
    pub transition: Option<AnimationTrackTransition>,
}

impl AnimationTrackState {
    pub fn elapsed_millis(self, time_millis: i64) -> i64 {
        self.phase_millis
            + (time_millis - self.started_at_millis).max(0) * i64::from(self.speed_milli) / 1_000
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnimationTrackTransition {
    pub clip: usize,
    pub revision: u64,
    pub started_at_millis: i64,
    pub phase_millis: i64,
    pub speed_milli: u16,
    pub forced_frame: Option<usize>,
    pub blend_started_at_millis: i64,
    pub blend_duration_millis: u16,
}

impl AnimationTrackTransition {
    /// Sample the outgoing track up to the blend boundary, then hold that pose.
    ///
    /// A renderer may present times before a future snapshot's transition has
    /// become current. Retaining the outgoing clock makes that delayed
    /// presentation continuous; clamping at `blend_started_at_millis` preserves
    /// the frozen-source-pose behavior used during the actual blend.
    pub fn elapsed_millis(self, time_millis: i64) -> i64 {
        let sample_time = time_millis.min(self.blend_started_at_millis);
        self.phase_millis
            + (sample_time - self.started_at_millis).max(0) * i64::from(self.speed_milli) / 1_000
    }

    /// Ghoul2 blend fraction at presentation time.
    ///
    /// `CG_SetLerpFrameAnimation` uses a zero-duration transition for death
    /// cuts. Those still retain the outgoing pose while presenting time before
    /// the future snapshot, then switch exactly at its timestamp.
    pub fn blend_fraction(self, time_millis: i64) -> f32 {
        if self.blend_duration_millis == 0 {
            return if time_millis < self.blend_started_at_millis {
                0.0
            } else {
                1.0
            };
        }
        ((time_millis - self.blend_started_at_millis).max(0) as f32
            / f32::from(self.blend_duration_millis))
        .clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnimationState {
    pub lower: AnimationTrackState,
    pub upper: AnimationTrackState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeldItemKind {
    EnergyBlade,
    Melee,
    Ranged,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HeldEquipment {
    /// The primary held item is not in the actor's hand.
    pub primary_in_flight: bool,
    pub kind: HeldItemKind,
    pub weapon: u8,
    pub active: bool,
    pub color: [u8; 3],
    /// Whether a second held item or secondary blade group is active.
    pub secondary_active: bool,
    /// Presentation color of a second held item.
    pub secondary_color: [u8; 3],
    /// Adapter-authored motion-trail duration; zero disables ordinary trails.
    pub trail_duration_millis: u16,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ItemState {
    pub dropped: bool,
    pub weapon: bool,
    pub powerup: bool,
    pub vertical_offset: i8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Transform {
    pub const IDENTITY: Self = Self {
        translation: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionSample {
    pub time_millis: i64,
    pub transform: Transform,
}

/// Motion samples each entity keeps, oldest first.
///
/// Presentation trails the newest sample by about one sample interval plus the
/// arrival jitter: stock's clock drifts back 2 ms whenever a frame came within 5 ms of
/// the newest snapshot (`CL_AdjustTimeDelta`, `cl_cgame.cpp`), so when a snapshot
/// arrives the drawn time is usually still short of the one before it. cgame then
/// still interpolates the two snapshots before it (`CG_ProcessSnapshots` keeps
/// `cg.snap`/`cg.nextSnap` from its snapshot queue). With only the newest two kept, such
/// frames held the older one and then caught up, so remote players stepped at the
/// snapshot rate (hub #261). Four cover a drawn time three intervals behind.
pub const MOTION_HISTORY: usize = 4;

/// The furthest an actor is drawn past its newest sample while led ([`World::lead_actors`]),
/// the same for every actor ([`SceneEntity::furthest_past_newest`]).
///
/// Long enough for Figo's 279 ms gap (a 254 ms ping) to be shown whole: at 100 ms
/// past the newest snapshot it showed barely half, and a lead past the reach held the
/// players there until each snapshot came.
pub const MAX_LEAD_PAST_NEWEST: i64 = 300;
/// A newest sample older than this behind the time drawn (before the lead) is not
/// extrapolated from: the actor stopped being sent (out of view), and holds where it was
/// last seen.
const STALE_AFTER: i64 = 150;
/// Two samples further apart than this give no speed to extrapolate with.
const LONGEST_GAP: i64 = 250;
/// Faster than this (units a millisecond) is a jump in place, not movement.
const FASTEST: f32 = 3.0;
/// How long a led actor takes to glide from where it was drawn to where a new sample
/// puts it, rather than jumping there in one frame (as `cg_errorDecay` does for the
/// player's own view).
pub const CORRECTION_MILLIS: i64 = 100;
/// A miss this large (units) is a teleport or a respawn, not a wrong guess: it is
/// jumped, not glided. A runner's guess carried the whole [`MAX_LEAD_PAST_NEWEST`]
/// past a sharp turn misses by more than 96 units, once the limit.
const LARGEST_GLIDE: f32 = 160.0;

/// How [`World::lead_actors`] draws other players ahead this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lead {
    /// How far ahead of the time asked, in milliseconds (0: as sent).
    pub millis: i64,
    /// The time this frame is drawn at: a correction glides from here.
    pub now_millis: i64,
    /// How fast an actor in the air falls, in units a second squared (`g_gravity`).
    pub gravity: f32,
}

/// What stands in the way of an actor on the ground carried on past its newest sample,
/// as the viewer traced it ([`World::set_way`]): in milliseconds past that sample.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Way {
    /// A wall, or something too high to step onto: it goes no further than this.
    pub blocked_after: Option<i64>,
    /// A step or a kerb it steps onto: from this on it stands at least this high.
    pub step: Option<(i64, f32)>,
}

/// The guess past the newest sample that a led actor is drawn by: from where and when,
/// at what velocity, falling or not, and for how long at most.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Guess {
    origin: [f32; 3],
    from_millis: i64,
    velocity: [f32; 3],
    airborne: bool,
    gravity: f32,
    furthest: i64,
    /// Past its start by more than this (the lead plus [`STALE_AFTER`]) it holds.
    stale_past: i64,
    /// In the air it falls no lower than this ([`World::set_floor`]).
    floor: Option<f32>,
    /// On the ground, what stands in its way ([`World::set_way`]).
    way: Way,
}

impl Guess {
    /// Where it puts the actor at `time_millis`: held before its start and once stale.
    fn at(&self, time_millis: i64) -> [f32; 3] {
        let past = time_millis - self.from_millis;
        if past <= 0 || past > self.stale_past {
            return self.origin;
        }
        let carried = past.min(self.furthest);
        let moved = match self.way.blocked_after {
            Some(blocked) if !self.airborne => carried.min(blocked),
            _ => carried,
        };
        let seconds = moved as f32 / 1000.0;
        let mut at: [f32; 3] =
            std::array::from_fn(|axis| self.origin[axis] + self.velocity[axis] * seconds);
        if self.airborne {
            at[2] -= 0.5 * self.gravity * seconds * seconds;
            if let Some(floor) = self.floor {
                at[2] = at[2].max(floor);
            }
        } else if let Some((after, height)) = self.way.step
            && carried >= after
        {
            at[2] = at[2].max(height);
        }
        at
    }
}

/// A guess a new sample proved wrong, glided away over [`CORRECTION_MILLIS`].
#[derive(Clone, Copy, Debug, PartialEq)]
struct Correction {
    /// The guess the actor was drawn by before the sample came; `None` for a glide
    /// from one lead to another ([`World::lead_actors`]), anchored from the start.
    guess: Option<Guess>,
    /// The led time it glides from and the offset drawn then; set by the first
    /// [`World::lead_actors`] after the sample came.
    anchor: Option<(i64, [f32; 3])>,
}

impl Correction {
    /// What is left of it at the led time `time_millis`.
    fn at(&self, time_millis: i64) -> [f32; 3] {
        let Some((start, offset)) = self.anchor else {
            return [0.0; 3];
        };
        let left = 1.0 - (time_millis - start).max(0) as f32 / CORRECTION_MILLIS as f32;
        offset.map(|axis| axis * left.clamp(0.0, 1.0))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneEntity {
    pub id: EntityId,
    pub kind: EntityKind,
    motion_revision: u64,
    motion_discontinuity_at_millis: Option<i64>,
    appearance: Option<Appearance>,
    animation: Option<AnimationState>,
    equipment: Option<HeldEquipment>,
    item: Option<ItemState>,
    /// Per-entity RGBA modulation applied by materials that opt into entity
    /// colour; `[255; 4]` is the neutral default.
    color: [u8; 4],
    /// Whether the entity drops a ground-contact shadow; adapters clear it
    /// for states the game hides (dead, cloaked, mounted).
    ground_shadow: bool,
    /// The newest [`MOTION_HISTORY`] samples, oldest first; the last is the current one.
    samples: [MotionSample; MOTION_HISTORY],
    /// The pose given with each sample ([`World::set_pose`]).
    poses: [Option<PoseState>; MOTION_HISTORY],
    /// Whether each sample must not be reached by interpolating from the one before.
    breaks: [bool; MOTION_HISTORY],
    /// How far ahead of the asked time it is drawn ([`World::lead_actors`]); 0 for none.
    lead_millis: i64,
    /// How fast it falls while in the air ([`Lead::gravity`]).
    gravity: f32,
    /// The correction gliding now, and one a new sample brought, waiting for its start.
    correction: Option<Correction>,
    pending_correction: Option<Correction>,
    /// The floor under its fall from the newest sample at that time, once the viewer
    /// has looked ([`World::set_floor`]): a guess in the air lands on it.
    floor: Option<(i64, Option<f32>)>,
    /// What stands in its way on the ground from the newest sample at that time, once
    /// the viewer has looked ([`World::set_way`]).
    way: Option<(i64, Way)>,
    /// Whether [`World::lead_actors`] has set its lead yet: a new one is not glided.
    lead_set: bool,
}

/// The samples a time falls between: `(earlier, later, fraction)`.
type Bracket = (usize, usize, f32);

const NEWEST: usize = MOTION_HISTORY - 1;

impl SceneEntity {
    fn new(id: EntityId, kind: EntityKind, sample: MotionSample) -> Self {
        Self {
            id,
            kind,
            motion_revision: 0,
            motion_discontinuity_at_millis: None,
            appearance: None,
            animation: None,
            equipment: None,
            item: None,
            color: [u8::MAX; 4],
            ground_shadow: true,
            samples: [sample; MOTION_HISTORY],
            poses: [None; MOTION_HISTORY],
            breaks: [false; MOTION_HISTORY],
            lead_millis: 0,
            gravity: 0.0,
            correction: None,
            pending_correction: None,
            floor: None,
            way: None,
            lead_set: false,
        }
    }

    /// The time drawn for `time_millis`: later by the lead, if any.
    fn led(&self, time_millis: i64) -> i64 {
        time_millis.saturating_add(self.lead_millis)
    }

    /// How far ahead of the asked time it is drawn, in milliseconds.
    pub fn lead_millis(&self) -> i64 {
        self.lead_millis
    }

    /// How far past the newest sample it is carried on (milliseconds): the same
    /// [`MAX_LEAD_PAST_NEWEST`] for every actor. Cut for one whose guesses missed (a
    /// duellist turning all the time), and the lead fitted under it, the player sped
    /// up and slowed down as it changed, or jumped with each miss. Figo's first test
    /// client, whose reach and lead never changed, showed neither.
    pub fn furthest_past_newest(&self) -> i64 {
        MAX_LEAD_PAST_NEWEST
    }

    pub fn current(&self) -> MotionSample {
        self.samples[NEWEST]
    }

    /// The kept samples `time_millis` falls between, as cgame's `cg.snap` and
    /// `cg.nextSnap`: past the newest it holds the newest, before the oldest the
    /// oldest, and across a discontinuity the sample before it.
    fn bracket(&self, time_millis: i64) -> Bracket {
        if time_millis >= self.samples[NEWEST].time_millis {
            return (NEWEST, NEWEST, 0.0);
        }
        for later in (1..MOTION_HISTORY).rev() {
            let earlier = later - 1;
            let (start, end) = (
                self.samples[earlier].time_millis,
                self.samples[later].time_millis,
            );
            if time_millis >= start && end > start {
                if self.breaks[later] {
                    return (earlier, earlier, 0.0);
                }
                let fraction = (time_millis - start) as f32 / (end - start) as f32;
                return (earlier, later, fraction.clamp(0.0, 1.0));
            }
        }
        (0, 0, 0.0)
    }

    /// Monotonic revision changed when motion must not interpolate from its
    /// previous sample (for example, a portal or retained-world handoff).
    pub fn motion_revision(&self) -> u64 {
        self.motion_revision
    }

    /// Revision of the motion sample actually visible at `time_millis`.
    pub fn sampled_motion_revision(&self, time_millis: i64) -> u64 {
        let time_millis = self.led(time_millis);
        if self
            .motion_discontinuity_at_millis
            .is_some_and(|boundary| time_millis < boundary)
        {
            self.motion_revision.wrapping_sub(1)
        } else {
            self.motion_revision
        }
    }

    pub fn appearance(&self) -> Option<&Appearance> {
        self.appearance.as_ref()
    }

    pub fn animation(&self) -> Option<AnimationState> {
        self.animation
    }

    pub fn equipment(&self) -> Option<HeldEquipment> {
        self.equipment
    }

    pub fn pose(&self) -> Option<PoseState> {
        self.poses[NEWEST]
    }

    /// Sample adapter-owned pose inputs on the same snapshot interval as the
    /// entity transform. Angles use Quake's shortest-arc `LerpAngle`; discrete
    /// state is the later sample's of the interval drawn, as cgame keeps one
    /// snapshot's `currentState` beside `cent->lerpAngles`.
    pub fn sample_pose(&self, time_millis: i64) -> Option<PoseState> {
        let time_millis = self.led(time_millis);
        let newest = self.poses[NEWEST]?;
        let (earlier, later, fraction) = self.bracket(time_millis);
        let current = self.poses[later].unwrap_or(newest);
        if earlier == later {
            return Some(current);
        }
        let previous = self.poses[earlier].unwrap_or(current);
        Some(PoseState {
            view_angles_degrees: std::array::from_fn(|axis| {
                lerp_angle(
                    previous.view_angles_degrees[axis],
                    current.view_angles_degrees[axis],
                    fraction,
                )
            }),
            ..current
        })
    }

    pub fn item(&self) -> Option<ItemState> {
        self.item
    }

    /// Per-entity RGBA modulation consumed by entity-coloured material stages.
    pub fn color(&self) -> [u8; 4] {
        self.color
    }

    /// Whether the presentation should drop a ground-contact shadow.
    pub fn ground_shadow(&self) -> bool {
        self.ground_shadow
    }

    /// Where it is drawn at `time_millis`: between the samples around it, as cgame; led
    /// ([`World::lead_actors`]) past the newest, carried on at its velocity for at most
    /// [`Self::furthest_past_newest`], as `cg_smoothClients` extrapolates
    /// (`BG_EvaluateTrajectory` past the snapshot), and a wrong guess glided away.
    pub fn sample(&self, time_millis: i64) -> Transform {
        let time_millis = self.led(time_millis);
        let mut transform = self.sampled(time_millis);
        if let Some(correction) = &self.correction {
            let offset = correction.at(time_millis);
            for (axis, value) in transform.translation.iter_mut().enumerate() {
                *value += offset[axis];
            }
        }
        transform
    }

    /// Where the samples put it at `time_millis` itself (no lead added, no glide);
    /// [`Self::sample`] reads it at the led time. Past the newest it is carried on only
    /// while led. The high ping helper asks where a shooter stood when a missile set off.
    pub fn sampled(&self, time_millis: i64) -> Transform {
        if self.lead_millis > 0
            && let Some(ahead) = self.extrapolated(time_millis, self.furthest_past_newest())
        {
            return ahead;
        }
        let (earlier, later, fraction) = self.bracket(time_millis);
        if earlier == later {
            return self.samples[earlier].transform;
        }
        interpolate_transform(
            self.samples[earlier].transform,
            self.samples[later].transform,
            fraction,
        )
    }

    /// The led position past the newest sample, carried on for at most `furthest`.
    fn extrapolated(&self, time_millis: i64, furthest: i64) -> Option<Transform> {
        let past = time_millis - self.samples[NEWEST].time_millis;
        if past <= 0 || past - self.lead_millis > STALE_AFTER {
            return None;
        }
        let guess = self.guess(furthest)?;
        Some(Transform {
            translation: guess.at(time_millis),
            ..self.samples[NEWEST].transform
        })
    }

    /// How it is carried on past the newest sample, if that can be told: the newest two
    /// are continuous, close in time and a believable speed apart. The velocity is the
    /// one the server sent with the newest sample (`trDelta`, which `cg_smoothClients`
    /// carries on), which already has a turn the newest two only average; in the air it
    /// falls (`TR_GRAVITY`). Without one, the newest two's.
    fn guess(&self, furthest: i64) -> Option<Guess> {
        let newest = self.samples[NEWEST];
        if self.breaks[NEWEST] {
            return None;
        }
        let before = self.samples[NEWEST - 1];
        let gap = newest.time_millis - before.time_millis;
        if gap <= 0 || gap > LONGEST_GAP {
            return None;
        }
        let step: [f32; 3] = std::array::from_fn(|axis| {
            newest.transform.translation[axis] - before.transform.translation[axis]
        });
        let length = step.iter().map(|value| value * value).sum::<f32>().sqrt();
        if length / gap as f32 > FASTEST {
            return None;
        }
        let averaged = step.map(|axis| axis * 1000.0 / gap as f32);
        // A server that sends velocities (either of the newest two poses has one) is
        // believed when it sends none: the player stopped. Carried on at the newest
        // two's average instead, a player who stopped ran on past where they stood and
        // glided back, a bounce at every stop.
        let sends = |pose: Option<PoseState>| {
            pose.is_some_and(|pose| pose.velocity.iter().any(|axis| *axis != 0.0))
        };
        let (velocity, airborne) = match self.poses[NEWEST] {
            Some(pose) if sends(self.poses[NEWEST]) || sends(self.poses[NEWEST - 1]) => {
                (pose.velocity, !pose.grounded)
            }
            Some(pose) => (averaged, !pose.grounded && averaged[2] != 0.0),
            None => (averaged, false),
        };
        // In the air on both samples, it falls as fast as it was seen to, never faster
        // than gravity nor upwards: a jetpack or water holds a player up, and pulled
        // down by gravity each guess sank and glided back. Just off the ground (or
        // with no earlier pose), gravity.
        let gravity = match (self.poses[NEWEST - 1], self.poses[NEWEST]) {
            (Some(before), Some(now)) if !before.grounded && !now.grounded => {
                let seen = (before.velocity[2] - now.velocity[2]) * 1000.0 / gap as f32;
                seen.clamp(0.0, self.gravity)
            }
            _ => self.gravity,
        };
        Some(Guess {
            origin: newest.transform.translation,
            from_millis: newest.time_millis,
            velocity,
            airborne,
            gravity,
            furthest: furthest.max(0),
            stale_past: STALE_AFTER.saturating_add(self.lead_millis),
            floor: self
                .floor
                .filter(|(time, _)| *time == newest.time_millis)
                .and_then(|(_, floor)| floor),
            way: self
                .way
                .filter(|(time, _)| *time == newest.time_millis)
                .map(|(_, way)| way)
                .unwrap_or_default(),
        })
    }

    /// A guess on the ground, moving, with its way not looked at yet for its newest
    /// sample: its start, the newest sample's time, where it ends the full reach on,
    /// and that reach (milliseconds). The viewer traces the map between them and sets
    /// what it finds with [`World::set_way`]. Without it a player who stopped at a
    /// wall or stepped onto a kerb was carried on into it, and pulled back when the
    /// next sample came (testers: players jumped back stepping onto a ledge).
    pub fn unchecked_walk(&self) -> Option<([f32; 3], i64, [f32; 3], i64)> {
        let newest = self.samples[NEWEST].time_millis;
        if self.way.is_some_and(|(time, _)| time == newest) {
            return None;
        }
        let guess = self.guess(self.furthest_past_newest())?;
        if guess.airborne || guess.velocity[0].hypot(guess.velocity[1]) < 1.0 {
            return None;
        }
        let seconds = guess.furthest as f32 / 1000.0;
        let end = std::array::from_fn(|axis| guess.origin[axis] + guess.velocity[axis] * seconds);
        Some((guess.origin, newest, end, guess.furthest))
    }

    /// A guess in the air with no floor looked up yet for its newest sample: its start,
    /// the newest sample's time and where it ends, the full reach on. The viewer traces
    /// the map between them and sets what it finds with [`World::set_floor`]; without
    /// it a player landing is drawn sinking into the ground until the sample that
    /// shows the landing comes.
    pub fn unfloored_fall(&self) -> Option<([f32; 3], i64, [f32; 3])> {
        let newest = self.samples[NEWEST].time_millis;
        if self.floor.is_some_and(|(time, _)| time == newest) {
            return None;
        }
        let guess = self.guess(self.furthest_past_newest())?;
        guess
            .airborne
            .then(|| (guess.origin, newest, guess.at(newest + guess.furthest)))
    }

    /// Weigh a new sample against the guess drawn before it came: the actor glides from
    /// the guess.
    fn weigh_guess(&mut self, sample: &MotionSample) {
        let length = |guess: Guess| {
            let at = guess.at(sample.time_millis);
            (0..3)
                .map(|axis| (at[axis] - sample.transform.translation[axis]).powi(2))
                .sum::<f32>()
                .sqrt()
        };
        // The guess drawn. Several samples in one frame: the one drawn is from before
        // the first, which a later one is weighed against too; the ones between were
        // never drawn.
        let drawn = match self.pending_correction {
            Some(pending) => pending.guess,
            None => self.guess(self.furthest_past_newest()),
        };
        self.pending_correction =
            drawn
                .filter(|guess| length(*guess) <= LARGEST_GLIDE)
                .map(|guess| Correction {
                    guess: Some(guess),
                    anchor: None,
                });
        if self.pending_correction.is_none() {
            // A teleport, or nothing to guess from: drawn where the samples are.
            self.correction = None;
        }
    }

    /// Lead it `led` milliseconds from now on, gliding from where it was drawn at
    /// `now_millis` to where the new lead puts it rather than jumping there; a jump as
    /// long as a teleport is not glided.
    fn switch_lead(&mut self, led: i64, now_millis: i64) {
        let was = self.sample(now_millis).translation;
        self.lead_millis = led;
        self.pending_correction = None;
        self.correction = None;
        let time_millis = self.led(now_millis);
        let now = self.sampled(time_millis).translation;
        let offset: [f32; 3] = std::array::from_fn(|axis| was[axis] - now[axis]);
        let length = offset.iter().map(|axis| axis * axis).sum::<f32>().sqrt();
        if length > 0.0 && length <= LARGEST_GLIDE {
            self.correction = Some(Correction {
                guess: None,
                anchor: Some((time_millis, offset)),
            });
        }
    }

    /// Start gliding at this frame's led time `time_millis` from where the actor was
    /// drawn before the new sample came (its guess, plus what was left of the glide
    /// before) to where the samples now put it.
    fn start_correction(&mut self, time_millis: i64) {
        let Some(mut pending) = self.pending_correction.take() else {
            return;
        };
        let Some(guess) = pending.guess else {
            return;
        };
        let left = self
            .correction
            .as_ref()
            .map_or([0.0; 3], |correction| correction.at(time_millis));
        let offset = if time_millis <= guess.from_millis {
            // Still drawn between older samples, which the new one does not change.
            left
        } else {
            let was = guess.at(time_millis);
            let now = self.sampled(time_millis).translation;
            std::array::from_fn(|axis| was[axis] + left[axis] - now[axis])
        };
        pending.anchor = Some((time_millis, offset));
        self.correction = Some(pending);
    }

    /// Append a sample (or replace the newest at the same time). A `discontinuous`
    /// sample is never interpolated into. The newest pose carries over until
    /// [`World::set_pose`] gives the new sample its own.
    fn push(&mut self, sample: MotionSample, discontinuous: bool) -> bool {
        let newest = self.samples[NEWEST].time_millis;
        if sample.time_millis < newest {
            return false;
        }
        if sample.time_millis > newest {
            if self.lead_millis > 0 && !discontinuous {
                self.weigh_guess(&sample);
            } else {
                // A glide from a lead switched off still fades; a jump ends it.
                self.pending_correction = None;
                if discontinuous {
                    self.correction = None;
                }
            }
            self.samples.rotate_left(1);
            self.poses.rotate_left(1);
            self.breaks.rotate_left(1);
            self.poses[NEWEST] = self.poses[NEWEST - 1];
            self.breaks[NEWEST] = false;
        }
        self.samples[NEWEST] = sample;
        self.breaks[NEWEST] |= discontinuous;
        true
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct World {
    id: WorldId,
    entities: BTreeMap<EntityId, SceneEntity>,
    /// Whether the last [`Self::lead_actors`] led anyone: only then is an actor's lead
    /// switching on or off glided, not when the helper itself is switched.
    leading: bool,
}

impl World {
    pub fn new(id: WorldId) -> Self {
        Self {
            id,
            entities: BTreeMap::new(),
            leading: false,
        }
    }

    pub fn id(&self) -> WorldId {
        self.id
    }

    pub fn entities(&self) -> impl Iterator<Item = &SceneEntity> {
        self.entities.values()
    }

    pub fn entity(&self, id: EntityId) -> Option<&SceneEntity> {
        self.entities.get(&id)
    }

    /// Draw every actor but those `exempt` [`Lead::millis`] ahead of the time asked (0:
    /// as sent): the high ping helper's view of other players nearer to where the server
    /// has them by the time the player's own commands reach it. A sample that proves a
    /// guess wrong is glided to from [`Lead::now_millis`]. Every other kind is drawn as
    /// sent.
    ///
    /// While others stay led, an actor whose own lead is switched on or off (a player
    /// stepping onto or off a lift) glides from where it was drawn over
    /// [`CORRECTION_MILLIS`] instead of jumping the whole lead; switched each snapshot
    /// (two players pressed together, one now and then on the other), the jumps showed
    /// as both trembling. A new actor, and every one when the helper itself is
    /// switched, takes its place at once.
    pub fn lead_actors(&mut self, lead: Lead, exempt: &[EntityId]) {
        let lead_millis = lead.millis.max(0);
        let glide = self.leading && lead_millis > 0;
        self.leading = lead_millis > 0;
        for entity in self.entities.values_mut() {
            let led = if lead_millis > 0
                && entity.kind == EntityKind::Actor
                && !exempt.contains(&entity.id)
            {
                lead_millis
            } else {
                0
            };
            entity.gravity = lead.gravity;
            if (led == 0) != (entity.lead_millis == 0) {
                if glide && entity.lead_set {
                    entity.switch_lead(led, lead.now_millis);
                } else {
                    entity.correction = None;
                    entity.pending_correction = None;
                }
            }
            entity.lead_set = true;
            entity.lead_millis = led;
            if led == 0 {
                entity.pending_correction = None;
            } else {
                entity.start_correction(lead.now_millis.saturating_add(led));
            }
        }
    }

    pub fn upsert(&mut self, id: EntityId, kind: EntityKind, sample: MotionSample) -> bool {
        if let Some(entity) = self.entities.get_mut(&id) {
            entity.kind = kind;
            return entity.push(sample, false);
        }
        self.entities.insert(id, SceneEntity::new(id, kind, sample));
        true
    }

    /// Insert a motion sample that is intentionally discontinuous.
    ///
    /// Consumers retain the old endpoint before `sample`'s timestamp and see
    /// the new endpoint at it, rather than gliding across the discontinuity.
    pub fn upsert_discontinuous(
        &mut self,
        id: EntityId,
        kind: EntityKind,
        sample: MotionSample,
    ) -> bool {
        if let Some(entity) = self.entities.get_mut(&id) {
            if !entity.push(sample, true) {
                return false;
            }
            entity.kind = kind;
            entity.motion_revision = entity.motion_revision.wrapping_add(1);
            entity.motion_discontinuity_at_millis = Some(sample.time_millis);
            return true;
        }
        self.upsert(id, kind, sample)
    }

    pub fn remove(&mut self, id: EntityId) -> Option<SceneEntity> {
        self.entities.remove(&id)
    }

    pub fn set_appearance(&mut self, id: EntityId, appearance: Option<Appearance>) -> bool {
        let Some(entity) = self.entities.get_mut(&id) else {
            return false;
        };
        entity.appearance = appearance;
        true
    }

    pub fn set_animation(
        &mut self,
        id: EntityId,
        lower: AnimationTrackInput,
        upper: AnimationTrackInput,
        time_millis: i64,
    ) -> bool {
        let Some(entity) = self.entities.get_mut(&id) else {
            return false;
        };
        let update_track = |current: Option<AnimationTrackState>, input: AnimationTrackInput| {
            if let Some(mut current) = current
                && current.clip == input.clip
                && current.revision == input.revision
                && current.forced_frame == input.forced_frame
            {
                if current.speed_milli != input.speed_milli {
                    current.phase_millis = current.elapsed_millis(time_millis);
                    current.started_at_millis = time_millis;
                    current.speed_milli = input.speed_milli;
                    current.transition = None;
                }
                return current;
            }
            AnimationTrackState {
                clip: input.clip,
                revision: input.revision,
                started_at_millis: time_millis,
                phase_millis: input.resume_phase_millis.unwrap_or(0),
                speed_milli: input.speed_milli,
                forced_frame: input.forced_frame,
                transition: current.map(|previous| AnimationTrackTransition {
                    clip: previous.clip,
                    revision: previous.revision,
                    started_at_millis: previous.started_at_millis,
                    phase_millis: previous.phase_millis,
                    speed_milli: previous.speed_milli,
                    forced_frame: previous.forced_frame,
                    blend_started_at_millis: time_millis,
                    blend_duration_millis: input.blend_millis,
                }),
            }
        };
        let current = entity.animation;
        entity.animation = Some(AnimationState {
            lower: update_track(current.map(|state| state.lower), lower),
            upper: update_track(current.map(|state| state.upper), upper),
        });
        true
    }

    /// The floor under the fall from `id`'s sample at `time_millis` ([`SceneEntity::unfloored_fall`]):
    /// `None` when nothing is under it within the reach.
    pub fn set_floor(&mut self, id: EntityId, time_millis: i64, floor: Option<f32>) {
        if let Some(entity) = self.entities.get_mut(&id) {
            entity.floor = Some((time_millis, floor));
        }
    }

    /// What stands in the way of `id`'s walk from its sample at `time_millis`
    /// ([`SceneEntity::unchecked_walk`]).
    pub fn set_way(&mut self, id: EntityId, time_millis: i64, way: Way) {
        if let Some(entity) = self.entities.get_mut(&id) {
            entity.way = Some((time_millis, way));
        }
    }

    pub fn set_pose(&mut self, id: EntityId, pose: Option<PoseState>) -> bool {
        let Some(entity) = self.entities.get_mut(&id) else {
            return false;
        };
        if entity.poses[NEWEST].is_none() {
            // The first pose stands for the samples before it too.
            entity.poses = [pose; MOTION_HISTORY];
        }
        entity.poses[NEWEST] = pose;
        true
    }

    pub fn set_equipment(&mut self, id: EntityId, equipment: Option<HeldEquipment>) -> bool {
        let Some(entity) = self.entities.get_mut(&id) else {
            return false;
        };
        entity.equipment = equipment;
        true
    }

    /// Set the per-entity RGBA modulation; returns `false` for unknown ids.
    pub fn set_color(&mut self, id: EntityId, color: [u8; 4]) -> bool {
        let Some(entity) = self.entities.get_mut(&id) else {
            return false;
        };
        entity.color = color;
        true
    }

    pub fn set_item(&mut self, id: EntityId, item: Option<ItemState>) -> bool {
        let Some(entity) = self.entities.get_mut(&id) else {
            return false;
        };
        entity.item = item;
        true
    }

    pub fn set_ground_shadow(&mut self, id: EntityId, ground_shadow: bool) -> bool {
        let Some(entity) = self.entities.get_mut(&id) else {
            return false;
        };
        entity.ground_shadow = ground_shadow;
        true
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldSet {
    worlds: BTreeMap<WorldId, World>,
    foreground: Option<WorldId>,
}

impl WorldSet {
    pub fn insert(&mut self, world: World) -> Option<World> {
        self.worlds.insert(world.id(), world)
    }

    pub fn world(&self, id: WorldId) -> Option<&World> {
        self.worlds.get(&id)
    }

    pub fn world_mut(&mut self, id: WorldId) -> Option<&mut World> {
        self.worlds.get_mut(&id)
    }

    pub fn set_foreground(&mut self, id: WorldId) -> bool {
        if !self.worlds.contains_key(&id) {
            return false;
        }
        self.foreground = Some(id);
        true
    }

    pub fn foreground(&self) -> Option<&World> {
        self.foreground.and_then(|id| self.worlds.get(&id))
    }

    pub fn remove(&mut self, id: WorldId) -> Option<World> {
        if self.foreground == Some(id) {
            self.foreground = None;
        }
        self.worlds.remove(&id)
    }
}

fn interpolate_transform(start: Transform, end: Transform, fraction: f32) -> Transform {
    Transform {
        translation: lerp_array(start.translation, end.translation, fraction),
        rotation: normalized_lerp_quaternion(start.rotation, end.rotation, fraction),
        scale: lerp_array(start.scale, end.scale, fraction),
    }
}

fn lerp_array<const N: usize>(start: [f32; N], end: [f32; N], fraction: f32) -> [f32; N] {
    std::array::from_fn(|axis| start[axis] + (end[axis] - start[axis]) * fraction)
}

fn lerp_angle(start: f32, end: f32, fraction: f32) -> f32 {
    let delta = (end - start + 180.0).rem_euclid(360.0) - 180.0;
    start + fraction * delta
}

fn normalized_lerp_quaternion(start: [f32; 4], mut end: [f32; 4], fraction: f32) -> [f32; 4] {
    if start
        .iter()
        .zip(end)
        .map(|(left, right)| left * right)
        .sum::<f32>()
        < 0.0
    {
        end = end.map(|component| -component);
    }
    let interpolated = lerp_array(start, end, fraction);
    let length = interpolated
        .iter()
        .map(|value| value * value)
        .sum::<f32>()
        .sqrt();
    if length <= f32::EPSILON {
        Transform::IDENTITY.rotation
    } else {
        interpolated.map(|component| component / length)
    }
}

#[cfg(test)]
mod motion_history_tests {
    use super::*;

    /// The high ping helper's lead: within the samples it reads them, past the newest it
    /// carries the newest two's speed on for at most `MAX_LEAD_PAST_NEWEST`, and only
    /// for actors not exempted.
    #[test]
    fn a_led_actor_is_drawn_ahead_and_carried_on_past_the_newest() {
        let mut world = World::new(WorldId::new(1));
        let (runner, own, mover) = (EntityId::new(2), EntityId::new(1), EntityId::new(3));
        for (time, x) in [(1_000, 0.0), (1_033, 10.0), (1_066, 20.0), (1_099, 30.0)] {
            world.upsert(runner, EntityKind::Actor, at(time, x));
            world.upsert(own, EntityKind::Actor, at(time, x));
            world.upsert(mover, EntityKind::Mover, at(time, x));
        }
        let x = |world: &World, id, time| world.entity(id).unwrap().sample(time).translation[0];
        assert_eq!(x(&world, runner, 1_066), 20.0, "no lead: as sent");
        world.lead_actors(lead(33, 0), &[own]);
        assert_eq!(x(&world, runner, 1_033), 20.0, "a sample later");
        assert!((x(&world, runner, 1_066) - 30.0).abs() < 1e-4);
        // Past the newest: on at 10 units every 33 ms.
        assert!((x(&world, runner, 1_099) - 40.0).abs() < 1e-3);
        // At most `MAX_LEAD_PAST_NEWEST` past it.
        world.lead_actors(lead(MAX_LEAD_PAST_NEWEST, 0), &[own]);
        let furthest = 30.0 + 10.0 * MAX_LEAD_PAST_NEWEST as f32 / 33.0;
        assert!((x(&world, runner, 1_099 + 100) - furthest).abs() < 1e-3);
        world.lead_actors(lead(33, 0), &[own]);
        // Not sent for long: held where it was last seen.
        assert_eq!(x(&world, runner, 1_099 + 400), 30.0);
        // The exempt and other kinds are drawn as sent.
        assert_eq!(x(&world, own, 1_066), 20.0);
        assert_eq!(x(&world, mover, 1_066), 20.0);
        // Back to no lead.
        world.lead_actors(Lead::default(), &[]);
        assert_eq!(x(&world, runner, 1_066), 20.0);
    }

    /// A jump in place (a teleport not marked so) or a discontinuity is not carried on.
    #[test]
    fn a_jump_is_not_extrapolated() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(2);
        world.upsert(id, EntityKind::Actor, at(1_000, 0.0));
        world.upsert(id, EntityKind::Actor, at(1_033, 500.0));
        world.lead_actors(lead(50, 0), &[]);
        assert_eq!(
            world.entity(id).unwrap().sample(1_033).translation[0],
            500.0
        );
        world.upsert(id, EntityKind::Actor, at(1_066, 510.0));
        world.upsert_discontinuous(id, EntityKind::Actor, at(1_099, 0.0));
        world.lead_actors(lead(50, 0), &[]);
        assert_eq!(world.entity(id).unwrap().sample(1_099).translation[0], 0.0);
    }

    /// The velocity the server sent is carried on, not the newest two's average: a
    /// player who has just turned is drawn going the new way.
    #[test]
    fn the_sent_velocity_is_carried_on() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(2);
        world.upsert(id, EntityKind::Actor, at(1_000, 0.0));
        world.upsert(id, EntityKind::Actor, at(1_033, 10.0));
        world.set_pose(id, moving([0.0, 300.0, 0.0], true));
        world.lead_actors(lead(50, 1_000), &[]);
        let drawn = world.entity(id).unwrap().sample(1_033).translation;
        // 50 ms at 300 units a second sideways; none further along x.
        assert!((drawn[0] - 10.0).abs() < 1e-3, "{drawn:?}");
        assert!((drawn[1] - 15.0).abs() < 1e-3, "{drawn:?}");
    }

    /// In the air the guess falls (`TR_GRAVITY`); on the ground it does not.
    #[test]
    fn an_actor_in_the_air_falls_on_the_ground_not() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(2);
        world.upsert(id, EntityKind::Actor, at(1_000, 0.0));
        // Just off the ground: gravity.
        world.set_pose(id, moving([300.0, 0.0, 0.0], true));
        world.upsert(id, EntityKind::Actor, at(1_033, 10.0));
        for (grounded, fall) in [(false, 1.0), (true, 0.0)] {
            world.set_pose(id, moving([300.0, 0.0, 0.0], grounded));
            world.lead_actors(lead(50, 1_000), &[]);
            let z = world.entity(id).unwrap().sample(1_033).translation[2];
            // 800 units a second squared for 50 ms: half of 800 times 0.05 squared.
            assert!((z + fall).abs() < 1e-3, "grounded {grounded}: {z}");
        }
    }

    /// A player held up in the air (a jetpack, water) is not pulled down: it falls only
    /// as fast as it was seen to, at most at gravity.
    #[test]
    fn a_hovering_actor_does_not_fall() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(2);
        world.upsert(id, EntityKind::Actor, at(1_000, 0.0));
        world.set_pose(id, moving([300.0, 0.0, 0.0], false));
        world.upsert(id, EntityKind::Actor, at(1_025, 7.5));
        world.set_pose(id, moving([300.0, 0.0, 0.0], false));
        world.lead_actors(lead(50, 1_000), &[]);
        let z = |world: &World, time| world.entity(id).unwrap().sample(time).translation[2];
        assert!(
            z(&world, 1_025).abs() < 1e-3,
            "hovering: {}",
            z(&world, 1_025)
        );
        // Now losing 20 units a second in 25 ms: 800 a second squared, a fall.
        world.upsert(id, EntityKind::Actor, at(1_050, 15.0));
        world.set_pose(id, moving([300.0, 0.0, -20.0], false));
        world.lead_actors(lead(50, 1_000), &[]);
        let fell = world.entity(id).unwrap().sampled(1_100).translation[2];
        // 20 units a second for 50 ms, and half of 800 times 0.05 squared.
        assert!((fell + 2.0).abs() < 1e-3, "{fell}");
    }

    /// Toad's test: a player landing from a jump sank into the ground until the
    /// landing came. With the floor set the guess falls no lower than it.
    #[test]
    fn a_falling_actor_lands_on_the_floor() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(2);
        world.upsert(id, EntityKind::Actor, at(1_000, 0.0));
        world.set_pose(id, moving([300.0, 0.0, 0.0], true));
        world.upsert(id, EntityKind::Actor, at(1_033, 10.0));
        world.set_pose(id, moving([300.0, 0.0, -400.0], false));
        world.lead_actors(lead(150, 1_000), &[]);
        let z = |world: &World| world.entity(id).unwrap().sample(1_033).translation[2];
        assert!(
            z(&world) < -60.0,
            "unfloored it falls through: {}",
            z(&world)
        );
        let (start, time, end) = world.entity(id).unwrap().unfloored_fall().unwrap();
        assert_eq!((start[2], time), (0.0, 1_033));
        assert!(end[2] < -60.0);
        world.set_floor(id, time, Some(-20.0));
        assert_eq!(z(&world), -20.0);
        assert!(
            world.entity(id).unwrap().unfloored_fall().is_none(),
            "looked up once"
        );
        // A new sample needs its own floor.
        world.upsert(id, EntityKind::Actor, at(1_066, 20.0));
        assert!(world.entity(id).unwrap().unfloored_fall().is_some());
    }

    /// Testers: a player stepping onto a ledge jumped back. Carried on past the newest
    /// sample, a walk stops at what blocks it and steps up onto a kerb, once the
    /// viewer has traced its way.
    #[test]
    fn a_walk_stops_at_a_wall_and_steps_onto_a_kerb() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(2);
        world.upsert(id, EntityKind::Actor, at(1_000, 0.0));
        world.set_pose(id, moving([300.0, 0.0, 0.0], true));
        world.upsert(id, EntityKind::Actor, at(1_033, 10.0));
        world.set_pose(id, moving([300.0, 0.0, 0.0], true));
        world.lead_actors(lead(200, 1_000), &[]);
        let drawn = |world: &World| world.entity(id).unwrap().sample(1_033).translation;
        assert!((drawn(&world)[0] - 70.0).abs() < 1e-3, "unchecked: on");
        let (start, time, end, reach) = world.entity(id).unwrap().unchecked_walk().unwrap();
        assert_eq!((start[0], time, reach), (10.0, 1_033, MAX_LEAD_PAST_NEWEST));
        assert!((end[0] - (10.0 + 0.3 * MAX_LEAD_PAST_NEWEST as f32)).abs() < 1e-3);
        // A wall 30 units on: it stops there.
        world.set_way(
            id,
            time,
            Way {
                blocked_after: Some(100),
                step: None,
            },
        );
        assert!(
            (drawn(&world)[0] - 40.0).abs() < 1e-3,
            "{:?}",
            drawn(&world)
        );
        assert!(world.entity(id).unwrap().unchecked_walk().is_none(), "once");
        // A kerb 15 units on, 12 high: it walks on, up on it.
        world.set_way(
            id,
            time,
            Way {
                blocked_after: None,
                step: Some((50, 12.0)),
            },
        );
        let on = drawn(&world);
        assert!(
            (on[0] - 70.0).abs() < 1e-3 && (on[2] - 12.0).abs() < 1e-3,
            "{on:?}"
        );
        assert_eq!(
            world
                .entity(id)
                .unwrap()
                .sample(1_033 - 200 + 40)
                .translation[2],
            0.0,
            "not before it"
        );
    }

    /// Two players pressed together: one now and then reads as standing on the other,
    /// which leaves it unled for a snapshot. It glides there and back instead of
    /// jumping the whole lead each time.
    #[test]
    fn an_actor_whose_lead_switches_glides() {
        let mut world = World::new(WorldId::new(1));
        let (id, other) = (EntityId::new(2), EntityId::new(3));
        for (time, x) in [(1_000, 0.0), (1_025, 7.5)] {
            world.upsert(id, EntityKind::Actor, at(time, x));
            world.upsert(other, EntityKind::Actor, at(time, x));
        }
        world.set_pose(id, moving([300.0, 0.0, 0.0], true));
        world.lead_actors(lead(100, 1_000), &[]);
        world.lead_actors(lead(100, 1_000), &[]);
        let x = |world: &World, time| world.entity(id).unwrap().sample(time).translation[0];
        let before = x(&world, 1_000);
        // Unled now: drawn where it was, then gliding to the samples.
        world.lead_actors(lead(100, 1_000), &[id]);
        assert!((x(&world, 1_000) - before).abs() < 1e-3, "no jump back");
        let unled = world.entity(id).unwrap().sampled(1_000 + CORRECTION_MILLIS);
        assert!((x(&world, 1_000 + CORRECTION_MILLIS) - unled.translation[0]).abs() < 1e-3);
        // Led again: no jump forward either.
        let back = x(&world, 1_010);
        world.lead_actors(lead(100, 1_010), &[]);
        assert!((x(&world, 1_010) - back).abs() < 1e-3, "no jump forward");
        // The helper switched off: everyone at once, no glide.
        world.lead_actors(Lead::default(), &[]);
        assert!(world.entity(id).unwrap().correction.is_none());
    }

    /// A lead up to the whole reach is never held between snapshots, and taken as it
    /// is wanted: the motion keeps its speed. Fitted under the snapshots' timing and
    /// eased (test builds 3 and 4), players sped up and slowed down in front of the
    /// testers.
    #[test]
    fn a_lead_within_the_reach_never_holds_an_actor_between_snapshots() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(2);
        let mut last = f32::MIN;
        // Snapshots 50 ms apart at 300 units a second, frames 7 ms apart drawn a
        // snapshot behind; Figo's 279 ms gap wanted.
        for snapshot in 0..8_i64 {
            let time = 1_000 + 50 * snapshot;
            world.upsert(id, EntityKind::Actor, at(time, 15.0 * snapshot as f32));
            world.set_pose(id, moving([300.0, 0.0, 0.0], true));
            if snapshot == 0 {
                continue;
            }
            for now in (time - 50..time).step_by(7) {
                world.lead_actors(lead(279, now), &[]);
                assert_eq!(world.entity(id).unwrap().lead_millis(), 279);
                let x = world.entity(id).unwrap().sample(now).translation[0];
                assert!(x > last, "held at {now}: {x} after {last}");
                assert!(
                    (x - 0.3 * (now + 279 - 1_000) as f32).abs() < 1e-2,
                    "{x} at {now}"
                );
                last = x;
            }
        }
    }

    /// A player who stops is not carried on: a server that sent velocities is believed
    /// when it sends none.
    #[test]
    fn a_player_who_stops_is_not_carried_on() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(2);
        world.upsert(id, EntityKind::Actor, at(1_000, 0.0));
        world.set_pose(id, moving([300.0, 0.0, 0.0], true));
        world.upsert(id, EntityKind::Actor, at(1_025, 7.5));
        world.set_pose(id, moving([0.0, 0.0, 0.0], true));
        world.lead_actors(lead(100, 1_000), &[]);
        let drawn = world.entity(id).unwrap().sample(1_025).translation[0];
        assert!((drawn - 7.5).abs() < 1e-3, "{drawn}");
    }

    /// A sample that proves the guess wrong is glided to over `CORRECTION_MILLIS`, from
    /// exactly where the actor was drawn, not jumped to.
    #[test]
    fn a_wrong_guess_glides_to_the_new_sample() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(2);
        for (time, x) in [(1_000, 0.0), (1_033, 10.0), (1_066, 20.0), (1_099, 30.0)] {
            world.upsert(id, EntityKind::Actor, at(time, x));
        }
        let x = |world: &World, time| world.entity(id).unwrap().sample(time).translation[0];
        world.lead_actors(lead(50, 1_105), &[]);
        let before = x(&world, 1_105);
        // The runner stopped: the new sample is short of the guess.
        world.upsert(id, EntityKind::Actor, at(1_132, 31.0));
        world.lead_actors(lead(50, 1_105), &[]);
        assert!((x(&world, 1_105) - before).abs() < 1e-3, "no jump");
        let settled = world
            .entity(id)
            .unwrap()
            .sampled(1_105 + 50 + CORRECTION_MILLIS);
        let after = x(&world, 1_105 + CORRECTION_MILLIS);
        assert!(
            (after - settled.translation[0]).abs() < 1e-3,
            "glided all the way"
        );
        // A teleport is jumped, not glided.
        world.upsert(id, EntityKind::Actor, at(1_165, 500.0));
        world.lead_actors(lead(50, 1_140), &[]);
        assert!(world.entity(id).unwrap().correction.is_none());
    }

    /// Two samples arriving in one frame (common at a high ping): the glide starts from
    /// what was drawn, the guess before the first, not from one never drawn.
    #[test]
    fn two_samples_in_one_frame_glide_from_what_was_drawn() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(2);
        for (time, x) in [(1_000, 0.0), (1_033, 10.0), (1_066, 20.0), (1_099, 30.0)] {
            world.upsert(id, EntityKind::Actor, at(time, x));
        }
        let x = |world: &World, time| world.entity(id).unwrap().sample(time).translation[0];
        world.lead_actors(lead(50, 1_105), &[]);
        let before = x(&world, 1_105);
        world.upsert(id, EntityKind::Actor, at(1_132, 31.0));
        world.upsert(id, EntityKind::Actor, at(1_165, 29.0));
        world.lead_actors(lead(50, 1_105), &[]);
        assert!((x(&world, 1_105) - before).abs() < 1e-3, "no jump");
    }

    /// An actor whose guesses keep missing (a duellist changing direction) is led as
    /// far as one running straight: a lead cut by the misses grew back faster than the
    /// player moved, who sped up in front of the testers (build 4).
    #[test]
    fn a_zigzagging_actor_is_led_as_far_as_a_runner() {
        let mut world = World::new(WorldId::new(1));
        let (straight, zigzag) = (EntityId::new(2), EntityId::new(3));
        world.lead_actors(lead(400, 0), &[]);
        for step in 0..12_i64 {
            let time = 1_000 + 33 * step;
            world.upsert(straight, EntityKind::Actor, at(time, 10.0 * step as f32));
            let side = if step % 2 == 0 { 0.0 } else { 30.0 };
            world.upsert(zigzag, EntityKind::Actor, at(time, side));
            world.lead_actors(lead(400, time), &[]);
            let led = |id| world.entity(id).unwrap().lead_millis();
            assert_eq!(led(straight), led(zigzag), "at {time}");
        }
    }

    fn lead(millis: i64, now_millis: i64) -> Lead {
        Lead {
            millis,
            now_millis,
            gravity: 800.0,
        }
    }

    fn moving(velocity: [f32; 3], grounded: bool) -> Option<PoseState> {
        Some(PoseState {
            velocity,
            grounded,
            ..PoseState::default()
        })
    }

    fn at(time_millis: i64, x: f32) -> MotionSample {
        MotionSample {
            time_millis,
            transform: Transform {
                translation: [x, 0.0, 0.0],
                ..Transform::IDENTITY
            },
        }
    }

    fn yawing(yaw: f32) -> Option<PoseState> {
        Some(PoseState {
            view_angles_degrees: [0.0, yaw, 0.0],
            ..PoseState::default()
        })
    }

    /// A player running 10 units and turning 10 degrees a snapshot, every 33 ms.
    fn running(world: &mut World, id: EntityId, snapshots: i64) {
        for snapshot in 0..snapshots {
            world.upsert(
                id,
                EntityKind::Actor,
                at(snapshot * 33, snapshot as f32 * 10.0),
            );
            world.set_pose(id, yawing(snapshot as f32 * 10.0));
        }
    }

    #[test]
    fn a_time_before_the_second_newest_sample_still_interpolates() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(1);
        running(&mut world, id, 4);
        let entity = world.entity(id).expect("entity");
        // Drawn 10 ms short of the second newest sample (66 ms), as the stock clock
        // often is when the newest (99 ms) arrives: between the first two, not held.
        let x = entity.sample(56).translation[0];
        assert!((x - 560.0 / 33.0).abs() < 1e-3, "{x}");
        let yaw = entity.sample_pose(56).expect("pose").view_angles_degrees[1];
        assert!((yaw - 560.0 / 33.0).abs() < 1e-3, "{yaw}");
        // Past the newest, the newest is held; before the oldest, the oldest.
        assert_eq!(entity.sample(150).translation[0], 30.0);
        assert_eq!(entity.sample(-5).translation[0], 0.0);
    }

    #[test]
    fn a_teleport_is_never_glided_into_once_newer_samples_arrive() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(1);
        world.upsert(id, EntityKind::Actor, at(0, 0.0));
        world.upsert_discontinuous(id, EntityKind::Actor, at(33, 1_000.0));
        world.upsert(id, EntityKind::Actor, at(66, 1_010.0));
        let entity = world.entity(id).expect("entity");
        assert_eq!(entity.sample(20).translation[0], 0.0);
        assert_eq!(entity.sample(33).translation[0], 1_000.0);
        assert!((entity.sample(50).translation[0] - (1_000.0 + 170.0 / 33.0)).abs() < 1e-3);
        assert_eq!(
            entity.sampled_motion_revision(20),
            entity.motion_revision().wrapping_sub(1)
        );
    }

    #[test]
    fn the_newest_pose_stands_until_its_sample_gets_its_own() {
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(1);
        running(&mut world, id, 2);
        world.upsert(id, EntityKind::Actor, at(66, 20.0));
        let entity = world.entity(id).expect("entity");
        assert_eq!(entity.pose(), yawing(10.0));
        assert_eq!(entity.sample_pose(66), yawing(10.0));
    }
}
