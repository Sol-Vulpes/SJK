//! The Collection's Medals tab: every medal the client knows hangs by its ribbon from a
//! lit rail, the ones the SJK team gave the player first, in colour on a soft gold
//! light, the others dark; the one chosen is marked on the rail and shown up close on
//! the right, with its name (and how many times for one given again), its rank, when it
//! was given, what it is for and the team's note. A medal held shows in its rank's light
//! (`medals/rank.rs`), leaning towards the pointer from rank III. The medals come from
//! the player's own hub
//! profile (`crate::medals::awards`), as the Players page and the profile card read
//! them.

use super::view::{LEFT_X, SHOWCASE_WIDTH, SHOWCASE_X, centred_lines, glow};
use super::*;
use crate::medals::{Award, Medal};
use crate::menu::sjk::{Frame, color, text};
use crate::menu_widgets::TextFamily;
use sjk_ui::{Color, DrawCommand, FontWeight, TextAlign};

/// The rail: its height on the page and its length.
const RAIL_Y: f32 = 336.0;
const RAIL_WIDTH: f32 = 904.0;
/// A medal's room along the rail and its picture's size, at most.
const SLOT: f32 = 226.0;
const ART: f32 = 220.0;
/// The medal up close.
const BIG_ART: f32 = 400.0;
/// The keys the rank's lean eases under ([`crate::tile_shine::HoverEase`]): the rail's
/// medals from the first, then the one up close; clear of the cards' (the tabs share
/// the easing, never at once).
const LEAN_KEY: usize = 10_000;
const LEAN_KEY_CLOSE: usize = 10_999;

/// A medal as the tab shows it: the player's award, or the medal they do not hold.
pub(super) struct Showing {
    pub(super) medal: Medal,
    pub(super) award: Option<Award>,
}

/// How many medals the player holds, once the hub answered with the identity on.
pub(super) fn held(inputs: &Inputs<'_>) -> Option<usize> {
    inputs
        .snapshot
        .filter(|_| inputs.enabled)
        .and_then(|snapshot| snapshot.me.as_ref())
        .map(|me| crate::medals::awards(&me.medals).len())
}

/// What the tab says at its top, and the medals: the ones given first, in the
/// catalogue's order, then the others.
pub(super) fn showing(inputs: &Inputs<'_>) -> ((String, &'static str), Vec<Showing>) {
    let me = inputs
        .snapshot
        .filter(|_| inputs.enabled)
        .and_then(|snapshot| snapshot.me.as_ref());
    let awards = me.map(|me| crate::medals::awards(&me.medals));
    let held = awards.as_ref().map_or(0, Vec::len);
    let count = listed(awards.as_deref().unwrap_or_default()).count();
    let headline = match (inputs.enabled, &awards) {
        (false, _) => (
            "Identity is off".to_owned(),
            "Your medals are kept on the SJK hub: switch the identity on in Settings, Network, to see them.",
        ),
        (true, None) => (
            "Contacting the hub...".to_owned(),
            "Your medals show once the SJK hub has answered.",
        ),
        (true, Some(_)) if held == 0 => (
            format!("0 of {count} medals"),
            "The SJK team gives medals by hand, for what players do for SJK.",
        ),
        (true, Some(_)) => (
            format!("{held} of {count} medals"),
            "Given by the SJK team by hand, for what players do for SJK.",
        ),
    };
    let mut shown: Vec<Showing> = awards
        .unwrap_or_default()
        .into_iter()
        .map(|award| Showing {
            medal: award.medal,
            award: Some(award),
        })
        .collect();
    for medal in Medal::ALL {
        if !shown.iter().any(|showing| showing.medal == medal) && !shelved(medal) {
            shown.push(Showing { medal, award: None });
        }
    }
    (headline, shown)
}

/// Whether `medal` stays out of the tab until given: Supporter, whose offer for
/// donations is shelved (14/10/2026; docs/sjk.md "Donations"), and Videographer, whose
/// video bounties are not open (Sol, 09/12/2026: "this medal isn't even supposed to
/// show").
fn shelved(medal: Medal) -> bool {
    matches!(medal, Medal::Supporter | Medal::Videographer)
}

/// The medals the tab lists: every one but the shelved ones not in `awards`.
fn listed(awards: &[Award]) -> impl Iterator<Item = Medal> + '_ {
    Medal::ALL
        .into_iter()
        .filter(|&medal| !shelved(medal) || awards.iter().any(|award| award.medal == medal))
}

