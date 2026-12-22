//! The high ping helper's lead for missiles (`cg_highPingHelper`, [`crate::high_ping_helper`]).
//!
//! Missiles are drawn from their trajectories (`BG_EvaluateTrajectory`) at the
//! presentation time, as cgame does. While other players are led, every missile in
//! flight is evaluated as far ahead as they are (at most
//! [`sjk_runtime::MAX_LEAD_PAST_NEWEST`] past the newest snapshot): a shot leaves the
//! led shooter's gun rather than a lead behind it, an incoming one shows where the server
//! will have it when the player's reaction reaches it, and a flying grapple hook stays
//! at the end of its led player's rope. Its model, trail, light and sound all go by it.
//!
//! Led, a missile reaches what it hits before the snapshot that shows the hit comes:
//! - the map, traced once along each trajectory: a bolt or rocket is hidden there until
//!   its explosion comes; a falling one (`TR_GRAVITY`: a thermal detonator, which
//!   bounces) and a grapple hook, which takes hold, are held there;
//! - a player's drawn box, our own predicted one included (not the shooter's): hidden
//!   there, as the hit will come; shown again if a newer snapshot has it fly on (a
//!   miss).
//!
//! A hit on a led player (a saber's sparks, a clash, a shot's blood) comes where the
//! server had them, a lead behind where they are drawn: [`HitShift`] moves it with them.
//!
//! Without the lead every missile and hit is drawn as before.

use sjk_bsp::{Aabb, Bsp, TraceScratch};
use sjk_protocol::{EntityState, Snapshot};
use sjk_runtime::{EntityKind, World};

/// `ET_MISSILE`.
const ET_MISSILE: u8 = 3;
/// The trajectories that move: `TR_LINEAR`, `TR_LINEAR_STOP`, `TR_NONLINEAR_STOP` and
/// `TR_GRAVITY`.
const TR_LINEAR: u8 = 2;
const TR_NONLINEAR_STOP: u8 = 4;
const TR_GRAVITY: u8 = 6;
/// `MASK_SOLID` (`CONTENTS_SOLID | CONTENTS_TERRAIN`): the map a missile is traced
/// against.
const MASK_SOLID: u32 = 0x0000_1001;
/// A missile the server still has in flight this long past where the map was traced
/// in its way did not hit it (the trace was wrong): it is shown on.
const WALL_MISSED: i32 = 100;
/// How far along a trajectory the map is traced, and in what steps a falling one is.
const TRACED_MILLIS: i32 = 3_000;
const FALL_STEP_MILLIS: i32 = 50;
/// The player box a led missile is hidden in (`DEFAULT_MINS_2`, `DEFAULT_MAXS_2`).
const PLAYER_MINS: [f32; 3] = [-15.0, -15.0, -24.0];
const PLAYER_MAXS: [f32; 3] = [15.0, 15.0, 40.0];
/// A player this near where a missile set off is its shooter, which it never hits.
const SHOOTER_RANGE: f32 = 64.0;

/// What a missile, by its entity number and `trTime`, ran into.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Flight {
    number: u16,
    launched: i32,
    /// When its trajectory first meets the map, if within [`TRACED_MILLIS`].
    wall: Option<i32>,
    /// The newest snapshot's time when it went into a player's drawn box: hidden
    /// until it goes, or a newer snapshot still has it flying on past (a miss).
    spent: Option<i32>,
}

/// This frame's lead of missiles, and what the led ones ran into.
#[derive(Default)]
pub(crate) struct MissileLead {
    presentation: i32,
    /// How far ahead missiles in flight are evaluated (0: as cgame does).
    lead: i32,
    /// The latest time one is evaluated at: the newest snapshot's, plus at most
    /// [`sjk_runtime::MAX_LEAD_PAST_NEWEST`].
    latest: i32,
    /// The missiles in flight of the newest snapshot; kept while each flies.
    flights: Vec<Flight>,
    scratch: TraceScratch,
    /// The lead fitted under the newest snapshot's reach (`sjk_runtime::LeadFit`), as
    /// the players' is: never held there until the next comes.
    fit: sjk_runtime::LeadFit,
    /// The newest snapshot's time, the one before's, and the last frame's.
    newest: i32,
    before: i32,
    last_presentation: Option<i64>,
}

/// A missile in flight: one on a trajectory that moves.
fn moving(state: &EntityState) -> bool {
    state.entity_type() == ET_MISSILE
        && matches!(
            state.trajectory_type(),
            TR_LINEAR..=TR_NONLINEAR_STOP | TR_GRAVITY
        )
}

fn evaluate(state: &EntityState, time: i32) -> [f32; 3] {
    sjk_client::legacy_evaluate_trajectory(
        state.trajectory_base(),
        state.trajectory_delta(),
        state.trajectory_type(),
        state.trajectory_time(),
        state.trajectory_duration(),
        time,
    )
}

