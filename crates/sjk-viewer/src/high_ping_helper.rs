//! The high ping helper (`cg_highPingHelper`, Settings > Network): one switch for players
//! far from the server (a ping of [`FROM_PING`] and more), with three parts that only change what this
//! client draws and how often it repeats its own commands.
//!
//! - **Other players led.** At a ping of [`FROM_PING`] or more every other player is
//!   drawn ahead by the measured gap between what was on screen when a command was made
//!   and the server frame that ran it ([`HighPingHelper::observe_execution`]; half the
//!   ping until measured; at most [`MAX_LEAD`]), carried on past the newest snapshot
//!   at the velocity the server sent, falling in the air, for at most
//!   [`sjk_runtime::MAX_LEAD_PAST_NEWEST`] ([`sjk_runtime::World::lead_actors`]). The
//!   server decides hits and blocks on where it has players when our commands reach it,
//!   about half a ping after we drew them; drawn this much later they stand nearer to
//!   that. When a snapshot shows a guess was wrong (a sharp turn), the player glides to
//!   it over [`sjk_runtime::CORRECTION_MILLIS`] instead of jumping. The reach is long
//!   enough that a measured lead is never held between snapshots, and the same for
//!   every player. Our own player, the one followed,
//!   the vehicle ridden and players standing on a lift or another mover (which would
//!   be led off it) are drawn as before; one standing on a led player goes with them.
//!   Missiles, a flying grapple hook and hits on players go with the lead
//!   ([`crate::missile_lead`]). The command stamps are untouched, so anti-cheats that
//!   read them (JoF's Heimdall) see nothing new.
//! - **Lost packets covered.** When snapshots were lost in the last [`LOSS_WINDOW`] (the
//!   lagometer's red), every packet repeats the commands of two earlier ones, three when
//!   it keeps happening, instead of `cl_packetdup`'s one, so a lost packet drops no
//!   jump or swing. Without loss `cl_packetdup` stands as set.
//! - **Softer corrections.** A prediction miss (a push, a pull, a knockback the client
//!   could not foresee) is smoothed out over longer at a high ping, up to [`MAX_DECAY`],
//!   instead of a jump, as `cg_errorDecay` does at its own value.
//!
//! What it cannot change: the ping itself, and that the server decides hits on its own
//! time.

/// The switch's cvar.
pub(crate) const CVAR: &str = "cg_highPingHelper";
/// The console command that shows what the helper measures and does, for testers.
pub(crate) const COMMAND: &str = "highping";
/// [`COMMAND`]'s line in the command list.
pub(crate) const HELP: &str = "Show what the high ping helper measures and does";
/// The average ping from which other players are led and corrections softened.
pub(crate) const FROM_PING: f32 = 60.0;
/// The furthest other players are drawn ahead, in milliseconds.
pub(crate) const MAX_LEAD: i64 = 400;
/// Commands remembered with the time on screen when each was made, waiting for the
/// snapshot that shows the server ran it.
const SENT_KEPT: usize = 256;
/// Snapshots further apart than this give no server frame length.
const LONGEST_FRAME: i32 = 100;
/// The longest correction smoothing, in milliseconds.
pub(crate) const MAX_DECAY: f32 = 250.0;
/// Newest lagometer snapshots read for lost ones.
pub(crate) const LOSS_WINDOW: usize = 64;
/// How fast the average follows a new ping: a sixteenth of the way a snapshot.
const FOLLOW: f32 = 1.0 / 16.0;
/// `ENTITYNUM_WORLD` and `ENTITYNUM_NONE`: standing on the world, or on nothing.
const ON_WORLD: u16 = 1_022;
const ON_NOTHING: u16 = 1_023;
/// The gravity guessed falls use when the snapshot gives none (`g_gravity`'s default).
const DEFAULT_GRAVITY: f32 = 800.0;

