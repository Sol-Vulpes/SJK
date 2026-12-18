//! The chat feed's side of @mentions (`mentions.rs`): which lines mention the player
//! (drawn on a gold band, `chat/view.rs`), which of them notify (the abuse limits), and
//! the list under `@` in the composer on the SJK channel.

use super::*;
use crate::mentions::{self, Mention, PickKey, Shown};
use sjk_identity::ChatMessage;
use winit::keyboard::KeyCode;

impl ChatOverlay {
    /// Follow `cl_sjkChatMentions` (`on`) and the player's names (`names`, in normal form,
    /// [`mentions::own_names`]).
    pub(crate) fn set_mentions(&mut self, on: bool, names: Vec<String>) {
        self.mentions.on = on;
        if self.mentions.names != names {
            self.mentions.names = names;
        }
    }

    /// Whether the names are due to be read again, `every` apart; they count as read.
    pub(crate) fn mention_names_due(&mut self, now: Instant, every: std::time::Duration) -> bool {
        let due = self
            .mentions
            .checked
            .is_none_or(|at| now.saturating_duration_since(at) >= every);
        if due {
            self.mentions.checked = Some(now);
        }
        due
    }

    /// The people the list under `@` offers ([`mentions::people_names`]).
    pub(crate) fn set_mention_people(&mut self, people: Vec<String>) {
        self.mentions.people = people;
    }

    /// Open the composer on the SJK chat with `text` typed, mentions on and `people` to
    /// offer under `@`, for world shots.
    #[cfg(test)]
    pub(crate) fn sjk_draft_for_shot(&mut self, text: &str, people: Vec<String>) {
        self.mentions.on = true;
        self.mentions.people = people;
        self.open(false);
        if let Some(input) = &mut self.input {
            input.channel = Channel::Sjk;
            input.insert(text);
        }
    }

    /// The mentions that notify, taken once (`mentions_frame.rs`).
    pub(crate) fn take_mentions(&mut self) -> Vec<Mention> {
        std::mem::take(&mut self.mentions.pending)
    }

    /// Whether mentions wait to notify: the SJK chat's own sound then gives way to the
    /// mention's (`sjk_chat_frame.rs`).
    pub(crate) fn mentions_pending(&self) -> bool {
        !self.mentions.pending.is_empty()
    }

    /// Whether a line from another player, `text`, mentions the player now.
    fn mentions_me(&self, text: &str) -> bool {
        self.mentions.on && mentions::mentions(text, &self.mentions.names)
    }

    /// Queue `mention` from `sender` (an id of the sender's own) to notify, unless Do not
    /// disturb is on or `sender` notified in the last [`mentions::SENDER_GAP`].
    fn notify(&mut self, sender: &str, mention: Mention, now: Instant) {
        if self.options.quiet || !self.mentions.limiter.allow(sender, now) {
            return;
        }
        self.mentions.pending.push(mention);
    }

    /// A game server's chat `line`, before it joins the feed: whether it mentions the
    /// player, and if so whether it notifies. Not the player's own lines, a whisper (it
    /// notifies as one), a line with no sender (the server's words) or one from a player
    /// blocked here.
    pub(super) fn note_game_mention(&mut self, line: &mut ChatLine, private: bool, now: Instant) {
        let Some(target) = line.sender else {
            return;
        };
        if private
            || line.muted
            || Some(target.slot()) == self.own_slot
            || !self.mentions_me(&line.body)
        {
            return;
        }
        line.mention = true;
        let sender = format!(
            "slot {} {}",
            target.slot(),
            sjk_identity::normal_form(&line.name)
        );
        let mention = Mention {
            who: line.name.clone(),
            text: line.body.clone(),
            sjk: false,
        };
        self.notify(&sender, mention, now);
    }