/// When `state`'s trajectory first meets the map: one trace for a straight one, steps
/// for a falling one.
fn wall(bsp: &Bsp, scratch: &mut TraceScratch, state: &EntityState) -> Option<i32> {
    let launched = state.trajectory_time();
    let step = if state.trajectory_type() == TR_GRAVITY {
        FALL_STEP_MILLIS
    } else {
        TRACED_MILLIS
    };
    let mut time = launched;
    let mut from = evaluate(state, time);
    while time < launched + TRACED_MILLIS {
        let next = time + step;
        let to = evaluate(state, next);
        let trace = bsp.trace_box_with(scratch, from, to, Aabb::POINT, MASK_SOLID);
        if trace.start_solid {
            // Set off inside the map (fired point-blank into it): it goes off at once.
            return Some(time);
        }
        if trace.fraction < 1.0 {
            return Some(time + (trace.fraction * step as f32) as i32);
        }
        (time, from) = (next, to);
    }
    None
}

/// Whether the segment `from`-`to` passes through the box `mins`-`maxs` (slabs).
fn crosses(from: [f32; 3], to: [f32; 3], mins: [f32; 3], maxs: [f32; 3]) -> bool {
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for axis in 0..3 {
        let delta = to[axis] - from[axis];
        if delta.abs() < f32::EPSILON {
            if from[axis] < mins[axis] || from[axis] > maxs[axis] {
                return false;
            }
            continue;
        }
        let (a, b) = (
            (mins[axis] - from[axis]) / delta,
            (maxs[axis] - from[axis]) / delta,
        );
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
        if enter > leave {
            return false;
        }
    }
    true
}

fn boxed(origin: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    (
        std::array::from_fn(|axis| origin[axis] + PLAYER_MINS[axis]),
        std::array::from_fn(|axis| origin[axis] + PLAYER_MAXS[axis]),
    )
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3)
        .map(|axis| (a[axis] - b[axis]).powi(2))
        .sum::<f32>()
        .sqrt()
}

impl MissileLead {
    /// No lead this frame: every missile as cgame draws it.
    pub(crate) fn off(&mut self, presentation: i64) {
        self.presentation = presentation as i32;
        self.lead = 0;
        self.flights.clear();
        self.fit.reset();
        self.last_presentation = None;
    }