/// The ping the helper goes by, averaged from the snapshots that time our own commands.
#[derive(Default)]
pub(crate) struct HighPingHelper {
    average: Option<f32>,
    /// How far ahead of what was on screen the server ran our commands, averaged.
    measured: Option<f32>,
    /// The time drawn by the newest frame: what the player saw when making a command.
    presented: Option<i64>,
    /// Commands made, `(stamp, time on screen)`, oldest first.
    sent: std::collections::VecDeque<(i32, i64)>,
    /// The newest snapshot's server time, for the server frame's length.
    last_snapshot: Option<i32>,
    /// Whether other players were led last frame, so switching off clears it once.
    leading: bool,
    /// The players drawn as sent this frame; kept to spare a per-frame allocation.
    exempt: Vec<sjk_runtime::EntityId>,
    /// Floors found this frame for players in the air, `(player, sample time, floor)`.
    floors: Vec<(sjk_runtime::EntityId, i64, Option<f32>)>,
    /// What stands in the way of players on the ground this frame, `(player, sample
    /// time, way)`.
    ways: Vec<(sjk_runtime::EntityId, i64, sjk_runtime::Way)>,
    /// Storage for the floor traces.
    scratch: sjk_bsp::TraceScratch,
    /// The map's entity solids a fall can land on (brush models: platforms, bridges,
    /// doors, lifts, `misc_bsp`; breakable boxes), read once a snapshot.
    solids: Vec<crate::local_prediction::movers::Collider>,
}

/// The standing player box (`DEFAULT_MINS_2`/`DEFAULT_MAXS_2`) the floor is traced with,
/// and the crouched top (`CROUCH_MAXS_2`) for one that starts inside something.
const PLAYER_MINS: [f32; 3] = [-15.0, -15.0, -24.0];
const PLAYER_MAXS: [f32; 3] = [15.0, 15.0, 40.0];
const PLAYER_CROUCH_MAXS: [f32; 3] = [15.0, 15.0, 16.0];

/// The floor a player in the air guessed from `start` to `end` lands on: the player box
/// swept across at the start's height (stopping at a wall), then down to the lowest
/// the guess goes. A standing box that starts inside something (a crouched jump under
/// a low ceiling) sweeps again crouched. `None` when nothing is under it within that.
///
/// The map's entity solids (`solids`) are floors too: a platform, bridge or walkway
/// built as a brush entity (`func_static`, `func_breakable`, a door or lift,
/// `misc_bsp`) is not in the world's brushes, and traced against those alone a player
/// landing on one was drawn falling through it until the snapshot that showed them
/// standing came.
fn floor_under(
    bsp: &sjk_bsp::Bsp,
    scratch: &mut sjk_bsp::TraceScratch,
    solids: &[crate::local_prediction::movers::Collider],
    start: [f32; 3],
    end: [f32; 3],
) -> Option<f32> {
    let mut bounds = sjk_bsp::Aabb::new(PLAYER_MINS, PLAYER_MAXS).ok()?;
    let level = [end[0], end[1], start[2]];
    let mut across = sweep(bsp, scratch, solids, start, level, bounds);
    if across.start_solid {
        bounds = sjk_bsp::Aabb::new(PLAYER_MINS, PLAYER_CROUCH_MAXS).ok()?;
        across = sweep(bsp, scratch, solids, start, level, bounds);
    }
    if across.start_solid {
        return None;
    }
    let from = across.end_position;
    let lowest = start[2].min(end[2]) - 1.0;
    let down = sweep(
        bsp,
        scratch,
        solids,
        from,
        [from[0], from[1], lowest],
        bounds,
    );
    (down.fraction < 1.0 && !down.start_solid).then_some(down.end_position[2])
}

/// `STEPSIZE` (`bg_slidemove.c`): the highest a player steps up without a jump.
const STEP_SIZE: f32 = 18.0;

