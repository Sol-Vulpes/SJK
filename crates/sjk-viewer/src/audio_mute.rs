//! The sounds a local mute silences (`docs/hub-chat.md`, "Muting a player"): every
//! sound whose source is a muted player's entity (footsteps, jumps, pain, taunts, weapon
//! fire, saber swings and hum, Force), every sound the event names them as the cause of
//! ([`sjk_client::LegacySoundDecision::cause`]: a saber hit or block they made, a voice
//! command they gave, the chat beep of their message) and the hum of a saber they
//! threw. The test is a bit test over entity numbers, rebuilt once a snapshot and only
//! while someone is muted, so it costs nothing otherwise.
//!
//! With `s_muteDuels` on ([`DUELS_CVAR`]) a player in no private duel does not hear the
//! players who duel either: every sound of a player whose `bolt1` says it duels, of its
//! thrown saber and its events, as `cg_duelGhost 2` hides them
//! ([`sjk_client::DuelHide::duellists`]), and the hits, blocks and voice commands they
//! cause. Their chat still beeps. In the duel, the two hear each other as before.
//!
//! Force sounds name no player: the server raises them as temporary entities of their
//! own where the player stands (`G_PreDefSound`'s `EV_PREDEFSOUND`: the Force jump,
//! grip, protect and absorb; `G_Sound`'s `EV_GENERAL_SOUND`: push, pull, heal, speed,
//! rage, Mind Trick and the rest). A tracked one (`EF_SOUNDTRACKER`) names its player
//! in `trickedentindex`; the others are the nearest player's, within
//! [`NEAREST_PLAYER`] units ([`AudioMute::observe`]).

use sjk_audio::SourceId;
use sjk_client::DuelHideScope;
use sjk_protocol::{GameState, Snapshot};

/// Every entity number a connection can use (2048 with `jofents`).
const ENTITIES: usize = sjk_protocol::ENTITY_CAPACITY;
/// Game slots the muted mask holds, one bit each.
const CLIENTS: usize = u64::BITS as usize;
/// `ET_PLAYER`, and `ET_EVENTS`, the first event entity type.
const ET_PLAYER: u8 = 1;
const ET_EVENTS: u8 = 18;
/// The events Force sounds come as: `EV_PREDEFSOUND` and `EV_GENERAL_SOUND`.
const EV_PREDEFSOUND: u8 = 40;
const EV_GENERAL_SOUND: u8 = 76;
/// `EF_SOUNDTRACKER`: a `G_Sound` on a tracked channel, naming its player in
/// `trickedentindex`.
const EF_SOUNDTRACKER: u32 = 1 << 24;
/// How far from where a player stands a Force sound naming no one is still theirs
/// (units): the server raises it at the player's origin during the frame, which the
/// snapshot shows at the frame's end.
const NEAREST_PLAYER: f32 = 64.0;

/// Archived player preference: a player in no private duel does not hear the players
/// who duel. Off by default.
pub(crate) const DUELS_CVAR: &str = "s_muteDuels";
/// [`DUELS_CVAR`]'s default.
pub(crate) const DEFAULT_DUELS: bool = false;

/// Which sound sources are silenced.
#[derive(Clone, Debug)]
pub(crate) struct AudioMute {
    /// Muted client slots, as bits.
    clients: u64,
    /// Silenced entity numbers, as bits: the muted clients' own and their thrown sabers,
    /// and what the duellists bring ([`Self::observe`]).
    entities: [u32; ENTITIES / 32],
    /// [`DUELS_CVAR`].
    duels: bool,
    /// The server's family, for whether its missiles carry their owner, and the
    /// serverinfo it was read from (read again only when that changes).
    profile: Option<sjk_client::CompatProfile>,
    server_info: Vec<u8>,
    /// The players duelling as of the last snapshot, as bits, while [`Self::duels`].
    duellists: u64,
    /// The viewer of the last snapshot: its chat beeps name the sender as their cause.
    own: u16,
}

