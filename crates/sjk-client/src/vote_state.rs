//! Read-only BaseJKA vote projection and reliable call-vote construction.

use sjk_protocol::GameState;
use std::borrow::Cow;
use std::fmt::{self, Write as _};

const CS_VOTE_TIME: usize = 8;
const CS_VOTE_STRING: usize = 9;
const CS_VOTE_YES: usize = 10;
const CS_VOTE_NO: usize = 11;
const CS_TEAMVOTE_TIME: usize = 12;
const CS_TEAMVOTE_STRING: usize = 14;
const CS_TEAMVOTE_YES: usize = 16;
const CS_TEAMVOTE_NO: usize = 18;
const VOTE_TIME_MILLIS: i32 = 30_000;

/// The scope of one active BaseJKA vote.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LegacyVoteScope {
    /// The vote is visible to every connected player.
    Global,
    /// The vote belongs to the red team.
    RedTeam,
    /// The vote belongs to the blue team.
    BlueTeam,
}

/// Allocation-free view of one vote in the current gamestate.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VoteState<'a> {
    /// Whether the server's vote-time configstring is non-zero.
    pub active: bool,
    /// Global or team vote scope.
    pub scope: LegacyVoteScope,
    /// Server-provided display string, with a player's legacy name bytes decoded
    /// ([`crate::decode_legacy`]), as the poll's centre print has them.
    pub text: Cow<'a, str>,
    /// Current affirmative count.
    pub yes: i32,
    /// Current negative count.
    pub no: i32,
    /// Time remaining at the supplied cgame/server presentation time.
    pub remaining_ms: i32,
}

impl VoteState<'_> {
    /// Return the rounded-down seconds displayed by `CG_DrawVote`.
    pub const fn remaining_seconds(&self) -> i32 {
        self.remaining_ms / 1_000
    }
}

/// Project the global vote from configstrings 8 through 11.
///
/// OpenJK defines these slots in `codemp/game/bg_public.h:98-101`, updates
/// them from reliable `cs` commands in `cg_servercmds.c:804-814`, and uses a
/// 30-second countdown in `cg_draw.c:6513-6578`.
pub fn legacy_global_vote(game: &GameState, server_time: i32) -> VoteState<'_> {
    vote_at(game, LegacyVoteScope::Global, 0, server_time)
}

/// Project the local player's team vote, or `None` for a non-team player.
///
/// Team slots are paired red/blue ranges at 12..19
/// (`bg_public.h:103-106`); `CG_DrawTeamVote` selects offset 0 for red and 1
/// for blue (`cg_draw.c:6585-6622`).
pub fn legacy_team_vote(game: &GameState, team: u8, server_time: i32) -> Option<VoteState<'_>> {
    match team {
        1 => Some(vote_at(game, LegacyVoteScope::RedTeam, 0, server_time)),
        2 => Some(vote_at(game, LegacyVoteScope::BlueTeam, 1, server_time)),
        _ => None,
    }
}

fn vote_at(
    game: &GameState,
    scope: LegacyVoteScope,
    offset: usize,
    server_time: i32,
) -> VoteState<'_> {
    let (time_index, string_index, yes_index, no_index) = match scope {
        LegacyVoteScope::Global => (CS_VOTE_TIME, CS_VOTE_STRING, CS_VOTE_YES, CS_VOTE_NO),
        LegacyVoteScope::RedTeam | LegacyVoteScope::BlueTeam => (
            CS_TEAMVOTE_TIME + offset,
            CS_TEAMVOTE_STRING + offset,
            CS_TEAMVOTE_YES + offset,
            CS_TEAMVOTE_NO + offset,
        ),
    };
    let start = config_i32(game, time_index);
    VoteState {
        active: start != 0,
        scope,
        text: config_text(game, string_index),
        yes: config_i32(game, yes_index),
        no: config_i32(game, no_index),
        remaining_ms: VOTE_TIME_MILLIS
            .saturating_sub(server_time.saturating_sub(start))
            .max(0),
    }
}

