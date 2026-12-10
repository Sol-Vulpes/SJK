//! Refining in the Forge (09/12/2026, Blep's craft-up, Sol's decision; `docs/cards.md`,
//! "Refine"): copies of one finish and tier, tags or cards, give one copy a finish up. The
//! hub's tables say how many: five Normal copies make a Holo one, ten Holo copies a Solar
//! one (`economy.tags.refine` on a hub that says `tag_refine`, `economy.cards.refine` on one
//! that says `card_copies`). A refined tag is one of that tier the player lacks in that
//! finish first, picked by the hub; a refined card comes sealed, to reveal on the Cards
//! tab, and never brings a blade.
//!
//! This holds what the Forge's Refine section lists and sends, apart from any drawing:
//! the piles ([`piles`]: every tier and finish with copies to spare, the readiest and
//! biggest first), the copies a pile gives ([`Pile::propose`]: one at a time from the
//! fullest source) and the request. The rules follow the hub's: a player keeps one copy of
//! every tag; of every card one copy and its best finish; free tags, the blank tag and
//! anything the player locked or starred never take part. The hub checks everything again.

use crate::unlockables::Rarity;

/// What a pile holds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Tags,
    Cards,
}

/// Copies of one kind, tier and finish the player may give, by source (a tag or a card).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Pile {
    pub(crate) kind: Kind,
    /// The tier (a tag's) or rarity (a card's), Common to Mythical.
    pub(crate) tier: Rarity,
    /// The copies' finish and the one a refine gives.
    pub(crate) finish: &'static str,
    pub(crate) up: &'static str,
    /// The copies one refine takes.
    pub(crate) need: u32,
    /// Each source's id and the copies it may give, the most first.
    pub(crate) sources: Vec<(String, u32)>,
}

impl Pile {
    /// The copies it may give in all.
    pub(crate) fn spare(&self) -> u32 {
        self.sources.iter().map(|(_, spare)| spare).sum()
    }

    /// Whether one refine can be had from it.
    pub(crate) fn ready(&self) -> bool {
        self.spare() >= self.need
    }

    /// The copies a refine takes, one at a time from the source with the most left, so
    /// the biggest piles shrink first: each source's id and how many; empty when the pile
    /// is short.
    pub(crate) fn propose(&self) -> Vec<(String, u32)> {
        if !self.ready() {
            return Vec::new();
        }
        let mut left: Vec<u32> = self.sources.iter().map(|(_, spare)| *spare).collect();
        let mut taken = vec![0u32; left.len()];
        for _ in 0..self.need {
            let Some(at) = (0..left.len())
                .filter(|at| left[*at] > 0)
                .max_by(|a, b| left[*a].cmp(&left[*b]).then(b.cmp(a)))
            else {
                return Vec::new();
            };
            left[at] -= 1;
            taken[at] += 1;
        }
        self.sources
            .iter()
            .zip(taken)
            .filter(|(_, copies)| *copies > 0)
            .map(|((id, _), copies)| (id.clone(), copies))
            .collect()
    }

    /// "Uncommon tags, Normal": what it is.
    pub(crate) fn title(&self) -> String {
        format!(
            "{} {}, {}",
            self.tier.label(),
            match self.kind {
                Kind::Tags => "tags",
                Kind::Cards => "cards",
            },
            finish_name(self.finish)
        )
    }

    /// "5 Normal Uncommon tags -> 1 Holo Uncommon tag": what one refine does.
    pub(crate) fn summary(&self) -> String {
        let (many, one) = match self.kind {
            Kind::Tags => ("tags", "tag you lack in that finish first"),
            Kind::Cards => ("cards", "card, sealed"),
        };
        format!(
            "{} {} {} {many} -> 1 {} {} {one}",
            self.need,
            finish_name(self.finish),
            self.tier.label(),
            finish_name(self.up),
            self.tier.label()
        )
    }
}

/// What players read for finish `id`.
pub(crate) fn finish_name(id: &str) -> &'static str {
    crate::cards::Finish::from_id(id).map_or("Normal", |finish| finish.name)
}

/// The finish a refine of copies in `finish` gives; `None` for Solar.
pub(crate) fn up(finish: &str) -> Option<&'static str> {
    match finish {
        "normal" => Some("holo"),
        "holo" => Some("solar"),
        _ => None,
    }
}

/// The tiers Common to Mythical, as the hub's tables index them.
const TIERS: [Rarity; 5] = [
    Rarity::Common,
    Rarity::Uncommon,
    Rarity::Rare,
    Rarity::Legendary,
    Rarity::Mythical,
];