/// What stands in the way of a player on the ground carried on from `start` to `end`
/// over `reach` milliseconds: the player box swept along it (a unit up, so the floor
/// it slides on is not met), and when something stops it, swept again a step higher,
/// as `PM_StepSlideMove` does. One that gets further that way steps up where the low
/// sweep stopped, onto what is under the high one's end; otherwise the low sweep's
/// stop is a wall. Without it a player who stopped at a wall or stepped onto a ledge
/// was drawn walking into it until the next snapshot pulled them back.
fn way_ahead(
    bsp: &sjk_bsp::Bsp,
    scratch: &mut sjk_bsp::TraceScratch,
    solids: &[crate::local_prediction::movers::Collider],
    start: [f32; 3],
    end: [f32; 3],
    reach: i64,
) -> sjk_runtime::Way {
    let after = |fraction: f32| (fraction * reach as f32).round() as i64;
    let lift = |point: [f32; 3], height: f32| [point[0], point[1], point[2] + height];
    let Some(mut bounds) = sjk_bsp::Aabb::new(PLAYER_MINS, PLAYER_MAXS).ok() else {
        return sjk_runtime::Way::default();
    };
    let mut low = sweep(
        bsp,
        scratch,
        solids,
        lift(start, 1.0),
        lift(end, 1.0),
        bounds,
    );
    if low.start_solid {
        let Some(crouched) = sjk_bsp::Aabb::new(PLAYER_MINS, PLAYER_CROUCH_MAXS).ok() else {
            return sjk_runtime::Way::default();
        };
        bounds = crouched;
        low = sweep(
            bsp,
            scratch,
            solids,
            lift(start, 1.0),
            lift(end, 1.0),
            bounds,
        );
    }
    if low.start_solid || low.fraction >= 1.0 {
        return sjk_runtime::Way::default();
    }
    let blocked = sjk_runtime::Way {
        blocked_after: Some(after(low.fraction)),
        step: None,
    };
    let up = sweep(bsp, scratch, solids, start, lift(start, STEP_SIZE), bounds);
    let rise = up.end_position[2] - start[2];
    if up.start_solid || rise < 1.0 {
        return blocked;
    }
    let high = sweep(
        bsp,
        scratch,
        solids,
        up.end_position,
        lift(end, rise),
        bounds,
    );
    if high.start_solid || high.fraction <= low.fraction + 1e-3 {
        return blocked;
    }
    let landed = high.end_position;
    let down = sweep(
        bsp,
        scratch,
        solids,
        landed,
        lift(landed, -(rise + 1.0)),
        bounds,
    );
    if down.start_solid || down.fraction >= 1.0 {
        // Nothing under the high sweep's end within a step: it walks off something.
        return blocked;
    }
    let top = down.end_position[2];
    let start_height = start[2] + (end[2] - start[2]) * low.fraction;
    sjk_runtime::Way {
        blocked_after: (high.fraction < 1.0).then(|| after(high.fraction)),
        step: (top > start_height + 0.5).then(|| (after(low.fraction), top)),
    }
}

/// What a box swept from `start` to `end` meets first: the map's brushes or one of
/// `solids` near the sweep.
fn sweep(
    bsp: &sjk_bsp::Bsp,
    scratch: &mut sjk_bsp::TraceScratch,
    solids: &[crate::local_prediction::movers::Collider],
    start: [f32; 3],
    end: [f32; 3],
    bounds: sjk_bsp::Aabb,
) -> Sweep {
    let mask = sjk_client::pmove::PLAYER_CONTENT_MASK;
    let world = bsp.trace_box_with(scratch, start, end, bounds, mask);
    let mut best = Sweep {
        fraction: world.fraction,
        end_position: world.end_position,
        start_solid: world.start_solid,
    };
    let low: [f32; 3] =
        std::array::from_fn(|axis| start[axis].min(end[axis]) + bounds.minimums()[axis]);
    let high: [f32; 3] =
        std::array::from_fn(|axis| start[axis].max(end[axis]) + bounds.maximums()[axis]);
    for solid in solids.iter().filter(|solid| near(bsp, solid, low, high)) {
        let hit = crate::movement_collision::solid_trace(bsp, solid, start, end, bounds, mask);
        best.start_solid |= hit.start_solid;
        if hit.fraction < best.fraction {
            best.fraction = hit.fraction;
            best.end_position = hit.end_position;
        }
    }
    best
}

/// A sweep's first hit ([`sweep`]).
struct Sweep {
    fraction: f32,
    end_position: [f32; 3],
    start_solid: bool,
}

