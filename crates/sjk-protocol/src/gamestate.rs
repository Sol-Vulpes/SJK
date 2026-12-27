use crate::{
    ENTITY_CAPACITY, EntityDeltaError, EntityField, EntityState, EntityWire, LEGACY_ENTITY_FIELDS,
    MAX_CONFIGSTRINGS_EXTENDED, MAX_LEGACY_ENTITIES, MessageError, MessageReader,
    ReliableServerCommand, ServiceCommand, SoundWire, WireFormat, WireOffer, read_delta_entity_on,
};
use std::error::Error;
use std::fmt;

pub const MAX_CONFIGSTRINGS: usize = 1_700;
/// Room for the configstring text of one gamestate. Stock JKA keeps 16000, which 64
/// real players' configstrings on a `jof64` server can pass; the gamestate still has
/// to fit one server message (`MAX_MSGLEN` 49152), so that is the useful ceiling.
pub const MAX_GAMESTATE_CHARS: usize = 49_152;
/// [`MAX_GAMESTATE_CHARS`] on a connection with more sounds and effects: its message is
/// longer too, and compressed.
pub const MAX_GAMESTATE_CHARS_EXTENDED: usize = 98_304;
pub const MAX_BIG_INFO_STRING_BYTES: usize = 8_191;

/// The state carried by JKA's initial `svc_gamestate` command.
///
/// Strings remain bytes until a subsystem chooses an encoding policy. This is
/// important for compatibility with old servers containing non-UTF-8 text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState {
    pub server_command_sequence: i32,
    config_strings: Vec<Option<Vec<u8>>>,
    baselines: Vec<Option<EntityState>>,
    /// How this connection's server messages number entities, sounds and effects.
    wire: WireFormat,
    pub client_num: i32,
    pub checksum_feed: i32,
    pub rmg_marker: i16,
}

impl GameState {
    /// Empty state for a local game host using the compatibility presentation schema.
    /// This does not encode, decode or change any network message. It holds every sound and
    /// effect the game can register.
    pub fn empty_local(client_num: i32) -> Self {
        Self {
            server_command_sequence: 0,
            config_strings: vec![None; MAX_CONFIGSTRINGS_EXTENDED],
            baselines: vec![None; MAX_LEGACY_ENTITIES],
            wire: WireFormat::default(),
            client_num,
            checksum_feed: 0,
            rmg_marker: 0,
        }
    }

    /// How the server numbers entities in this gamestate and the snapshots after it.
    pub fn entity_wire(&self) -> EntityWire {
        self.wire.entities
    }

    /// How the server numbers sounds and effects in this gamestate and the snapshots
    /// after it.
    pub fn sound_wire(&self) -> SoundWire {
        self.wire.sounds
    }

    pub(crate) fn wire_format(&self) -> WireFormat {
        self.wire
    }

    /// The name of sound `number`.
    pub fn sound_name(&self, number: u16) -> Option<&[u8]> {
        self.config_string(crate::sound_config_string(number.into()))
    }

    /// The name of effect `number`.
    pub fn effect_name(&self, number: u16) -> Option<&[u8]> {
        self.config_string(crate::effect_config_string(number.into()))
    }

    /// Room for configstring text: a table of the extended size is a local game's or an
    /// extended connection's.
    fn text_capacity(&self) -> usize {
        text_capacity(self.config_strings.len())
    }

    pub fn config_string(&self, index: usize) -> Option<&[u8]> {
        self.config_strings.get(index)?.as_deref()
    }

    /// `CS_SERVERINFO` (config string 0) parsed as an info string.
    ///
    /// Read lossily: servers pad `sv_hostname` with bytes such as `0x80`
    /// (the KR main server does), which are not UTF-8. Read strictly, one such
    /// byte dropped the whole string, so the client saw no `mapname` and stayed
    /// on the loading screen, and a JA+ server looked unknown (#319, #325).
    pub fn server_info(&self) -> Option<crate::InfoString> {
        let bytes = self.config_string(0)?;
        crate::InfoString::parse(&String::from_utf8_lossy(bytes)).ok()
    }