/// One card's revealed copies by finish (Normal, Holo, Solar), from the profile's groups.
fn card_copies(cards: &[sjk_identity::CardStack]) -> Vec<(String, usize, [u32; 3])> {
    let mut held: Vec<(String, usize, [u32; 3])> = Vec::new();
    for stack in cards {
        let (Some(card), Some(rarity), Some(finish)) = (
            stack.card.as_deref(),
            crate::cards::Rarity::from_id(&stack.rarity),
            crate::cards::Finish::from_id(&stack.finish),
        ) else {
            continue;
        };
        match held.iter_mut().find(|(id, _, _)| id == card) {
            Some((_, _, counts)) => counts[finish.index] += stack.count,
            None => {
                let mut counts = [0; 3];
                counts[finish.index] = stack.count;
                held.push((card.to_owned(), rarity.index, counts));
            }
        }
    }
    held
}

/// How many copies of a card held `counts` (Normal, Holo, Solar) may go in finish index
/// `finish`: one copy of the card stays, and one in the best finish held.
pub(crate) fn card_spare(counts: [u32; 3], finish: usize) -> u32 {
    let total: u32 = counts.iter().sum();
    let best = (0..3).rev().find(|at| counts[*at] > 0);
    let keep_in_finish = u32::from(best == Some(finish));
    counts[finish]
        .saturating_sub(keep_in_finish)
        .min(total.saturating_sub(1))
}

/// Every pile the player has copies to spare in: tags from `unlocks` when `tag_need` says
/// how many a refine of a finish takes, cards from `cards` likewise with `card_need`;
/// never what `skip` says (locked or starred). The piles one refine can be had from come
/// first, then the biggest.
pub(crate) fn piles(
    unlocks: &[sjk_identity::Unlock],
    cards: &[sjk_identity::CardStack],
    tag_need: impl Fn(&str) -> Option<u32>,
    card_need: impl Fn(&str) -> Option<u32>,
    skip: impl Fn(&str) -> bool,
) -> Vec<Pile> {
    let mut piles = Vec::new();
    let held_cards = card_copies(cards);
    for finish in ["normal", "holo"] {
        let Some(up) = up(finish) else { continue };
        for (index, tier) in TIERS.into_iter().enumerate() {
            if let Some(need) = tag_need(finish) {
                let mut sources: Vec<(String, u32)> = crate::tags::CATALOGUE
                    .iter()
                    .filter(|tag| {
                        crate::tag_copies::takes_part(tag)
                            && tag.id != crate::tags::BLANK
                            && tag.tier == tier
                            && !skip(tag.id)
                    })
                    .map(|tag| {
                        let held = crate::tags::Held::of_parts(tag.id, Some(unlocks), None);
                        (tag.id.to_owned(), crate::tag_copies::spare(held, finish))
                    })
                    .filter(|(_, spare)| *spare > 0)
                    .collect();
                sources.sort_by_key(|(_, spare)| std::cmp::Reverse(*spare));
                if !sources.is_empty() {
                    piles.push(Pile {
                        kind: Kind::Tags,
                        tier,
                        finish,
                        up,
                        need,
                        sources,
                    });
                }
            }
            if let Some(need) = card_need(finish) {
                let at = crate::cards::Finish::from_id(finish).map_or(0, |finish| finish.index);
                let mut sources: Vec<(String, u32)> = held_cards
                    .iter()
                    .filter(|(id, rarity, _)| *rarity == index && !skip(id))
                    .map(|(id, _, counts)| (id.clone(), card_spare(*counts, at)))
                    .filter(|(_, spare)| *spare > 0)
                    .collect();
                sources.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                if !sources.is_empty() {
                    piles.push(Pile {
                        kind: Kind::Cards,
                        tier,
                        finish,
                        up,
                        need,
                        sources,
                    });
                }
            }
        }
    }
    piles.sort_by(|a, b| {
        b.ready()
            .cmp(&a.ready())
            .then((b.spare() * a.need).cmp(&(a.spare() * b.need)))
    });
    piles
}