/// Whether `solid` can reach into the box from `low` to `high` (a rotated brush model
/// by the sphere round its bounds), so far ones are not traced.
fn near(
    bsp: &sjk_bsp::Bsp,
    solid: &crate::local_prediction::movers::Collider,
    low: [f32; 3],
    high: [f32; 3],
) -> bool {
    let (minimums, maximums) = match solid.bounds {
        Some(bounds) => (bounds.minimums(), bounds.maximums()),
        None => match bsp.render().models().get(solid.model) {
            Some(model) if solid.rotated => {
                let radius = (0..3)
                    .map(|axis| {
                        let far = model.minimums[axis].abs().max(model.maximums[axis].abs());
                        far * far
                    })
                    .sum::<f32>()
                    .sqrt();
                ([-radius; 3], [radius; 3])
            }
            Some(model) => (model.minimums, model.maximums),
            None => return false,
        },
    };
    (0..3).all(|axis| {
        solid.origin[axis] + minimums[axis] <= high[axis]
            && solid.origin[axis] + maximums[axis] >= low[axis]
    })
}

impl HighPingHelper {
    /// A snapshot that shows our own commands run had the stock ping `ping`; stock's
    /// 999 (no packet reached) and anything out of range are left out.
    pub(crate) fn observe_ping(&mut self, ping: i32) {
        if !(0..sjk_client::NO_MATCH_PING).contains(&ping) {
            return;
        }
        let ping = ping as f32;
        self.average = Some(match self.average {
            Some(average) => average + (ping - average) * FOLLOW,
            None => ping,
        });
    }

    /// Forget the ping and the measured gap: another session or map.
    pub(crate) fn forget(&mut self) {
        self.average = None;
        self.measured = None;
        self.presented = None;
        self.sent.clear();
        self.last_snapshot = None;
    }

    /// This frame draws the world at `presentation_time` (server time).
    /// The time the last frame was drawn at, if one was.
    pub(crate) fn presented_time(&self) -> Option<i64> {
        self.presented
    }

    pub(crate) fn presented(&mut self, presentation_time: i64) {
        self.presented = Some(presentation_time);
    }

    /// A command stamped `stamp` was made while the world on screen was the newest
    /// frame's.
    pub(crate) fn command_sent(&mut self, stamp: i32) {
        let Some(presented) = self.presented else {
            return;
        };
        if self.sent.len() == SENT_KEPT {
            self.sent.pop_front();
        }
        self.sent.push_back((stamp, presented));
    }

    /// A snapshot of server time `server_time` shows our commands run up to the one
    /// stamped `acknowledged`. The server ran it within the frame before (`SV_UserMove`
    /// runs a packet's commands on arrival), so half a frame before `server_time` is
    /// when it acted on the other players as the server had them: how far that is past
    /// what was on screen when the command was made is how far ahead they should be
    /// drawn. It takes in the whole round, the interpolation and `cl_timeNudge`, which
    /// half the ping leaves out.
    ///
    /// The command is the newest made at or before `acknowledged`: with `pmove_fixed`
    /// the server rounds a command's time up to its `pmove_msec` (`ClientThink_real`),
    /// so `commandTime` need not be any stamp sent. Nothing made since the snapshot
    /// before (a lost packet), or no frame length to go by, measures nothing.
    pub(crate) fn observe_execution(&mut self, server_time: i32, acknowledged: i32) {
        let frame = self
            .last_snapshot
            .replace(server_time)
            .map(|before| server_time - before)
            .filter(|frame| (1..=LONGEST_FRAME).contains(frame));
        let mut run = None;
        while let Some(&(stamp, presented)) = self.sent.front() {
            if stamp > acknowledged {
                break;
            }
            run = Some(presented);
            self.sent.pop_front();
        }
        let (Some(presented), Some(frame)) = (run, frame) else {
            return;
        };
        let gap = (i64::from(server_time) - i64::from(frame) / 2 - presented) as f32;
        if !(0.0..=1_000.0).contains(&gap) {
            return;
        }
        self.measured = Some(match self.measured {
            Some(measured) => measured + (gap - measured) * FOLLOW,
            None => gap,
        });
    }

    /// The averaged ping and measured gap, for [`COMMAND`].
    pub(crate) fn readings(&self) -> (Option<f32>, Option<f32>) {
        (self.average, self.measured)
    }

    fn high_ping(&self) -> Option<f32> {
        self.average.filter(|ping| *ping >= FROM_PING)
    }

    /// How far ahead other players are drawn: the measured gap
    /// ([`Self::observe_execution`]), half the ping until there is one, at most
    /// [`MAX_LEAD`], and none under [`FROM_PING`].
    pub(crate) fn lead_millis(&self) -> i64 {
        self.high_ping().map_or(0, |ping| {
            (self.measured.unwrap_or(ping / 2.0).round() as i64).clamp(0, MAX_LEAD)
        })
    }

