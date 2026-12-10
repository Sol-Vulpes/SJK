//! @mentions (`docs/hub-chat.md`, "Mentions"; headshots' idea, approved by Sol on
//! 09/12/2026): a chat line that says `@` and the player's name calls for them. Phase 1
//! lives in the client alone, with no change at the hub:
//!
//! - **Who is meant** ([`mentions`]): a line mentions the player when it holds `@` followed
//!   by their SJK hub name or the name they wear in the game, compared in normal form
//!   ([`sjk_identity::normal_form`]: colour codes, case and anything but letters and digits
//!   aside), and not followed by another letter or digit (`@Sol` does not call `Solar`).
//!   The `@` starts a word, so an e-mail address calls nobody. A JoF EJK player who types
//!   it by hand is heard the same way.
//! - **What it does** (`mentions_frame.rs`): the line is drawn on a gold band in the chat
//!   feed (`chat/view.rs`), a ping of its own plays ([`crate::audio::sjk_chat_sound`]'s
//!   mention variant), the taskbar flashes while the window is away and a banner says
//!   "X mentioned you" ([`crate::unlock_toast`]).
//! - **What it never does** (the abuse limits): nothing comes from the player's own
//!   lines, from a player blocked or muted here, under Do not disturb (`chat/quiet.rs`),
//!   or from the backlog a hub sends when its reading starts (only live lines are read);
//!   and one sender notifies at most once in [`SENDER_GAP`] ([`Limiter`]). The line is
//!   still drawn on its band.
//! - **Typing one** ([`query`], [`matches`], [`accept`]): `@` in the composer on the SJK
//!   channel, or in the SJK chat page's field, opens a list of the people the hub says are
//!   online or were recently (the feed's `people`), filtered by what follows the `@`; Up
//!   and Down choose, Tab or Enter put the chosen name in, Escape closes the list.
//!
//! `cl_sjkChatMentions` ([`CVAR`], archived, on by default: Sol's decision) switches it all
//! off, the game-server chat's `@name` included.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// `cl_sjkChatMentions`: a line that mentions the player (`@name`, SJK chat or the game's)
/// is highlighted and notifies them.
pub(crate) const CVAR: &str = "cl_sjkChatMentions";

/// One sender notifies the player at most once in this long.
pub(crate) const SENDER_GAP: Duration = Duration::from_secs(30);

/// The most names the list under `@` shows.
pub(crate) const LIST_MAX: usize = 6;

/// The longest name the list looks for after an `@` (a hub name holds at most 24).
const QUERY_MAX: usize = sjk_identity::CUSTOM_NAME_MAX;

/// Whether `text` mentions one of `names` (each already in normal form, empty ones
/// skipped): an `@` that starts a word, then the name ([`after_at_is`]).
pub(crate) fn mentions(text: &str, names: &[String]) -> bool {
    let mut previous: Option<char> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        // A colour code (`^2@Sol`) is no part of a word.
        if c == '^' && chars.peek().is_some_and(|&(_, next)| next != '^') {
            let _ = chars.next();
            continue;
        }
        let starts_word = previous.is_none_or(|before| !before.is_alphanumeric());
        previous = Some(c);
        if c != '@' || !starts_word {
            continue;
        }
        let rest = &text[at + 1..];
        if names
            .iter()
            .any(|name| !name.is_empty() && after_at_is(rest, name))
        {
            return true;
        }
    }
    false
}

