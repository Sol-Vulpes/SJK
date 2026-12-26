//! A fall to death's scream plays out whole: the landing (`EV_FALL`, `EV_ROLL`), the fall
//! damage's pain (`EV_PAIN`), the death cry (`EV_DEATH1-3`) and the death's voice mute
//! (`EV_MUTE_SOUND`) that follow it stay silent until the player respawns. A deadly fall
//! onto solid ground, with no scream, sounds as before. With `s_pitScreamWhole` a body
//! killed in the air by a fall or a map's hurt (a void with no scream) lands silently.
use super::*;
use crate::maintained_sounds::LegacyMaintainedActionKind;
use sjk_protocol::{CS_PLAYERS, LEGACY_ENTITY_FIELDS, PlayerState};

/// The `CS_SOUNDS` slot of `*falling1.wav`.
const FALLING: u8 = 13;
/// The falling player.
const FALLER: u16 = 5;
/// Another player, landing hard at the same time.
const OTHER: u16 = 6;

fn adapter() -> LegacySoundAdapter {
    let mut vfs = VirtualFileSystem::new();
    vfs.mount_memory(
        "test",
        [
            "sound/player/fallsplat.wav",
            "sound/player/land1.wav",
            "sound/chars/kyle/misc/falling1.wav",
            "sound/chars/kyle/misc/land1.wav",
            "sound/chars/kyle/misc/pain25.wav",
            "sound/chars/kyle/misc/death1.wav",
            "sound/chars/kyle/misc/jump1.wav",
            "sound/player/roll1.wav",
        ]
        .into_iter()
        .map(|path| (path.to_owned(), b"wav".to_vec())),
    )
    .unwrap();
    let mut game = GameState::empty_local(0);
    game.replace_config_string(CS_SOUNDS + usize::from(FALLING), b"*falling1.wav".to_vec())
        .unwrap();
    for client in [FALLER, OTHER] {
        game.replace_config_string(
            CS_PLAYERS + usize::from(client),
            b"n\\Kyle\\model\\kyle/default".to_vec(),
        )
        .unwrap();
    }
    let mut next = 0;
    LegacySoundAdapter::new(&game, &vfs, |_, _| {
        next += 1;
        Some(SoundHandle(next))
    })
}

/// A temporary entity carrying `event` for `client`.
fn temp_event(number: u16, event: u16, client: u16, parameter: u8) -> EntityState {
    let mut state = EntityState::zero(number, &LEGACY_ENTITY_FIELDS);
    state.set_raw_field(8, u32::from(ET_EVENTS) + u32::from(event));
    state.set_raw_field(32, u32::from(client));
    state.set_raw_field(42, u32::from(parameter));
    state
}

/// Player `client`'s own entity with `event` (`sequence` toggles the event bits, so
/// each one is new).
fn player_event(client: u16, event: u16, parameter: u8, sequence: u32) -> EntityState {
    let mut state = EntityState::zero(client, &LEGACY_ENTITY_FIELDS);
    state.set_raw_field(8, 1);
    state.set_raw_field(32, u32::from(client));
    state.set_raw_field(28, u32::from(event) | (sequence & 3) << 8);
    state.set_raw_field(42, u32::from(parameter));
    state
}

fn snapshot(time: i32, entities: Vec<EntityState>) -> Snapshot {
    let mut player = PlayerState::zero();
    player.set_client_num(0);
    Snapshot {
        message_sequence: time,
        reliable_acknowledge: 0,
        server_commands: Vec::new(),
        server_time: time,
        delta_from: None,
        flags: 0,
        area_mask: Vec::new(),
        player,
        vehicle_player: None,
        entities,
        consumed_bits: 0,
    }
}

/// The audible paths a snapshot plays, by source.
fn played(adapter: &mut LegacySoundAdapter, snapshot: &Snapshot) -> Vec<(u16, String)> {
    adapter.observe_snapshot(snapshot);
    adapter
        .decisions()
        .iter()
        .filter_map(|decision| {
            let sound = adapter.sound(decision.sound?)?;
            sound.handle?;
            Some((decision.request.source.0 as u16, sound.path.to_string()))
        })
        .collect()
}