    /// `cg_errorDecay` raised to one and a half pings, at most [`MAX_DECAY`], from
    /// [`FROM_PING`]; never lowered.
    pub(crate) fn error_decay(&self, set: f32) -> f32 {
        self.high_ping()
            .map_or(set, |ping| set.max((ping * 1.5).min(MAX_DECAY)))
    }
}

/// `ET_PLAYER` and `ET_NPC`: what stands on one of these goes with its lead.
const ET_PLAYER: u8 = 1;
const ET_NPC: u8 = 13;

/// What `entity` stands on when that is not the world nor nothing: a lift, a door, a
/// vehicle or another player.
fn standing_on(entity: &sjk_protocol::EntityState) -> Option<u16> {
    let ground = entity.ground_entity_num();
    (ground != ON_WORLD && ground != ON_NOTHING).then_some(ground)
}

/// Add to `exempt` the players standing on something drawn as sent: a lift, a door or
/// another mover (led, they would be drawn off it), or a player or NPC that is itself
/// exempt (our own player, the vehicle ridden, or one on a lift), however they are
/// stacked. A player standing on a led player is led with them: exempted, two
/// players pressed together, one now and then on the other, switched each snapshot.
fn exempt_standing(snapshot: &sjk_protocol::Snapshot, exempt: &mut Vec<sjk_runtime::EntityId>) {
    let id = |number: u16| sjk_runtime::EntityId::new(u64::from(number) + 1);
    let actor = |number: u16| {
        snapshot
            .entities
            .iter()
            .find(|state| state.number() == number)
            .is_some_and(|state| matches!(state.entity_type(), ET_PLAYER | ET_NPC))
    };
    // A stack is a few high at most; each pass settles one more level.
    for _ in 0..4 {
        let before = exempt.len();
        for state in &snapshot.entities {
            let Some(ground) = standing_on(state) else {
                continue;
            };
            if !exempt.contains(&id(state.number()))
                && (!actor(ground) || exempt.contains(&id(ground)))
            {
                exempt.push(id(state.number()));
            }
        }
        if exempt.len() == before {
            break;
        }
    }
}

/// `cl_packetdup` raised for the snapshots lost in the newest [`LOSS_WINDOW`]: to 2 for
/// one or two, to 3 for more; never lowered.
pub(crate) fn packet_dup(set: usize, lost: usize) -> usize {
    match lost {
        0 => set,
        1 | 2 => set.max(2),
        _ => set.max(3),
    }
}

/// The lagometer's lost snapshots (its `-1` columns) among the newest [`LOSS_WINDOW`].
pub(crate) fn lost_snapshots(samples: &sjk_client::LagometerSamples) -> usize {
    (0..LOSS_WINDOW)
        .filter(|offset| samples.snapshot_newest(*offset).ping < 0)
        .count()
}