/// Whether `rest` (what follows an `@`) begins with the name whose normal form is
/// `normal`: its letters and digits in order, case aside, colour codes and other
/// characters between them skipped (`@Warrior SmoKeY` for `warriorsmokey`), the first
/// one right after the `@`, and no letter or digit straight after the last.
fn after_at_is(rest: &str, normal: &str) -> bool {
    let mut wanted = normal.chars().peekable();
    let mut chars = rest.chars().peekable();
    let mut begun = false;
    loop {
        if wanted.peek().is_none() {
            // The whole name: what follows (colour codes aside) must not go on with it.
            loop {
                match chars.peek() {
                    Some('^') => {
                        let _ = chars.next();
                        if chars.peek().is_some_and(|&next| next != '^') {
                            let _ = chars.next();
                        }
                    }
                    Some(next) => return !next.is_alphanumeric(),
                    None => return true,
                }
            }
        }
        let Some(c) = chars.next() else {
            return false;
        };
        if c == '^' && chars.peek().is_some_and(|&next| next != '^') {
            let _ = chars.next();
            continue;
        }
        if c.is_alphanumeric() {
            begun = true;
            for lower in c.to_lowercase() {
                if wanted.next() != Some(lower) {
                    return false;
                }
            }
        } else if !begun {
            // `@ Sol`: the name must start at the `@`.
            return false;
        }
    }
}

/// The names to listen for, in normal form, each once: the hub's name for the player
/// and the one they wear in the game.
pub(crate) fn own_names(hub: Option<&str>, worn: Option<&str>) -> Vec<String> {
    let mut names: Vec<String> = Vec::with_capacity(2);
    for name in [hub, worn].into_iter().flatten() {
        let normal = sjk_identity::normal_form(name);
        if !normal.is_empty() && !names.contains(&normal) {
            names.push(normal);
        }
    }
    names
}

/// What the SJK chat page reads to band the lines that mention the player: whether
/// mentions are on, the player's names in normal form and their own key, as the frame
/// last shared them ([`share`]).
#[derive(Default)]
struct Shared {
    on: bool,
    names: Vec<String>,
    own_key: Option<String>,
}

static SHARED: std::sync::Mutex<Shared> = std::sync::Mutex::new(Shared {
    on: false,
    names: Vec::new(),
    own_key: None,
});

/// Share the mentions' switch, the player's names and key for the SJK chat page
/// (`mentions_frame.rs`, twice a second).
pub(crate) fn share(on: bool, names: &[String], own_key: Option<String>) {
    let mut shared = SHARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    shared.on = on;
    if shared.names != names {
        shared.names = names.to_vec();
    }
    shared.own_key = own_key;
}

/// The player's own key, as last shared.
pub(crate) fn own_key() -> Option<String> {
    SHARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .own_key
        .clone()
}

/// Whether mentions are on, as last shared.
pub(crate) fn on() -> bool {
    SHARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .on
}

/// Whether a line from `key` saying `text` mentions the player, as last shared: mentions
/// on, not the player's own key, and [`mentions`].
pub(crate) fn mentions_me(key: &str, text: &str) -> bool {
    let shared = SHARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    shared.on && shared.own_key.as_deref() != Some(key) && mentions(text, &shared.names)
}

/// At most one notification per sender in [`SENDER_GAP`]: the last time each sender
/// (an SJK key, or a game server's player) notified, the oldest forgotten past 32.
#[derive(Default)]
pub(crate) struct Limiter {
    last: VecDeque<(String, Instant)>,
}

impl Limiter {
    /// Whether `sender` may notify at `now`; if so, it counts as having notified.
    pub(crate) fn allow(&mut self, sender: &str, now: Instant) -> bool {
        if let Some(at) = self.last.iter().position(|(who, _)| who == sender) {
            if now.saturating_duration_since(self.last[at].1) < SENDER_GAP {
                return false;
            }
            self.last[at].1 = now;
            return true;
        }
        if self.last.len() == 32 {
            self.last.pop_front();
        }
        self.last.push_back((sender.to_owned(), now));
        true
    }
}

/// One mention that notifies: who sent it, as shown (colour codes kept), and its words.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Mention {
    pub(crate) who: String,
    pub(crate) text: String,
    /// It came by the SJK chat (else the game server's chat).
    pub(crate) sjk: bool,
}

