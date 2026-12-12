//! The box hunt's kiss (Sol, 10/12/2026): JA+'s `amkiss` between the mark and a hunter
//! takes the hunter out of the chase as if the mark had killed them, whoever kissed whom.
//! The hub never sees an emote, so the hunter's own client watches for it, as it does for
//! the mark's kills: its player and the mark side by side, both in the kiss's paired
//! animations (`BOTH_KISSER` for the one who kissed, `BOTH_KISSEE` for the one kissed,
//! set by the server, never predicted), and tells the hub ([`HuntOut::Kiss`]).
//!
//! [`HuntOut::Kiss`]: sjk_identity::mystery_box::HuntOut::Kiss

use glam::Vec3;
use std::sync::LazyLock;

/// How far apart the pair may stand, in game units: a kiss is face to face, far closer
/// (the quests' hug and kiss use the same reach, `crate::quests`).
const REACH: f32 = 160.0;
/// `ANIM_TOGGLEBIT`: flipped when the same animation restarts.
const ANIM_TOGGLEBIT: u16 = 0x800;
/// `PMF_FOLLOW`: the player state is another player's, followed.
const PMF_FOLLOW: u16 = 0x1000;

/// The kiss's animations as the wire numbers them: the kissed half, the kisser's and its
/// end (`anims.h`, `BOTH_KISSEE` to `BOTH_KISSER1STOP`).
static KISS: LazyLock<[Option<u16>; 3]> = LazyLock::new(|| {
    ["BOTH_KISSEE", "BOTH_KISSER", "BOTH_KISSER1STOP"].map(|name| {
        sjk_game_jka::legacy_animation_index(name).and_then(|index| u16::try_from(index).ok())
    })
});

/// Whether a legs or torso animation `shown` (toggle bit and all) is the kiss's.
fn kissing(shown: u16) -> bool {
    KISS.contains(&Some(shown & !ANIM_TOGGLEBIT))
}

/// One body as the watch reads it: its legs and torso animations and where it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Body {
    pub(super) animations: [u16; 2],
    pub(super) origin: Vec3,
}

impl Body {
    fn kissing(&self) -> bool {
        self.animations.into_iter().any(kissing)
    }
}

/// Whether the player (`own`, their own view: `watching` someone else's says nothing)
/// and the mark (`mark`, when the snapshot has them) are kissing each other.
pub(super) fn kissing_each_other(own: Body, watching: bool, mark: Option<Body>) -> bool {
    !watching
        && own.kissing()
        && mark.is_some_and(|mark| mark.kissing() && mark.origin.distance(own.origin) <= REACH)
}

/// Whether the player on slot `own` and the mark on slot `mark` are kissing each other in
/// `snapshot`.
pub(super) fn kissed(snapshot: &sjk_protocol::Snapshot, own: u8, mark: u8) -> bool {
    let player = &snapshot.player;
    let watching = player.client_num() != u16::from(own)
        || player.movement_flags() & PMF_FOLLOW != 0
        || player.movement_type() == sjk_game_jka::PM_SPECTATOR;
    let body = Body {
        animations: [player.leg_animation(), player.torso_animation()],
        origin: Vec3::from_array(player.origin()),
    };
    let partner = snapshot
        .entities
        .iter()
        .find(|entity| entity.number() == u16::from(mark))
        .map(|entity| Body {
            animations: [entity.leg_animation(), entity.torso_animation()],
            origin: Vec3::from_array(entity.trajectory_base()),
        });
    kissing_each_other(body, watching, partner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn animation(name: &str) -> u16 {
        sjk_game_jka::legacy_animation_index(name)
            .and_then(|index| u16::try_from(index).ok())
            .expect("the game's animation")
    }

    fn body(legs: &str, x: f32) -> Body {
        Body {
            animations: [animation(legs), animation("BOTH_STAND1")],
            origin: Vec3::new(x, 0.0, 0.0),
        }
    }

    /// Kissing the mark or kissed by them, the pair side by side in the kiss: out.
    #[test]
    fn a_kiss_with_the_mark_either_way_counts() {
        let kisser = body("BOTH_KISSER", 0.0);
        let kissed = body("BOTH_KISSEE", 30.0);
        assert!(kissing_each_other(kisser, false, Some(kissed)));
        assert!(kissing_each_other(kissed, false, Some(kisser)));
        // The restarted animation (its toggle bit flipped) is the same kiss.
        let toggled = Body {
            animations: [animation("BOTH_KISSEE") | ANIM_TOGGLEBIT, 0],
            ..kissed
        };
        assert!(kissing_each_other(kisser, false, Some(toggled)));
        assert!(kissing_each_other(
            body("BOTH_KISSER1STOP", 0.0),
            false,
            Some(kissed)
        ));
    }

    /// The player kissing someone else beside the mark, the mark kissing someone else,
    /// the mark far off or unseen, or a view of someone else: no kiss with the mark.
    #[test]
    fn only_a_kiss_between_the_two_counts() {
        let kisser = body("BOTH_KISSER", 0.0);
        assert!(!kissing_each_other(
            kisser,
            false,
            Some(body("BOTH_STAND1", 30.0))
        ));
        assert!(!kissing_each_other(
            body("BOTH_STAND1", 0.0),
            false,
            Some(body("BOTH_KISSEE", 30.0))
        ));
        assert!(!kissing_each_other(
            kisser,
            false,
            Some(body("BOTH_KISSEE", 400.0))
        ));
        assert!(!kissing_each_other(kisser, false, None));
        assert!(!kissing_each_other(
            kisser,
            true,
            Some(body("BOTH_KISSEE", 30.0))
        ));
    }
}
