//! `cg_autoAcceptDuel`: a private duel challenge is accepted without a key.
//!
//! The server tells the challenged player `cp "<challenger> @@@PLDUELCHALLENGE"`
//! (`Cmd_EngageDuel_f`, `codemp/game/g_cmds.c`; JA+'s Full Force challenge
//! `cp "<challenger> \n^7 is challenging you in ^5Full Force"`). `engage_duel` names no
//! one: the server traces 256 units along the view and accepts for whoever it strikes, so
//! the client turns the view to the challenger, smoothly, then sends `engage_duel` as the
//! key would. The view stays on the challenger: the duel starts facing them.
//!
//! Only while the player is idle: not swinging, not hurt in the last two seconds, saber in
//! hand, alive, not duelling, not flying the free camera. A challenger out of reach, out
//! of view, behind another player or blocked on this PC is not answered, and no more than
//! [`CAP`] challenges are accepted a minute, so challenges cannot be used to pull the view
//! around. Nothing is sent that the player could not send with the key.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The switch, off by default.
pub(crate) const CVAR: &str = "cg_autoAcceptDuel";
/// The `engage_duel` `generic_cmd` (`GENCMD_ENGAGE_DUEL`).
const GENCMD_ENGAGE_DUEL: u8 = 2;
/// `WP_SABER`.
const WP_SABER: u8 = 3;
/// `ET_PLAYER`.
const ET_PLAYER: u8 = 1;
/// The token of the stock challenge the challenged player reads.
const CHALLENGE: &str = " @@@PLDUELCHALLENGE";
/// JA+'s Full Force challenge, after the challenger's name.
const FULL_FORCE: &str = " \n^7 is challenging you in ^5Full Force";
/// How long the view waits before turning, so the challenge is seen first.
const DELAY: Duration = Duration::from_millis(300);
/// How long the turn takes.
const TURN: Duration = Duration::from_millis(150);
/// A challenge stands five seconds on the server; past this it is left.
const STANDS: Duration = Duration::from_millis(4_500);
/// How long after a hit the player does not count as idle.
const HURT_QUIET: Duration = Duration::from_secs(2);
/// Challenges accepted at most per [`CAP_WINDOW`].
const CAP: usize = 3;
const CAP_WINDOW: Duration = Duration::from_secs(60);
/// `Cmd_EngageDuel_f`'s trace length.
const RANGE: f32 = 256.0;
/// Height above the challenger's origin the trace is aimed at (its box is -24..40).
const AIM_HEIGHT: f32 = 8.0;
/// A player box's half width: another player closer than this to the line, in front of
/// the challenger, would take the trace.
const BOX_RADIUS: f32 = 16.0;

/// The challenger's name in a centre print sent to the challenged player, if it is one.
pub(crate) fn challenger_name(text: &str) -> Option<&str> {
    let text = text.trim_start_matches(['\n', '\r']);
    let name = match text.split_once(CHALLENGE) {
        // `@@@PLDUELCHALLENGED <name>` is the challenger's own line.
        Some((name, rest)) if !rest.starts_with('D') => name,
        _ => text.split_once(FULL_FORCE)?.0,
    };
    (!name.is_empty()).then_some(name)
}

/// The game view angles `[pitch, yaw]` in degrees that make `Cmd_EngageDuel_f`'s trace,
/// from `origin` to `origin + (0, 0, view_height) + forward * 256`, pass through
/// `target` (a player's origin), or `None` when the trace cannot reach it.
pub(crate) fn aim(origin: [f32; 3], view_height: f32, target: [f32; 3]) -> Option<[f32; 2]> {
    let d = [
        target[0] - origin[0],
        target[1] - origin[1],
        target[2] + AIM_HEIGHT - origin[2],
    ];
    let length_sq = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if length_sq < 1.0 {
        return None;
    }
    // The trace runs along `k * d = (0, 0, h) + 256 f` with `|f| = 1`; the target is on
    // it at `t = 1 / k`, so within reach when `k >= 1`.
    let h = view_height;
    let b = d[2] * h;
    let discriminant = b * b - length_sq * (h * h - RANGE * RANGE);
    if discriminant < 0.0 {
        return None;
    }
    let k = (b + discriminant.sqrt()) / length_sq;
    if k < 1.0 {
        return None;
    }
    let forward = [d[0] * k / RANGE, d[1] * k / RANGE, (d[2] * k - h) / RANGE];
    let pitch = -forward[2].clamp(-1.0, 1.0).asin().to_degrees();
    let yaw = forward[1].atan2(forward[0]).to_degrees();
    Some([pitch, yaw])
}