impl Default for AudioMute {
    fn default() -> Self {
        Self {
            clients: 0,
            entities: [0; ENTITIES / 32],
            duels: DEFAULT_DUELS,
            profile: None,
            server_info: Vec::new(),
            duellists: 0,
            own: 0,
        }
    }
}

impl AudioMute {
    /// The muted slots changed (or not: this is called every frame).
    pub(crate) fn set_clients(&mut self, clients: u64) {
        if self.clients == clients {
            return;
        }
        self.clients = clients;
        self.entities = self.own_entities();
    }

    /// [`DUELS_CVAR`], read once a frame.
    pub(crate) fn set_duels(&mut self, duels: bool) {
        self.duels = duels;
    }

    /// The game state of each snapshot: its family says whether a duellist's missiles
    /// can be told by their owner.
    pub(crate) fn observe_game(&mut self, game: &GameState) {
        /// `CS_SERVERINFO`.
        const SERVER_INFO: usize = 0;
        if !self.duels {
            return;
        }
        let info = game.config_string(SERVER_INFO).unwrap_or(&[]);
        if self.profile.is_none() || info != self.server_info.as_slice() {
            self.server_info.clear();
            self.server_info.extend_from_slice(info);
            self.profile = Some(sjk_client::CompatProfile::from_game_state(game));
        }
    }

    /// Note the entities the muted players own among `snapshot`'s (their thrown
    /// sabers) and, with [`DUELS_CVAR`] on and the viewer in no duel, everything of the
    /// players who duel.
    pub(crate) fn observe(&mut self, snapshot: &Snapshot) {
        let hide = self
            .duels
            .then(|| {
                let profile = self
                    .profile
                    .get_or_insert_with(|| sjk_client::CompatProfile::Unknown(String::new()));
                sjk_client::DuelHide::duellists(
                    snapshot,
                    profile,
                    sjk_client::DuelHideSettings {
                        hide_duellists: true,
                        ..Default::default()
                    },
                )
            })
            .flatten();
        let duellists = match hide.map(|hide| hide.scope) {
            Some(DuelHideScope::Duellists(bits)) => bits,
            _ => 0,
        };
        self.own = snapshot.player.client_num();
        if self.clients == 0 && duellists == 0 && self.duellists == 0 {
            return;
        }
        self.duellists = duellists;
        self.entities = self.own_entities();
        for state in &snapshot.entities {
            let number = usize::from(state.number());
            if number < ENTITIES && hide.is_some_and(|hide| hide.hides(state)) {
                self.entities[number / 32] |= 1 << (number % 32);
            }
        }
        self.mark_force_sounds(snapshot);
        if self.clients == 0 {
            return;
        }
        for state in &snapshot.entities {
            let number = usize::from(state.number());
            if (sjk_protocol::player_slots()..ENTITIES).contains(&number)
                && sjk_client::legacy_thrown_saber_owner(state)
                    .is_some_and(|owner| self.client(owner))
            {
                self.entities[number / 32] |= 1 << (number % 32);
            }
        }
    }

    /// Silence the Force sounds of the muted players and the duellists, which name no
    /// player (the module's documentation): a tracked one by its `trickedentindex`,
    /// the rest by the player standing nearest.
    fn mark_force_sounds(&mut self, snapshot: &Snapshot) {
        let silenced = self.clients | self.duellists;
        if silenced == 0 {
            return;
        }
        let own = snapshot.player.client_num();
        for state in &snapshot.entities {
            let number = usize::from(state.number());
            let kind = state.entity_type();
            if number >= ENTITIES
                || kind < ET_EVENTS
                || !matches!(kind - ET_EVENTS, EV_PREDEFSOUND | EV_GENERAL_SOUND)
            {
                continue;
            }
            let player = if state.e_flags() & EF_SOUNDTRACKER != 0 {
                Some(state.tracked_entity_num())
            } else {
                nearest_player(snapshot, state.trajectory_base())
            };
            if player.is_some_and(|player| {
                player != own && usize::from(player) < CLIENTS && silenced & (1 << player) != 0
            }) {
                self.entities[number / 32] |= 1 << (number % 32);
            }
        }
    }