impl crate::GpuState {
    /// [`COMMAND`]: the switch, the ping and measured gap, the lead drawn, how far
    /// other players are carried on, lost packets and correction smoothing.
    pub(crate) fn high_ping_report(&self) -> Vec<String> {
        let console = self.console.as_ref();
        let on = console
            .and_then(|console| console.bool_cvar(CVAR))
            .unwrap_or(false);
        let helper = &self.high_ping_helper;
        let (ping, measured) = helper.readings();
        let millis =
            |value: Option<f32>| value.map_or("-".to_owned(), |value| format!("{value:.0} ms"));
        let mut lines = vec![
            format!(
                "^3High ping helper^7 ({CVAR}): {}",
                if on { "^2on" } else { "^1off" }
            ),
            format!(
                "ping {} (active from {FROM_PING:.0}); gap measured {} (half the ping {})",
                millis(ping),
                millis(measured),
                millis(ping.map(|ping| ping / 2.0)),
            ),
        ];
        let led = self
            .live_world
            .entities()
            .filter(|entity| entity.lead_millis() > 0)
            .count();
        // How far ahead each led player really shows: the lead, unless it reaches past
        // the newest snapshot by more than the player is carried on.
        let shown: Vec<i64> = helper.presented.map_or_else(Vec::new, |presented| {
            self.live_world
                .entities()
                .filter(|entity| entity.lead_millis() > 0)
                .map(|entity| {
                    let newest_ahead = entity.current().time_millis - presented;
                    entity
                        .lead_millis()
                        .min(newest_ahead + entity.furthest_past_newest())
                        .max(0)
                })
                .collect()
        });
        let lead = self
            .live_world
            .entities()
            .map(sjk_runtime::SceneEntity::lead_millis)
            .max()
            .unwrap_or(0);
        lines.push(format!(
            "drawn ahead {lead} ms (at most {MAX_LEAD}); {led} players led"
        ));
        if let Some(least) = shown.iter().min() {
            lines.push(format!(
                "really shown ahead: average {} ms, least {least} ms",
                shown.iter().sum::<i64>() / shown.len() as i64,
            ));
        }
        if led > 0 {
            lines.push(format!(
                "carried on at most {} ms past the newest snapshot; wrong guesses glide over {} ms",
                sjk_runtime::MAX_LEAD_PAST_NEWEST,
                sjk_runtime::CORRECTION_MILLIS,
            ));
        }
        let set_dup = console
            .and_then(|console| console.integer_cvar("cl_packetdup"))
            .unwrap_or(1)
            .max(0) as usize;
        let lost = lost_snapshots(&self.lagometer);
        let dup = if on {
            packet_dup(set_dup, lost)
        } else {
            set_dup
        };
        let set_decay = console
            .and_then(|console| console.float_cvar("cg_errorDecay"))
            .unwrap_or(f64::from(sjk_client::DEFAULT_ERROR_DECAY_MILLIS))
            as f32;
        let decay = if on {
            helper.error_decay(set_decay)
        } else {
            set_decay
        };
        lines.push(format!(
            "lost {lost} of the last {LOSS_WINDOW} snapshots; packet dup {dup} (set {set_dup}); corrections smoothed {decay:.0} ms"
        ));
        lines
    }

