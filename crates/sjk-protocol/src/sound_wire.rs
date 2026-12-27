//! More sounds and effects per map (`jofcs`), negotiated per connection.
//!
//! Protocol 26 has room for 255 sounds and 63 effects: their names are configstrings
//! `CS_SOUNDS + n` and `CS_EFFECTS + n`, and an entity names one in 8 bits. A server that
//! can have more says so with `jofcs\2660` in its `getinfo` answer, and a client that can
//! read them asks with `jofcs=2660` in its connect userinfo, as for `jofents`
//! ([`EntityWire`]). The server then writes `jofcs\2660` into that connection's own
//! serverinfo and from then on sends it:
//!
//! * sounds 256 to 1023 as configstrings 1700 to 2467 and effects 64 to 255 as 2468 to
//!   2659. No stock configstring moves;
//! * every field that names a sound or an effect in 10 bits instead of 8: they are marked
//!   [`EntityFieldEncoding::SoundNumber`](crate::EntityFieldEncoding::SoundNumber) in the
//!   entity schema and `N` in the player-state tables (`snapshot.rs`);
//! * messages of up to [`MAX_EXTENDED_MESSAGE_BYTES`], as a gamestate with that many names
//!   can pass the stock length.
//!
//! A connection without the key gets none of it, bit for bit, and on a map that uses the
//! extra numbers it gets "no sound" in their place.

use crate::{EntityWire, InfoString};

/// The key a server advertises and a client asks with.
pub const MORE_SOUNDS_KEY: &str = "jofcs";
/// Its only value: how many configstrings there are then.
pub const MORE_SOUNDS_VALUE: &str = "2660";

/// Configstrings on a connection with more sounds and effects.
pub const MAX_CONFIGSTRINGS_EXTENDED: usize = CS_EFFECTS_EXTENDED + EFFECT_CAPACITY - STOCK_EFFECTS;
/// Sound numbers any connection can have, and effect numbers: the sizes of a client's
/// tables. A stock server uses the first 256 and 64.
pub const SOUND_CAPACITY: usize = 1_024;
/// See [`SOUND_CAPACITY`].
pub const EFFECT_CAPACITY: usize = 256;
/// `MAX_SOUNDS` and `MAX_FX` of protocol 26.
pub const STOCK_SOUNDS: usize = 256;
/// See [`STOCK_SOUNDS`].
pub const STOCK_EFFECTS: usize = 64;
/// The longest server message on a connection with more sounds and effects: what a
/// fragment's 16-bit offset reaches.
pub const MAX_EXTENDED_MESSAGE_BYTES: usize = 65_532;

const CS_SOUNDS: usize = 811;
const CS_EFFECTS: usize = 1_355;
const CS_SOUNDS_EXTENDED: usize = crate::MAX_CONFIGSTRINGS;
const CS_EFFECTS_EXTENDED: usize = CS_SOUNDS_EXTENDED + SOUND_CAPACITY - STOCK_SOUNDS;

const STOCK_NUMBER_BITS: u8 = 8;
const EXTENDED_NUMBER_BITS: u8 = 10;

/// The configstring that names sound `number` (below [`SOUND_CAPACITY`]).
pub const fn sound_config_string(number: usize) -> usize {
    if number < STOCK_SOUNDS {
        CS_SOUNDS + number
    } else {
        CS_SOUNDS_EXTENDED + number - STOCK_SOUNDS
    }
}

/// The configstring that names effect `number` (below [`EFFECT_CAPACITY`]).
pub const fn effect_config_string(number: usize) -> usize {
    if number < STOCK_EFFECTS {
        CS_EFFECTS + number
    } else {
        CS_EFFECTS_EXTENDED + number - STOCK_EFFECTS
    }
}

/// The sound number configstring `index` names, or `None` if it names no sound.
pub fn config_string_sound(index: usize) -> Option<usize> {
    if (CS_SOUNDS..CS_SOUNDS + STOCK_SOUNDS).contains(&index) {
        Some(index - CS_SOUNDS)
    } else if (CS_SOUNDS_EXTENDED..CS_EFFECTS_EXTENDED).contains(&index) {
        Some(index - CS_SOUNDS_EXTENDED + STOCK_SOUNDS)
    } else {
        None
    }
}

/// The effect number configstring `index` names, or `None` if it names no effect.
pub fn config_string_effect(index: usize) -> Option<usize> {
    if (CS_EFFECTS..CS_EFFECTS + STOCK_EFFECTS).contains(&index) {
        Some(index - CS_EFFECTS)
    } else if (CS_EFFECTS_EXTENDED..MAX_CONFIGSTRINGS_EXTENDED).contains(&index) {
        Some(index - CS_EFFECTS_EXTENDED + STOCK_EFFECTS)
    } else {
        None
    }
}

