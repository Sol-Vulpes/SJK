//! The senders' pictures, for `cg_chatStyle pictures` (Sol, 14/12/2026, `chat/style.rs`):
//! SJK's chat with each sender's round picture where SJK's emblem goes, their tick after
//! their name, and no SJK, client or clan emblem.
//!
//! A sender's picture is the one they picked at the hub ([`crate::avatars`]); without one
//! (a player without SJK, or one who picked none), their model's head icon cut round, as
//! their nameplate shows it; without that either (an SJK chat sender who is not on this
//! server, a model this PC does not have), the initial of their name on a colour of their
//! own. While a picture loads, an empty disc holds its place.
//!
//! The pictures' versions come from what the hub already sends: the claims on this server
//! (`chat/marks.rs`), the player's own profile, the profiles fetched for cards and the SJK
//! chat's readers, read again every [`VERSIONS_EVERY`]. Head icons are cut by the frame,
//! which has the game data, one at most a frame ([`super::ChatOverlay::head_to_cut`]).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use sjk_ui::{Color, TextureId};

use crate::chat_mutes::SLOTS;

/// How often the pictures' versions are read again from the hub's answers.
pub(crate) const VERSIONS_EVERY: Duration = Duration::from_secs(2);
/// How long a head icon asked for and not had waits before it is asked again.
const HEAD_RETRY: Duration = Duration::from_secs(10);

/// What a line shows as its sender's picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Face {
    /// A picture in the atlas: the hub one, or the model's head icon cut round.
    Texture(TextureId),
    /// The initial of the name on this colour.
    StandIn(Color, char),
    /// An empty disc while the picture loads.
    Blank,
}

/// The senders' pictures' sources ([`super::ChatOverlay`]).
#[derive(Debug, Default)]
pub(crate) struct Faces {
    /// Each slot's model's head icon's key (`hud::nameplate::head_key`), 0 for an
    /// empty slot.
    heads: Vec<u64>,
    /// The pictures' versions by key id, non-empty only.
    versions: HashMap<String, String>,
    /// When [`Self::versions`] was last read.
    read_at: Option<Instant>,
    /// Head icons that could not be had, by key.
    missing: Vec<u64>,
    /// Head icons asked for, by key, and when.
    asked: Vec<(u64, Instant)>,
    /// The head icon to cut this frame: its slot and key.
    wanted: Option<(u16, u64)>,
}

impl Faces {
    /// Whether the versions are due to be read again; they count as read.
    pub(crate) fn versions_due(&mut self, now: Instant) -> bool {
        let due = self
            .read_at
            .is_none_or(|at| now.saturating_duration_since(at) >= VERSIONS_EVERY);
        if due {
            self.read_at = Some(now);
        }
        due
    }

    /// The pictures' versions, by key id ([`Self::versions_due`]).
    pub(crate) fn set_versions(&mut self, versions: HashMap<String, String>) {
        self.versions = versions;
    }

    /// Each slot's head icon key, 0 for none.
    pub(crate) fn set_heads(&mut self, heads: Vec<u64>) {
        if heads != self.heads {
            self.heads = heads;
        }
    }

    /// Forget every source: no game, or another chat style.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    fn version(&self, key_id: &str) -> Option<&str> {
        self.versions.get(key_id).map(String::as_str)
    }

    fn head(&self, slot: Option<usize>) -> Option<u64> {
        slot.and_then(|slot| self.heads.get(slot))
            .copied()
            .filter(|&key| key != 0)
    }

    /// The face of a sender with key `key_id` (empty when unknown), whose picture is at
    /// `version` (empty when unknown), in slot `slot` on this server, named `name`; `now`
    /// for the head icons' retries.
    pub(crate) fn face(
        &mut self,
        key_id: &str,
        version: &str,
        slot: Option<usize>,
        name: &str,
        now: Instant,
    ) -> Face {
        use crate::avatars::Wanted;
        let version = if version.is_empty() {
            self.version(key_id).unwrap_or_default()
        } else {
            version
        };
        let hub = if !key_id.is_empty() && !version.is_empty() {
            Wanted::Hub(key_id, version)
        } else {
            Wanted::Nothing
        };
        let head = self.head(slot).filter(|key| !self.missing.contains(key));
        let local = head.map_or(Wanted::Nothing, Wanted::Local);
        let [hub, local] = crate::avatars::textures(&[hub, local]);
        if let Some(texture) = hub.or(local) {
            return Face::Texture(texture);
        }
        let stand_in = || {
            Face::StandIn(
                crate::profile_card::stand_in_colour(key_id, name),
                crate::profile_card::initial(name),
            )
        };
        let Some(key) = head else {
            return stand_in();
        };
        // The head icon is not in the cache: cut it, once in a while at most.
        let due = self
            .asked
            .iter()
            .find(|(asked, _)| *asked == key)
            .is_none_or(|(_, at)| now.saturating_duration_since(*at) >= HEAD_RETRY);
        if due && self.wanted.is_none() {
            self.asked.retain(|(asked, _)| *asked != key);
            self.asked.push((key, now));
            self.wanted = slot
                .and_then(|slot| u16::try_from(slot).ok())
                .map(|slot| (slot, key));
        }
        Face::Blank
    }

    /// The head icon to cut this frame, taken.
    pub(crate) fn take_wanted(&mut self) -> Option<(u16, u64)> {
        self.wanted.take()
    }

    /// The head icon under `key` could not be had: its senders show their initial.
    pub(crate) fn head_missing(&mut self, key: u64) {
        if !self.missing.contains(&key) {
            self.missing.push(key);
        }
    }
}

