//! The viewed player's JA+ grapple hook as the snapshots show it, so an obituary can say
//! whether its killer's hook held the victim and whether the killer was being pulled.
//!
//! What the JA+ game does (JoF JA+ `g_missile.c` `G_MissileImpact`, VisionJK
//! `g_japlus_hook.c` `JP_HookMissileImpact`): firing sets bit 9 of the shooter's
//! `ps.eFlags2` until the hook is freed (`Weapon_HookFree`). A hook striking a player
//! spawns an effect entity carrying `EV_MISSILE_HIT` with `otherEntityNum` the player
//! struck and no weapon, at the player's centre, and copies that same point to the
//! shooter's `ps.lastHitLoc`, the anchor it then pulls towards with `PMF_GRAPPLE`. The
//! hook's own blow does one point with `MOD_STUN_BATON`, all of it taken by any shield
//! (`CheckArmor` without `DAMAGE_HALF_ABSORB`), so the hook alone kills only a player
//! left with 1 health and no shield; a kill "with the hook" in play is nearly always a
//! saber or a fall while the hook holds its victim. Only the viewed player's hook is
//! seen: the server sends no other player's `eFlags2` or anchor.

use sjk_protocol::{EntityState, Snapshot};

/// `EV_MISSILE_HIT` (`entity_event_t`, `bg_public.h`).
const EV_MISSILE_HIT: u16 = 85;
/// `ET_EVENTS`: a temporary entity's type is this plus its event.
const ET_EVENTS: u8 = 18;
const EVENT_MASK: u16 = 0xff;
/// Bit 9 of `ps.eFlags2` (player field 103): the player's hook is out.
const EF2_HOOK_OUT: u32 = 1 << 9;
/// `WP_STUN_BATON`: the hook missile's own weapon with the client plugin.
const WP_STUN_BATON: u8 = 1;
/// Players' entity numbers are below this.
const PLAYERS: u16 = 64;
/// How far a hit effect may stand from the anchor and still be the viewed player's hook
/// (game units). Both are the same point when written; the hook's think may move the
/// anchor to the victim's centre again a frame later, before the snapshot is taken.
const ANCHOR_REACH: f32 = 64.0;
/// How long after the pull or the hold ends an obituary still counts it (server
/// milliseconds): the kill that ends a pull may come in the snapshot after it.
pub const HOOK_GRACE_MS: i32 = 500;

/// What the snapshots showed of the viewed player's hook.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HookWatch {
    /// The client whose snapshots these are; another one starts afresh.
    viewer: Option<u16>,
    /// The player the hook holds, and when the hook let go of them (server time).
    held: Option<(u16, Option<i32>)>,
    /// The last server time the viewed player was being pulled (`PMF_GRAPPLE`).
    pulled_at: Option<i32>,
}