/// When it was given, as the medal's line says it.
fn given(award: Option<&Award>) -> String {
    let Some(award) = award else {
        return "Not given yet".to_owned();
    };
    let date = crate::medals::date_text(award.awarded);
    match (award.count, date.is_empty()) {
        (1, true) => "Given".to_owned(),
        (1, false) => format!("Given {date}"),
        (count, true) => format!("Given {count} times"),
        (count, false) => format!("Given {count} times, last on {date}"),
    }
}

impl Panel {
    /// The Medals tab, `seconds` into the page's clock.
    pub(super) fn medals(&mut self, frame: &Frame, inputs: &Inputs<'_>, seconds: f32) {
        let ((headline, line), shown) = showing(inputs);
        self.lead(
            frame,
            &crate::terms::say(&headline),
            &crate::terms::say(line),
        );
        self.medals_shown = shown.len();
        self.medal = self.medal.min(shown.len().saturating_sub(1));
        let s = frame.s;
        // The rail, with a bead at each end.
        let _ = self.ui.draw_list_mut().push(DrawCommand::SolidRect {
            rect: frame.rect(LEFT_X, RAIL_Y, RAIL_WIDTH, 1.5),
            color: color::alpha(color::holo(), 0.45),
        });
        for x in [LEFT_X, LEFT_X + RAIL_WIDTH] {
            let _ = self.ui.draw_list_mut().push(DrawCommand::RoundedRect {
                rect: frame.rect(x - 4.0, RAIL_Y - 3.0, 8.0, 8.0),
                radius: 4.0 * s,
                color: color::holo(),
            });
        }
        let slot = (RAIL_WIDTH / shown.len().max(1) as f32).min(SLOT);
        let art = (slot - 6.0).min(ART);
        for (index, showing) in shown.iter().enumerate() {
            let centre = LEFT_X + slot * (index as f32 + 0.5);
            self.hanging_medal(frame, showing, index, [centre, art], seconds);
        }
        // Room for the medals to come.
        let mut x = LEFT_X;
        while x < LEFT_X + RAIL_WIDTH {
            let _ = self.ui.draw_list_mut().push(DrawCommand::SolidRect {
                rect: frame.rect(x, 720.0, 8.0, 1.0),
                color: color::alpha(color::holo(), 0.22),
            });
            x += 16.0;
        }
        let known = inputs
            .snapshot
            .filter(|_| inputs.enabled)
            .is_some_and(|snapshot| snapshot.me.is_some());
        if known && shown.iter().all(|showing| showing.award.is_none()) {
            // None given yet (15/11/2026, "Empty states"): what they are, nothing to press.
            super::view::empty_state(
                &mut self.ui,
                frame,
                [LEFT_X, 744.0, RAIL_WIDTH, 96.0],
                super::view::Ghosts::Medals,
                (
                    &crate::terms::say("No medals yet"),
                    &crate::terms::say(
                        "Given by the SJK team by hand, for help and events. They hang on the rail above.",
                    ),
                ),
                None,
            );
        } else {
            text(
                &mut self.ui,
                TextFamily::Body,
                format_args!(
                    "{}",
                    crate::terms::say("More medals will hang here as the SJK team adds them.")
                ),
                frame.rect(LEFT_X, 736.0, RAIL_WIDTH, 24.0),
                15.0 * s,
                color::quiet(),
                FontWeight::Regular,
                TextAlign::Start,
            );
        }
        if let Some(chosen) = shown.get(self.medal) {
            self.medal_up_close(frame, chosen, seconds);
        }
    }