/// The `@` the caret is typing a name after, in `text` with the caret at byte `caret`:
/// its byte and what was typed after it. The `@` starts a word and nothing after it is
/// a space; `None` when the caret is not after one.
pub(crate) fn query(text: &str, caret: usize) -> Option<(usize, &str)> {
    let before = text.get(..caret)?;
    let at = before.rfind('@')?;
    let typed = &before[at + 1..];
    if typed.chars().any(char::is_whitespace) || typed.chars().count() > QUERY_MAX {
        return None;
    }
    let mut back = before[..at].chars().rev();
    // After a colour code (`^2@`) as after a space.
    let starts_word = match (back.next(), back.next()) {
        (None, _) => true,
        (Some(c), Some('^')) if c != '^' => true,
        (Some(c), _) => !c.is_alphanumeric(),
    };
    starts_word.then_some((at, typed))
}

/// The people (`names`, as the list shows them) whose name fits `typed`: those whose
/// normal form starts with its normal form first, then those holding it, in the list's
/// order, at most [`LIST_MAX`]. Indices into `names`; `count` of them are set.
pub(crate) fn matches(typed: &str, names: &[String]) -> ([usize; LIST_MAX], usize) {
    let wanted = sjk_identity::normal_form(typed);
    let mut found = [0; LIST_MAX];
    let mut count = 0;
    for starts in [true, false] {
        for (index, name) in names.iter().enumerate() {
            if count == LIST_MAX {
                return (found, count);
            }
            let normal = sjk_identity::normal_form(name);
            let fits = if starts {
                normal.starts_with(&wanted)
            } else {
                !normal.starts_with(&wanted) && normal.contains(&wanted)
            };
            if fits && !normal.is_empty() {
                found[count] = index;
                count += 1;
            }
        }
    }
    (found, count)
}

/// Put `name` in place of the `@` at byte `at` and what was typed after it up to
/// `caret`: `@name ` (the name as the chat takes it, [`plain_name`]). Returns the byte
/// the caret goes to, after the space.
pub(crate) fn accept(text: &mut String, at: usize, caret: usize, name: &str) -> usize {
    let inserted = format!("@{} ", plain_name(name));
    // A space already after the caret is not doubled.
    let end = if text[caret..].starts_with(' ') {
        caret + 1
    } else {
        caret
    };
    text.replace_range(at..end, &inserted);
    at + inserted.len()
}

/// `name` as the list shows it and the draft takes it: colour codes out, and only what
/// a chat message may hold (letters, digits, spaces, plain punctuation).
pub(crate) fn plain_name(name: &str) -> String {
    let plain = crate::text::Plain(name).to_string();
    plain
        .chars()
        .filter(|c| {
            c.is_alphanumeric()
                || *c == ' '
                || (c.is_ascii_punctuation()
                    && !matches!(c, '{' | '}' | '\\' | '^' | '@' | '"' | '%'))
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The people the list under `@` offers from the SJK chat's `people` (online first,
/// then recently), each once by normal form, as [`plain_name`]s, the player's own key
/// (`own_key`) left out.
pub(crate) fn people_names(people: &sjk_identity::People, own_key: Option<&str>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for person in people.online.iter().chain(&people.recent) {
        if own_key == Some(person.key_id.as_str()) {
            continue;
        }
        let name = plain_name(&person.name);
        let normal = sjk_identity::normal_form(&name);
        if normal.is_empty() || seen.contains(&normal) {
            continue;
        }
        seen.push(normal);
        names.push(name);
    }
    names
}

/// The list under `@` in a field: which entry is chosen, and the `@` the player closed
/// it on with Escape (it stays closed until another `@`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Picker {
    chosen: usize,
    closed_at: Option<usize>,
}

/// A key the list under `@` takes while it shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PickKey {
    Up,
    Down,
    Accept,
    Close,
}

/// What the list under `@` shows now: the `@`'s byte, the indices of the fitting names
/// and how many, and which one is chosen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shown {
    pub(crate) at: usize,
    pub(crate) found: [usize; LIST_MAX],
    pub(crate) count: usize,
    pub(crate) chosen: usize,
}