    /// Lead the missiles of `snapshot` `lead` milliseconds this frame, drawn at
    /// `presentation`: trace each new trajectory against the map once, and hide the
    /// ones that went into a led player's drawn box in `world` or our own predicted
    /// one at `own_at` (not their shooter's).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update(
        &mut self,
        snapshot: &Snapshot,
        presentation: i64,
        lead: i64,
        bsp: &Bsp,
        world: &World,
        own: sjk_runtime::EntityId,
        own_at: Option<[f32; 3]>,
    ) {
        self.presentation = presentation as i32;
        self.latest = snapshot
            .server_time
            .saturating_add(sjk_runtime::MAX_LEAD_PAST_NEWEST as i32);
        if lead <= 0 {
            self.off(presentation);
            return;
        }
        if snapshot.server_time != self.newest {
            (self.before, self.newest) = (self.newest, snapshot.server_time);
        }
        let elapsed = self
            .last_presentation
            .map_or(0, |last| (presentation - last).clamp(0, 100)) as f32;
        self.last_presentation = Some(presentation);
        self.lead = self.fit.fit(sjk_runtime::Fit {
            wanted: lead,
            newest: i64::from(self.newest),
            interval: i64::from(self.newest - self.before),
            reach: sjk_runtime::MAX_LEAD_PAST_NEWEST,
            now_millis: presentation,
            elapsed,
        }) as i32;
        self.flights.retain(|flight| {
            snapshot.entities.iter().any(|state| {
                state.number() == flight.number
                    && state.trajectory_time() == flight.launched
                    && moving(state)
            })
        });
        for state in snapshot.entities.iter().filter(|state| moving(state)) {
            let index = match self.flights.iter().position(|flight| {
                flight.number == state.number() && flight.launched == state.trajectory_time()
            }) {
                Some(index) => index,
                None => {
                    let wall = wall(bsp, &mut self.scratch, state);
                    self.flights.push(Flight {
                        number: state.number(),
                        launched: state.trajectory_time(),
                        wall,
                        spent: None,
                    });
                    self.flights.len() - 1
                }
            };
            if self.flights[index]
                .wall
                .is_some_and(|wall| snapshot.server_time > wall.saturating_add(WALL_MISSED))
            {
                self.flights[index].wall = None;
            }
            let flight = self.flights[index];
            if flight.spent == Some(snapshot.server_time) {
                continue;
            }
            // From where the newest snapshot still has it in flight to where it is
            // drawn, against every led player drawn now.
            let since = snapshot.server_time.max(flight.launched);
            let until = self.led(flight);
            if until <= since {
                continue;
            }
            let (from, to) = (evaluate(state, since), evaluate(state, until));
            let set_off = evaluate(state, flight.launched);
            let hits = |drawn: [f32; 3], then: [f32; 3]| {
                let (mins, maxs) = boxed(drawn);
                distance(then, set_off) > SHOOTER_RANGE && crosses(from, to, mins, maxs)
            };
            let own_hit = own_at.is_some_and(|at| {
                let then = world.entity(own).map_or(at, |entity| {
                    entity.sampled(i64::from(flight.launched)).translation
                });
                hits(at, then)
            });
            let spent = own_hit
                || world
                    .entities()
                    .filter(|entity| {
                        entity.kind == EntityKind::Actor
                            && entity.id != own
                            && entity.lead_millis() > 0
                    })
                    .any(|entity| {
                        // Where it stood when the missile set off.
                        let then = entity.sampled(i64::from(flight.launched)).translation;
                        hits(entity.sample(presentation).translation, then)
                    });
            self.flights[index].spent = spent.then_some(snapshot.server_time);
        }
    }

    /// The time `flight` is drawn at: led, up to its wall.
    fn led(&self, flight: Flight) -> i32 {
        let time = self
            .presentation
            .saturating_add(self.lead)
            .min(self.latest)
            .max(self.presentation);
        flight
            .wall
            .map_or(time, |wall| time.min(wall.max(self.presentation)))
    }

    fn flight(&self, state: &EntityState) -> Option<Flight> {
        if self.lead == 0 || !moving(state) {
            return None;
        }
        self.flights
            .iter()
            .find(|flight| {
                flight.number == state.number() && flight.launched == state.trajectory_time()
            })
            .copied()
    }

    /// The time `state` is drawn at, or `None` while hidden: a led bolt or rocket that
    /// reached the map or went into a player, until its hit comes. A falling one is
    /// held at the map instead.
    pub(crate) fn shown(&self, state: &EntityState) -> Option<i32> {
        let Some(flight) = self.flight(state) else {
            return Some(self.presentation);
        };
        if flight.spent.is_some() {
            return None;
        }
        let time = self.led(flight);
        let at_wall = flight.wall.is_some_and(|wall| time >= wall);
        (!at_wall || state.trajectory_type() == TR_GRAVITY).then_some(time)
    }

    /// The time `state` is drawn at, never hidden: a grapple hook held where it takes
    /// hold, a sound or light where its missile went.
    pub(crate) fn held(&self, state: &EntityState) -> i32 {
        self.in_flight(state).unwrap_or(self.presentation)
    }

    /// [`Self::held`] for a led missile in flight, `None` for anything else (drawn as
    /// before).
    pub(crate) fn in_flight(&self, state: &EntityState) -> Option<i32> {
        self.flight(state).map(|flight| self.led(flight))
    }
}

/// How far past a player's box a hit on them, or on their blade, may land: a blade's
/// reach.
const HIT_REACH: f32 = 48.0;
/// A led player drawn further than this from where a hit found them moved too fast to
/// follow (a teleport): the hit stays where it was.
const LONGEST_SHIFT: f32 = 192.0;

/// Moves hits on led players to where they are drawn: a hit at `origin` the server
/// made at `time` is moved by how far the led players within [`HIT_REACH`] of it
/// then are drawn from there now (their average, two duellists on one clash). A wall
/// is not moved, nor a hit with no one led.
#[derive(Clone, Copy)]
pub(crate) struct HitShift<'a> {
    world: Option<&'a World>,
    now: i64,
}

impl<'a> HitShift<'a> {
    /// No one led (a demo): hits stay where they came.
    pub(crate) const NONE: Self = Self {
        world: None,
        now: 0,
    };

    /// Hits on the players of `world`, drawn at `now` (the last presentation time;
    /// none yet: no shift).
    pub(crate) fn new(world: &'a World, now: Option<i64>) -> Self {
        now.map_or(Self::NONE, |now| Self {
            world: Some(world),
            now,
        })
    }