/// The pictures' versions the hub gave, by key id: the claims on this server, the
/// player's own, the profiles fetched and the SJK chat's readers.
pub(crate) fn versions() -> HashMap<String, String> {
    let mut versions = HashMap::new();
    let mut keep = |key_id: &str, avatar: &str| {
        if !key_id.is_empty() && !avatar.is_empty() {
            versions.insert(key_id.to_owned(), avatar.to_owned());
        }
    };
    crate::player_identity::with_chat(|state| {
        if let Some(people) = &state.people {
            for person in people.online.iter().chain(&people.recent) {
                keep(&person.key_id, &person.avatar);
            }
        }
    });
    crate::player_identity::with_snapshot(|snapshot| {
        for (key_id, profile) in &snapshot.profiles {
            keep(key_id, &profile.avatar);
        }
        for player in &snapshot.players {
            keep(&player.key_id, &player.avatar);
        }
        if let Some(me) = &snapshot.me {
            keep(&snapshot.key_id, &me.avatar);
        }
    });
    versions
}

/// Each slot's model's head icon key in `game` (0 for an empty slot), [`SLOTS`] long.
pub(crate) fn heads(game: &sjk_protocol::GameState) -> Vec<u64> {
    (0..SLOTS)
        .map(|slot| {
            crate::player_info::player_info(game, slot)
                .and_then(|info| sjk_client::LegacyClientInfo::new(info).bytes("model"))
                .filter(|model| !model.is_empty())
                .map_or(0, crate::hud::nameplate::head_key)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sender_without_picture_or_model_gets_their_initial() {
        let mut faces = Faces::default();
        let now = Instant::now();
        let face = faces.face("", "", None, "^1Sol", now);
        assert_eq!(
            face,
            Face::StandIn(crate::profile_card::stand_in_colour("", "^1Sol"), 'S')
        );
        assert_eq!(faces.take_wanted(), None);
    }

    #[test]
    fn a_model_head_is_asked_once_then_again_after_a_while() {
        let mut faces = Faces::default();
        let mut heads = vec![0; SLOTS];
        heads[3] = 0xfeed_1234_5678_9abc;
        faces.set_heads(heads);
        let now = Instant::now();
        assert_eq!(faces.face("", "", Some(3), "Kyle", now), Face::Blank);
        assert_eq!(faces.take_wanted(), Some((3, 0xfeed_1234_5678_9abc)));
        assert_eq!(faces.face("", "", Some(3), "Kyle", now), Face::Blank);
        assert_eq!(faces.take_wanted(), None);
        let later = now + HEAD_RETRY;
        assert_eq!(faces.face("", "", Some(3), "Kyle", later), Face::Blank);
        assert_eq!(faces.take_wanted(), Some((3, 0xfeed_1234_5678_9abc)));
        // No icon for that model: the initial from then on.
        faces.head_missing(0xfeed_1234_5678_9abc);
        assert!(matches!(
            faces.face("", "", Some(3), "Kyle", later),
            Face::StandIn(_, 'K')
        ));
    }

    #[test]
    fn a_known_version_is_used_when_the_line_has_none() {
        let mut faces = Faces::default();
        faces.set_versions(HashMap::from([(
            "0123456789abcdef".to_owned(),
            "fedcba9876543210".to_owned(),
        )]));
        assert_eq!(faces.version("0123456789abcdef"), Some("fedcba9876543210"));
        assert_eq!(faces.version("nobody"), None);
    }
}
