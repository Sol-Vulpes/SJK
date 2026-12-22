//! What a failed join or a lost connection says, and what the loading screen
//! offers next (`docs/sjk-ui.md`, Loading; `docs/client.md`, loading screens).
//!
//! Servers and the network layer give one line of text ("connection rejected:
//! Server is full.", "@@@WAS_KICKED", "timed out waiting for gamestate"). The
//! [`REASONS`] table turns it into a [`Failure`]: a title in plain words, a
//! sentence of advice and which ways on the screen shows (reconnect, keep
//! trying, type the password). A line no entry knows still shows, as it came.
//!
//! [`KeepTrying`] is the "keep trying" mode of a full server: the screen joins
//! the same address again every [`RETRY_SECONDS`] until it gets in, the reason
//! changes or the player stops it.

use std::time::{Duration, Instant};

/// Seconds between two tries while the screen keeps trying.
pub(crate) const RETRY_SECONDS: u64 = 8;

/// Why a join failed, as far as the screen tells them apart.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Full,
    Password,
    Banned,
    Kicked,
    TooSoon,
    Protocol,
    Ping,
    NoAnswer,
    TimedOut,
    Closed,
    Download,
    MapMissing,
    MapDiffers,
    Address,
    /// No entry knows the line: it is shown as it came.
    Other,
}

/// One entry of [`REASONS`].
struct Reason {
    kind: Kind,
    /// Lower-case pieces of the line, any of which picks this entry.
    needles: &'static [&'static str],
    title: &'static str,
    advice: &'static str,
    /// The screen's ways on besides going back.
    offers: Offers,
}

/// What the failure screen offers besides going back.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Offers {
    /// Join the same address again (Enter or R).
    pub(crate) reconnect: bool,
    /// Join again by itself every few seconds (K).
    pub(crate) keep_trying: bool,
    /// Open the password prompt for the address (P; Enter when offered).
    pub(crate) password: bool,
}

const RETRY: Offers = Offers {
    reconnect: true,
    keep_trying: false,
    password: false,
};
const RETRY_AND_WAIT: Offers = Offers {
    reconnect: true,
    keep_trying: true,
    password: false,
};
const NOTHING: Offers = Offers {
    reconnect: false,
    keep_trying: false,
    password: false,
};

/// Ends the line of a missing map while `cl_allowDownload` is off
/// ([`missing_map_reason`]).
const DOWNLOADS_OFF: &str = "(download server files is off)";
const MAP_MISSING_TITLE: &str = "You do not have this server's map";

/// The line of a failed map load, saying so when the map is missing because downloads are
/// off (`downloads` is `cl_allowDownload`).
pub(crate) fn missing_map_reason(error: String, downloads: bool) -> String {
    if downloads || !error.starts_with("session map missing") {
        return error;
    }
    format!("{error} {DOWNLOADS_OFF}")
}