    /// The shift of a hit at `origin` made at `time`.
    pub(crate) fn of(&self, origin: [f32; 3], time: i32) -> [f32; 3] {
        let Some(world) = self.world else {
            return [0.0; 3];
        };
        let (mut sum, mut count) = ([0.0_f32; 3], 0);
        for entity in world
            .entities()
            .filter(|entity| entity.kind == EntityKind::Actor && entity.lead_millis() > 0)
        {
            let then = entity.sampled(i64::from(time)).translation;
            let (mins, maxs) = boxed(then);
            if (0..3).any(|axis| {
                origin[axis] < mins[axis] - HIT_REACH || origin[axis] > maxs[axis] + HIT_REACH
            }) {
                continue;
            }
            let drawn = entity.sample(self.now).translation;
            if distance(drawn, then) > LONGEST_SHIFT {
                continue;
            }
            for axis in 0..3 {
                sum[axis] += drawn[axis] - then[axis];
            }
            count += 1;
        }
        if count == 0 {
            return [0.0; 3];
        }
        sum.map(|axis| axis / count as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hit on a led player moves with them; one far from anyone, or with no one led,
    /// stays.
    #[test]
    fn a_hit_on_a_led_player_moves_with_them() {
        use sjk_runtime::{EntityId, Lead, Transform, WorldId};
        let mut world = World::new(WorldId::new(1));
        let id = EntityId::new(2);
        for (time, x) in [(1_000, 0.0), (1_050, 15.0)] {
            let transform = Transform {
                translation: [x, 0.0, 0.0],
                ..Transform::IDENTITY
            };
            world.upsert(
                id,
                EntityKind::Actor,
                sjk_runtime::MotionSample {
                    time_millis: time,
                    transform,
                },
            );
        }
        let shift = |world: &World| HitShift::new(world, Some(1_050)).of([20.0, 0.0, 0.0], 1_050);
        assert_eq!(shift(&world), [0.0; 3], "no one led");
        world.lead_actors(
            Lead {
                millis: 50,
                now_millis: 1_050,
                ..Lead::default()
            },
            &[],
        );
        let moved = shift(&world);
        assert!((moved[0] - 15.0).abs() < 0.5, "{moved:?}");
        let far = HitShift::new(&world, Some(1_050)).of([500.0, 0.0, 0.0], 1_050);
        assert_eq!(far, [0.0; 3]);
        assert_eq!(HitShift::NONE.of([20.0, 0.0, 0.0], 1_050), [0.0; 3]);
    }

    #[test]
    fn a_segment_crosses_a_box_it_goes_through_only() {
        let (mins, maxs) = ([-15.0, -15.0, -24.0], [15.0, 15.0, 40.0]);
        assert!(crosses([-100.0, 0.0, 0.0], [100.0, 0.0, 0.0], mins, maxs));
        assert!(!crosses(
            [-100.0, 50.0, 0.0],
            [100.0, 50.0, 0.0],
            mins,
            maxs
        ));
        assert!(
            !crosses([-100.0, 0.0, 0.0], [-20.0, 0.0, 0.0], mins, maxs),
            "short of it"
        );
        assert!(
            crosses([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], mins, maxs),
            "inside"
        );
    }

    /// A bolt flying along x at 1000 units a second, set off at time 1_000.
    fn bolt(number: u16, kind: u8) -> EntityState {
        let mut state = EntityState::zero(number, &sjk_protocol::LEGACY_ENTITY_FIELDS);
        state.set_raw_field(8, u32::from(ET_MISSILE));
        // `pos.trType`, `pos.trTime` and `pos.trDelta[0]`, as `EntityState` reads them.
        state.set_raw_field(23, u32::from(kind));
        state.set_raw_field(0, 1_000);
        state.set_raw_field(6, 1_000.0_f32.to_bits());
        state
    }

    /// Led, a bolt is drawn ahead, up to the wall it meets and then hidden; a falling
    /// one is held there; one that went into a player is hidden; without a lead, as
    /// cgame.
    #[test]
    fn a_led_missile_stops_at_what_it_meets() {
        let mut lead = MissileLead {
            presentation: 1_100,
            lead: 100,
            latest: 1_300,
            ..MissileLead::default()
        };
        let straight = bolt(300, TR_LINEAR);
        let falling = bolt(301, TR_GRAVITY);
        lead.flights = vec![
            Flight {
                number: 300,
                launched: 1_000,
                wall: Some(1_400),
                spent: None,
            },
            Flight {
                number: 301,
                launched: 1_000,
                wall: Some(1_150),
                spent: None,
            },
        ];
        assert_eq!(lead.shown(&straight), Some(1_200));
        assert_eq!(lead.shown(&falling), Some(1_150), "held at the floor");
        lead.flights[0].wall = Some(1_180);
        assert_eq!(lead.shown(&straight), None, "at the wall: hidden");
        assert_eq!(lead.held(&straight), 1_180, "a hook holds there");
        lead.flights[0].wall = None;
        lead.flights[0].spent = Some(1_100);
        assert_eq!(lead.shown(&straight), None, "into a player");
        // Past the newest snapshot by at most the reach.
        lead.flights[0].spent = None;
        lead.lead = 400;
        assert_eq!(lead.shown(&straight), Some(1_300));
        lead.off(1_100);
        assert_eq!(lead.shown(&straight), Some(1_100));
    }
}