impl Picker {
    /// The list for `text` with the caret at byte `caret`, from `names`; `None` while no
    /// `@` is being typed, nothing fits or the player closed it on this `@`.
    pub(crate) fn shown(&self, text: &str, caret: usize, names: &[String]) -> Option<Shown> {
        let (at, typed) = query(text, caret)?;
        if self.closed_at == Some(at) {
            return None;
        }
        let (found, count) = matches(typed, names);
        (count > 0).then_some(Shown {
            at,
            found,
            count,
            chosen: self.chosen.min(count - 1),
        })
    }

    /// `key` pressed while the list shows `shown`: Up and Down move the choice (wrapping),
    /// Accept puts the chosen name into `text` and returns the caret's new byte, Close
    /// shuts the list until another `@`.
    pub(crate) fn key(
        &mut self,
        key: PickKey,
        shown: Shown,
        text: &mut String,
        caret: usize,
        names: &[String],
    ) -> Option<usize> {
        match key {
            PickKey::Up => {
                self.chosen = (shown.chosen + shown.count - 1) % shown.count;
                None
            }
            PickKey::Down => {
                self.chosen = (shown.chosen + 1) % shown.count;
                None
            }
            PickKey::Close => {
                self.closed_at = Some(shown.at);
                None
            }
            PickKey::Accept => {
                self.chosen = 0;
                let name = &names[shown.found[shown.chosen]];
                Some(accept(text, shown.at, caret, name))
            }
        }
    }

    /// The text changed: a new `@` opens with its first name chosen.
    pub(crate) fn follow(&mut self, text: &str, caret: usize) {
        let at = query(text, caret).map(|(at, _)| at);
        if at != self.closed_at {
            self.closed_at = None;
        }
        if at.is_none() {
            self.chosen = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter()
            .map(|name| sjk_identity::normal_form(name))
            .collect()
    }

    #[test]
    fn an_at_and_the_name_in_normal_form_mention() {
        let me = names(&["^1Sol^7Vulpes", "Fox"]);
        assert!(mentions("hey @solvulpes gg", &me));
        assert!(mentions("@^3Sol ^7Vulpes!", &me));
        assert!(mentions("@SOL-VULPES", &me));
        assert!(mentions("gg @fox", &me));
        assert!(mentions("@Fox^7, come", &me));
        assert!(!mentions("solvulpes without the at", &me));
        assert!(!mentions("@Foxy is someone else", &me));
        assert!(!mentions("@Fox2", &me));
        assert!(!mentions("mail me at fox@fox.example", &me), "an e-mail");
        assert!(!mentions("@ fox", &me), "the name starts at the @");
        assert!(!mentions("@", &me));
        assert!(!mentions("@fo", &me));
        assert!(mentions("@@fox", &me));
        assert!(mentions("^2@fox ^7hi", &me), "a colour code before the @");
        assert!(!mentions("@fox", &[String::new()]), "no name, no mention");
    }

    #[test]
    fn the_own_names_are_kept_once_in_normal_form() {
        assert_eq!(
            own_names(Some("^2Sol"), Some("sol")),
            vec!["sol".to_owned()]
        );
        assert_eq!(
            own_names(Some("Sol"), Some("^1Padawan")),
            vec!["sol".to_owned(), "padawan".to_owned()]
        );
        assert!(own_names(None, Some("^1^2")).is_empty());
    }

    #[test]
    fn one_sender_notifies_once_in_thirty_seconds() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        assert!(limiter.allow("a", start));
        assert!(!limiter.allow("a", start + Duration::from_secs(29)));
        assert!(limiter.allow("b", start + Duration::from_secs(1)));
        assert!(limiter.allow("a", start + SENDER_GAP));
        assert!(!limiter.allow("a", start + SENDER_GAP + Duration::from_secs(1)));
        // The oldest are forgotten past 32 senders.
        for n in 0..40 {
            assert!(limiter.allow(&format!("s{n}"), start));
        }
        assert!(limiter.last.len() <= 32);
    }