fn config_text(game: &GameState, index: usize) -> Cow<'_, str> {
    game.config_string(index)
        .map(crate::decode_legacy)
        .unwrap_or_default()
}

fn config_i32(game: &GameState, index: usize) -> i32 {
    config_text(game, index).parse().unwrap_or(0)
}

/// The question of a JA+ `ampoll`. JA+ puts only `poll <asker>` in the vote's
/// configstring; the question comes in a centre print the server sends every second
/// while the poll runs: `^7<asker> made a ^5POLL:\n <question>\nTimeLeft : ^2<n> s`
/// (the question is at most 149 characters, its colour codes kept, no `;`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PollPrint {
    /// Who asked, as the server names them (colour codes kept).
    pub asker: String,
    /// The question, its colour codes kept.
    pub question: String,
    /// The vote's start (`CS_VOTE_TIME`) when the print came: the print belongs to it.
    vote_time: i32,
}

impl PollPrint {
    /// The poll centre print `text` while `game`'s vote runs, or `None` for another one.
    pub fn read(text: &str, game: &GameState) -> Option<Self> {
        let (asker, question) = poll_print_parts(text)?;
        Some(Self {
            asker: asker.to_owned(),
            question: question.to_owned(),
            vote_time: config_i32(game, CS_VOTE_TIME),
        })
    }

    /// Whether the print is the one of `game`'s vote on now.
    pub fn current(&self, game: &GameState) -> bool {
        self.vote_time != 0 && self.vote_time == config_i32(game, CS_VOTE_TIME)
    }
}

/// The asker and the question of a JA+ poll centre print ([`PollPrint`]).
pub fn poll_print_parts(text: &str) -> Option<(&str, &str)> {
    const MADE: &str = " made a ^5POLL:\n";
    let at = text.find(MADE)?;
    let asker = text[..at].strip_prefix("^7").unwrap_or(&text[..at]).trim();
    let rest = &text[at + MADE.len()..];
    let question = rest.rfind("\nTimeLeft").map_or(rest, |end| &rest[..end]);
    let question = question.trim();
    (!question.is_empty()).then_some((asker, question))
}

/// What a vote asks, read from its display string (`CS_VOTE_STRING`) for showing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoteAsk<'a> {
    /// A poll: a question everyone answers, running nothing when it passes. `question`
    /// keeps its colour codes and is empty while JA+'s print has not come; `asker` is
    /// empty when the server does not say who asked.
    Poll { question: &'a str, asker: &'a str },
    /// A vote to change something: what, in words, and on what (empty for nothing more).
    Change { what: &'static str, detail: &'a str },
    /// A vote the client does not know, as the server words it.
    Other(&'a str),
}

impl<'a> VoteAsk<'a> {
    /// Read `display`. A poll's display is `poll: <question>` (OpenJK mods' `callvote
    /// poll`), `Poll: <question>` (SJK's server) or JA+'s `poll <asker>`, whose
    /// question is `print`'s when it is that asker's.
    pub fn read(display: &'a str, print: Option<&'a PollPrint>) -> Self {
        let display = display.trim();
        let (word, rest) = display
            .split_once(|c: char| c == ' ' || c == ':')
            .map_or((display, ""), |(word, rest)| (word, rest));
        let rest = rest.trim_start_matches([':', ' ']).trim();
        if word.eq_ignore_ascii_case("poll") {
            if display.as_bytes().get(4) == Some(&b':') {
                return Self::Poll {
                    question: rest,
                    asker: "",
                };
            }
            let question = print
                .filter(|print| print.asker == rest)
                .map_or("", |print| print.question.as_str());
            return Self::Poll {
                question,
                asker: rest,
            };
        }
        let what = match word {
            "map_restart" => "Restart the map",
            "nextmap" => "Next map",
            "vstr" if rest == "nextmap" => {
                return Self::Change {
                    what: "Next map",
                    detail: "",
                };
            }
            "map" => "Map",
            "g_gametype" => "Game type",
            "g_doWarmup" => "Warmup",
            "kick" | "clientkick" => "Kick",
            "timelimit" => "Time limit",
            "fraglimit" => "Frag limit",
            "capturelimit" => "Capture limit",
            "leader" => "Team leader",
            _ => return Self::Other(display),
        };
        let detail = match (word, rest) {
            ("g_doWarmup", "1") => "on",
            ("g_doWarmup", "0") => "off",
            _ => rest,
        };
        Self::Change { what, detail }
    }