/// Every reason the screen words, first match wins. The needles are what
/// stock Jedi Academy (`sv_client.cpp` `SV_DirectConnect`, `SV_DropClient`,
/// the `mp_svgame` string references), JA+, SJK's own server and the network
/// layer (`sjk_network::NetworkError`, `sjk_client::ClientError`) send; the
/// `@@@` forms are the string references a client without the retail string
/// tables leaves untranslated.
const REASONS: &[Reason] = &[
    Reason {
        kind: Kind::Banned,
        needles: &["banned"],
        title: "You are banned from this server",
        advice: "The server refuses this player or address. Pick another server.",
        offers: NOTHING,
    },
    Reason {
        kind: Kind::Full,
        needles: &[
            "server_is_full",
            "server is full",
            "server full",
            "no free slot",
        ],
        title: "The server is full",
        advice: "Every player slot is taken. Try again in a moment, or let SJK keep trying until one opens.",
        offers: RETRY_AND_WAIT,
    },
    Reason {
        kind: Kind::Password,
        needles: &["password"],
        title: "Wrong or missing password",
        advice: "This server is private. Type its password and join again.",
        offers: Offers {
            reconnect: true,
            keep_trying: false,
            password: true,
        },
    },
    Reason {
        kind: Kind::Kicked,
        needles: &["kicked"],
        title: "You were kicked",
        advice: "An admin or a vote removed you from the server.",
        offers: RETRY,
    },
    Reason {
        kind: Kind::TooSoon,
        needles: &["too soon"],
        title: "Joined again too soon",
        advice: "The server wants a few seconds between two joins. Try again in a moment.",
        offers: RETRY_AND_WAIT,
    },
    Reason {
        kind: Kind::Protocol,
        needles: &["protocol version"],
        title: "This server runs another game version",
        advice: "It does not speak Jedi Academy multiplayer 1.01 (protocol 26), which SJK plays.",
        offers: NOTHING,
    },
    Reason {
        kind: Kind::Ping,
        needles: &["pings only"],
        title: "Your ping does not suit this server",
        advice: "The server only takes players within its ping limits. Try a server closer to you.",
        offers: RETRY,
    },
    Reason {
        kind: Kind::NoAnswer,
        needles: &[
            "waiting for challenge",
            "waiting for connect",
            "waiting for oob",
            "connection refused",
            "forcibly closed",
            "unreachable",
            // Windows words its errors in the player's language: the codes of the
            // three above (WSAECONNRESET, WSAECONNREFUSED, WSAENETUNREACH,
            // WSAEHOSTUNREACH).
            "os error 10054",
            "os error 10061",
            "os error 10051",
            "os error 10065",
        ],
        title: "The server did not answer",
        advice: "It may be offline, restarting or behind a firewall. Try again, or pick another server.",
        offers: RETRY_AND_WAIT,
    },
    Reason {
        kind: Kind::TimedOut,
        needles: &[
            "timed out",
            "timeout",
            "lost connection",
            "connection_lost",
            // WSAETIMEDOUT, in any language.
            "os error 10060",
        ],
        title: "The connection timed out",
        advice: "The server stopped answering. Check your connection, then try again.",
        offers: RETRY,
    },
    Reason {
        kind: Kind::Closed,
        needles: &[
            "server disconnected",
            "closed the connection",
            "shutdown",
            "shutting down",
            "server quit",
            "server restart",
        ],
        title: "The server closed the connection",
        advice: "It may be restarting or changing map. Rejoin in a moment.",
        offers: RETRY_AND_WAIT,
    },
    Reason {
        kind: Kind::Download,
        needles: &["content download"],
        title: "A download failed",
        advice: "A file the server needs could not be fetched. Try again, or check the server's downloads.",
        offers: RETRY,
    },
    // Before the next entry: the same line with the setting named at its end.
    Reason {
        kind: Kind::MapMissing,
        needles: &[DOWNLOADS_OFF],
        title: MAP_MISSING_TITLE,
        advice: "Turn on Download server files (Settings, Network), or put its PK3 in GameData/base.",
        offers: RETRY,
    },
    Reason {
        kind: Kind::MapMissing,
        needles: &["session map missing"],
        title: MAP_MISSING_TITLE,
        advice: "The server did not send it. Put its PK3 in GameData/base (jkhub.org has most), then join again.",
        offers: RETRY,
    },
    Reason {
        kind: Kind::MapDiffers,
        needles: &["session map checksum mismatch"],
        title: "Your copy of this map is another version",
        advice: "The server runs a different one. Put the server's PK3 in GameData/base, then join again.",
        offers: RETRY,
    },
    Reason {
        kind: Kind::Address,
        needles: &[
            "bad server address",
            "resolved to no addresses",
            "no such host",
            "not known",
            // WSAHOST_NOT_FOUND, WSATRY_AGAIN and WSANO_DATA, in any language.
            "os error 11001",
            "os error 11002",
            "os error 11004",
        ],
        title: "That address does not work",
        advice: "Check the server's address and port, for example 203.0.113.5:29070.",
        offers: NOTHING,
    },
];

/// A failure worded for the screen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Failure<'a> {
    pub(crate) kind: Kind,
    /// The title: "The server is full"; empty for a line no entry knows.
    pub(crate) title: &'static str,
    /// The sentence under it; for an unknown line, the line itself.
    pub(crate) advice: &'a str,
    /// What the server or network said, without the prefixes the client adds;
    /// shown small under the advice when it says more than the title.
    pub(crate) detail: &'a str,
    pub(crate) offers: Offers,
}