    /// `CS_SYSTEMINFO` (config string 1) parsed as an info string, read lossily like
    /// [`Self::server_info`]: `sv_referencedPakNames` lists the server's pk3 files by
    /// name, and one accented letter in one of them is no UTF-8.
    pub fn system_info(&self) -> Option<crate::InfoString> {
        let bytes = self.config_string(1)?;
        crate::InfoString::parse(&String::from_utf8_lossy(bytes)).ok()
    }

    pub fn config_strings(&self) -> impl Iterator<Item = (usize, &[u8])> {
        self.config_strings
            .iter()
            .enumerate()
            .filter_map(|(index, value)| value.as_deref().map(|value| (index, value)))
    }

    pub fn config_string_count(&self) -> usize {
        self.config_strings.iter().flatten().count()
    }

    /// Replace a validated string, returning whether its bytes changed.
    pub fn replace_config_string(
        &mut self,
        index: usize,
        value: Vec<u8>,
    ) -> Result<bool, GameStateError> {
        if index >= self.config_strings.len() {
            return Err(GameStateError::InvalidConfigStringUpdateIndex(index));
        }
        if value.len() > MAX_BIG_INFO_STRING_BYTES {
            return Err(GameStateError::ConfigStringTooLarge {
                actual_bytes: value.len(),
                maximum_bytes: MAX_BIG_INFO_STRING_BYTES,
            });
        }
        if self.config_string(index).unwrap_or_default() == value {
            return Ok(false);
        }
        let old_bytes = self.config_strings[index]
            .as_ref()
            .map_or(0, |old| old.len() + 1);
        let current_bytes = 1 + self
            .config_strings
            .iter()
            .flatten()
            .map(|string| string.len() + 1)
            .sum::<usize>();
        let next_bytes = current_bytes - old_bytes + value.len() + 1;
        if next_bytes > self.text_capacity() {
            return Err(GameStateError::ConfigStringStorageExceeded {
                maximum_bytes: self.text_capacity(),
            });
        }
        self.config_strings[index] = Some(value);
        Ok(true)
    }

    pub fn baseline(&self, number: usize) -> Option<&EntityState> {
        self.baselines.get(number)?.as_ref()
    }

    pub fn baselines(&self) -> impl Iterator<Item = &EntityState> {
        self.baselines.iter().flatten()
    }