    /// Medal `index` hanging from the rail, its middle at `centre`, its picture `art`
    /// across, at `seconds`.
    fn hanging_medal(
        &mut self,
        frame: &Frame,
        showing: &Showing,
        index: usize,
        [centre, art]: [f32; 2],
        seconds: f32,
    ) {
        let s = frame.s;
        let held = showing.award.is_some();
        let chosen = index == self.medal;
        let token = MEDAL_BASE + index as u16;
        // The flourishes: the medals come in one after another as the page opens; the
        // others fade back while the pointer rests on one (focus).
        let (_, item) = self.lights.begin_item(
            &mut self.ui,
            frame,
            index,
            [centre - art * 0.5, RAIL_Y - 10.0, art, art + 70.0],
            (index, self.page_since),
        );
        if held {
            glow(
                &mut self.ui,
                frame,
                [centre, RAIL_Y + art * 0.68],
                art * 0.62,
                color::gold(),
                if chosen { 0.42 } else { 0.18 },
            );
        }
        let rect = frame.rect(centre - art * 0.5, RAIL_Y - art * 0.04, art, art);
        self.medal_art(showing, rect, LEAN_KEY + index, seconds, 0.4, false);
        if chosen {
            // Its pin on the rail, a gold dot (no bar).
            let _ = self.ui.draw_list_mut().push(DrawCommand::RoundedRect {
                rect: frame.rect(centre - 4.0, RAIL_Y - 4.0, 8.0, 8.0),
                radius: 4.0 * s,
                color: color::gold_bright(),
            });
        }
        let name = showing
            .award
            .as_ref()
            .map_or_else(|| showing.medal.name().to_owned(), Award::label);
        let caption = RAIL_Y + art * 0.98 + 14.0;
        text(
            &mut self.ui,
            TextFamily::Display,
            format_args!("{name}"),
            frame.rect(centre - 110.0, caption, 220.0, 30.0),
            23.0 * s,
            match (chosen, held) {
                (true, _) => color::gold_bright(),
                (false, true) => color::text(),
                (false, false) => color::quiet(),
            },
            FontWeight::Semibold,
            TextAlign::Center,
        );
        // A medal held says its rank under its name; the date is up close.
        let status = match &showing.award {
            Some(award) => award.rank.title().to_owned(),
            None => "Not given yet".to_owned(),
        };
        text(
            &mut self.ui,
            TextFamily::Body,
            format_args!("{status}"),
            frame.rect(centre - 110.0, caption + 32.0, 220.0, 22.0),
            15.0 * s,
            if held { color::gold() } else { color::quiet() },
            FontWeight::Regular,
            TextAlign::Center,
        );
        self.lights.end_item(&mut self.ui, item);
        self.ui.hit_region(
            token,
            frame.rect(centre - art * 0.5, RAIL_Y - 10.0, art, art + 70.0),
        );
    }

    /// `showing`'s whole picture over `rect` (window pixels) at `seconds`: a medal held
    /// in its rank's light, leaning towards the pointer under `key`; one not held dark,
    /// at `dim` opacity. `live` draws it from its 3D model, turning gently on its
    /// ribbon (`medals/model.rs`), as the medal up close is.
    fn medal_art(
        &mut self,
        showing: &Showing,
        rect: sjk_ui::Rect,
        key: usize,
        seconds: f32,
        dim: f32,
        live: bool,
    ) {
        let pose = live.then(|| crate::medals::model::Pose::idle(seconds));
        let Some(award) = &showing.award else {
            let texture = match pose {
                Some(pose) => {
                    crate::medals::model::show(
                        showing.medal,
                        rect.width,
                        crate::medals::model::Pose { lamp: 0.3, ..pose },
                    );
                    showing.medal.live()
                }
                None => showing.medal.art(),
            };
            let _ = self.ui.draw_list_mut().push(DrawCommand::TexturedQuad {
                rect,
                texture,
                color: Color::new(0.42, 0.45, 0.52, dim),
            });
            return;
        };
        let hover = (award.rank >= crate::medals::Rank::Engraved)
            .then(|| self.tilt.update(key, rect, self.pointer, seconds))
            .flatten();
        let art = crate::medals::rank::Art {
            hover,
            ..crate::medals::rank::Art::new(award.medal, award.rank, rect, seconds)
        };
        crate::medals::rank::draw_art(
            self.ui.draw_list_mut(),
            match pose {
                Some(pose) => art.live(pose),
                None => art,
            },
        );
    }

