use super::*;
use crate::gamestate_write::write_gamestate_block_on;
use crate::{
    EntityState, GameState, LEGACY_ENTITY_FIELDS, MAX_CONFIGSTRINGS, MessageWriter, PlayerState,
    ServiceCommand, SnapshotHeader, SnapshotWriter, decode_initial_gamestate,
    decode_initial_gamestate_offering, decode_snapshot, write_initial_gamestate,
};

const GIVEN: &[u8] = br"\mapname\mp/ffa3\jofcs\2660";
const EXTENDED: SoundWire = SoundWire {
    extended: true,
    map_has_more: true,
};
const STOCK: SoundWire = SoundWire {
    extended: false,
    map_has_more: true,
};
const EVENT_PARM: usize = 42;
const LOOP_SOUND: usize = 55;
const NPC_SOUNDS: [usize; 4] = [80, 103, 104, 105];

fn speaker(sound: u32) -> EntityState {
    let mut entity = EntityState::zero(70, &LEGACY_ENTITY_FIELDS);
    for field in [EVENT_PARM, LOOP_SOUND].into_iter().chain(NPC_SOUNDS) {
        entity.set_raw_field(field, sound);
    }
    entity
}

fn gamestate(server_info: &[u8], sounds: SoundWire, offer: WireOffer) -> GameState {
    let mut message = MessageWriter::new(sounds.message_bytes());
    message.write_i32(0).unwrap();
    let last = sounds.config_strings() - 1;
    write_gamestate_block_on(
        &mut message,
        7,
        [(0, server_info), (last, b"env/last".as_slice())],
        &[speaker(1_000)],
        0,
        0,
        sounds.into(),
    )
    .unwrap();
    message.write_u8(ServiceCommand::End as u8).unwrap();
    decode_initial_gamestate_offering(&message.finish().unwrap(), offer)
        .unwrap()
        .game_state
}

#[test]
fn every_number_has_its_own_configstring_and_no_stock_one_moves() {
    assert_eq!(sound_config_string(255), 1_066);
    assert_eq!(sound_config_string(256), MAX_CONFIGSTRINGS);
    assert_eq!(sound_config_string(1_023), 2_467);
    assert_eq!(effect_config_string(63), 1_418);
    assert_eq!(effect_config_string(64), 2_468);
    assert_eq!(effect_config_string(255), 2_659);
    assert_eq!(MAX_CONFIGSTRINGS_EXTENDED.to_string(), MORE_SOUNDS_VALUE);
    for index in 0..=MAX_CONFIGSTRINGS_EXTENDED {
        let (sound, effect) = (config_string_sound(index), config_string_effect(index));
        assert!(sound.is_none() || effect.is_none());
        assert!(sound.is_none_or(|number| sound_config_string(number) == index));
        assert!(effect.is_none_or(|number| effect_config_string(number) == index));
        assert_eq!(
            sound.is_some() || effect.is_some(),
            matches!(index, 811..=1_066 | 1_355..=1_418 | 1_700..=2_659)
        );
    }
}

#[test]
fn a_connection_without_the_key_gets_no_sound_for_a_number_it_cannot_have() {
    assert_eq!(EXTENDED.sent(1_000), 1_000);
    assert_eq!(STOCK.sent(1_000), 0);
    assert_eq!(STOCK.sent(255), 255);
    assert_eq!(STOCK.sent_whole(1_000), 0);
    assert_eq!(EXTENDED.sent_whole(1_000), 1_000);
    // On a map without the extra numbers the fields are cut as they always were.
    for extended in [false, true] {
        let wire = SoundWire {
            extended,
            map_has_more: false,
        };
        assert_eq!(wire.sent(0x123) & 0xff, 0x23);
        assert_eq!(wire.sent(0x123) >> wire.number_bits(), u32::from(!extended));
        assert_eq!(wire.sent_whole(0x123), 0x123);
    }
}

#[test]
fn a_gamestate_is_extended_only_when_asked_and_given() {
    let game = gamestate(GIVEN, EXTENDED, WireOffer::ALL);
    assert!(game.sound_wire().extended);
    assert_eq!(game.config_string(2_659), Some(b"env/last".as_slice()));
    let baseline = game.baseline(70).unwrap();
    assert_eq!(baseline.event_index(), 1_000);
    assert_eq!(baseline.loop_sound(), 1_000);
    assert_eq!(baseline.npc_sound_sets(), [1_000; 4]);

    for (info, offer) in [
        (GIVEN, WireOffer::default()),
        (br"\mapname\mp/ffa3".as_slice(), WireOffer::ALL),
        (br"\jofcs\1700", WireOffer::ALL),
    ] {
        let game = gamestate(info, STOCK, offer);
        assert!(!game.sound_wire().extended);
        assert_eq!(game.baseline(70).unwrap().loop_sound(), 0);
    }
}

#[test]
fn a_stock_gamestate_has_no_extra_configstring() {
    let mut message = MessageWriter::new(1_024);
    message.write_i32(0).unwrap();
    write_gamestate_block_on(
        &mut message,
        7,
        [(MAX_CONFIGSTRINGS, b"sound/a.wav".as_slice())],
        &[],
        0,
        0,
        STOCK.into(),
    )
    .unwrap();
    message.write_u8(ServiceCommand::End as u8).unwrap();
    assert_eq!(
        decode_initial_gamestate(&message.finish().unwrap()),
        Err(crate::GameStateError::InvalidConfigStringIndex(1_700))
    );
}

#[test]
fn a_recorded_demo_gamestate_keeps_the_extra_sounds() {
    let game = gamestate(GIVEN, EXTENDED, WireOffer::ALL);
    let payload = write_initial_gamestate(3, &game).unwrap();
    let replayed = decode_initial_gamestate_offering(&payload, WireOffer::ALL)
        .unwrap()
        .game_state;
    assert!(replayed.sound_wire().extended);
    assert_eq!(replayed.config_string(2_659), game.config_string(2_659));
    assert_eq!(replayed.baseline(70), game.baseline(70));
}

#[test]
fn snapshots_carry_the_numbers_in_the_gamestates_format() {
    for (info, wire, sent) in [
        (GIVEN, EXTENDED, 1_000),
        (br"\mapname\mp/ffa3".as_slice(), STOCK, 0),
    ] {
        let game = gamestate(info, wire, WireOffer::ALL);
        let mut player = PlayerState::zero();
        // `eventParms[1]`, `externalEventParm`, `eventParms[0]`, `loopSound`.
        for field in [60, 64, 65, 75] {
            player.set_raw_field(field, 1_000);
        }
        let entities = [speaker(700)];
        let mut message = MessageWriter::new(4_096);
        message.write_i32(0).unwrap();
        SnapshotWriter::default()
            .write_frame(
                &mut message,
                &SnapshotHeader {
                    server_time: 1_000,
                    distance: 0,
                    flags: 0,
                    area_mask: &[],
                    sounds: wire,
                },
                None,
                (&player).into(),
                entities.iter(),
                |_| None,
            )
            .unwrap();
        message.write_u8(ServiceCommand::End as u8).unwrap();
        let read = decode_snapshot(&message.finish().unwrap(), 1, &game, None).unwrap();
        for field in [60, 64, 65, 75] {
            assert_eq!(read.player.raw_field(field), Some(sent), "field {field}");
        }
        let expected = if wire.extended { 700 } else { 0 };
        assert_eq!(read.entities[0].loop_sound(), expected);
        assert_eq!(read.entities[0].event_index(), expected);
        assert_eq!(read.entities[0].number(), 70);
    }
}