    /// Whether it is a poll.
    pub const fn is_poll(self) -> bool {
        matches!(self, Self::Poll { .. })
    }
}

impl fmt::Display for VoteAsk<'_> {
    /// The words a vote card shows: the question, the change ("Map: mp/ffa3") or
    /// the server's words.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Poll { question, .. } if !question.is_empty() => formatter.write_str(question),
            Self::Poll { asker, .. } => write!(formatter, "A poll by {asker}^7"),
            Self::Change { what, detail: "" } => formatter.write_str(what),
            Self::Change { what, detail } => write!(formatter, "{what}: {detail}"),
            Self::Other(words) => formatter.write_str(words),
        }
    }
}

/// A validated BaseJKA `callvote` choice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LegacyCallVote<'a> {
    /// Restart the current map.
    MapRestart,
    /// Advance through the server's `nextmap` chain.
    NextMap,
    /// Change to the named map.
    Map(&'a str),
    /// Change `g_gametype` to the numeric legacy value.
    GameType(u8),
    /// Kick the player whose clean/display name matches this value.
    Kick(&'a str),
    /// Kick the player occupying a numeric client slot.
    ClientKick(u8),
    /// Enable or disable warmup.
    Warmup(bool),
    /// Set the time limit.
    TimeLimit(u32),
    /// Set the frag limit.
    FragLimit(u32),
}

/// Reusable-buffer errors from [`write_legacy_callvote`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LegacyCallVoteError {
    /// OpenJK rejects semicolons and line breaks in either argument.
    UnsafeArgument,
}

impl fmt::Display for LegacyCallVoteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("vote argument contains a command separator or line break")
    }
}

/// Write the byte-exact reliable payload accepted by `Cmd_CallVote_f`.
///
/// The allowlist and argument names come from OpenJK
/// `codemp/game/g_cmds.c:2096-2109`; its parser rejects `;`, CR and LF at
/// `g_cmds.c:2165-2170`. The caller retains `output`, so menu activation does
/// not require a second command-formatting path.
pub fn write_legacy_callvote(
    output: &mut String,
    vote: LegacyCallVote<'_>,
) -> Result<(), LegacyCallVoteError> {
    output.clear();
    match vote {
        LegacyCallVote::MapRestart => output.push_str("callvote map_restart"),
        LegacyCallVote::NextMap => output.push_str("callvote nextmap"),
        LegacyCallVote::Map(value) => write_argument(output, "map", value)?,
        LegacyCallVote::GameType(value) => {
            let _ = write!(output, "callvote g_gametype {value}");
        }
        LegacyCallVote::Kick(value) => write_argument(output, "kick", value)?,
        LegacyCallVote::ClientKick(value) => {
            let _ = write!(output, "callvote clientkick {value}");
        }
        LegacyCallVote::Warmup(value) => {
            let _ = write!(output, "callvote g_doWarmup {}", u8::from(value));
        }
        LegacyCallVote::TimeLimit(value) => {
            let _ = write!(output, "callvote timelimit {value}");
        }
        LegacyCallVote::FragLimit(value) => {
            let _ = write!(output, "callvote fraglimit {value}");
        }
    }
    Ok(())
}

