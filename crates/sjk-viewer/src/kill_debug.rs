//! `cg_debugKills` (09/12/2026, the HOOKED! feat silent on Sol's first hook kill of
//! 16/11/2026): one console line per obituary, with what the feats and the achievements
//! read from it, so a kill can be checked in game. Off by default and not archived.

use sjk_client::ObituaryEvent;
use sjk_protocol::GameState;

/// The switch.
pub(crate) const CVAR: &str = "cg_debugKills";

/// Client numbers below this are players.
const PLAYERS: u16 = sjk_protocol::PLAYER_CAPACITY as u16;

/// `event` as the console line says it: killer and victim, the means of death (number
/// and the kill message's key), the weapon the killer held, the hook's part, and whether
/// it is a hook kill (HOOKED!) or the hook's own blow.
pub(crate) fn line(game: &GameState, event: &ObituaryEvent) -> String {
    let name = |client: u16| {
        if client < PLAYERS {
            format!("{}^7 ({client})", sjk_client::obituary_name(game, client))
        } else {
            format!("the world ({client})")
        }
    };
    let yes = |on: bool| if on { "yes" } else { "no" };
    format!(
        "kill: {} by {}: means of death {} ({}), killer's weapon {}, hook held the victim {}, \
         pulled by the hook {}, HOOKED! {}, hook's own blow {}",
        name(event.target),
        name(event.attacker),
        event.means_of_death,
        event.attacker_message.unwrap_or(event.message),
        event.attacker_weapon,
        yes(event.attacker_hook_held),
        yes(event.attacker_pulled),
        yes(crate::feats::hook_kill(event)),
        yes(crate::feats::hook_blow(event)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_names_the_means_the_weapon_and_the_hook() {
        let mut game = GameState::empty_local(0);
        game.replace_config_string(sjk_protocol::CS_PLAYERS, b"n\\Sol".to_vec())
            .unwrap();
        game.replace_config_string(sjk_protocol::CS_PLAYERS + 3, b"n\\Bishop".to_vec())
            .unwrap();
        let event = ObituaryEvent {
            target: 3,
            attacker: 0,
            means_of_death: 1,
            message: "",
            attacker_message: Some("KILLED_STUN"),
            local_fragged: true,
            local_was_killed: false,
            server_time: 0,
            attacker_force: 0,
            attacker_weapon: 3,
            attacker_hook_held: true,
            attacker_pulled: false,
        };
        assert_eq!(
            line(&game, &event),
            "kill: Bishop^7 (3) by Sol^7 (0): means of death 1 (KILLED_STUN), killer's weapon 3, \
             hook held the victim yes, pulled by the hook no, HOOKED! yes, hook's own blow yes"
        );
        let world = ObituaryEvent {
            attacker: 1022,
            message: "DIED_GENERIC",
            attacker_message: None,
            ..event
        };
        assert!(line(&game, &world).starts_with("kill: Bishop^7 (3) by the world (1022)"));
    }
}
