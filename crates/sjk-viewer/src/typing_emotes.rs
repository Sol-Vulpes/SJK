//! Typing emotes (`docs/hub-chat.md`, "Typing emotes"; Neffie's idea, 09/12/2026): with
//! [`CVAR`] on, while the player's chat box is open on a JA+ server their character
//! plays JA+'s talking gestures one after another ([`LIST_CVAR`], from [`TALK_EMOTES`]),
//! as if talking, and stops when the message is sent or the box closed.
//!
//! The gestures are JA+'s own emote commands, sent to the server as a player typing
//! `amnod` would: other players see them whatever client they run. Only gestures that
//! play once and let go are allowed, never a pose JA+ holds until the player crouches
//! (`amsit`, `amkneel`), so closing the box needs nothing undone: the gesture under
//! way ends by itself. One goes only when the player could play it (alive, not
//! spectating, in no duel, on no vehicle, not held in a pose, the last gesture over:
//! JA+'s own `JP_CanAct` and `JP_Emote` checks, [`sjk_game_jka::emote_commands`]), not
//! while their own SJK emote plays or they are away, and never sooner than [`GAP`]
//! after the last, so the server gets at most one command every few seconds.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Whether the player's character gestures while their chat box is open.
/// Core-owned but JA+'s, so under the `japlus.` prefix (`docs/mods.md`).
pub(crate) const CVAR: &str = "japlus.typingEmotes";
/// The JA+ gestures played in turn, separated by spaces or commas; any not in
/// [`TALK_EMOTES`] is skipped.
pub(crate) const LIST_CVAR: &str = "japlus.typingEmoteList";
/// [`LIST_CVAR`]'s default.
pub(crate) const DEFAULT_LIST: &str = "amnod amwon amshake";
/// JA+'s emotes that look like talking and play once (VisionJK
/// `g_japlus_cmds.c:120-148`, `EmoteKind::Plain`, not a full-body pose, so allowed in
/// team games and never held): the only ones [`LIST_CVAR`] may name. Their poses: a
/// nod (`BOTH_HEADNOD`), a head shake (`BOTH_HEADSHAKE`), a hand signal
/// (`TORSO_HANDSIGNAL1`), a raised finger (`BOTH_SILENCEGESTURE1`) and a beckoning arm
/// (`BOTH_FORCEGRIP3THROW`). JA+ has no console or comlink emote.
pub(crate) const TALK_EMOTES: [&str; 5] = ["amnod", "amshake", "amwon", "amhello", "amcomeon"];
/// The least time between two gestures sent.
pub(crate) const GAP: Duration = Duration::from_millis(2_500);
/// How long the box stays open before the first gesture, so a box opened and closed
/// at once sends nothing.
pub(crate) const START_DELAY: Duration = Duration::from_millis(500);
/// `PM_FREEZE`: a JA+ pose holds the player.
const PM_FREEZE: u8 = 6;

/// The gestures [`LIST_CVAR`]'s `text` names, in order, those of [`TALK_EMOTES`] only.
pub(crate) fn parse_list(text: &str) -> Vec<&'static str> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter_map(|word| {
            TALK_EMOTES
                .iter()
                .find(|known| known.eq_ignore_ascii_case(word))
                .copied()
        })
        .collect()
}

/// The loop's place: which gesture is next and when the last went.
#[derive(Debug, Default)]
pub(crate) struct TypingLoop {
    next: usize,
    /// Since when the box is open, while it is.
    opened: Option<Instant>,
    /// When the last gesture was sent, kept across boxes so reopening one at once
    /// does not send sooner than [`GAP`].
    last: Option<Instant>,
}

impl TypingLoop {
    /// The gesture to send at `now`, if any: the box is open (`typing`), the player
    /// free to play one (`free`), and `list` names some. Each box starts the list
    /// again from its first gesture.
    pub(crate) fn step(
        &mut self,
        typing: bool,
        free: bool,
        list: &[&'static str],
        now: Instant,
    ) -> Option<&'static str> {
        if !typing {
            self.opened = None;
            self.next = 0;
            return None;
        }
        let opened = *self.opened.get_or_insert(now);
        if !free
            || list.is_empty()
            || now.saturating_duration_since(opened) < START_DELAY
            || self
                .last
                .is_some_and(|last| now.saturating_duration_since(last) < GAP)
        {
            return None;
        }
        let emote = list[self.next % list.len()];
        self.next = (self.next + 1) % list.len();
        self.last = Some(now);
        Some(emote)
    }
}

