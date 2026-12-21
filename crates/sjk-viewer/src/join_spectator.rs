//! Join as a spectator (AraLovesPlay's idea, 13/12/2026): a player who joins a server
//! while a team match is on is not put into it.
//!
//! What put them in was SJK itself, not the server. A server first holds a new client as
//! a spectator: in team games `G_InitSessionData` always does (unless the server sets
//! `g_teamAutoJoin`), and elsewhere `WP_InitForcePowers` parks a client whose Force
//! profile it has not confirmed yet, opening the stock Force menu (`spc`, `nfr`). The
//! join then answers that menu itself ([`sjk_client::enter_play`]) with
//! `forcechanged "FREE"`, the stock menu's accept, whose team `Cmd_ForceChanged_f` hands
//! to `Cmd_Team_f`: in a team game `SetTeam` turns "free" into the smaller team. With
//! [`CVAR`] on, the join answers with the bare `forcechanged` instead, as the stock
//! menu's "SPECTATOR" path does: the profile is confirmed, no team is asked for, and the
//! team menu opens over the match as it does for any spectator.
//!
//! Nothing keeps the player watching after that: the first team they pick
//! (`GpuState::select_team`) is the one a later `nfr` reply returns them to, as before.
//! A server that joins players by itself (`g_teamAutoJoin`) still does: the switch asks
//! for nothing, it only stops SJK asking.

use sjk_client::LegacyTeamChoice;

/// Archived, off by default: join servers as a spectator.
pub(crate) const CVAR: &str = "cl_joinAsSpectator";

/// The team a join asks for: none (the spectator's) with [`CVAR`] on, else a game,
/// as SJK always joined.
pub(crate) fn join_team(watch: bool) -> LegacyTeamChoice {
    if watch {
        LegacyTeamChoice::Spectator
    } else {
        LegacyTeamChoice::Free
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Off, the join asks for a game exactly as before; on, for no team.
    #[test]
    fn the_join_asks_for_a_team_only_when_the_switch_is_off() {
        assert_eq!(join_team(false), LegacyTeamChoice::Free);
        assert_eq!(join_team(true), LegacyTeamChoice::Spectator);
    }
}