/// Whether a player at `other` stands in the way of the trace from `from` to `target`.
fn blocks(from: [f32; 3], target: [f32; 3], other: [f32; 3]) -> bool {
    let line = [
        target[0] - from[0],
        target[1] - from[1],
        target[2] - from[2],
    ];
    let to_other = [other[0] - from[0], other[1] - from[1], other[2] - from[2]];
    let length_sq = line.iter().map(|v| v * v).sum::<f32>();
    if length_sq < 1.0 {
        return false;
    }
    let t = line.iter().zip(&to_other).map(|(a, b)| a * b).sum::<f32>() / length_sq;
    if !(0.0..1.0).contains(&t) {
        return false;
    }
    let off: f32 = (0..3)
        .map(|axis| (to_other[axis] - line[axis] * t).powi(2))
        .sum();
    off < (BOX_RADIUS * 2.0).powi(2)
}

/// A challenge waiting to be answered.
struct Waiting {
    slot: u8,
    at: Instant,
    /// The camera's `[pitch, yaw]` (radians) when the turn began, and when.
    turn: Option<([f32; 2], Instant)>,
}

#[derive(Default)]
pub(crate) struct AutoDuel {
    waiting: Option<Waiting>,
    accepted: VecDeque<Instant>,
    health: Option<i32>,
    hurt_at: Option<Instant>,
}

impl AutoDuel {
    /// A challenge from client `slot` just came.
    pub(crate) fn challenged(&mut self, slot: u8, now: Instant) {
        self.waiting = Some(Waiting {
            slot,
            at: now,
            turn: None,
        });
    }

    fn observe_health(&mut self, health: i32, now: Instant) {
        if self.health.is_some_and(|last| health < last) {
            self.hurt_at = Some(now);
        }
        self.health = Some(health);
    }

    fn capped(&mut self, now: Instant) -> bool {
        while self
            .accepted
            .front()
            .is_some_and(|at| now.duration_since(*at) > CAP_WINDOW)
        {
            self.accepted.pop_front();
        }
        self.accepted.len() >= CAP
    }
}