/// How a connection's server messages carry sound and effect numbers.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct SoundWire {
    /// `jofcs`: 10-bit numbers. Protocol 26 as stock otherwise.
    pub extended: bool,
    /// The map uses numbers past the stock ones. Only a writer looks at it.
    pub map_has_more: bool,
}

impl SoundWire {
    /// Bits of a field that names a sound or an effect.
    pub const fn number_bits(self) -> u8 {
        if self.extended {
            EXTENDED_NUMBER_BITS
        } else {
            STOCK_NUMBER_BITS
        }
    }

    /// Configstrings the connection can be sent.
    pub const fn config_strings(self) -> usize {
        if self.extended {
            MAX_CONFIGSTRINGS_EXTENDED
        } else {
            crate::MAX_CONFIGSTRINGS
        }
    }

    /// The longest message the connection can be sent.
    pub const fn message_bytes(self) -> usize {
        if self.extended {
            MAX_EXTENDED_MESSAGE_BYTES
        } else {
            crate::MAX_LEGACY_MESSAGE_BYTES
        }
    }

    /// What to write for `value` in an 8-bit (10-bit) field: a number past the stock ones
    /// whole on an extended connection and as 0, none, on any other, where its low 8 bits
    /// would name a different one. On a map without such numbers the field carries the low
    /// 8 bits it always did (a stock field cuts them itself): it holds other things than
    /// sounds too.
    pub const fn sent(self, value: u32) -> u32 {
        if self.is_extra(value) {
            self.sent_whole(value)
        } else if self.extended {
            value & 0xff
        } else {
            value
        }
    }

    /// [`Self::sent`] for a player-state field that is 16 bits wide on every connection.
    pub const fn sent_whole(self, value: u32) -> u32 {
        if self.is_extra(value) && !self.extended {
            0
        } else {
            value
        }
    }

    const fn is_extra(self, value: u32) -> bool {
        self.map_has_more && value >= STOCK_SOUNDS as u32 && value < SOUND_CAPACITY as u32
    }

    /// Whether an info string (a serverinfo or a userinfo) has the key.
    pub fn advertised(info: &[u8]) -> bool {
        crate::info_value(info, MORE_SOUNDS_KEY.as_bytes()) == Some(MORE_SOUNDS_VALUE.as_bytes())
    }
}

/// Everything about a connection's server messages that is negotiated.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct WireFormat {
    /// How entities are numbered (`jofents`).
    pub entities: EntityWire,
    /// How sounds and effects are numbered (`jofcs`).
    pub sounds: SoundWire,
}

impl From<EntityWire> for WireFormat {
    fn from(entities: EntityWire) -> Self {
        Self {
            entities,
            sounds: SoundWire::default(),
        }
    }
}

impl From<SoundWire> for WireFormat {
    fn from(sounds: SoundWire) -> Self {
        Self {
            entities: EntityWire::Classic,
            sounds,
        }
    }
}

/// What a client asked the server for at connect. Set only where `getinfo` offers it: a
/// server takes the keys at connect for the whole connection.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct WireOffer {
    /// Entity numbers past 1023 (`jofents`).
    pub wide_entities: bool,
    /// More sounds and effects (`jofcs`).
    pub more_sounds: bool,
}

impl WireOffer {
    /// Everything: how a demo is read, whose serverinfo alone says what its recorder had.
    pub const ALL: Self = Self {
        wide_entities: true,
        more_sounds: true,
    };

    /// What to ask the server of this `getinfo` answer for.
    pub fn offered_by(info: &InfoString) -> Self {
        Self {
            wide_entities: EntityWire::offered_by(info),
            more_sounds: info.get(MORE_SOUNDS_KEY) == Some(MORE_SOUNDS_VALUE),
        }
    }

    /// The userinfo pairs that ask for it.
    pub fn userinfo(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let entities = (crate::WIDE_ENTITIES_KEY, crate::WIDE_ENTITIES_VALUE);
        let sounds = (MORE_SOUNDS_KEY, MORE_SOUNDS_VALUE);
        [
            self.wide_entities.then_some(entities),
            self.more_sounds.then_some(sounds),
        ]
        .into_iter()
        .flatten()
    }

    /// The format of a gamestate with this serverinfo (configstring 0): what was asked for
    /// and the serverinfo says is given, as [`EntityWire::negotiated`].
    pub fn negotiated(self, server_info: Option<&[u8]>) -> WireFormat {
        let extended = self.more_sounds && server_info.is_some_and(SoundWire::advertised);
        WireFormat {
            entities: EntityWire::negotiated(self.wide_entities, server_info),
            sounds: SoundWire {
                extended,
                // The recorder of a demo writes the numbers it was sent.
                map_has_more: extended,
            },
        }
    }
}

#[cfg(test)]
#[path = "sound_wire_tests.rs"]
mod tests;
