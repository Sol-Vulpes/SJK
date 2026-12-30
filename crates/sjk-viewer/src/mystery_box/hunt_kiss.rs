//! The box hunt's kiss (Sol, 10/12/2026): JA+'s `amkiss` between the mark and a hunter
//! takes out the one kissed, as if the kisser had killed them: a hunter the mark kisses
//! is out of the chase, a mark a hunter kisses is hunted and that hunter wins. (Until
//! 22/12/2026 the hunter was out whoever kissed whom.) The hub never sees an emote, so
//! the kissed player's own client watches for it, as it does for kills: its player in
//! the kissed half of the kiss's paired animations (`BOTH_KISSEE`, what anti-kiss
//! detects) and, close by, a player in the kisser's (`BOTH_KISSER`), both set by the
//! server and never predicted. A hunter's client tells the hub [`HuntOut::Kiss`], the
//! mark's that the kisser killed them.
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

fn wire_animation(name: &str) -> Option<u16> {
    sjk_game_jka::legacy_animation_index(name).and_then(|index| u16::try_from(index).ok())
}

/// The kissed half's animation as the wire numbers it (`anims.h`).
static KISSED: LazyLock<Option<u16>> = LazyLock::new(|| wire_animation("BOTH_KISSEE"));
/// The kisser's half and its end.
static KISSER: LazyLock<[Option<u16>; 2]> =
    LazyLock::new(|| ["BOTH_KISSER", "BOTH_KISSER1STOP"].map(wire_animation));

/// One body as the watch reads it: its legs and torso animations (toggle bits and all)
/// and where it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Body {
    animations: [u16; 2],
    origin: Vec3,
}

impl Body {
    fn shows(&self, wanted: &[Option<u16>]) -> bool {
        self.animations
            .into_iter()
            .any(|shown| wanted.contains(&Some(shown & !ANIM_TOGGLEBIT)))
    }
}

/// Who kisses the player (`own`): the nearest of `others` (slot and body) in the
/// kisser's half within [`REACH`], while the player is in the kissed half.
fn kisser_of(own: Body, others: impl IntoIterator<Item = (u8, Body)>) -> Option<u8> {
    if !own.shows(&[*KISSED]) {
        return None;
    }
    others
        .into_iter()
        .filter(|(_, other)| other.shows(&*KISSER))
        .map(|(slot, other)| (other.origin.distance(own.origin), slot))
        .filter(|(distance, _)| *distance <= REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, slot)| slot)
}

/// The slot of the player kissing the one on slot `own` in `snapshot`. A view of someone
/// else followed, or a spectator's, says nothing.
pub(super) fn kissed_by(snapshot: &sjk_protocol::Snapshot, own: u8) -> Option<u8> {
    let player = &snapshot.player;
    if player.client_num() != u16::from(own)
        || player.movement_flags() & PMF_FOLLOW != 0
        || player.movement_type() == sjk_game_jka::PM_SPECTATOR
    {
        return None;
    }
    let body = Body {
        animations: [player.leg_animation(), player.torso_animation()],
        origin: Vec3::from_array(player.origin()),
    };
    let others = snapshot.entities.iter().filter_map(|entity| {
        let slot = u8::try_from(entity.number()).ok()?;
        (slot != own && sjk_protocol::is_player_number(usize::from(slot))).then(|| {
            let body = Body {
                animations: [entity.leg_animation(), entity.torso_animation()],
                origin: Vec3::from_array(entity.trajectory_base()),
            };
            (slot, body)
        })
    });
    kisser_of(body, others)
}

/// What a kiss by the player on slot `by` does to the one kissed, in the chase of the
/// mark on slot `mark`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kiss {
    /// A hunter kissed by the mark: out of the chase.
    HunterOut,
    /// The mark kissed by a hunter still in the chase: hunted by them.
    MarkHunted,
}

/// The [`Kiss`] the player on slot `own` got from slot `by`: `chasers` are the hunters
/// still after them when they are the mark, a bit a slot. A kiss between two hunters, or
/// from someone not in the chase, is nothing.
pub(super) fn outcome(own: u8, mark: u8, chasers: u64, by: u8) -> Option<Kiss> {
    if own == mark {
        let chases = 1u64
            .checked_shl(u32::from(by))
            .is_some_and(|bit| chasers & bit != 0);
        chases.then_some(Kiss::MarkHunted)
    } else {
        (by == mark).then_some(Kiss::HunterOut)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn animation(name: &str) -> u16 {
        wire_animation(name).expect("the game's animation")
    }

    fn body(legs: &str, x: f32) -> Body {
        Body {
            animations: [animation(legs), animation("BOTH_STAND1")],
            origin: Vec3::new(x, 0.0, 0.0),
        }
    }

    /// Only the one kissed finds a kisser, the nearest one, to the end of the kiss.
    #[test]
    fn only_the_one_kissed_is_kissed() {
        let kisser = body("BOTH_KISSER", 0.0);
        let kissed = body("BOTH_KISSEE", 30.0);
        assert_eq!(kisser_of(kissed, [(4, kisser)]), Some(4));
        assert_eq!(kisser_of(kisser, [(5, kissed)]), None);
        assert_eq!(
            kisser_of(kissed, [(4, body("BOTH_KISSER1STOP", 0.0))]),
            Some(4)
        );
        // The restarted animation (its toggle bit flipped) is the same kiss.
        let toggled = Body {
            animations: [animation("BOTH_KISSEE") | ANIM_TOGGLEBIT, 0],
            ..kissed
        };
        assert_eq!(kisser_of(toggled, [(4, kisser)]), Some(4));
        // Another pair kissing a little further off is not theirs.
        let further = body("BOTH_KISSER", 130.0);
        assert_eq!(kisser_of(kissed, [(7, further), (4, kisser)]), Some(4));
    }

    /// Nobody kissing, a kisser far off or unseen: no kiss.
    #[test]
    fn a_kiss_needs_a_kisser_close_by() {
        let kissed = body("BOTH_KISSEE", 0.0);
        assert_eq!(kisser_of(kissed, [(4, body("BOTH_STAND1", 30.0))]), None);
        assert_eq!(kisser_of(kissed, [(4, body("BOTH_KISSER", 400.0))]), None);
        assert_eq!(kisser_of(kissed, []), None);
        assert_eq!(
            kisser_of(body("BOTH_STAND1", 0.0), [(4, body("BOTH_KISSER", 30.0))]),
            None
        );
    }

    /// The mark's kiss takes a hunter out, a hunter's kiss takes the mark; between two
    /// hunters, or from a player out of the chase, nothing.
    #[test]
    fn the_one_kissed_loses_the_chase() {
        let chasers = 1 << 4 | 1 << 40;
        assert_eq!(outcome(4, 2, 0, 2), Some(Kiss::HunterOut));
        assert_eq!(outcome(4, 2, 0, 5), None);
        assert_eq!(outcome(2, 2, chasers, 4), Some(Kiss::MarkHunted));
        assert_eq!(outcome(2, 2, chasers, 40), Some(Kiss::MarkHunted));
        assert_eq!(outcome(2, 2, chasers, 5), None);
        assert_eq!(outcome(2, 2, chasers, 200), None);
    }
}