    pub fn baseline_count(&self) -> usize {
        self.baselines.iter().flatten().count()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InitialGameStateMessage {
    pub reliable_acknowledge: i32,
    pub game_state: GameState,
    pub consumed_bits: usize,
    /// The reliable commands the server flushed ahead of the gamestate.
    ///
    /// `SV_CreateClientGameStateMessage` sends everything still pending
    /// before `svc_gamestate` precisely because the gamestate then sets the
    /// client's command sequence (`codemp/server/sv_client.cpp:429-433`).
    /// Dropping them leaves the client acknowledging commands whose text it
    /// never saw, and that text is the key both sides encode packets with
    /// (`cl_net_chan.cpp:64`), so everything reliable it sends afterwards —
    /// `cp` included — reaches the server as garbage.
    pub server_commands: Vec<ReliableServerCommand>,
}

/// Room for the configstring text of a table of `strings` entries.
const fn text_capacity(strings: usize) -> usize {
    if strings > MAX_CONFIGSTRINGS {
        MAX_GAMESTATE_CHARS_EXTENDED
    } else {
        MAX_GAMESTATE_CHARS
    }
}

/// A gamestate on a connection that asked for nothing (`jofents`, `jofcs`): protocol 26.
pub fn decode_initial_gamestate(payload: &[u8]) -> Result<InitialGameStateMessage, GameStateError> {
    decode_initial_gamestate_with_schema(payload, &LEGACY_ENTITY_FIELDS)
}

/// A gamestate on a connection that asked for what `offered` holds (`jofents`, `jofcs`):
/// each is read so when its own serverinfo says the server gives it
/// ([`WireOffer::negotiated`]), as stock otherwise.
pub fn decode_initial_gamestate_offering(
    payload: &[u8],
    offered: WireOffer,
) -> Result<InitialGameStateMessage, GameStateError> {
    decode_initial_gamestate_inner(payload, &LEGACY_ENTITY_FIELDS, offered)
}

pub fn decode_initial_gamestate_with_schema(
    payload: &[u8],
    entity_schema: &[EntityField],
) -> Result<InitialGameStateMessage, GameStateError> {
    decode_initial_gamestate_inner(payload, entity_schema, WireOffer::default())
}

fn decode_initial_gamestate_inner(
    payload: &[u8],
    entity_schema: &[EntityField],
    offered: WireOffer,
) -> Result<InitialGameStateMessage, GameStateError> {
    let mut message = MessageReader::new(payload);
    let reliable_acknowledge = message.read_i32()?;
    let mut server_commands = Vec::new();
    loop {
        match message.read_service_command()? {
            ServiceCommand::GameState => break,
            ServiceCommand::ServerCommand => {
                let sequence = message.read_i32()?;
                let command = message.read_c_string(MAX_BIG_INFO_STRING_BYTES)?;
                server_commands.push(ReliableServerCommand { sequence, command });
            }
            ServiceCommand::Nop | ServiceCommand::MapChange => {}
            actual => {
                return Err(GameStateError::ExpectedCommand {
                    expected: ServiceCommand::GameState,
                    actual,
                });
            }
        }
    }
    let game_state = decode_gamestate_command(&mut message, entity_schema, offered)?;
    expect_command(&mut message, ServiceCommand::End)?;

    Ok(InitialGameStateMessage {
        reliable_acknowledge,
        game_state,
        consumed_bits: message.bit_position(),
        server_commands,
    })
}

fn decode_gamestate_command(
    message: &mut MessageReader<'_>,
    entity_schema: &[EntityField],
    offered: WireOffer,
) -> Result<GameState, GameStateError> {
    let server_command_sequence = message.read_i32()?;
    let mut config_strings: Vec<Option<Vec<u8>>> = vec![None; MAX_CONFIGSTRINGS];
    let mut baselines = vec![None; MAX_LEGACY_ENTITIES];
    // Settled by the serverinfo, which a server sends before any other configstring and
    // any baseline (`SV_CreateClientGameStateMessage`: in index order, then the baselines).
    let mut settled = None;
    let negotiated =
        |config_strings: &[Option<Vec<u8>>]| offered.negotiated(config_strings[0].as_deref());
    // The legacy string table reserves byte zero for the empty string.
    let mut string_storage_bytes = 1_usize;

    loop {
        match message.read_service_command()? {
            ServiceCommand::ConfigString => {
                let wire_index = message.read_i16()?;
                let index = usize::try_from(wire_index).unwrap_or(usize::MAX);
                if (config_strings.len()..MAX_CONFIGSTRINGS_EXTENDED).contains(&index)
                    && settled
                        .get_or_insert_with(|| negotiated(&config_strings))
                        .sounds
                        .extended
                {
                    config_strings.resize(MAX_CONFIGSTRINGS_EXTENDED, None);
                }
                if index >= config_strings.len() {
                    return Err(GameStateError::InvalidConfigStringIndex(wire_index));
                }
                let mut value = message.read_c_string(MAX_BIG_INFO_STRING_BYTES)?;
                // MSG_ReadBigString neutralizes printf format markers before
                // placing the value in the legacy gamestate table.
                value.iter_mut().for_each(|byte| {
                    if *byte == b'%' {
                        *byte = b'.';
                    }
                });
                string_storage_bytes = string_storage_bytes
                    .checked_add(value.len() + 1)
                    .filter(|bytes| *bytes <= text_capacity(config_strings.len()))
                    .ok_or(GameStateError::ConfigStringStorageExceeded {
                        maximum_bytes: text_capacity(config_strings.len()),
                    })?;
                config_strings[index] = Some(value);
            }
            ServiceCommand::Baseline => {
                let format = *settled.get_or_insert_with(|| negotiated(&config_strings));
                let wire = format.entities;
                if baselines.len() < wire.capacity() {
                    baselines.resize(wire.capacity(), None);
                }
                let number = message.read_bits(wire.number_bits())? as u16;
                let zero = EntityState::zero(number, entity_schema);
                let baseline = read_delta_entity_on(message, &zero, number, entity_schema, format)?;
                baselines[usize::from(number)] = Some(baseline);
            }
            ServiceCommand::End => break,
            actual => {
                return Err(GameStateError::UnexpectedInnerCommand { actual });
            }
        }
    }

    let wire = settled.unwrap_or_else(|| negotiated(&config_strings));
    if baselines.len() < wire.entities.capacity() {
        baselines.resize(wire.entities.capacity(), None);
    }
    // A later `cs` command may be the first to use an extra one.
    if wire.sounds.extended {
        config_strings.resize(MAX_CONFIGSTRINGS_EXTENDED, None);
    }
    debug_assert!(baselines.len() <= ENTITY_CAPACITY);
    Ok(GameState {
        server_command_sequence,
        config_strings,
        baselines,
        wire,
        client_num: message.read_i32()?,
        checksum_feed: message.read_i32()?,
        rmg_marker: message.read_i16()?,
    })
}

fn expect_command(
    message: &mut MessageReader<'_>,
    expected: ServiceCommand,
) -> Result<(), GameStateError> {
    let actual = message.read_service_command()?;
    if actual != expected {
        return Err(GameStateError::ExpectedCommand { expected, actual });
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GameStateError {
    Message(MessageError),
    EntityDelta(EntityDeltaError),
    ExpectedCommand {
        expected: ServiceCommand,
        actual: ServiceCommand,
    },
    UnexpectedInnerCommand {
        actual: ServiceCommand,
    },
    InvalidConfigStringIndex(i16),
    InvalidConfigStringUpdateIndex(usize),
    ConfigStringTooLarge {
        actual_bytes: usize,
        maximum_bytes: usize,
    },
    ConfigStringStorageExceeded {
        maximum_bytes: usize,
    },
}

impl fmt::Display for GameStateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Message(error) => error.fmt(formatter),
            Self::EntityDelta(error) => error.fmt(formatter),
            Self::ExpectedCommand { expected, actual } => {
                write!(formatter, "expected {expected:?}, received {actual:?}")
            }
            Self::UnexpectedInnerCommand { actual } => {
                write!(formatter, "unexpected {actual:?} inside gamestate")
            }
            Self::InvalidConfigStringIndex(index) => {
                write!(formatter, "invalid configstring index {index}")
            }
            Self::InvalidConfigStringUpdateIndex(index) => {
                write!(formatter, "invalid configstring update index {index}")
            }
            Self::ConfigStringTooLarge {
                actual_bytes,
                maximum_bytes,
            } => write!(
                formatter,
                "configstring has {actual_bytes} bytes; maximum is {maximum_bytes}"
            ),
            Self::ConfigStringStorageExceeded { maximum_bytes } => write!(
                formatter,
                "gamestate configstrings exceed the {maximum_bytes}-byte legacy limit"
            ),
        }
    }
}

impl Error for GameStateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Message(error) => Some(error),
            Self::EntityDelta(error) => Some(error),
            _ => None,
        }
    }
}

impl From<MessageError> for GameStateError {
    fn from(value: MessageError) -> Self {
        Self::Message(value)
    }
}

impl From<EntityDeltaError> for GameStateError {
    fn from(value: EntityDeltaError) -> Self {
        Self::EntityDelta(value)
    }
}