#[test]
fn a_pit_scream_is_not_cut_by_the_landing_or_its_pain() {
    let mut adapter = adapter();
    let scream = played(
        &mut adapter,
        &snapshot(
            1_000,
            vec![temp_event(400, EV_ENTITY_SOUND, FALLER, FALLING)],
        ),
    );
    assert_eq!(
        scream,
        [(FALLER, "sound/chars/kyle/misc/falling1.wav".to_owned())]
    );
    // The body hits the pit's floor: no impact, no land cry, then no pain.
    let landing = played(
        &mut adapter,
        &snapshot(2_500, vec![player_event(FALLER, EV_FALL, 60, 1)]),
    );
    assert_eq!(landing, []);
    let pain = played(
        &mut adapter,
        &snapshot(2_550, vec![player_event(FALLER, EV_PAIN, 20, 2)]),
    );
    assert_eq!(pain, []);
}

#[test]
fn others_and_a_landing_after_respawn_still_sound() {
    let mut adapter = adapter();
    played(
        &mut adapter,
        &snapshot(
            1_000,
            vec![temp_event(400, EV_ENTITY_SOUND, FALLER, FALLING)],
        ),
    );
    // Someone else's hard landing at the same time is heard whole.
    let other = played(
        &mut adapter,
        &snapshot(1_500, vec![player_event(OTHER, EV_FALL, 60, 1)]),
    );
    assert!(
        other.contains(&(OTHER, "sound/player/fallsplat.wav".to_owned())),
        "{other:?}"
    );
    assert!(
        other.contains(&(OTHER, "sound/chars/kyle/misc/land1.wav".to_owned())),
        "{other:?}"
    );
    // The faller respawns, then lands hard: heard again.
    played(
        &mut adapter,
        &snapshot(
            2_000,
            vec![temp_event(402, EV_PLAYER_TELEPORT_IN, FALLER, 0)],
        ),
    );
    let after = played(
        &mut adapter,
        &snapshot(2_500, vec![player_event(FALLER, EV_FALL, 60, 2)]),
    );
    assert!(
        after.contains(&(FALLER, "sound/player/fallsplat.wav".to_owned())),
        "{after:?}"
    );
}

#[test]
fn the_scream_holds_only_for_its_time() {
    let mut adapter = adapter();
    played(
        &mut adapter,
        &snapshot(
            1_000,
            vec![temp_event(400, EV_ENTITY_SOUND, FALLER, FALLING)],
        ),
    );
    let later = played(
        &mut adapter,
        &snapshot(
            1_000 + FALL_SCREAM_MS + 1,
            vec![player_event(FALLER, EV_FALL, 60, 1)],
        ),
    );
    assert!(!later.is_empty());
}

/// The death's `G_MuteSound(number, CHAN_VOICE)` (`trickedentindex2`, `trickedentindex`).
fn mute_voice(number: u16, target: u16) -> EntityState {
    let mut state = EntityState::zero(number, &LEGACY_ENTITY_FIELDS);
    state.set_raw_field(8, u32::from(ET_EVENTS) + u32::from(EV_MUTE_SOUND));
    state.set_raw_field(74, u32::from(target));
    state.set_raw_field(58, CHAN_VOICE);
    state
}

/// The kinds of the maintained actions a snapshot gave, for `source`.
fn actions(adapter: &LegacySoundAdapter, source: u16) -> Vec<LegacyMaintainedActionKind> {
    adapter
        .maintained_actions()
        .iter()
        .filter(|action| action.source.0 == u32::from(source))
        .map(|action| action.kind)
        .collect()
}