/// The spare copies of card `card` the player may break down on the Cards tab, held
/// `counts` (Normal, Holo, Solar) of rarity index `rarity`, and what they give by the
/// hub's `tables`: `None` when the hub does not break cards down or none is spare. The
/// lower finishes go first; the best finish keeps its copy, the card keeps one.
pub(crate) fn card_breakdown(
    card: &str,
    rarity: usize,
    counts: [u32; 3],
    tables: Option<&sjk_identity::CardTables>,
) -> Option<(Vec<(sjk_identity::CardCopy, u32)>, u64)> {
    let tables = tables?;
    let mut left = counts;
    let mut items = Vec::new();
    let mut shards = 0;
    for finish in crate::cards::FINISHES {
        let spare = card_spare(left, finish.index);
        if spare == 0 {
            continue;
        }
        left[finish.index] -= spare;
        shards += tables.yield_of(rarity, finish.id)? * u64::from(spare);
        items.push((sjk_identity::CardCopy::new(card, finish.id), spare));
    }
    (!items.is_empty()).then_some((items, shards))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unlock(id: &str, count: u32, holo: u32) -> sjk_identity::Unlock {
        serde_json::from_value(serde_json::json!({
            "id": id, "granted": 1, "count": count, "holo": holo
        }))
        .unwrap()
    }

    fn stack(card: &str, rarity: &str, finish: &str, count: u32) -> sjk_identity::CardStack {
        serde_json::from_value(serde_json::json!({
            "card": card, "rarity": rarity, "finish": finish, "count": count
        }))
        .unwrap()
    }

    fn need(finish: &str) -> Option<u32> {
        match finish {
            "normal" => Some(5),
            "holo" => Some(10),
            _ => None,
        }
    }

    #[test]
    fn a_card_keeps_one_copy_and_its_best_finish() {
        assert_eq!(card_spare([3, 0, 0], 0), 2);
        assert_eq!(card_spare([3, 1, 0], 0), 3, "the Holo copy stays");
        assert_eq!(card_spare([3, 1, 0], 1), 0, "the best finish's last copy");
        assert_eq!(card_spare([0, 2, 0], 1), 1);
        assert_eq!(card_spare([1, 0, 0], 0), 0);
        assert_eq!(card_spare([0, 0, 0], 2), 0);
    }

    #[test]
    fn piles_list_tags_and_cards_the_readiest_first_and_skip_marked_ones() {
        let unlocks = [
            unlock("tag_gonk", 4, 0),
            unlock("tag_kyber", 3, 0),
            unlock("tag_rage_quit", 2, 0),
            // Free and blank tags never take part.
            unlock("tag_blank", 9, 0),
        ];
        let cards = [stack("s_001", "rare", "normal", 3)];
        let all = piles(&unlocks, &cards, need, need, |_| false);
        assert_eq!(all[0].kind, Kind::Tags);
        assert_eq!(
            (all[0].tier, all[0].finish, all[0].up),
            (Rarity::Uncommon, "normal", "holo")
        );
        assert_eq!(all[0].spare(), 6);
        assert!(all[0].ready());
        // The proposal takes from the fullest first: Gonk 3, Kyber 2, then nothing more.
        assert_eq!(
            all[0].propose(),
            [("tag_gonk".to_owned(), 3), ("tag_kyber".to_owned(), 2)]
        );
        let card = all.iter().find(|pile| pile.kind == Kind::Cards).unwrap();
        assert_eq!((card.spare(), card.ready()), (2, false));
        assert!(card.propose().is_empty());
        assert!(
            all.iter()
                .all(|pile| pile.sources.iter().all(|(id, _)| id != "tag_blank"))
        );
        // A locked or starred tag is left out.
        let skipped = piles(&unlocks, &cards, need, need, |id| id == "tag_gonk");
        assert_eq!(skipped[0].spare(), 3);
        // A hub that does not refine: nothing.
        assert!(piles(&unlocks, &cards, |_| None, |_| None, |_| false).is_empty());
    }

    #[test]
    fn a_cards_breakdown_keeps_its_best_copy() {
        let tables: sjk_identity::CardTables = serde_json::from_value(serde_json::json!({
            "shatter": [1, 3, 6, 15, 40], "finish": {"normal": 1, "holo": 5, "solar": 25}
        }))
        .unwrap();
        let (items, shards) = card_breakdown("s_001", 2, [3, 2, 0], Some(&tables)).unwrap();
        assert_eq!(
            items,
            [
                (sjk_identity::CardCopy::new("s_001", "normal"), 3),
                (sjk_identity::CardCopy::new("s_001", "holo"), 1)
            ]
        );
        assert_eq!(shards, 3 * 6 + 30);
        assert!(card_breakdown("s_001", 2, [3, 2, 0], None).is_none());
        assert!(card_breakdown("s_001", 2, [0, 1, 0], Some(&tables)).is_none());
    }
}