    /// The SJK chat's live `messages` newer than `after` (never the backlog a reading
    /// starts with, which [`Self::sync_sjk_in_feed`] only marks): those that mention the
    /// player are banded in the feed and notify, but for the player's own (`own_key`),
    /// those of a player blocked here (`muted`), holocron drops and the SJK team's lines.
    pub(crate) fn note_sjk_mentions<'a>(
        &mut self,
        messages: impl IntoIterator<Item = &'a ChatMessage>,
        after: u64,
        muted: impl Fn(&str) -> bool,
        own_key: Option<&str>,
        now: Instant,
    ) {
        if !self.mentions.on {
            return;
        }
        for message in messages {
            if message.id <= after
                || message.holocron.is_some()
                || message.official.is_some()
                || message.key_id.is_empty()
                || own_key == Some(message.key_id.as_str())
                || muted(&message.key_id)
                || !self.mentions_me(&message.text)
            {
                continue;
            }
            for line in &mut self.lines {
                if line.hub.as_ref().is_some_and(|hub| hub.id == message.id) {
                    line.mention = true;
                }
            }
            let mention = Mention {
                who: sjk_identity::chat::name_for_display(&message.name),
                text: crate::sjk_chat_look::message_text(&message.text),
                sjk: true,
            };
            self.notify(&format!("key {}", message.key_id), mention, now);
        }
    }

    /// The list under `@` in the composer, while it is open on the SJK channel and an `@`
    /// is being typed that some of the people fit.
    pub(super) fn mention_list(&self) -> Option<Shown> {
        let input = self.input.as_ref()?;
        if input.channel != Channel::Sjk || !self.mentions.on {
            return None;
        }
        let caret = input.edit.cursor(&input.text);
        self.mentions
            .picker
            .shown(&input.text, caret, &self.mentions.people)
    }

    /// `key` pressed in the composer: Up, Down, Tab, Enter and Escape go to the list
    /// under `@` while it shows. Whether the list took it.
    pub(super) fn mention_key(&mut self, key: KeyCode) -> bool {
        let Some(shown) = self.mention_list() else {
            return false;
        };
        let pick = match key {
            KeyCode::ArrowUp => PickKey::Up,
            KeyCode::ArrowDown => PickKey::Down,
            KeyCode::Tab | KeyCode::Enter | KeyCode::NumpadEnter => PickKey::Accept,
            KeyCode::Escape => PickKey::Close,
            _ => return false,
        };
        let input = self.input.as_mut().expect("the list shows in the composer");
        let caret = input.edit.cursor(&input.text);
        if let Some(caret) =
            self.mentions
                .picker
                .key(pick, shown, &mut input.text, caret, &self.mentions.people)
        {
            input.edit.place(&input.text, caret, false);
        }
        true
    }

    /// A chosen entry of the list under `@`: its name goes in, as Tab would put it.
    pub(super) fn mention_pick(&mut self, row: usize) {
        let Some(shown) = self.mention_list() else {
            return;
        };
        if row >= shown.count {
            return;
        }
        let shown = Shown {
            chosen: row,
            ..shown
        };
        let input = self.input.as_mut().expect("the list shows in the composer");
        let caret = input.edit.cursor(&input.text);
        if let Some(caret) = self.mentions.picker.key(
            PickKey::Accept,
            shown,
            &mut input.text,
            caret,
            &self.mentions.people,
        ) {
            input.edit.place(&input.text, caret, false);
        }
    }

    /// The draft changed: the list follows it ([`mentions::Picker::follow`]).
    pub(super) fn mention_follow(&mut self) {
        if let Some(input) = &self.input {
            let caret = input.edit.cursor(&input.text);
            self.mentions.picker.follow(&input.text, caret);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sjk_identity::ChatState;

    fn message(id: u64, key: &str, text: &str) -> ChatMessage {
        ChatMessage {
            reactions: Default::default(),
            id,
            at: 0,
            key_id: key.to_owned(),
            name: "^2Fox".to_owned(),
            verified: false,
            tick: sjk_identity::Tick::None,
            tick_skin: sjk_identity::TickSkin::None,
            staff: false,
            creator: false,
            trust: None,
            emoji: String::new(),
            client: String::new(),
            text: text.to_owned(),
            holocron: None,
            official: None,
        }
    }

    fn chat() -> ChatOverlay {
        let mut chat = ChatOverlay::new();
        chat.set_mentions(true, mentions::own_names(Some("Sol"), Some("^1Padawan")));
        chat
    }

    fn state(messages: Vec<ChatMessage>) -> ChatState {
        ChatState {
            messages: messages.into(),
            loaded: Some(1),
            ..ChatState::default()
        }
    }

    /// The backlog is only marked; live lines that mention the player are banded and
    /// notify, but not the player's own, a blocked player's, or a second one from the
    /// same sender within 30 seconds.
    #[test]
    fn live_sjk_lines_that_mention_the_player_notify_within_the_limits() {
        let mut chat = chat();
        let now = Instant::now();
        let backlog = state(vec![message(1, "a", "@sol old")]);
        let after = chat.sync_sjk(&backlog, |_| false, now);
        assert_eq!(after, None, "the backlog is not news");
        let live = state(vec![
            message(1, "a", "@sol old"),
            message(2, "a", "hey @Sol gg"),
            message(3, "a", "@sol again"),
            message(4, "me", "@sol talking to myself"),
            message(5, "blocked", "@sol hi"),
            message(6, "b", "@padawan come"),
            message(7, "c", "nothing for you"),
        ]);
        let muted = |key: &str| key == "blocked";
        let after = chat.sync_sjk(&live, muted, now).expect("news");
        chat.note_sjk_mentions(&live.messages, after, muted, Some("me"), now);
        let banded: Vec<u64> = chat
            .lines
            .iter()
            .filter(|line| line.mention)
            .filter_map(|line| line.hub.as_ref().map(|hub| hub.id))
            .collect();
        assert_eq!(banded, [2, 3, 6]);
        let notified = chat.take_mentions();
        assert_eq!(notified.len(), 2, "one per sender in 30 s");
        assert_eq!(notified[0].text, "hey @Sol gg");
        assert!(notified[0].sjk);
        assert_eq!(notified[1].text, "@padawan come");
        assert!(chat.take_mentions().is_empty());
    }

    #[test]
    fn switched_off_or_under_do_not_disturb_nothing_notifies() {
        let now = Instant::now();
        let live = state(vec![message(2, "a", "@sol hi")]);
        let mut off = chat();
        off.set_mentions(false, mentions::own_names(Some("Sol"), None));
        off.note_sjk_mentions(&live.messages, 1, |_| false, None, now);
        assert!(off.take_mentions().is_empty());
        let mut quiet = chat();
        quiet.options.quiet = true;
        quiet.note_sjk_mentions(&live.messages, 1, |_| false, None, now);
        assert!(quiet.take_mentions().is_empty());
    }

    #[test]
    fn a_game_line_that_mentions_the_player_is_banded_and_notifies() {
        let mut chat = chat();
        let mut game = sjk_protocol::GameState::empty_local(0);
        for (slot, name) in [(3_usize, "Kyle"), (0, "Padawan")] {
            game.replace_config_string(1_131 + slot, format!("n\\{name}\\t\\0").into_bytes())
                .expect("a player");
        }
        chat.update_roster(&game);
        let now = Instant::now();
        chat.receive(
            ServerEventKind::Chat,
            "Kyle^7: ^2@Padawan duel?".to_owned(),
            Some(3),
            now,
        );
        assert!(chat.lines.back().unwrap().mention);
        let notified = chat.take_mentions();
        assert_eq!(notified.len(), 1);
        assert!(!notified[0].sjk);
        // The player's own line does not.
        chat.receive(
            ServerEventKind::Chat,
            "Padawan^7: ^2@Padawan me".to_owned(),
            Some(0),
            now,
        );
        assert!(!chat.lines.back().unwrap().mention);
        assert!(chat.take_mentions().is_empty());
    }

    #[test]
    fn the_list_under_at_puts_the_chosen_name_in() {
        let mut chat = chat();
        chat.set_mention_people(vec!["Kyle".to_owned(), "Kylo Ren".to_owned()]);
        chat.open_sjk();
        chat.input.as_mut().unwrap().insert("gg @ky");
        chat.mention_follow();
        let shown = chat.mention_list().expect("two fit");
        assert_eq!(shown.count, 2);
        assert!(chat.mention_key(KeyCode::ArrowDown));
        assert!(chat.mention_key(KeyCode::Tab));
        assert_eq!(chat.input.as_ref().unwrap().text, "gg @Kylo Ren ");
        assert!(chat.mention_list().is_none());
        // Not on another channel.
        chat.choose(Channel::Global);
        chat.input.as_mut().unwrap().insert("@k");
        assert!(chat.mention_list().is_none());
    }
}
