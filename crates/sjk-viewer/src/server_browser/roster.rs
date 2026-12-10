//! Who plays on the listed servers, for the browser's player search ("find my
//! friend"): one `getstatus` to every listed server with people on it, asked in
//! the background the first time a search is typed (and again once the list is
//! refreshed or the answers are a minute old), as retail's Find Player asked every
//! server for its status. Nobody's server is asked while nobody searches.

use super::{FRESH_FOR, ServerEntry};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

/// How long the sweep waits for the last servers' answers, as the info query does.
const SWEEP_TIMEOUT: Duration = Duration::from_millis(900);

/// One player a server named, bots left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RosterPlayer {
    /// The name as the server sent it, colour codes kept for drawing.
    pub(crate) name: String,
    /// The name without colour codes, lowercased, for matching.
    pub(crate) folded: String,
}

impl RosterPlayer {
    pub(crate) fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            folded: fold(name),
        }
    }
}

/// `text` without its colour codes, lowercased: what a search is matched against.
pub(crate) fn fold(text: &str) -> String {
    crate::text::Plain(text).to_string().to_lowercase()
}

/// What the sweep's worker sends back.
enum Swept {
    Server(SocketAddr, Vec<RosterPlayer>),
    Done,
}

/// The players each listed server named, and the sweep asking them.
#[derive(Default)]
pub(super) struct Rosters {
    players: HashMap<SocketAddr, Vec<RosterPlayer>>,
    sweep: Option<Receiver<Swept>>,
    /// When the last sweep started; `None` until one has, or once the list it asked
    /// about was refreshed (a sweep then in flight is followed by another).
    swept_at: Option<Instant>,
    /// Servers the sweep in flight (or the last one) asked, and how many answered.
    asked: usize,
    answered: usize,
}

impl Rosters {
    /// Whether a sweep is asking the servers now.
    pub(super) fn sweeping(&self) -> bool {
        self.sweep.is_some()
    }

    /// How many servers the sweep in flight asked, and how many have answered.
    pub(super) fn progress(&self) -> (usize, usize) {
        (self.asked, self.answered)
    }

    /// The players `address` named, if it answered.
    pub(super) fn of(&self, address: SocketAddr) -> &[RosterPlayer] {
        self.players.get(&address).map_or(&[], Vec::as_slice)
    }

    /// The list was fetched again: the next search asks the servers again.
    pub(super) fn outdate(&mut self) {
        self.swept_at = None;
    }

    /// Whether a search should start a sweep now: none in flight, and none yet for
    /// this list or the last one older than the list's own freshness.
    pub(super) fn due(&self) -> bool {
        self.sweep.is_none()
            && self
                .swept_at
                .is_none_or(|swept_at| swept_at.elapsed() > FRESH_FOR)
    }

    /// Ask every server of `entries` with a person on it who plays there.
    pub(super) fn start(&mut self, entries: &[ServerEntry]) {
        let servers: Vec<SocketAddr> = entries
            .iter()
            .filter(|entry| i32::from(entry.players) > entry.bots.max(0))
            .map(|entry| entry.address)
            .collect();
        // The last answers stay until each server answers again, so a search being
        // typed does not lose what it found while the servers are asked again.
        self.asked = servers.len();
        self.answered = 0;
        self.swept_at = Some(Instant::now());
        if servers.is_empty() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ =
                sjk_network::query_server_statuses(&servers, SWEEP_TIMEOUT, |server, status| {
                    let players = status
                        .players
                        .iter()
                        // A bot answers with ping 0, as the details panel reads it.
                        .filter(|player| player.ping != 0)
                        .map(|player| RosterPlayer::new(&player.name))
                        .collect();
                    let _ = sender.send(Swept::Server(server, players));
                });
            let _ = sender.send(Swept::Done);
        });
        self.sweep = Some(receiver);
    }

    /// Take the answers in since last frame. Whether any arrived (the list is then
    /// filtered again).
    pub(super) fn poll(&mut self) -> bool {
        let Some(receiver) = &self.sweep else {
            return false;
        };
        let mut arrived = false;
        loop {
            match receiver.try_recv() {
                Ok(Swept::Server(server, players)) => {
                    self.players.insert(server, players);
                    self.answered += 1;
                    arrived = true;
                }
                Ok(Swept::Done) | Err(TryRecvError::Disconnected) => {
                    self.sweep = None;
                    crate::log::progress(format_args!(
                        "server browser: {} of {} servers said who plays there",
                        self.answered, self.asked
                    ));
                    return arrived;
                }
                Err(TryRecvError::Empty) => return arrived,
            }
        }
    }

    /// Count the servers as asked already, so a search in a test never goes to the
    /// network.
    #[cfg(test)]
    pub(super) fn settle_for_test(&mut self) {
        self.swept_at = Some(Instant::now());
    }

    /// Show `players` as `address`'s answer (the tests and world shots).
    #[cfg(test)]
    pub(super) fn answer_for_test(&mut self, address: SocketAddr, players: &[&str]) {
        self.players.insert(
            address,
            players.iter().map(|name| RosterPlayer::new(name)).collect(),
        );
        self.swept_at = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn names_fold_without_colours_or_case() {
        assert_eq!(fold("^1Darth ^7SOL"), "darth sol");
        assert_eq!(fold("\u{b7}JoF\u{a7}"), "\u{b7}jof\u{a7}");
    }
}