impl<'a> Failure<'a> {
    /// Word `reason` (the menu's status, with or without "Connection failed: ").
    pub(crate) fn of(reason: &'a str) -> Self {
        let detail = detail(reason);
        let lower = detail.to_ascii_lowercase();
        match REASONS
            .iter()
            .find(|entry| entry.needles.iter().any(|needle| lower.contains(needle)))
        {
            Some(entry) => Self {
                kind: entry.kind,
                title: entry.title,
                advice: entry.advice,
                detail,
                offers: entry.offers,
            },
            None => Self {
                kind: Kind::Other,
                title: "",
                advice: detail,
                detail: "",
                offers: RETRY,
            },
        }
    }

    /// What to put before the detail line: the server's own words, or what this client
    /// and the network found.
    pub(crate) fn detail_label(&self) -> &'static str {
        match self.kind {
            Kind::NoAnswer
            | Kind::TimedOut
            | Kind::Download
            | Kind::MapMissing
            | Kind::MapDiffers
            | Kind::Address => "Details",
            _ => "The server said",
        }
    }

    /// Whether the detail line is worth showing: a string reference or a
    /// repeat of the title says nothing more.
    pub(crate) fn shows_detail(&self) -> bool {
        let said = self.detail.trim_end_matches('.').to_ascii_lowercase();
        !said.is_empty()
            && !said.contains("@@@")
            && !self.title.to_ascii_lowercase().contains(&said)
    }
}

/// `reason` without the prefixes the client puts before what it was told.
fn detail(reason: &str) -> &str {
    let mut text = reason.trim();
    for prefix in [
        "Connection failed:",
        "connection rejected:",
        "Disconnected:",
    ] {
        if let Some(rest) = strip_prefix_ignore_case(text, prefix) {
            text = rest.trim();
        }
    }
    text
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &text[prefix.len()..])
}

/// The "keep trying" mode: the address it joins again and when.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct KeepTrying {
    pub(crate) address: String,
    /// Tries made since it started.
    pub(crate) attempts: u32,
    /// When the next try starts; `None` while one is under way.
    pub(crate) due: Option<Instant>,
}

impl KeepTrying {
    /// Start trying `address` again, the first try after the usual wait.
    pub(crate) fn start(address: &str, now: Instant) -> Self {
        Self {
            address: address.to_owned(),
            attempts: 0,
            due: Some(now + Duration::from_secs(RETRY_SECONDS)),
        }
    }

    /// The try under way failed again for a reason worth waiting out.
    pub(crate) fn failed_again(&mut self, now: Instant) {
        self.due = Some(now + Duration::from_secs(RETRY_SECONDS));
    }

    /// Whether a try is due at `now`: it is then under way.
    pub(crate) fn take_due(&mut self, now: Instant) -> bool {
        if self.due.is_some_and(|due| now >= due) {
            self.due = None;
            self.attempts += 1;
            return true;
        }
        false
    }

    /// Whole seconds until the next try, at least one while one is waiting.
    pub(crate) fn seconds_left(&self, now: Instant) -> Option<u64> {
        self.due.map(|due| {
            due.saturating_duration_since(now)
                .as_secs_f64()
                .ceil()
                .max(1.0) as u64
        })
    }
}

/// A way on from the failure screen, by key or by click.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Choice {
    /// Back to the server list (Escape, Space, the Esc button).
    Back,
    /// The screen's main way: the password prompt when it offers one, else
    /// reconnect, else back (Enter).
    Main,
    Reconnect,
    /// Start or stop trying again by itself.
    KeepTrying,
    Password,
}

/// The failure screen's pointer tokens: the way back keeps the classic
/// screen's 0, which covers the whole classic screen.
pub(crate) const BACK_TOKEN: u16 = 0;
pub(crate) const RECONNECT_TOKEN: u16 = 1;
pub(crate) const KEEP_TRYING_TOKEN: u16 = 2;
pub(crate) const PASSWORD_TOKEN: u16 = 3;

impl Choice {
    pub(crate) fn of_key(key: winit::keyboard::KeyCode) -> Option<Self> {
        use winit::keyboard::KeyCode;
        Some(match key {
            KeyCode::Escape | KeyCode::Space | KeyCode::Backspace => Self::Back,
            KeyCode::Enter | KeyCode::NumpadEnter => Self::Main,
            KeyCode::KeyR => Self::Reconnect,
            KeyCode::KeyK => Self::KeepTrying,
            KeyCode::KeyP => Self::Password,
            _ => return None,
        })
    }