    /// The medal chosen, up close on the right, at `seconds`.
    fn medal_up_close(&mut self, frame: &Frame, showing: &Showing, seconds: f32) {
        let s = frame.s;
        let held = showing.award.is_some();
        let middle = SHOWCASE_X + SHOWCASE_WIDTH * 0.5;
        let top = 214.0;
        if held {
            glow(
                &mut self.ui,
                frame,
                [middle, top + BIG_ART * 0.62],
                280.0,
                color::gold(),
                0.4,
            );
        }
        let rect = frame.rect(middle - BIG_ART * 0.5, top, BIG_ART, BIG_ART);
        self.medal_art(showing, rect, LEAN_KEY_CLOSE, seconds, 0.45, true);
        let name = showing
            .award
            .as_ref()
            .map_or_else(|| showing.medal.name().to_owned(), Award::label);
        let mut y = top + BIG_ART + 24.0;
        text(
            &mut self.ui,
            TextFamily::Display,
            format_args!("{name}"),
            frame.rect(SHOWCASE_X, y, SHOWCASE_WIDTH, 60.0),
            54.0 * s,
            if held {
                color::gold_bright()
            } else {
                color::alpha(color::text(), 0.75)
            },
            FontWeight::Semibold,
            TextAlign::Center,
        );
        y += 66.0;
        let line = match &showing.award {
            Some(award) => format!(
                "{}  \u{b7}  {}  \u{b7}  {}",
                award.rank.title(),
                given(Some(award)),
                crate::editions::name(showing.medal.edition())
            ),
            None => format!(
                "{}  \u{b7}  {}",
                given(None),
                crate::editions::name(showing.medal.edition())
            ),
        };
        text(
            &mut self.ui,
            TextFamily::Body,
            format_args!("{line}"),
            frame.rect(SHOWCASE_X, y, SHOWCASE_WIDTH, 24.0),
            18.0 * s,
            if held { color::gold() } else { color::quiet() },
            FontWeight::Semibold,
            TextAlign::Center,
        );
        y += 36.0;
        let about = match showing.medal.blade() {
            Some(id) => {
                let blade = crate::unlockables::find(id).map_or("a kyber", |blade| blade.name);
                format!(
                    "{} Comes with the {blade}, a kyber.",
                    showing.medal.description()
                )
            }
            None => showing.medal.description().to_owned(),
        };
        y = centred_lines(
            &mut self.ui,
            frame,
            &about,
            [SHOWCASE_X, y, SHOWCASE_WIDTH],
            56,
            2,
            20.0,
            if held { color::text() } else { color::muted() },
        );
        let note = showing
            .award
            .as_ref()
            .map(|award| award.note.as_str())
            .filter(|note| !note.is_empty());
        if let Some(note) = note {
            y += 10.0;
            let _ = self.ui.draw_list_mut().push(DrawCommand::SolidRect {
                rect: frame.rect(middle - 32.0, y, 64.0, 1.0),
                color: color::alpha(color::holo(), 0.45),
            });
            y += 14.0;
            text(
                &mut self.ui,
                TextFamily::Body,
                format_args!(
                    "{}",
                    if note == crate::debug_collectibles::NOTE {
                        "Not really yours"
                    } else {
                        "From the SJK team"
                    }
                ),
                frame.rect(SHOWCASE_X, y, SHOWCASE_WIDTH, 20.0),
                14.0 * s,
                color::quiet(),
                FontWeight::Regular,
                TextAlign::Center,
            );
            y += 24.0;
            let quoted = format!("\u{201c}{note}\u{201d}");
            y = centred_lines(
                &mut self.ui,
                frame,
                &quoted,
                [SHOWCASE_X, y, SHOWCASE_WIDTH],
                58,
                2,
                18.0,
                color::text(),
            );
        }
        let footer = if held {
            "Every SJK player sees it on your card, on the scoreboard and in SJK chat."
        } else {
            "The SJK team gives it by hand."
        };
        text(
            &mut self.ui,
            TextFamily::Body,
            format_args!("{footer}"),
            frame.rect(SHOWCASE_X, (y + 14.0).max(910.0), SHOWCASE_WIDTH, 22.0),
            15.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Center,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sjk_identity::Profile;

    fn medal(id: &str, count: u32, note: &str) -> sjk_identity::Medal {
        sjk_identity::Medal {
            id: id.to_owned(),
            count,
            awarded: 1_791_336_225,
            note: note.to_owned(),
            rank: 1,
        }
    }

    fn holding(medals: Vec<sjk_identity::Medal>) -> Snapshot {
        crate::console::profile_panel::tests::snapshot(
            Some(Profile {
                medals,
                ..crate::console::profile_panel::tests::me("")
            }),
            None,
        )
    }

    fn with<'a>(enabled: bool, snapshot: Option<&'a Snapshot>) -> Inputs<'a> {
        Inputs {
            enabled,
            snapshot,
            ..super::super::tests::inputs(Holdings::Known(&[]), "")
        }
    }