/// The camera angle `to` moves to over the turn, `progress` from 0 to 1, the short way
/// round.
fn turn(from: f32, to: f32, progress: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let delta = (to - from + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI;
    from + delta * progress
}

impl crate::GpuState {
    /// Answer a standing challenge before the next user command is assembled.
    pub(crate) fn apply_auto_duel(&mut self) {
        let now = Instant::now();
        let challenge = self.hud.duel_pairs.take_challenge();
        let enabled = self
            .console
            .as_ref()
            .is_some_and(|console| console.bool_cvar(CVAR) == Some(true));
        let Some(session) = self.live_session.as_ref().filter(|_| enabled) else {
            self.auto_duel.waiting = None;
            return;
        };
        let snapshot = session.latest_snapshot();
        let player = &snapshot.player;
        self.auto_duel.observe_health(player.health(), now);
        if let Some(slot) = challenge
            && !self.chat.slot_blocked(slot)
        {
            self.auto_duel.challenged(slot, now);
        }
        let Some((slot, at)) = self
            .auto_duel
            .waiting
            .as_ref()
            .map(|waiting| (waiting.slot, waiting.at))
        else {
            return;
        };
        let idle = player.health() > 0
            && !player.is_spectator()
            && player.movement_type() == sjk_game_jka::PM_NORMAL
            && !player.duel_in_progress()
            && player.weapon() == WP_SABER
            && !player.saber_in_flight()
            && player.weapon_time() <= 0
            && self
                .auto_duel
                .hurt_at
                .is_none_or(|at| now.duration_since(at) > HURT_QUIET)
            && !self.local_prediction.free_camera()
            && !self.local_prediction.fake_noclip();
        if !idle || now.duration_since(at) > STANDS || self.auto_duel.capped(now) {
            self.auto_duel.waiting = None;
            return;
        }
        if now.duration_since(at) < DELAY {
            return;
        }
        let players = || {
            snapshot
                .entities
                .iter()
                .filter(|entity| entity.entity_type() == ET_PLAYER)
        };
        let Some(target) = players()
            .find(|entity| entity.number() == u16::from(slot))
            .map(|entity| entity.trajectory_base())
        else {
            self.auto_duel.waiting = None;
            return;
        };
        let origin = self
            .local_prediction
            .committed_state()
            .map_or(player.origin(), |state| state.origin);
        let own = player.client_num();
        let in_the_way = players().any(|entity| {
            entity.number() != u16::from(slot)
                && entity.number() != own
                && blocks(origin, target, entity.trajectory_base())
        });
        let Some([pitch, yaw]) =
            aim(origin, self.local_prediction.view_height(), target).filter(|_| !in_the_way)
        else {
            self.auto_duel.waiting = None;
            return;
        };
        let goal = [(-pitch).to_radians(), yaw.to_radians()];
        let Some(waiting) = &mut self.auto_duel.waiting else {
            return;
        };
        let (from, started) = *waiting
            .turn
            .get_or_insert(([self.camera_pitch, self.camera_yaw], now));
        let progress = (now.duration_since(started).as_secs_f32() / TURN.as_secs_f32()).min(1.0);
        self.camera_pitch = turn(from[0], goal[0], progress);
        self.camera_yaw = turn(from[1], goal[1], progress);
        // A command the player pressed this frame goes first.
        if progress < 1.0 || self.pending_generic_command != 0 {
            return;
        }
        self.pending_generic_command = GENCMD_ENGAGE_DUEL;
        self.auto_duel.waiting = None;
        self.auto_duel.accepted.push_back(now);
        let name = self.chat.player_name(u16::from(slot)).map(str::to_owned);
        if let (Some(console), Some(name)) = (self.console.as_mut(), name) {
            console.push_log(format!("^5Auto-accepted^7 {name}^7's duel."));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenged_players_lines_name_the_challenger() {
        assert_eq!(challenger_name("Kit @@@PLDUELCHALLENGE\n"), Some("Kit"));
        assert_eq!(
            challenger_name("^1Sol^7 @@@PLDUELCHALLENGE\n"),
            Some("^1Sol^7")
        );
        assert_eq!(
            challenger_name("Kit \n^7 is challenging you in ^5Full Force\n"),
            Some("Kit")
        );
        // The challenger's own line, and anything else, are not.
        assert_eq!(challenger_name("@@@PLDUELCHALLENGED Kit\n"), None);
        assert_eq!(
            challenger_name("^7Asking ^5Full Force ^7Duel to\n Kit\n"),
            None
        );
        assert_eq!(challenger_name("Kit @@@PLDUELACCEPT Sol!\n"), None);
    }

    /// The aimed trace passes through the target, as the server traces it.
    #[test]
    fn the_aim_puts_the_trace_through_the_challenger() {
        let origin = [100.0, -40.0, 24.0];
        let view_height = 36.0;
        for target in [
            [200.0, -40.0, 24.0],
            [100.0, 120.0, 24.0],
            [-50.0, -100.0, 80.0],
            [130.0, -10.0, -30.0],
        ] {
            let [pitch, yaw] = aim(origin, view_height, target).expect("in reach");
            let (pitch, yaw) = (pitch.to_radians(), yaw.to_radians());
            let forward = [
                pitch.cos() * yaw.cos(),
                pitch.cos() * yaw.sin(),
                -pitch.sin(),
            ];
            let end = [
                origin[0] + forward[0] * RANGE,
                origin[1] + forward[1] * RANGE,
                origin[2] + view_height + forward[2] * RANGE,
            ];
            let aimed = [target[0], target[1], target[2] + AIM_HEIGHT];
            assert!(blocks(origin, end, aimed), "{target:?} missed");
        }
    }

    #[test]
    fn a_challenger_out_of_reach_is_not_aimed_at() {
        assert!(aim([0.0; 3], 36.0, [300.0, 0.0, 0.0]).is_none());
        assert!(aim([0.0; 3], 36.0, [0.0, 0.0, 400.0]).is_none());
    }

    #[test]
    fn a_player_in_front_of_the_challenger_blocks_it() {
        let from = [0.0, 0.0, 0.0];
        let target = [200.0, 0.0, 0.0];
        assert!(blocks(from, target, [100.0, 10.0, 0.0]));
        assert!(!blocks(from, target, [100.0, 80.0, 0.0]));
        assert!(!blocks(from, target, [-50.0, 0.0, 0.0]));
        assert!(!blocks(from, target, [260.0, 0.0, 0.0]));
    }

    #[test]
    fn the_turn_takes_the_short_way_round() {
        let pi = std::f32::consts::PI;
        let half = turn(0.9 * pi, -0.9 * pi, 0.5);
        assert!((half - pi).abs() < 1e-4, "{half}");
        assert!((turn(0.0, 1.0, 1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn at_most_three_challenges_a_minute() {
        let mut auto = AutoDuel::default();
        let start = Instant::now();
        for _ in 0..CAP {
            assert!(!auto.capped(start));
            auto.accepted.push_back(start);
        }
        assert!(auto.capped(start + Duration::from_secs(30)));
        assert!(!auto.capped(start + Duration::from_secs(61)));
    }

    #[test]
    fn a_hit_counts_only_when_health_drops() {
        let mut auto = AutoDuel::default();
        let now = Instant::now();
        auto.observe_health(100, now);
        auto.observe_health(100, now);
        assert!(auto.hurt_at.is_none());
        auto.observe_health(80, now);
        assert_eq!(auto.hurt_at, Some(now));
    }
}