    pub(crate) fn of_token(token: u16) -> Option<Self> {
        Some(match token {
            BACK_TOKEN => Self::Back,
            RECONNECT_TOKEN => Self::Reconnect,
            KEEP_TRYING_TOKEN => Self::KeepTrying,
            PASSWORD_TOKEN => Self::Password,
            _ => return None,
        })
    }
}

impl super::ClientMenu {
    /// The failure on show, worded.
    pub(crate) fn failure(&self) -> Failure<'_> {
        Failure::of(self.state.status())
    }

    /// What the failure screen offers: nothing to join again for a game this
    /// client hosted or a join without an address.
    pub(crate) fn failure_offers(&self) -> Offers {
        let address = self.loading.server();
        if self.hosting_local() || self.loading.is_local() || address.is_empty() {
            return NOTHING;
        }
        self.failure().offers
    }

    /// The "keep trying" mode, while it runs.
    pub(crate) fn keep_trying(&self) -> Option<&KeepTrying> {
        self.keep_trying.as_ref()
    }

    /// Act on `choice` on the failure screen.
    pub(crate) fn failure_choice(&mut self, choice: Choice) -> super::MenuAction {
        use super::MenuAction;
        let offers = self.failure_offers();
        let choice = match choice {
            Choice::Main if offers.password => Choice::Password,
            Choice::Main if offers.reconnect => Choice::Reconnect,
            Choice::Main => Choice::Back,
            other => other,
        };
        let address = self.loading.server().to_owned();
        match choice {
            Choice::Back => {
                self.keep_trying = None;
                self.state.open_browser();
                MenuAction::None
            }
            Choice::Reconnect if offers.reconnect => {
                // A try by hand keeps the mode going: it waits again if this
                // one finds the server still full.
                if let Some(keep) = &mut self.keep_trying {
                    keep.due = None;
                    keep.attempts += 1;
                }
                MenuAction::Connect(address)
            }
            Choice::KeepTrying if self.keep_trying.is_some() => {
                self.keep_trying = None;
                MenuAction::None
            }
            Choice::KeepTrying if offers.keep_trying => {
                self.keep_trying = Some(KeepTrying::start(&address, Instant::now()));
                MenuAction::None
            }
            Choice::Password if offers.password => {
                self.keep_trying = None;
                self.state.open_browser();
                self.open_password_prompt(address);
                MenuAction::None
            }
            _ => MenuAction::None,
        }
    }

    /// A join failed at `now`: the "keep trying" mode waits for its next try
    /// while the reason is still one worth waiting out, and stops otherwise.
    pub(super) fn keep_trying_after_failure(&mut self, now: Instant) {
        let waits = self.failure_offers().keep_trying;
        let same = self
            .keep_trying
            .as_ref()
            .is_some_and(|keep| keep.address == self.loading.server());
        match &mut self.keep_trying {
            Some(keep) if waits && same => keep.failed_again(now),
            _ => self.keep_trying = None,
        }
    }

    /// The address to join again at `now`, when the "keep trying" mode's
    /// next try is due. Anything but the failure screen or a join under way
    /// (the game, the server list) ends the mode.
    pub(crate) fn due_rejoin(&mut self, now: Instant) -> Option<String> {
        use crate::client_state::ClientPhase;
        match self.state.phase() {
            ClientPhase::ConnectionError => {}
            ClientPhase::Connecting(_) => return None,
            _ => {
                self.keep_trying = None;
                return None;
            }
        }
        let keep = self.keep_trying.as_mut()?;
        keep.take_due(now).then(|| keep.address.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_server_is_told_in_every_form_servers_send() {
        for reason in [
            "Connection failed: connection rejected: Server is full.",
            "Connection failed: connection rejected: @@@SERVER_IS_FULL",
            "connection rejected: server is full",
        ] {
            let failure = Failure::of(reason);
            assert_eq!(failure.kind, Kind::Full, "{reason}");
            assert_eq!(failure.title, "The server is full");
            assert!(failure.offers.reconnect && failure.offers.keep_trying);
        }
    }

    #[test]
    fn the_detail_drops_the_client_prefixes_and_hides_what_says_nothing_more() {
        let full = Failure::of("Connection failed: connection rejected: Server is full.");
        assert_eq!(full.detail, "Server is full.");
        assert!(!full.shows_detail());
        assert!(!Failure::of("connection rejected: @@@SERVER_IS_FULL").shows_detail());
        let kicked = Failure::of("Connection failed: was kicked: spamming");
        assert_eq!(kicked.kind, Kind::Kicked);
        assert_eq!(kicked.detail, "was kicked: spamming");
        assert!(kicked.shows_detail());
    }

    #[test]
    fn each_reason_finds_its_entry() {
        let cases = [
            ("connection rejected: Invalid password", Kind::Password),
            (
                "connection rejected: You are banned from this server.",
                Kind::Banned,
            ),
            ("@@@WAS_KICKED", Kind::Kicked),
            (
                "connection rejected: Reconnect rejected : too soon",
                Kind::TooSoon,
            ),
            (
                "connection rejected: Server uses protocol version 26 (yours is 25).",
                Kind::Protocol,
            ),
            (
                "connection rejected: Server is for low pings only",
                Kind::Ping,
            ),
            ("timed out waiting for challenge response", Kind::NoAnswer),
            ("timed out waiting for gamestate", Kind::TimedOut),
            ("Server disconnected", Kind::Closed),
            ("Server closed the connection", Kind::Closed),
            ("content download: refused", Kind::Download),
            ("Bad server address: empty host", Kind::Address),
            (
                "session map missing: maps/mp/somewhere.bsp",
                Kind::MapMissing,
            ),
            (
                "session map checksum mismatch: maps/a.bsp from a.pk3",
                Kind::MapDiffers,
            ),
            // The same three failures on a French Windows.
            (
                "Une connexion existante a dû être fermée par l’hôte distant. (os error 10054)",
                Kind::NoAnswer,
            ),
            ("Hôte inconnu. (os error 11001)", Kind::Address),
            (
                "Une opération a été tentée sur un réseau impossible à atteindre. (os error 10051)",
                Kind::NoAnswer,
            ),
        ];
        for (reason, kind) in cases {
            assert_eq!(Failure::of(reason).kind, kind, "{reason}");
        }
    }

    #[test]
    fn a_missing_map_says_when_downloads_are_off() {
        let line = "session map missing: maps/mp/somewhere.bsp";
        let on = missing_map_reason(line.to_owned(), true);
        let off = missing_map_reason(line.to_owned(), false);
        assert_eq!(on, line);
        assert!(Failure::of(&on).advice.contains("GameData/base"));
        let failure = Failure::of(&off);
        assert_eq!(failure.kind, Kind::MapMissing);
        assert!(failure.advice.contains("Download server files"));
        // Another failure stays as it came.
        assert_eq!(missing_map_reason("map broken".into(), false), "map broken");
    }

    #[test]
    fn only_the_servers_words_are_given_as_its_own() {
        assert_eq!(
            Failure::of("was kicked: spam").detail_label(),
            "The server said"
        );
        for own in [
            "timed out waiting for gamestate",
            "session map missing: maps/a.bsp",
        ] {
            assert_eq!(Failure::of(own).detail_label(), "Details");
        }
    }

    #[test]
    fn a_ban_offers_no_way_back_in_and_a_password_offers_the_prompt() {
        assert_eq!(Failure::of("You are banned").offers, NOTHING);
        let password = Failure::of("Invalid password").offers;
        assert!(password.password && password.reconnect && !password.keep_trying);
    }

    #[test]
    fn an_unknown_line_is_shown_as_it_came_and_can_be_retried() {
        let failure = Failure::of("Connection failed: something odd");
        assert_eq!(failure.kind, Kind::Other);
        assert_eq!(failure.title, "");
        assert_eq!(failure.advice, "something odd");
        assert!(!failure.shows_detail());
        assert!(failure.offers.reconnect);
    }

    #[test]
    fn keep_trying_waits_between_tries_and_counts_them() {
        let now = Instant::now();
        let mut keep = KeepTrying::start("203.0.113.5:29070", now);
        assert!(!keep.take_due(now));
        assert_eq!(keep.seconds_left(now), Some(RETRY_SECONDS));
        let later = now + Duration::from_secs(RETRY_SECONDS);
        assert!(keep.take_due(later));
        assert_eq!(keep.attempts, 1);
        assert_eq!(keep.seconds_left(later), None);
        assert!(!keep.take_due(later + Duration::from_secs(60)));
        keep.failed_again(later);
        assert_eq!(
            keep.seconds_left(later + Duration::from_millis(7_500)),
            Some(1)
        );
    }
}
