//! The high ping helper (`cg_highPingHelper`, Settings > Network): one switch for players
//! far from the server (100 ms and more), with three parts that only change what this
//! client draws and how often it repeats its own commands.
//!
//! - **Other players led.** At a ping of [`FROM_PING`] or more every other player is
//!   drawn half the ping ahead (at most [`MAX_LEAD`]), carried on past the newest snapshot
//!   at the velocity the server sent, falling in the air, for at most
//!   [`sjk_runtime::MAX_LEAD_PAST_NEWEST`] ([`sjk_runtime::World::lead_actors`]). The
//!   server decides hits and blocks on where it has players when our commands reach it,
//!   about half a ping after we drew them; drawn this much later they stand nearer to
//!   that. When a snapshot shows a guess was wrong (a sharp turn), the player glides to
//!   it over [`sjk_runtime::CORRECTION_MILLIS`] instead of jumping, and a player whose
//!   guesses keep missing (a duellist changing direction) is carried on less far. Our
//!   own player, the one followed, the vehicle ridden and players standing on a lift or
//!   another moving thing (which would be led off it) are drawn as before, and the
//!   command stamps are untouched, so anti-cheats that read them (JoF's Heimdall) see
//!   nothing new.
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
/// The average ping from which other players are led and corrections softened.
pub(crate) const FROM_PING: f32 = 60.0;
/// The furthest other players are drawn ahead, in milliseconds.
pub(crate) const MAX_LEAD: i64 = 100;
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
    /// Whether other players were led last frame, so switching off clears it once.
    leading: bool,
    /// The players drawn as sent this frame; kept to spare a per-frame allocation.
    exempt: Vec<sjk_runtime::EntityId>,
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

    /// Forget the ping: another session or map.
    pub(crate) fn forget(&mut self) {
        self.average = None;
    }

    fn high_ping(&self) -> Option<f32> {
        self.average.filter(|ping| *ping >= FROM_PING)
    }

    /// How far ahead other players are drawn: half the ping, at most [`MAX_LEAD`], and
    /// none under [`FROM_PING`].
    pub(crate) fn lead_millis(&self) -> i64 {
        self.high_ping()
            .map_or(0, |ping| ((ping / 2.0).round() as i64).min(MAX_LEAD))
    }

    /// `cg_errorDecay` raised to one and a half pings, at most [`MAX_DECAY`], from
    /// [`FROM_PING`]; never lowered.
    pub(crate) fn error_decay(&self, set: f32) -> f32 {
        self.high_ping()
            .map_or(set, |ping| set.max((ping * 1.5).min(MAX_DECAY)))
    }
}

/// The entity of a player standing on something that moves (a lift, a door, a vehicle
/// or another player), not on the world or in the air: led, it would be drawn off it.
fn on_moving_ground(entity: &sjk_protocol::EntityState) -> Option<sjk_runtime::EntityId> {
    let ground = entity.ground_entity_num();
    (ground != ON_WORLD && ground != ON_NOTHING)
        .then(|| sjk_runtime::EntityId::new(u64::from(entity.number()) + 1))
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
    /// Set this frame's lead of other players and correction smoothing from the switch
    /// and the ping: a remote live game only, never a demo or a local one.
    pub(crate) fn apply_high_ping_helper(&mut self, presentation_time: i64) {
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
                self.live_world
                    .lead_actors(sjk_runtime::Lead::default(), &[]);
            }
            self.local_prediction.set_error_decay_millis(set_decay);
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
        helper
            .exempt
            .extend(snapshot.entities.iter().filter_map(on_moving_ground));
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
        self.local_prediction
            .set_error_decay_millis(self.high_ping_helper.error_decay(set_decay));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sol's review of #518: a player on a lift is drawn as sent, not led off it.
    #[test]
    fn only_players_on_moving_ground_are_left_unled() {
        let mut entity = sjk_protocol::EntityState::zero(5, &sjk_protocol::LEGACY_ENTITY_FIELDS);
        for (ground, exempt) in [(ON_WORLD, false), (ON_NOTHING, false), (40, true)] {
            assert!(entity.set_raw_field(22, u32::from(ground)));
            assert_eq!(
                on_moving_ground(&entity),
                exempt.then(|| sjk_runtime::EntityId::new(6)),
                "ground {ground}"
            );
        }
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
        helper.observe_ping(400);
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
