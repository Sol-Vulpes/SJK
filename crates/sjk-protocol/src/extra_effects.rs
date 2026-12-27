//! Effect numbers past the stock ones, on their way to a client without `jofcs`.
//!
//! [`SoundWire::sent`] catches a number that needs more than 8 bits. The extra effects
//! start at 64, and a stock client looks one up in `cgs.gameEffects[MAX_FX]` without
//! checking (`codemp/cgame/cg_ents.c`, `cg_event.c`), so these are sent as 0, none, too.
//! What names an effect depends on the entity: its type and its event.

use crate::{EntityState, PlayerState, STOCK_EFFECTS, SoundWire};

/// `ET_MISSILE`, `ET_FX`, `ET_EVENTS` (`codemp/game/bg_public.h`).
const ET_MISSILE: u32 = 3;
const ET_FX: u32 = 17;
const ET_EVENTS: u32 = 18;
/// `EV_PLAY_EFFECT_ID`, `EV_PLAY_PORTAL_EFFECT_ID`.
const EFFECT_EVENTS: [u32; 2] = [69, 70];
/// `EV_MISSILE_HIT`, `EV_MISSILE_MISS`, `EV_MISSILE_MISS_METAL`.
const IMPACT_EVENTS: [u32; 3] = [85, 86, 87];
/// `EV_EVENT_BITS`: which of an entity's successive events it is.
const EVENT_BITS: u32 = 0x300;
const WP_SABER: u32 = 3;
/// `EF_JETPACK_ACTIVE`: on a missile, a vehicle weapon's shot.
const EF_JETPACK_ACTIVE: u32 = 1 << 11;

const TYPE: usize = 8;
const WEAPON: usize = 14;
const FLAGS: usize = 19;
const EVENT: usize = 28;
const OTHER_ENTITY_NUM2: usize = 39;
const EVENT_PARM: usize = 42;
const MODEL_INDEX: usize = 46;
const EMPLACED_OWNER: usize = 47;

const PLAYER_EXTERNAL_EVENT: usize = 56;
const PLAYER_EXTERNAL_EVENT_PARM: usize = 64;

impl SoundWire {
    /// Field `index` of an entity as this connection is sent it: 0 where it names an
    /// effect the client cannot have.
    pub(crate) fn entity_field(self, state: &EntityState, index: usize) -> Option<u32> {
        let value = state.raw_field(index)?;
        let extra = self.hides_effect(value) && names_effect(state, index);
        Some(if extra { 0 } else { value })
    }

    /// The same for `value` in field `index` of a player state: a vehicle's effects are
    /// events on it.
    pub(crate) fn player_field(self, state: &PlayerState, index: usize, value: u32) -> u32 {
        let extra = index == PLAYER_EXTERNAL_EVENT_PARM
            && self.hides_effect(value)
            && state
                .raw_field(PLAYER_EXTERNAL_EVENT)
                .is_some_and(|event| EFFECT_EVENTS.contains(&(event & !EVENT_BITS)));
        if extra { 0 } else { value }
    }

    const fn hides_effect(self, value: u32) -> bool {
        self.map_has_more && !self.extended && value >= STOCK_EFFECTS as u32
    }
}