fn write_argument(output: &mut String, name: &str, value: &str) -> Result<(), LegacyCallVoteError> {
    if value.contains([';', '\r', '\n']) {
        return Err(LegacyCallVoteError::UnsafeArgument);
    }
    let _ = write!(output, "callvote {name} {value}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRINT: &str = "^7^1Sol^7Fox made a ^5POLL:\n Do we play ^3CTF^7 next, or ^2duels^7 on ffa3?\nTimeLeft : ^228 s";

    fn voting(time: &str, display: &str) -> GameState {
        let mut game = GameState::empty_local(0);
        game.replace_config_string(CS_VOTE_TIME, time.as_bytes().to_vec())
            .expect("vote time");
        game.replace_config_string(CS_VOTE_STRING, display.as_bytes().to_vec())
            .expect("vote string");
        game
    }

    #[test]
    fn a_ja_plus_poll_takes_its_question_from_the_centre_print() {
        assert_eq!(
            poll_print_parts(PRINT),
            Some((
                "^1Sol^7Fox",
                "Do we play ^3CTF^7 next, or ^2duels^7 on ffa3?"
            ))
        );
        let game = voting("41000", "poll ^1Sol^7Fox");
        let print = PollPrint::read(PRINT, &game).expect("poll print");
        assert!(print.current(&game));
        let vote = legacy_global_vote(&game, 45_000);
        assert_eq!(
            VoteAsk::read(&vote.text, Some(&print)),
            VoteAsk::Poll {
                question: "Do we play ^3CTF^7 next, or ^2duels^7 on ffa3?",
                asker: "^1Sol^7Fox",
            }
        );
        // A later vote does not show the old question.
        let later = voting("90000", "poll ^1Sol^7Fox");
        assert!(!print.current(&later));
        // Another asker's poll does not take it either.
        let other = VoteAsk::read("poll Rain", Some(&print));
        assert_eq!(
            other,
            VoteAsk::Poll {
                question: "",
                asker: "Rain"
            }
        );
        assert_eq!(other.to_string(), "A poll by Rain^7");
    }

    /// A vote that names a player whose name is no UTF-8 used to show an empty card.
    #[test]
    fn a_vote_shows_a_name_in_legacy_bytes() {
        let mut game = voting("41000", "");
        game.replace_config_string(CS_VOTE_STRING, b"kick Andr\xe9 Kyle".to_vec())
            .expect("vote string");
        let vote = legacy_global_vote(&game, 45_000);
        assert_eq!(
            VoteAsk::read(&vote.text, None).to_string(),
            "Kick: André Kyle"
        );
    }

    #[test]
    fn other_centre_prints_are_not_polls() {
        assert_eq!(poll_print_parts("^7Fight!"), None);
        assert_eq!(
            poll_print_parts("Sol made a ^5POLL:\n \nTimeLeft : ^228 s"),
            None
        );
        assert_eq!(PollPrint::read("Welcome", &GameState::empty_local(0)), None);
    }

    #[test]
    fn polls_with_the_question_in_the_display_keep_it_whole() {
        let long = "^5Poll^7 for everyone: should the ^1red^7 team keep the base or swap sides with ^4blue^7 at half time?";
        for display in [format!("poll: {long}"), format!("Poll: {long}")] {
            let ask = VoteAsk::read(&display, None);
            assert!(ask.is_poll());
            assert_eq!(ask.to_string(), long);
        }
    }

    #[test]
    fn ordinary_votes_read_in_words() {
        let words = |display| VoteAsk::read(display, None).to_string();
        assert_eq!(words("map_restart"), "Restart the map");
        assert_eq!(words("vstr nextmap"), "Next map");
        assert_eq!(words("map mp/ffa3"), "Map: mp/ffa3");
        assert_eq!(words("g_gametype Duel"), "Game type: Duel");
        assert_eq!(words("g_doWarmup 1"), "Warmup: on");
        assert_eq!(words("kick ^1Rain"), "Kick: ^1Rain");
        assert_eq!(words("timelimit 20"), "Time limit: 20");
        assert_eq!(words("amvstr ffa"), "amvstr ffa");
        assert!(!VoteAsk::read("map mp/ffa3", None).is_poll());
    }
}
