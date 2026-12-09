//! The per-frame hook of @mentions (`mentions.rs`): twice a second, hand the chat feed
//! and the SJK chat page `cl_sjkChatMentions` and the player's names (their hub name and
//! the name they wear);
//! each frame, tell of the mentions the feed found (`chat/mention.rs`): a banner "X
//! mentioned you" (`unlock_toast.rs`), the mention's ping while the chat sounds' master
//! switch (`cg_chatSounds`) is on, and a taskbar flash while the window is away.

use super::*;

/// How often the player's names are read again.
const NAMES_EVERY: std::time::Duration = std::time::Duration::from_millis(500);

impl GpuState {
    /// Follow the mentions' switch and names, and tell of the mentions found.
    pub(crate) fn update_mentions(&mut self) {
        let Some(console) = self.console.as_ref() else {
            return;
        };
        let now = Instant::now();
        if self.chat.mention_names_due(now, NAMES_EVERY) {
            let on = console.bool_cvar(mentions::CVAR) != Some(false);
            let worn = console.text_value("name").map(str::to_owned);
            let hub = player_identity::own_hub_name();
            let names = mentions::own_names(hub.as_deref(), worn.as_deref());
            mentions::share(on, &names, player_identity::own_key_id());
            self.chat.set_mentions(on, names);
        }
        if !self.chat.mentions_pending() {
            return;
        }
        let sound = console.integer_cvar(chat_sounds::MASTER_CVAR).unwrap_or(1) != 0;
        let found = self.chat.take_mentions();
        for mention in &found {
            self.unlock_toast
                .push_mention(&mention.who, &mention.text, mention.sjk);
        }
        if sound {
            audio::ui_cues::post(audio::ui_cues::Cue::Mention);
        }
        if let Some(console) = self.console.as_mut() {
            console.note_mention();
        }
    }
}