/// `FALL_FADE_TIME` (3 s) after the scream the server kills the faller: its death cry
/// and its voice's mute would cut the scream; with `s_pitScreamWhole` neither does. A
/// rolling landing neither.
#[test]
fn the_whole_pit_scream_neither_cries_nor_mutes() {
    let mut adapter = adapter();
    adapter.set_whole_pit_scream(true);
    played(
        &mut adapter,
        &snapshot(
            1_000,
            vec![temp_event(400, EV_ENTITY_SOUND, FALLER, FALLING)],
        ),
    );
    let roll = played(
        &mut adapter,
        &snapshot(2_000, vec![player_event(FALLER, EV_ROLL, 60, 1)]),
    );
    assert_eq!(roll, []);
    let death = played(
        &mut adapter,
        &snapshot(
            4_000,
            vec![player_event(FALLER, 90, 0, 2), mute_voice(401, FALLER)],
        ),
    );
    assert_eq!(death, []);
    // Its loops stop, its voice is not muted.
    assert_eq!(
        actions(&adapter, FALLER),
        [LegacyMaintainedActionKind::Stop]
    );
}

/// Off (the default), the pit death sounds as stock's: the rolling landing stays silent
/// while the scream is due, but the death cry plays and the mute cuts the scream.
#[test]
fn by_default_the_pit_death_cries_and_mutes_as_stock() {
    let mut adapter = adapter();
    played(
        &mut adapter,
        &snapshot(
            1_000,
            vec![temp_event(400, EV_ENTITY_SOUND, FALLER, FALLING)],
        ),
    );
    let roll = played(
        &mut adapter,
        &snapshot(2_000, vec![player_event(FALLER, EV_ROLL, 60, 1)]),
    );
    assert_eq!(roll, []);
    let death = played(
        &mut adapter,
        &snapshot(
            4_000,
            vec![player_event(FALLER, 90, 0, 2), mute_voice(401, FALLER)],
        ),
    );
    assert_eq!(
        death,
        [(FALLER, "sound/chars/kyle/misc/death1.wav".to_owned())]
    );
    assert_eq!(
        actions(&adapter, FALLER),
        [LegacyMaintainedActionKind::Mute]
    );
}

/// A deadly fall onto solid ground voices no scream: its impact, land cry and death cry
/// sound, and a mute of its voice mutes it, as before.
#[test]
fn a_deadly_fall_onto_the_ground_sounds_as_before() {
    let mut adapter = adapter();
    let landing = played(
        &mut adapter,
        &snapshot(1_000, vec![player_event(FALLER, EV_FALL, 60, 1)]),
    );
    assert!(
        landing.contains(&(FALLER, "sound/player/fallsplat.wav".to_owned())),
        "{landing:?}"
    );
    let death = played(
        &mut adapter,
        &snapshot(
            1_100,
            vec![player_event(FALLER, 90, 0, 2), mute_voice(401, FALLER)],
        ),
    );
    assert_eq!(
        death,
        [(FALLER, "sound/chars/kyle/misc/death1.wav".to_owned())]
    );
    assert_eq!(
        actions(&adapter, FALLER),
        [LegacyMaintainedActionKind::Mute]
    );
}

/// `MOD_TRIGGER_HURT` and `MOD_SABER`.
const MOD_TRIGGER_HURT: u8 = 41;
const MOD_SABER: u8 = 3;

/// Player `client`'s entity standing on `ground` (`ENTITYNUM_NONE`, 1023, in the air).
fn player_on(client: u16, ground: u16) -> EntityState {
    let mut state = EntityState::zero(client, &LEGACY_ENTITY_FIELDS);
    state.set_raw_field(8, 1);
    state.set_raw_field(22, u32::from(ground));
    state
}

/// `client`'s death by `means` (`EV_OBITUARY`, the victim in `otherEntityNum`).
fn obituary(number: u16, client: u16, means: u8) -> EntityState {
    let mut state = temp_event(number, EV_OBITUARY, client, means);
    state.set_raw_field(59, u32::from(client));
    state
}

/// [`player_event`] of a dead player (`EF_DEAD`).
fn body_event(client: u16, event: u16, parameter: u8, sequence: u32) -> EntityState {
    let mut state = player_event(client, event, parameter, sequence);
    state.set_raw_field(19, 1 << 1);
    state
}