    /// The medals given come first, lit, then every other medal the client knows; a
    /// medal the client does not know is left out.
    #[test]
    fn the_medals_given_come_first_then_the_others() {
        let shot = holding(vec![
            medal("bug_hunter", 3, "three fixes"),
            medal("unknown", 1, ""),
            medal("early_tester", 1, ""),
        ]);
        let ((headline, _), shown) = showing(&with(true, Some(&shot)));
        let listed = Medal::ALL
            .into_iter()
            .filter(|&medal| !shelved(medal))
            .count();
        assert_eq!(headline, format!("2 of {listed} medals"));
        assert_eq!(held(&with(true, Some(&shot))), Some(2));
        let order: Vec<(Medal, bool)> = shown
            .iter()
            .map(|showing| (showing.medal, showing.award.is_some()))
            .collect();
        assert_eq!(
            order,
            [
                (Medal::Tester, true),
                (Medal::BugHunter, true),
                (Medal::Contributor, false),
            ]
        );
        // Videographer is shelved as Supporter: out of the tab until given, then shown.
        let filmed = holding(vec![medal("videographer", 2, "")]);
        let (_, filmed_shown) = showing(&with(true, Some(&filmed)));
        assert_eq!(filmed_shown[0].medal, Medal::Videographer);
        assert!(filmed_shown[0].award.is_some());
        // Bug Hunter is held once since 21/10/2026: an old count of 3 reads as one.
        assert_eq!(
            given(shown[1].award.as_ref()),
            format!("Given {}", crate::medals::date_text(1_791_336_225))
        );
        // Without the hub every listed medal shows, none given, and none is counted.
        for (enabled, snapshot) in [(false, Some(&shot)), (true, None)] {
            let (_, shown) = showing(&with(enabled, snapshot));
            assert_eq!(shown.len(), listed);
            assert!(shown.iter().all(|showing| showing.award.is_none()));
            assert_eq!(held(&with(enabled, snapshot)), None);
        }
    }

    /// Every medal hangs within the canvas over the keys, notes at their longest, and
    /// answers the pointer, at 1080 lines, 4K, 4:3 and 21:9.
    #[test]
    fn every_medal_hangs_over_the_keys() {
        let note = "a very long note from the team ".repeat(10);
        let shot = holding(
            Medal::ALL
                .iter()
                .map(|kind| sjk_identity::Medal {
                    rank: 5,
                    ..medal(kind.id(), 12, &note)
                })
                .collect(),
        );
        let font = crate::text::load_modern(1.0, None).expect("Inter").font;
        for viewport in [
            [1_920.0, 1_080.0],
            [3_840.0, 2_160.0],
            [1_440.0, 1_080.0],
            [2_560.0, 1_080.0],
        ] {
            let mut panel = Panel::new();
            panel.open(Tab::Medals, true, true, ReturnTarget::MainMenu);
            panel.build(&with(true, Some(&shot)), &font, viewport);
            assert!(!panel.ui.overflowed(), "{viewport:?}");
            let frame = Frame::new(viewport);
            let keys = frame.point(0.0, super::super::view::KEYS_Y)[1];
            let arts = panel
                .ui
                .draw_list()
                .commands()
                .iter()
                .filter(|command| {
                    matches!(command, DrawCommand::TexturedQuad { texture, .. }
                        if Medal::from_art(*texture).is_some())
                })
                .count();
            let live = panel
                .ui
                .draw_list()
                .commands()
                .iter()
                .filter(|command| {
                    matches!(command, DrawCommand::TexturedQuad { texture, .. }
                        if Medal::from_live(*texture).is_some())
                })
                .count();
            // Each on the rail as its picture, and the chosen one up close live.
            assert_eq!((arts, live), (Medal::COUNT, 1), "{viewport:?}");
            for index in 0..Medal::COUNT {
                assert!(panel.ui.rect_for(MEDAL_BASE + index as u16).is_some());
            }
            for command in panel.ui.draw_list().commands() {
                if let DrawCommand::Text { rect, .. } = command {
                    assert!(rect.bottom() <= keys || rect.y >= keys, "{rect:?}");
                    assert!(rect.right() <= viewport[0] + 1.0, "{rect:?}");
                }
            }
        }
    }
}