impl HookWatch {
    /// Follow `snapshot`: the hook taking hold of a player, letting go, and the pull.
    pub fn observe(&mut self, snapshot: &Snapshot) {
        let player = &snapshot.player;
        let viewer = player.client_num();
        if self.viewer != Some(viewer) {
            *self = Self {
                viewer: Some(viewer),
                ..Self::default()
            };
        }
        let now = snapshot.server_time;
        if player.movement_flags() & sjk_game_jka::pmove::grapple::PMF_GRAPPLE != 0 {
            self.pulled_at = Some(now);
        }
        let out = player.raw_field(103).unwrap_or(0) & EF2_HOOK_OUT != 0;
        if !out {
            if let Some((_, released)) = &mut self.held {
                released.get_or_insert(now);
            }
            return;
        }
        let anchor =
            [102, 105, 100].map(|index| f32::from_bits(player.raw_field(index).unwrap_or(0)));
        let struck = snapshot
            .entities
            .iter()
            .filter(|entity| is_hook_hit(entity) && entity.other_entity_num() != viewer)
            .map(|entity| {
                (
                    entity.other_entity_num(),
                    distance(entity.trajectory_base(), anchor),
                )
            })
            .filter(|(_, far)| *far <= ANCHOR_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((victim, _)) = struck {
            self.held = Some((victim, None));
        }
    }

    /// Whether the viewed player's hook holds `victim` at `now`, or let go of them at
    /// most [`HOOK_GRACE_MS`] before.
    pub fn holds(&self, victim: u16, now: i32) -> bool {
        self.held.is_some_and(|(held, released)| {
            held == victim && released.is_none_or(|at| now.wrapping_sub(at) <= HOOK_GRACE_MS)
        })
    }

    /// Whether the viewed player was being pulled by the hook at `now` or at most
    /// [`HOOK_GRACE_MS`] before.
    pub fn pulled(&self, now: i32) -> bool {
        self.pulled_at
            .is_some_and(|at| (0..=HOOK_GRACE_MS).contains(&now.wrapping_sub(at)))
    }
}

/// A hook's hit on a player: `EV_MISSILE_HIT` on a plain entity naming a player, with
/// no weapon (the hook's effect entity) or the stun baton's.
fn is_hook_hit(entity: &EntityState) -> bool {
    let event = if entity.entity_type() >= ET_EVENTS {
        u16::from(entity.entity_type() - ET_EVENTS)
    } else {
        entity.event() & EVENT_MASK
    };
    event == EV_MISSILE_HIT
        && entity.other_entity_num() < PLAYERS
        && matches!(entity.weapon(), 0 | WP_STUN_BATON)
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sjk_protocol::{LEGACY_ENTITY_FIELDS, PlayerState};

    fn snapshot(time: i32, player: PlayerState, entities: Vec<EntityState>) -> Snapshot {
        Snapshot {
            message_sequence: 0,
            reliable_acknowledge: 0,
            server_commands: Vec::new(),
            server_time: time,
            delta_from: None,
            flags: 0,
            area_mask: Vec::new(),
            player,
            vehicle_player: None,
            entities,
            consumed_bits: 0,
        }
    }

    /// The viewed player (client 0) with the hook out or not, pulled or not, its anchor
    /// at `anchor`.
    fn hooker(out: bool, pulled: bool, anchor: [f32; 3]) -> PlayerState {
        let mut player = PlayerState::zero();
        player.set_raw_field(103, if out { EF2_HOOK_OUT } else { 0 });
        if pulled {
            player.set_movement_flags(sjk_game_jka::pmove::grapple::PMF_GRAPPLE);
        }
        for (index, value) in [102, 105, 100].into_iter().zip(anchor) {
            player.set_raw_field(index, value.to_bits());
        }
        player
    }

    /// The hook's hit effect on `victim` at `at`.
    fn hit(number: u16, victim: u16, at: [f32; 3], weapon: u8) -> EntityState {
        let mut entity = EntityState::zero(number, &LEGACY_ENTITY_FIELDS);
        entity.set_raw_field(28, 0x100 | u32::from(EV_MISSILE_HIT));
        entity.set_raw_field(59, u32::from(victim));
        entity.set_raw_field(14, u32::from(weapon));
        for (index, value) in [2, 1, 4].into_iter().zip(at) {
            entity.set_raw_field(index, value.to_bits());
        }
        entity
    }

    #[test]
    fn the_hook_holds_the_player_its_hit_names_until_it_lets_go() {
        let at = [100.0, 200.0, 32.0];
        let mut watch = HookWatch::default();
        watch.observe(&snapshot(1_000, hooker(true, false, [0.0; 3]), Vec::new()));
        assert!(!watch.holds(3, 1_000));
        // Another hook's hit far from our anchor, and a blaster bolt's, are not ours.
        let far = hit(300, 4, [900.0, 0.0, 0.0], 0);
        let bolt = hit(301, 3, at, 4);
        watch.observe(&snapshot(1_050, hooker(true, true, at), vec![far, bolt]));
        assert!(!watch.holds(4, 1_050) && !watch.holds(3, 1_050));
        // Our hook's hit on player 3, at the anchor.
        watch.observe(&snapshot(
            1_100,
            hooker(true, true, at),
            vec![hit(302, 3, at, 0)],
        ));
        assert!(watch.holds(3, 1_100) && !watch.holds(4, 1_100));
        assert!(watch.pulled(1_100));
        // Still held while the hook is out, the event gone.
        watch.observe(&snapshot(1_400, hooker(true, false, at), Vec::new()));
        assert!(watch.holds(3, 1_400));
        // Let go: held half a second more, then not.
        watch.observe(&snapshot(1_500, hooker(false, false, at), Vec::new()));
        assert!(watch.holds(3, 1_500) && watch.holds(3, 2_000));
        assert!(!watch.holds(3, 2_001));
        // The pull counts half a second after it ends.
        assert!(watch.pulled(1_600) && !watch.pulled(1_601));
    }

    #[test]
    fn another_viewed_player_starts_afresh() {
        let at = [0.0, 0.0, 8.0];
        let mut watch = HookWatch::default();
        watch.observe(&snapshot(
            1_000,
            hooker(true, true, at),
            vec![hit(300, 3, at, 1)],
        ));
        assert!(watch.holds(3, 1_000) && watch.pulled(1_000));
        let mut other = hooker(false, false, at);
        other.set_client_num(5);
        watch.observe(&snapshot(1_050, other, Vec::new()));
        assert!(!watch.holds(3, 1_050) && !watch.pulled(1_050));
    }
}
