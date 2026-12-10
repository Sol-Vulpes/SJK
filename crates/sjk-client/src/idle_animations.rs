//! Idle animations shown or not (MicroPCS, #ideas 09/12/2026): `cg_idleAnimations`.
//!
//! Stock Jedi Academy's server plays a stance's idle animation on a player who stands
//! still, presses nothing and keeps their view for five seconds (`G_CheckClientIdle`,
//! `codemp/game/g_active.c`; SJK's own server: `sjk_game_jka::client_idle`): the
//! character looks around, shifts its weight, as if bored. JK2 had none, and some
//! players want that stillness back. The idle is a server animation every client sees,
//! so the only place to take it away is presentation: with the setting off, each idle
//! clip is drawn as the plain stance it came from, for the player's own character and
//! every other one alike. Movement, timers and the wire keep the server's animation.

use std::sync::atomic::{AtomicBool, Ordering};

/// Archived, on by default (the stock game): idle animations play; off draws the
/// stance instead.
pub const CVAR: &str = "cg_idleAnimations";

/// [`CVAR`] as last set ([`set_shown`]).
static SHOWN: AtomicBool = AtomicBool::new(true);

/// Each idle `G_CheckClientIdle` plays and the stance it plays it from, in protocol-26
/// animation ordinals: `BOTH_STAND1IDLE1` from `BOTH_STAND1`, `BOTH_STAND2IDLE1` and
/// `BOTH_STAND2IDLE2` from `BOTH_STAND2`, `BOTH_STAND3IDLE1` from `BOTH_STAND3`,
/// `BOTH_STAND5IDLE1` from `BOTH_STAND5`.
const IDLES: [(u16, u16); 5] = [(916, 915), (918, 917), (919, 917), (921, 920), (924, 923)];

/// Follow [`CVAR`].
pub fn set_shown(shown: bool) {
    SHOWN.store(shown, Ordering::Relaxed);
}

/// The clips to draw for `legs` and `torso` under the setting.
pub(crate) fn present(legs: u16, torso: u16) -> (u16, u16) {
    present_with(SHOWN.load(Ordering::Relaxed), legs, torso)
}

fn present_with(shown: bool, legs: u16, torso: u16) -> (u16, u16) {
    if shown {
        return (legs, torso);
    }
    let still = |clip: u16| {
        IDLES
            .iter()
            .find(|(idle, _)| *idle == clip)
            .map_or(clip, |(_, stance)| *stance)
    };
    (still(legs), still(torso))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idles_and_their_stances_are_the_reference_ordinals() {
        for (idle, stance, idle_name, stance_name) in [
            (916, 915, "BOTH_STAND1IDLE1", "BOTH_STAND1"),
            (918, 917, "BOTH_STAND2IDLE1", "BOTH_STAND2"),
            (919, 917, "BOTH_STAND2IDLE2", "BOTH_STAND2"),
            (921, 920, "BOTH_STAND3IDLE1", "BOTH_STAND3"),
            (924, 923, "BOTH_STAND5IDLE1", "BOTH_STAND5"),
        ] {
            assert_eq!(crate::legacy_animation_name(idle), Some(idle_name));
            assert_eq!(crate::legacy_animation_name(stance), Some(stance_name));
            assert!(IDLES.contains(&(idle as u16, stance as u16)));
        }
    }

    #[test]
    fn off_draws_the_stance_and_on_changes_nothing() {
        assert_eq!(present_with(true, 916, 918), (916, 918));
        assert_eq!(present_with(false, 916, 919), (915, 917));
        assert_eq!(present_with(false, 921, 924), (920, 923));
        // Anything else, a stance or a run, stays.
        assert_eq!(present_with(false, 915, 1102), (915, 1102));
    }
}
