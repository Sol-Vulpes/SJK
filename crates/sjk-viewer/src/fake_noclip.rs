//! JoF EternalJK's `/fakenoclip` (`cg_consolecmds.c:2943`, `cg_predict.c:1239-1255`): fly
//! around the map locally while the server keeps a motionless player.
//!
//! The predictor runs a noclip move on the real input and is never pulled back to the
//! snapshot; [`LocalPrediction::command_for_server`] sends the server a still player with
//! the talk balloon up. Ending it, or the state it needs ending (death, spectating, a
//! vehicle, a duel), snaps back to the server's position. While it lasts every map area is drawn:
//! the snapshot's area mask is keyed to where the server thinks the player stands.

use super::*;

/// Archived: a free spectator's camera flies as the drone does, through walls and up to
/// anything, instead of the server's player-sized spectator box.
pub(crate) const SPECTATOR_FLIGHT_CVAR: &str = "cg_spectatorFreeFly";
/// [`SPECTATOR_FLIGHT_CVAR`]'s default: off, so spectating stays stock's until a player
/// turns it on (Sol's review of PR #514: defaults stay as they were).
pub(crate) const DEFAULT_SPECTATOR_FLIGHT: bool = false;

/// Whether a free spectator flies this frame: `following` a player never, and only with
/// the switch on (`setting`, [`DEFAULT_SPECTATOR_FLIGHT`] when unset).
pub(crate) fn spectator_flies(
    player: &sjk_protocol::PlayerState,
    following: bool,
    setting: Option<bool>,
) -> bool {
    sjk_game_jka::prediction_policy::spectator_flight_allowed(player, following)
        && setting.unwrap_or(DEFAULT_SPECTATOR_FLIGHT)
}

/// This frame's `(fake noclip, spectator flight)` from the player's own fake noclip
/// (`cg_fakeNoclip` or `freecam`, wanted and allowed) and the spectator's flight: either
/// flies the predictor; only the spectator's flight passes commands through as they are.
pub(crate) fn flight_modes(own_flight: bool, spectating: bool) -> (bool, bool) {
    (own_flight || spectating, spectating && !own_flight)
}

impl GpuState {
    /// Follow `cg_fakeNoclip`, switching it off when the player can no longer fly
    /// (`CG_PredictPlayerState`).
    pub(crate) fn sync_fake_noclip(&mut self, player: &sjk_protocol::PlayerState) {
        let free_camera = self.free_camera_active();
        let wanted = free_camera
            || self
                .console
                .as_ref()
                .and_then(|console| console.integer_cvar("cg_fakeNoclip"))
                .unwrap_or(0)
                != 0;
        let allowed = sjk_game_jka::prediction_policy::fake_noclip_allowed(
            player,
            !local_prediction::predicts_local_view(player.movement_flags()),
        );
        if wanted
            && !allowed
            && let Some(console) = &mut self.console
        {
            console.set_cvar("cg_fakeNoclip", "0");
            console.set_cvar("cg_freeCamera", "0");
        }
        if wanted
            && allowed
            && !self.local_prediction.fake_noclip()
            && self
                .console
                .as_ref()
                .is_some_and(|console| console.integer_cvar("developer").unwrap_or(0) != 0)
        {
            // The body's speed, which the flight does without when it is zero
            // (`Predictor::fake_noclip_speed`).
            eprintln!(
                "fake noclip on: pm_type {}, speed {}, basespeed {}, hand extend {}",
                player.movement_type(),
                player.speed(),
                player.raw_field(37).unwrap_or(0) as i32,
                player.force_hand_extend(),
            );
        }
        // A free spectator flies as the drone does (`cg_spectatorFreeFly`), through walls
        // and up to anything; following a player (attack), the flight ends and the view
        // locks onto them.
        let spectating = spectator_flies(
            player,
            !local_prediction::predicts_local_view(player.movement_flags()),
            self.console
                .as_ref()
                .and_then(|console| console.bool_cvar(SPECTATOR_FLIGHT_CVAR)),
        );
        let (fake_noclip, spectator_flight) = flight_modes(wanted && allowed, spectating);
        self.local_prediction.set_spectator_flight(spectator_flight);
        self.local_prediction.set_fake_noclip(fake_noclip);
        self.local_prediction
            .set_free_camera(free_camera && allowed, player.weapon());
        self.detached_camera = free_camera && allowed;
    }

    /// `/fakenoclip`: toggle, only while alive, on foot and out of a duel.
    pub(crate) fn fake_noclip_command(&mut self) -> Result<Vec<String>, String> {
        let player = self
            .live_session
            .as_ref()
            .map(|session| session.latest_snapshot().player.clone())
            .ok_or("fakenoclip: not in a game")?;
        let console = self.console.as_mut().ok_or("Console unavailable")?;
        console.set_cvar("cg_freeCamera", "0");
        if console.integer_cvar("cg_fakeNoclip").unwrap_or(0) != 0 {
            console.set_cvar("cg_fakeNoclip", "0");
            self.sync_fake_noclip(&player);
            return Ok(vec![
                "^1fakenoclip OFF^7 - snapping back to your real position.".into(),
            ]);
        }
        if !sjk_game_jka::prediction_policy::fake_noclip_allowed(
            &player,
            !local_prediction::predicts_local_view(player.movement_flags()),
        ) {
            return Err(
                "fakenoclip: only available while alive, on foot and not in a duel.".into(),
            );
        }
        console.set_cvar("cg_fakeNoclip", "1");
        self.sync_fake_noclip(&player);
        Ok(vec![
            "^2fakenoclip ON^7 - flying locally; the server sees you standing still. \
             Type ^5/fakenoclip^7 again to snap back."
                .into(),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spectator() -> sjk_protocol::PlayerState {
        let mut player = sjk_protocol::PlayerState::default();
        player.set_raw_field(63, u32::from(sjk_game_jka::PM_SPECTATOR));
        player
    }

    /// Sol's review of PR #514: with the switch off (or never set, now that it is off by
    /// default) a free spectator never flies, so nothing that reads
    /// `LocalPrediction::fake_noclip()` sees a flight.
    #[test]
    fn a_free_spectator_with_the_switch_off_never_flies() {
        let player = spectator();
        assert!(player.is_spectator());
        for setting in [None, Some(false)] {
            let spectating = spectator_flies(&player, false, setting);
            assert!(!spectating, "{setting:?}");
            // A spectator's own fake noclip is never allowed.
            let own = sjk_game_jka::prediction_policy::fake_noclip_allowed(&player, false);
            assert!(!own);
            assert_eq!(flight_modes(own, spectating), (false, false), "{setting:?}");
        }
    }

    #[test]
    fn the_switch_flies_a_free_spectator_but_not_one_following() {
        let player = spectator();
        assert!(spectator_flies(&player, false, Some(true)));
        assert!(!spectator_flies(&player, true, Some(true)), "following");
        assert!(!spectator_flies(
            &sjk_protocol::PlayerState::default(),
            false,
            Some(true)
        ));
        assert_eq!(flight_modes(false, true), (true, true));
        assert_eq!(flight_modes(true, false), (true, false));
        assert_eq!(flight_modes(false, false), (false, false));
    }
}