/// Whether the player in `state` may gesture now: alive and able to act, hands free
/// (the last gesture over), not held in a pose, in no duel, on no vehicle, not
/// spectating.
pub(crate) fn free(state: &sjk_protocol::PlayerState) -> bool {
    !state.is_spectator()
        && !state.duel_in_progress()
        && state.vehicle_entity_num() == 0
        && state.movement_type() != PM_FREEZE
        && sjk_game_jka::emote_commands::can_act(state, state.stats[0] as i32)
        && sjk_game_jka::emote_commands::may_pose(state)
}

static LOOP: Mutex<Option<TypingLoop>> = Mutex::new(None);

impl crate::GpuState {
    /// Send the next talking gesture while the chat box is open, when one is due.
    pub(crate) fn update_typing_emotes(&mut self) {
        let mut slot = LOOP.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let (Some(console), Some(session)) = (self.console.as_ref(), self.live_session.as_mut())
        else {
            *slot = None;
            return;
        };
        let state = slot.get_or_insert_with(TypingLoop::default);
        let enabled = console.bool_cvar(CVAR) == Some(true);
        let typing = enabled && self.chat.is_typing();
        let ja_plus = typing
            && session
                .game_state()
                .config_string(0)
                .and_then(|info| sjk_client::LegacyClientInfo::new(info).text("gamename"))
                .is_some_and(sjk_protocol::is_ja_plus_game_name);
        let player = &session.latest_snapshot().player;
        let own_emote = u8::try_from(player.client_num())
            .ok()
            .is_some_and(|own| crate::emotes::active(own).is_some());
        let free = ja_plus && free(player) && !own_emote && !crate::away_emote::own_away();
        let list = parse_list(console.text_value(LIST_CVAR).unwrap_or(DEFAULT_LIST));
        if let Some(command) = state.step(ja_plus, free, &list, Instant::now())
            && let Err(error) = session.send_reliable_command(command.as_bytes())
        {
            eprintln!("failed to send {command}: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_keeps_only_talking_gestures() {
        assert_eq!(parse_list(DEFAULT_LIST), ["amnod", "amwon", "amshake"]);
        assert_eq!(
            parse_list("AMNOD, amsit amkneel,amhello  ambreakdance"),
            ["amnod", "amhello"],
            "held poses and dances skipped"
        );
        assert!(parse_list("").is_empty());
    }

    #[test]
    fn gestures_loop_while_typing_at_most_one_per_gap() {
        let list = parse_list("amnod amshake");
        let start = Instant::now();
        let mut typing = TypingLoop::default();
        assert_eq!(typing.step(true, true, &list, start), None, "just opened");
        let first = start + START_DELAY;
        assert_eq!(typing.step(true, true, &list, first), Some("amnod"));
        assert_eq!(
            typing.step(true, true, &list, first + GAP / 2),
            None,
            "too soon"
        );
        assert_eq!(
            typing.step(true, false, &list, first + GAP),
            None,
            "the last gesture still plays"
        );
        assert_eq!(typing.step(true, true, &list, first + GAP), Some("amshake"));
        assert_eq!(
            typing.step(true, true, &list, first + GAP * 2),
            Some("amnod"),
            "round again"
        );
    }

    #[test]
    fn closing_the_box_stops_and_the_next_box_starts_over() {
        let list = parse_list("amnod amshake");
        let start = Instant::now();
        let mut typing = TypingLoop::default();
        typing.step(true, true, &list, start);
        assert_eq!(
            typing.step(true, true, &list, start + START_DELAY),
            Some("amnod")
        );
        let closed = start + START_DELAY + GAP;
        assert_eq!(typing.step(false, true, &list, closed), None, "sent");
        // Reopened at once: its own delay, and the gap since the last gesture.
        assert_eq!(typing.step(true, true, &list, closed), None);
        assert_eq!(
            typing.step(true, true, &list, closed + START_DELAY),
            Some("amnod"),
            "from the first again"
        );
    }

    #[test]
    fn nothing_goes_when_not_free_or_nothing_listed() {
        let start = Instant::now();
        let mut typing = TypingLoop::default();
        let later = start + START_DELAY + GAP;
        typing.step(true, false, &[], start);
        assert_eq!(typing.step(true, true, &[], later), None, "empty list");
        assert_eq!(
            typing.step(true, false, &parse_list("amnod"), later),
            None,
            "dead, in a duel, riding..."
        );
    }
}