    #[test]
    fn the_query_is_what_follows_an_at_that_starts_a_word() {
        assert_eq!(query("hi @So", 6), Some((3, "So")));
        assert_eq!(query("@", 1), Some((0, "")));
        assert_eq!(query("hi @Sol and", 11), None, "a space ends it");
        assert_eq!(query("fox@sol", 7), None, "an e-mail");
        assert_eq!(query("no at", 5), None);
        assert_eq!(query("^2@k", 4), Some((2, "k")));
        // Only up to the caret.
        assert_eq!(query("@Solar", 3), Some((0, "So")));
    }

    #[test]
    fn names_that_start_with_it_come_before_those_that_hold_it() {
        let list: Vec<String> = ["Padawan", "^1Sol", "Kylo Sol", "Solar"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        let (found, count) = matches("sol", &list);
        assert_eq!(&found[..count], &[1, 3, 2]);
        let (_, all) = matches("", &list);
        assert_eq!(all, 4);
        let (_, none) = matches("zz", &list);
        assert_eq!(none, 0);
    }

    #[test]
    fn accepting_puts_the_plain_name_and_a_space() {
        let mut text = "gg @so".to_owned();
        let caret = accept(&mut text, 3, 6, "^1Sol^7Vulpes");
        assert_eq!(text, "gg @SolVulpes ");
        assert_eq!(caret, text.len());
        let mut text = "@k more".to_owned();
        let caret = accept(&mut text, 0, 2, "Kylo {Ren}");
        assert_eq!(text, "@Kylo Ren more");
        assert_eq!(&text[caret..], "more");
    }

    #[test]
    fn the_people_are_offered_once_and_never_oneself() {
        let person = |key: &str, name: &str| sjk_identity::Person {
            key_id: key.to_owned(),
            name: name.to_owned(),
            ..Default::default()
        };
        let people = sjk_identity::People {
            online: vec![
                person("me", "Sol"),
                person("a", "^2Fox"),
                person("b", "fox"),
            ],
            recent: vec![person("c", "Kylo")],
        };
        assert_eq!(people_names(&people, Some("me")), ["Fox", "Kylo"]);
    }

    #[test]
    fn the_picker_moves_accepts_and_closes() {
        let list: Vec<String> = ["Sol", "Solar", "Fox"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        let mut picker = Picker::default();
        let mut text = "hi @so".to_owned();
        let shown = picker.shown(&text, 6, &list).expect("two fit");
        assert_eq!((shown.count, shown.chosen), (2, 0));
        picker.key(PickKey::Down, shown, &mut text, 6, &list);
        let shown = picker.shown(&text, 6, &list).unwrap();
        assert_eq!(shown.chosen, 1);
        picker.key(PickKey::Down, shown, &mut text, 6, &list);
        assert_eq!(picker.shown(&text, 6, &list).unwrap().chosen, 0, "wraps");
        picker.key(
            PickKey::Up,
            picker.shown(&text, 6, &list).unwrap(),
            &mut text,
            6,
            &list,
        );
        let shown = picker.shown(&text, 6, &list).unwrap();
        let caret = picker.key(PickKey::Accept, shown, &mut text, 6, &list);
        assert_eq!(text, "hi @Solar ");
        assert_eq!(caret, Some(text.len()));
        assert!(picker.shown(&text, text.len(), &list).is_none());
        // Escape closes it on this @ until another.
        let mut text = "@f".to_owned();
        let shown = picker.shown(&text, 2, &list).unwrap();
        picker.key(PickKey::Close, shown, &mut text, 2, &list);
        assert!(picker.shown(&text, 2, &list).is_none());
        text.push_str("o @");
        picker.follow(&text, text.len());
        assert!(picker.shown(&text, text.len(), &list).is_some());
    }
}