fn names_effect(state: &EntityState, index: usize) -> bool {
    let field = |index| state.raw_field(index).unwrap_or(0);
    let entity_type = field(TYPE);
    let event = || {
        let event = match entity_type.checked_sub(ET_EVENTS) {
            Some(event) if event > 0 => event,
            _ => field(EVENT),
        };
        event & !EVENT_BITS
    };
    match index {
        MODEL_INDEX => entity_type == ET_FX,
        EVENT_PARM => EFFECT_EVENTS.contains(&event()),
        // Its trail, or a vehicle weapon's number.
        OTHER_ENTITY_NUM2 => {
            entity_type == ET_MISSILE
                && field(WEAPON) != WP_SABER
                && field(FLAGS) & EF_JETPACK_ACTIVE == 0
        }
        EMPLACED_OWNER => entity_type == ET_MISSILE || IMPACT_EVENTS.contains(&event()),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LEGACY_ENTITY_FIELDS, MessageReader, MessageWriter, read_delta_entity};

    const STOCK: SoundWire = SoundWire {
        extended: false,
        map_has_more: true,
    };

    fn entity(fields: &[(usize, u32)]) -> EntityState {
        let mut entity = EntityState::zero(70, &LEGACY_ENTITY_FIELDS);
        for &(field, value) in fields {
            entity.set_raw_field(field, value);
        }
        entity
    }

    /// `to` as a client that has `from` reads it.
    fn received(from: &EntityState, to: &EntityState, wire: SoundWire) -> EntityState {
        let mut message = MessageWriter::new(1_024);
        crate::write_delta_entity_on(
            &mut message,
            from,
            Some(to),
            true,
            &LEGACY_ENTITY_FIELDS,
            wire,
        )
        .unwrap();
        let bytes = message.finish().unwrap();
        let mut reader = MessageReader::new(&bytes);
        assert_eq!(reader.read_bits(10).unwrap(), 70);
        let mut known = entity(&[]);
        known.copy_from(from);
        for index in 0..LEGACY_ENTITY_FIELDS.len() {
            known.set_raw_field(index, wire.entity_field(from, index).unwrap());
        }
        read_delta_entity(&mut reader, &known, 70, &LEGACY_ENTITY_FIELDS).unwrap()
    }

    #[test]
    fn the_field_numbers_are_the_schemas() {
        for (index, name) in [
            (TYPE, "eType"),
            (WEAPON, "weapon"),
            (FLAGS, "eFlags"),
            (EVENT, "event"),
            (OTHER_ENTITY_NUM2, "otherEntityNum2"),
            (EVENT_PARM, "eventParm"),
            (MODEL_INDEX, "modelindex"),
            (EMPLACED_OWNER, "emplacedOwner"),
        ] {
            assert_eq!(LEGACY_ENTITY_FIELDS[index].name, name);
        }
    }

    #[test]
    fn a_client_without_the_extra_effects_is_told_of_none() {
        let trail = [
            (TYPE, ET_MISSILE),
            (OTHER_ENTITY_NUM2, 64),
            (EMPLACED_OWNER, 255),
        ];
        for (fields, named) in [
            (&[(TYPE, ET_FX), (MODEL_INDEX, 64)][..], &[MODEL_INDEX][..]),
            (&[(TYPE, ET_EVENTS + 69), (EVENT_PARM, 200)], &[EVENT_PARM]),
            (&[(EVENT, 70 | 0x200), (EVENT_PARM, 200)], &[EVENT_PARM]),
            (&trail, &[OTHER_ENTITY_NUM2, EMPLACED_OWNER]),
            (
                &[(EVENT, 86 | 0x100), (EMPLACED_OWNER, 90)],
                &[EMPLACED_OWNER],
            ),
        ] {
            let state = entity(fields);
            let read = received(&entity(&[]), &state, STOCK);
            for &(field, value) in fields {
                let expected = if named.contains(&field) { 0 } else { value };
                assert_eq!(read.raw_field(field), Some(expected), "field {field}");
            }
            let stock_map = received(&entity(&[]), &state, SoundWire::default());
            for &(field, value) in fields {
                assert_eq!(stock_map.raw_field(field), Some(value));
            }
        }
    }

    #[test]
    fn other_numbers_in_the_same_fields_stay() {
        for fields in [
            &[(TYPE, ET_FX), (MODEL_INDEX, 63)][..],
            &[(TYPE, 0), (MODEL_INDEX, 200)],
            &[(TYPE, ET_EVENTS + 68), (EVENT_PARM, 200)],
            &[
                (TYPE, ET_MISSILE),
                (FLAGS, EF_JETPACK_ACTIVE),
                (OTHER_ENTITY_NUM2, 90),
            ],
            &[(TYPE, 1), (EMPLACED_OWNER, 123_456)],
        ] {
            let read = received(&entity(&[]), &entity(fields), STOCK);
            for &(field, value) in fields {
                assert_eq!(read.raw_field(field), Some(value), "field {field}");
            }
        }
    }

    #[test]
    fn a_field_that_stops_or_starts_naming_an_effect_is_sent_again() {
        let effect = entity(&[(EVENT, 69), (EVENT_PARM, 200)]);
        let other = entity(&[(EVENT, 40), (EVENT_PARM, 200)]);
        let read = received(&effect, &other, STOCK);
        assert_eq!(read.raw_field(EVENT_PARM), Some(200));
        let read = received(&other, &effect, STOCK);
        assert_eq!(read.raw_field(EVENT_PARM), Some(0));
    }

    #[test]
    fn a_vehicles_effect_event_loses_only_an_extra_effect() {
        let mut state = PlayerState::zero();
        state.set_raw_field(PLAYER_EXTERNAL_EVENT, 69 | 0x100);
        let parm = PLAYER_EXTERNAL_EVENT_PARM;
        assert_eq!(STOCK.player_field(&state, parm, 64), 0);
        assert_eq!(STOCK.player_field(&state, parm, 63), 63);
        assert_eq!(SoundWire::default().player_field(&state, parm, 64), 64);
        state.set_raw_field(PLAYER_EXTERNAL_EVENT, 40);
        assert_eq!(STOCK.player_field(&state, parm, 64), 64);
    }
}