    /// The muted clients' and the duellists' own entities (a client's entity number is
    /// its slot).
    fn own_entities(&self) -> [u32; ENTITIES / 32] {
        let clients = self.clients | self.duellists;
        let mut entities = [0; ENTITIES / 32];
        entities[0] = clients as u32;
        entities[1] = (clients >> 32) as u32;
        entities
    }

    fn client(&self, client: u16) -> bool {
        usize::from(client) < CLIENTS && self.clients & (1 << client) != 0
    }

    /// Whether a sound from `source`, caused by `cause`, is silenced.
    pub(crate) fn silences(&self, source: SourceId, cause: Option<u16>) -> bool {
        if self.clients == 0 && self.duellists == 0 {
            return false;
        }
        let number = source.0 as usize;
        (number < ENTITIES && self.entities[number / 32] & (1 << (number % 32)) != 0)
            || cause.is_some_and(|cause| {
                self.client(cause)
                    // A duellist's chat beep (the viewer's own source) still sounds.
                    || (usize::from(cause) < CLIENTS
                        && self.duellists & (1 << cause) != 0
                        && source.0 != u32::from(self.own))
            })
    }
}

/// The player standing nearest `origin` within [`NEAREST_PLAYER`] units: one of the
/// snapshot's players, or the viewer unless it spectates.
fn nearest_player(snapshot: &Snapshot, origin: [f32; 3]) -> Option<u16> {
    let distance = |at: [f32; 3]| {
        (0..3)
            .map(|axis| (at[axis] - origin[axis]).powi(2))
            .sum::<f32>()
    };
    let viewer = (!snapshot.player.is_spectator())
        .then(|| (snapshot.player.client_num(), snapshot.player.origin()));
    viewer
        .into_iter()
        .chain(
            snapshot
                .entities
                .iter()
                .filter(|state| state.entity_type() == ET_PLAYER)
                .map(|state| (state.number(), state.trajectory_base())),
        )
        .map(|(number, at)| (number, distance(at)))
        .filter(|(_, squared)| *squared <= NEAREST_PLAYER * NEAREST_PLAYER)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(number, _)| number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sjk_protocol::{EntityState, LEGACY_ENTITY_FIELDS, PlayerState};

    /// A snapshot seen by client 0, in no duel, holding `entities`.
    fn seen(entities: Vec<EntityState>) -> Snapshot {
        Snapshot {
            message_sequence: 1,
            reliable_acknowledge: 0,
            server_commands: Vec::new(),
            server_time: 1_000,
            delta_from: None,
            flags: 0,
            area_mask: Vec::new(),
            player: PlayerState::default(),
            vehicle_player: None,
            entities,
            consumed_bits: 0,
        }
    }

    /// Player `number`, duelling (`bolt1`) when `duels`.
    fn player(number: u16, duels: bool) -> EntityState {
        let mut state = EntityState::zero(number, &LEGACY_ENTITY_FIELDS);
        state.set_raw_field(8, 1);
        state.set_raw_field(91, u32::from(duels));
        state
    }

    /// A temporary `EV_SABER_HIT` (18 + 30) made by `owner`.
    fn saber_hit(number: u16, owner: u16) -> EntityState {
        let mut state = EntityState::zero(number, &LEGACY_ENTITY_FIELDS);
        state.set_raw_field(8, 48);
        state.set_raw_field(39, u32::from(owner));
        state
    }

    /// A saber thrown by `owner`, as `w_saber.c` marks it (`genericenemyindex`).
    fn thrown_saber(number: u16, owner: u16) -> EntityState {
        let mut state = EntityState::zero(number, &LEGACY_ENTITY_FIELDS);
        state.set_raw_field(14, 3);
        state.set_raw_field(18, 1_024 + u32::from(owner));
        state
    }

    #[test]
    fn a_muted_players_sounds_are_silenced_and_no_one_elses() {
        let mut mute = AudioMute::default();
        assert!(!mute.silences(SourceId(4), Some(4)), "nobody muted");
        mute.set_clients(1 << 4);
        // Their entity: footsteps, voice, weapon fire, swings, hum.
        assert!(mute.silences(SourceId(4), Some(4)));
        assert!(mute.silences(SourceId(4), None));
        // A saber hit or block they made, a voice command they gave, the beep of their
        // chat: another source, but they are the cause.
        assert!(mute.silences(SourceId(300), Some(4)));
        assert!(mute.silences(SourceId(0), Some(4)));
        // Everyone else, and what nobody is named as the cause of.
        assert!(!mute.silences(SourceId(5), Some(5)));
        assert!(!mute.silences(SourceId(300), None));
        assert!(!mute.silences(SourceId(300), Some(7)));
        // A source outside the table.
        assert!(!mute.silences(SourceId(5_000), None));
    }

    /// A server with more than 32 player slots: a player past slot 31 is silenced, and
    /// nobody else is.
    #[test]
    fn a_muted_player_past_slot_31_is_silenced() {
        let mut mute = AudioMute::default();
        mute.set_clients(1 << 40);
        assert!(mute.silences(SourceId(40), None));
        assert!(mute.silences(SourceId(300), Some(40)));
        assert!(!mute.silences(SourceId(8), Some(8)), "slot 40, not 8");
        assert!(!mute.silences(SourceId(41), Some(41)));
    }

    #[test]
    fn a_saber_they_throw_is_silent_too() {
        let mut mute = AudioMute::default();
        mute.set_clients(1 << 2);
        mute.observe(&seen(vec![thrown_saber(200, 2), thrown_saber(201, 3)]));
        assert!(mute.silences(SourceId(200), None));
        assert!(
            !mute.silences(SourceId(201), None),
            "another player's saber"
        );
        assert!(mute.silences(SourceId(2), None), "the player still");
        mute.set_clients(0);
        assert!(!mute.silences(SourceId(200), None));
    }

    /// `s_muteDuels`: clients 1 and 2 duel, client 3 does not, client 0 looks on.
    #[test]
    fn the_players_who_duel_are_not_heard_with_the_switch_on() {
        let duel = || {
            seen(vec![
                player(1, true),
                player(2, true),
                player(3, false),
                thrown_saber(200, 1),
                saber_hit(300, 2),
            ])
        };
        let mut mute = AudioMute::default();
        mute.observe(&duel());
        assert!(!mute.silences(SourceId(1), None), "off by default");
        mute.set_duels(true);
        mute.observe(&duel());
        // Their bodies, thrown saber, hits and what they cause.
        assert!(mute.silences(SourceId(1), None));
        assert!(mute.silences(SourceId(2), None));
        assert!(mute.silences(SourceId(200), None));
        assert!(mute.silences(SourceId(300), None));
        assert!(mute.silences(SourceId(301), Some(2)), "a voice command");
        // Their chat still beeps, on the viewer's own source.
        assert!(!mute.silences(SourceId(0), Some(1)));
        // The others, and the viewer.
        assert!(!mute.silences(SourceId(3), None));
        assert!(!mute.silences(SourceId(0), None));
        // The duel ends: heard again.
        mute.observe(&seen(vec![player(1, false), player(2, false)]));
        assert!(!mute.silences(SourceId(1), None));
        assert!(!mute.silences(SourceId(300), None));
    }

    /// Player `number` at `x` along the x axis, duelling when `duels`.
    fn player_at(number: u16, duels: bool, x: f32) -> EntityState {
        let mut state = player(number, duels);
        state.set_raw_field(2, x.to_bits());
        state
    }

    /// A temporary Force sound at `x`: `EV_PREDEFSOUND` (40) naming no one, or a tracked
    /// `EV_GENERAL_SOUND` (76) naming `tracked` (`EF_SOUNDTRACKER`, `trickedentindex`).
    fn force_sound(number: u16, x: f32, tracked: Option<u16>) -> EntityState {
        let mut state = EntityState::zero(number, &LEGACY_ENTITY_FIELDS);
        state.set_raw_field(2, x.to_bits());
        match tracked {
            None => {
                state.set_raw_field(8, 18 + 40);
            }
            Some(player) => {
                state.set_raw_field(8, 18 + 76);
                state.set_raw_field(19, EF_SOUNDTRACKER);
                state.set_raw_field(58, u32::from(player));
            }
        }
        state
    }

    /// The user's report on #510: a duellist's Force jump, push, grip and the rest
    /// were still heard. They name no player, and go by who stands nearest or by the
    /// tracked player; another player's Force, the viewer's and one far from everyone
    /// still sound.
    #[test]
    fn a_duellists_force_sounds_are_not_heard() {
        let mut mute = AudioMute::default();
        mute.set_duels(true);
        let snapshot = seen(vec![
            player_at(1, true, 1_000.0),
            player_at(2, true, 1_100.0),
            player_at(3, false, 2_000.0),
            force_sound(400, 1_010.0, None),
            force_sound(401, 1_095.0, None),
            force_sound(402, 2_005.0, None),
            force_sound(403, 0.0, Some(2)),
            force_sound(404, 5.0, None),
            force_sound(405, 5_000.0, None),
        ]);
        mute.observe(&snapshot);
        assert!(
            mute.silences(SourceId(400), None),
            "a duellist's Force jump"
        );
        assert!(mute.silences(SourceId(401), None), "the other's push");
        assert!(
            mute.silences(SourceId(403), None),
            "a tracked loop of theirs"
        );
        assert!(!mute.silences(SourceId(402), None), "a player in no duel");
        assert!(!mute.silences(SourceId(404), None), "the viewer's own");
        assert!(!mute.silences(SourceId(405), None), "near no one");
    }

    /// A player muted on this PC: their Force sounds go silent with them.
    #[test]
    fn a_muted_players_force_sounds_are_silent() {
        let mut mute = AudioMute::default();
        mute.set_clients(1 << 4);
        mute.observe(&seen(vec![
            player_at(4, false, 300.0),
            force_sound(400, 320.0, None),
        ]));
        assert!(mute.silences(SourceId(400), None));
    }

    /// In the duel, the viewer hears its partner (and nothing changes for it).
    #[test]
    fn a_duellist_hears_its_partner() {
        let mut mute = AudioMute::default();
        mute.set_duels(true);
        let mut snapshot = seen(vec![player(1, true), player(3, false)]);
        snapshot.player.set_raw_field(119, 1);
        snapshot.player.set_raw_field(44, 1);
        mute.observe(&snapshot);
        assert!(!mute.silences(SourceId(1), None));
        assert!(!mute.silences(SourceId(3), None));
    }

    /// A player muted on this PC stays silent with the switch on and the duel over.
    #[test]
    fn a_muted_player_stays_silent_after_a_duel() {
        let mut mute = AudioMute::default();
        mute.set_duels(true);
        mute.set_clients(1 << 4);
        mute.observe(&seen(vec![player(1, true), player(4, false)]));
        assert!(mute.silences(SourceId(1), None));
        assert!(mute.silences(SourceId(4), None));
        mute.observe(&seen(vec![player(1, false), player(4, false)]));
        assert!(!mute.silences(SourceId(1), None));
        assert!(mute.silences(SourceId(4), None));
    }
}