    /// Set this frame's lead of other players and correction smoothing from the switch
    /// and the ping: a remote live game only, never a demo or a local one.
    pub(crate) fn apply_high_ping_helper(&mut self, presentation_time: i64) {
        self.high_ping_helper.presented(presentation_time);
        let set_decay =
            self.console
                .as_ref()
                .and_then(|console| console.float_cvar("cg_errorDecay"))
                .unwrap_or(f64::from(sjk_client::DEFAULT_ERROR_DECAY_MILLIS)) as f32;
        let on = self
            .console
            .as_ref()
            .and_then(|console| console.bool_cvar(CVAR))
            .unwrap_or(false);
        let remote = self.demo_session.is_none()
            && self
                .live_session
                .as_ref()
                .is_some_and(|session| !session.is_local());
        let Some(session) = self.live_session.as_ref().filter(|_| on && remote) else {
            if std::mem::take(&mut self.high_ping_helper.leading) {
                self.live_world.lead_actors(
                    sjk_runtime::Lead {
                        now_millis: presentation_time,
                        ..sjk_runtime::Lead::default()
                    },
                    &[],
                );
            }
            self.local_prediction.set_error_decay_millis(set_decay);
            self.local_prediction.set_led_boxes(std::iter::empty());
            self.missile_lead.off(presentation_time);
            return;
        };
        // Our own player (or the one followed) and the vehicle ridden are drawn as
        // the prediction or the camera has them; players on moving ground as sent.
        let snapshot = session.latest_snapshot();
        let player = &snapshot.player;
        let own = sjk_runtime::EntityId::new(u64::from(player.client_num()) + 1);
        let vehicle = player.vehicle_entity_num();
        let helper = &mut self.high_ping_helper;
        helper.exempt.clear();
        helper.exempt.push(own);
        if vehicle != 0 {
            helper
                .exempt
                .push(sjk_runtime::EntityId::new(u64::from(vehicle) + 1));
        }
        exempt_standing(snapshot, &mut helper.exempt);
        // Players in the air land on the floor under their fall, not through it:
        // traced once a snapshot each, before the lead draws them; none while no one
        // is led.
        helper.floors.clear();
        helper.ways.clear();
        helper.solids.clear();
        let leading = helper.lead_millis() > 0;
        // Players and NPCs only, once a snapshot each: none at all most frames.
        let traced = |entity: &&sjk_runtime::SceneEntity| {
            leading
                && entity.kind == sjk_runtime::EntityKind::Actor
                && !helper.exempt.contains(&entity.id)
        };
        let due =
            self.live_world.entities().filter(traced).any(|entity| {
                entity.unfloored_fall().is_some() || entity.unchecked_walk().is_some()
            });
        if due {
            // Not players, NPCs (vehicles among them) nor missiles: only what is
            // built into the map, at the newest snapshot.
            let time = snapshot.server_time;
            helper.solids.extend(
                sjk_client::legacy_scene_entities(session.game_state(), snapshot)
                    .filter(|state| !matches!(state.entity_type(), 1 | 3 | 13))
                    .filter_map(|state| {
                        crate::local_prediction::movers::Collider::from_entity(
                            state, time, time, false,
                        )
                    }),
            );
        }
        for entity in self.live_world.entities().filter(|_| due) {
            if entity.kind != sjk_runtime::EntityKind::Actor || helper.exempt.contains(&entity.id) {
                continue;
            }
            if let Some((start, time, end)) = entity.unfloored_fall() {
                let floor = floor_under(&self.bsp, &mut helper.scratch, &helper.solids, start, end);
                helper.floors.push((entity.id, time, floor));
            }
            if let Some((start, time, end, reach)) = entity.unchecked_walk() {
                let way = way_ahead(
                    &self.bsp,
                    &mut helper.scratch,
                    &helper.solids,
                    start,
                    end,
                    reach,
                );
                helper.ways.push((entity.id, time, way));
            }
        }
        for &(id, time, floor) in &helper.floors {
            self.live_world.set_floor(id, time, floor);
        }
        for &(id, time, way) in &helper.ways {
            self.live_world.set_way(id, time, way);
        }
        let gravity = match player.gravity() {
            gravity if gravity > 0 => gravity as f32,
            _ => DEFAULT_GRAVITY,
        };
        let lead = sjk_runtime::Lead {
            millis: helper.lead_millis(),
            now_millis: presentation_time,
            gravity,
        };
        helper.leading = lead.millis > 0;
        self.live_world.lead_actors(lead, &helper.exempt);
        // Our prediction collides with them where they are drawn: where the server has
        // them when it runs our commands.
        self.local_prediction.set_led_boxes(
            self.live_world
                .entities()
                .filter(|entity| {
                    entity.kind == sjk_runtime::EntityKind::Actor && entity.lead_millis() > 0
                })
                .filter_map(|entity| {
                    let number = u16::try_from(entity.id.get().checked_sub(1)?).ok()?;
                    Some((number, entity.sample(presentation_time).translation))
                }),
        );
        // Missiles in flight with them (`missile_lead`).
        self.missile_lead.update(
            snapshot,
            presentation_time,
            lead.millis,
            &self.bsp,
            &self.live_world,
            own,
            self.local_prediction
                .predicted_state()
                .map(|predicted| predicted.origin),
        );
        self.local_prediction
            .set_error_decay_millis(self.high_ping_helper.error_decay(set_decay));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lead is measured: a command made while the screen showed time 1_000, run by
    /// the server in the 25 ms frame ending at 1_170, puts other players about 157 ms
    /// ahead, far more than half an 80 ms ping.
    #[test]
    fn the_lead_is_the_measured_gap_not_half_the_ping() {
        let mut helper = HighPingHelper::default();
        helper.observe_ping(80);
        assert_eq!(helper.lead_millis(), 40, "half the ping until measured");
        helper.observe_execution(1_120, 0);
        for step in 0..4 {
            helper.presented(1_000 + step);
            helper.command_sent(500 + step as i32);
        }
        helper.observe_execution(1_145, 499); // Not ours yet.
        helper.observe_execution(1_170, 501); // 500 was run before, 501 in this frame.
        assert_eq!(helper.lead_millis(), 1_170 - 12 - 1_001);
        // `pmove_fixed` rounds 503 up to 504: still 503's, the newest at or before it.
        helper.observe_execution(1_195, 504);
        let lead = helper.lead_millis();
        assert!(lead > 157 && lead < 170, "{lead}");
        // Nothing made since: nothing measured.
        helper.observe_execution(1_220, 504);
        assert_eq!(helper.lead_millis(), lead);
        // A gap past `MAX_LEAD` is held to it.
        helper.measured = Some(900.0);
        assert_eq!(helper.lead_millis(), MAX_LEAD);
        helper.forget();
        assert_eq!(helper.lead_millis(), 0);
    }

    /// Sol's review of #518: a player on a lift is drawn as sent, not led off it.
    #[test]
    fn only_players_on_moving_ground_are_left_unled() {
        let state = |number: u16, kind: u8, ground: u16| {
            let mut state =
                sjk_protocol::EntityState::zero(number, &sjk_protocol::LEGACY_ENTITY_FIELDS);
            state.set_raw_field(8, u32::from(kind));
            state.set_raw_field(22, u32::from(ground));
            state
        };
        let snapshot = sjk_protocol::Snapshot {
            message_sequence: 1,
            reliable_acknowledge: 0,
            server_commands: Vec::new(),
            server_time: 1_000,
            delta_from: None,
            flags: 0,
            area_mask: Vec::new(),
            player: sjk_protocol::PlayerState::zero(),
            vehicle_player: None,
            entities: vec![
                state(5, ET_PLAYER, ON_WORLD),
                state(6, ET_PLAYER, ON_NOTHING),
                // On a lift.
                state(7, ET_PLAYER, 40),
                state(40, 6, ON_NOTHING),
                // On a led player: led too, not switched each time they press together.
                state(8, ET_PLAYER, 9),
                state(9, ET_PLAYER, ON_WORLD),
                // On our own player (client 0), and on the one on the lift.
                state(10, ET_PLAYER, 0),
                state(11, ET_PLAYER, 7),
            ],
            consumed_bits: 0,
        };
        let id = |number: u64| sjk_runtime::EntityId::new(number + 1);
        let mut exempt = vec![id(0)];
        exempt_standing(&snapshot, &mut exempt);
        exempt.sort();
        assert_eq!(exempt, [id(0), id(7), id(10), id(11)]);
    }

    #[test]
    fn a_low_ping_changes_nothing() {
        let mut helper = HighPingHelper::default();
        assert_eq!(helper.lead_millis(), 0, "no ping yet");
        for _ in 0..100 {
            helper.observe_ping(40);
        }
        assert_eq!(helper.lead_millis(), 0);
        assert_eq!(helper.error_decay(100.0), 100.0);
    }

    #[test]
    fn a_high_ping_leads_half_of_it_up_to_the_cap() {
        let mut helper = HighPingHelper::default();
        helper.observe_ping(120);
        assert_eq!(helper.lead_millis(), 60);
        assert_eq!(helper.error_decay(100.0), 180.0);
        assert_eq!(helper.error_decay(300.0), 300.0, "a longer set value stays");
        helper.forget();
        helper.observe_ping(900);
        assert_eq!(helper.lead_millis(), MAX_LEAD);
        assert_eq!(helper.error_decay(100.0), MAX_DECAY);
        helper.observe_ping(sjk_client::NO_MATCH_PING);
        assert_eq!(helper.lead_millis(), MAX_LEAD, "999 is no ping");
    }

    #[test]
    fn the_average_follows_a_ping_that_changes_gradually() {
        let mut helper = HighPingHelper::default();
        helper.observe_ping(150);
        helper.observe_ping(30);
        assert!(
            helper.lead_millis() > 60,
            "one low snapshot does not turn it off"
        );
        for _ in 0..200 {
            helper.observe_ping(30);
        }
        assert_eq!(helper.lead_millis(), 0);
    }

    #[test]
    fn lost_snapshots_raise_the_repeats_and_never_lower_them() {
        assert_eq!(packet_dup(1, 0), 1);
        assert_eq!(packet_dup(0, 0), 0);
        assert_eq!(packet_dup(1, 1), 2);
        assert_eq!(packet_dup(1, 5), 3);
        assert_eq!(packet_dup(5, 5), 5);
        let mut samples = sjk_client::LagometerSamples::new();
        for sequence in [1, 2, 4, 5, 8] {
            samples.add_received(sequence, 90, 0);
        }
        assert_eq!(lost_snapshots(&samples), 3);
    }
}