/// Off (the default), a body killed in the air thuds as stock's does, and makes no land
/// cry (`DoFall`: "corpses crack into the ground").
#[test]
fn by_default_a_body_killed_in_the_air_thuds_as_stock() {
    let mut adapter = adapter();
    played(
        &mut adapter,
        &snapshot(
            1_000,
            vec![
                player_on(FALLER, 1_023),
                obituary(400, FALLER, MOD_TRIGGER_HURT),
            ],
        ),
    );
    let landing = played(
        &mut adapter,
        &snapshot(4_000, vec![body_event(FALLER, EV_FALL, 60, 1)]),
    );
    assert_eq!(landing, [(FALLER, "sound/player/fallsplat.wav".to_owned())]);
}

/// Respawned out of sight, no `EV_PLAYER_TELEPORT_IN` seen, a player landing within the
/// ten seconds is alive and is heard.
#[test]
fn a_player_respawned_out_of_sight_is_heard_landing() {
    let mut adapter = adapter();
    adapter.set_whole_pit_scream(true);
    played(
        &mut adapter,
        &snapshot(
            1_000,
            vec![
                player_on(FALLER, 1_023),
                obituary(400, FALLER, MOD_TRIGGER_HURT),
            ],
        ),
    );
    let landing = played(
        &mut adapter,
        &snapshot(4_000, vec![player_event(FALLER, EV_FALL, 60, 1)]),
    );
    assert!(
        landing.contains(&(FALLER, "sound/player/fallsplat.wav".to_owned())),
        "{landing:?}"
    );
}

/// With `s_pitScreamWhole`, killed in the air by a map's hurt (a void with no scream): the
/// body reaching a floor later makes no impact or pain; after its respawn a landing sounds
/// again.
#[test]
fn a_body_killed_in_the_air_lands_silently() {
    let mut adapter = adapter();
    adapter.set_whole_pit_scream(true);
    played(
        &mut adapter,
        &snapshot(
            1_000,
            vec![
                player_on(FALLER, 1_023),
                obituary(400, FALLER, MOD_TRIGGER_HURT),
            ],
        ),
    );
    let landing = played(
        &mut adapter,
        &snapshot(4_000, vec![body_event(FALLER, EV_FALL, 60, 1)]),
    );
    assert_eq!(landing, []);
    let pain = played(
        &mut adapter,
        &snapshot(4_050, vec![body_event(FALLER, EV_PAIN, 20, 2)]),
    );
    assert_eq!(pain, []);
    played(
        &mut adapter,
        &snapshot(
            5_000,
            vec![temp_event(402, EV_PLAYER_TELEPORT_IN, FALLER, 0)],
        ),
    );
    let after = played(
        &mut adapter,
        &snapshot(5_500, vec![player_event(FALLER, EV_FALL, 60, 3)]),
    );
    assert!(
        after.contains(&(FALLER, "sound/player/fallsplat.wav".to_owned())),
        "{after:?}"
    );
}

/// Only a death by falling or a map's hurt, in the air: killed by a saber in a jump, or
/// by a map's hurt on the ground, the body's landing sounds as before.
#[test]
fn other_deaths_leave_the_landing_as_it_was() {
    for (ground, means) in [(1_023, MOD_SABER), (1_022, MOD_TRIGGER_HURT)] {
        let mut adapter = adapter();
        adapter.set_whole_pit_scream(true);
        played(
            &mut adapter,
            &snapshot(
                1_000,
                vec![player_on(FALLER, ground), obituary(400, FALLER, means)],
            ),
        );
        let landing = played(
            &mut adapter,
            &snapshot(2_000, vec![body_event(FALLER, EV_FALL, 60, 1)]),
        );
        assert!(
            landing.contains(&(FALLER, "sound/player/fallsplat.wav".to_owned())),
            "ground {ground}, means {means}: {landing:?}"
        );
    }
}
