//! Collection > Shaders, Finishers (Sol, 04/11/2026: "a new finisher, make a category for
//! it") and Hilts (22/12/2026): the kinds' pills over the Shaders tab switch between the
//! saber's shaders, the finishers (`crate::finishers`), what a saber kill does to the body,
//! and the SJK hilts (`crate::sjk_hilts`), drawn over the player's own. Each finisher or
//! hilt is a card: its name in its tier's colour, its tier and maker, what it is, and Equip
//! or Unequip while the player holds it (`cg_saberFinisher`, `cg_saberHilt`), how to get it
//! otherwise. One of each is worn at a time, with any blade.

use super::view::{LEAD_Y, LEFT_X};
use super::*;
use crate::menu::sjk::{Frame, color, kit, text};
use crate::menu_widgets::TextFamily;
use crate::symbols;
use sjk_ui::{DrawCommand, FontWeight, TextAlign};

/// The kinds' pills: the saber's shaders, the finishers and the hilts, clickable.
pub(super) const SABER_KIND_TOKEN: u16 = 8_500;
pub(super) const FINISHERS_KIND_TOKEN: u16 = 8_501;
pub(super) const HILTS_KIND_TOKEN: u16 = 8_502;
/// Each finisher's or hilt's Equip or Unequip, by its place in its page's list.
pub(super) const EXTRA_WEAR_BASE: u16 = 8_510;
const _: () = assert!(crate::finishers::CATALOGUE.len() <= 40);
const _: () = assert!(crate::sjk_hilts::CATALOGUE.len() <= 40);

/// What the Shaders tab shows, by its kinds' pills.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum SaberPage {
    /// The saber's shaders.
    #[default]
    Shaders,
    /// The finishers (`crate::finishers`).
    Finishers,
    /// The SJK hilts (`crate::sjk_hilts`).
    Hilts,
}

impl SaberPage {
    /// Its place among the pills.
    pub(super) const fn index(self) -> usize {
        match self {
            Self::Shaders => 0,
            Self::Finishers => 1,
            Self::Hilts => 2,
        }
    }

    /// Whether it lists things worn with a blade rather than the blades themselves.
    pub(super) const fn is_extra(self) -> bool {
        !matches!(self, Self::Shaders)
    }

    /// Its name in the breadcrumb.
    pub(super) const fn title(self) -> &'static str {
        match self {
            Self::Shaders => "Kybers",
            Self::Finishers => "Finishers",
            Self::Hilts => "Hilts",
        }
    }

    /// The kind its things are New as.
    pub(super) const fn kind(self) -> crate::collection_seen::Kind {
        use crate::collection_seen::Kind;
        match self {
            Self::Shaders => Kind::Kyber,
            Self::Finishers => Kind::Finisher,
            Self::Hilts => Kind::Hilt,
        }
    }

    /// The finishers or the hilts it lists (none for the shaders).
    fn extras(self) -> Vec<Extra> {
        match self {
            Self::Shaders => Vec::new(),
            Self::Finishers => crate::finishers::CATALOGUE
                .iter()
                .map(|finisher| Extra {
                    id: finisher.id,
                    name: finisher.name,
                    tier: finisher.tier,
                    description: finisher.description,
                    how_to_get: finisher.how_to_get,
                    smith: finisher.smith,
                })
                .collect(),
            Self::Hilts => crate::sjk_hilts::CATALOGUE
                .iter()
                .map(|hilt| Extra {
                    id: hilt.id,
                    name: hilt.name,
                    tier: hilt.tier,
                    description: hilt.description,
                    how_to_get: hilt.how_to_get,
                    smith: hilt.smith,
                })
                .collect(),
        }
    }

    /// How many of its things the player holds, of how many are listed.
    pub(super) fn counts(self, inputs: &Inputs<'_>) -> (usize, usize) {
        let extras = self.extras();
        let held = extras.iter().filter(|extra| held(inputs, extra.id)).count();
        let listed = extras.iter().filter(|extra| extra.listed(inputs)).count();
        (held, listed)
    }
}

/// A finisher or a hilt, as its card shows it.
struct Extra {
    id: &'static str,
    name: &'static str,
    tier: crate::unlockables::Rarity,
    description: &'static str,
    how_to_get: &'static str,
    smith: &'static str,
}

impl Extra {
    /// Whether its page lists it: a Secret one only for whoever holds it, as the kybers.
    fn listed(&self, inputs: &Inputs<'_>) -> bool {
        self.tier != crate::unlockables::Rarity::Secret || held(inputs, self.id)
    }
}

/// From the first view switch to the first kind pill (two switches of 36 and their gaps).
const PILLS_AFTER_SWITCHES: f32 = 94.0;
/// A kind pill's width: the saber's wide enough for its count of hundreds ("146/299").
fn pill_width(name: &str) -> f32 {
    match name {
        "Saber" => 152.0,
        "Finishers" => 168.0,
        _ => 132.0,
    }
}
/// The three pills and the gaps between them.
const PILLS_WIDTH: f32 = 152.0 + 168.0 + 132.0 + 2.0 * 12.0;
// The pills end well before the stage's saber switch.
const _: () = assert!(
    super::shaders::SWITCH_X + PILLS_AFTER_SWITCHES + PILLS_WIDTH
        <= super::view::SABER_AREA[0] - 40.0
);

/// The cards' column and size (frame pixels).
const CARD_X: f32 = LEFT_X - 12.0;
const CARD_TOP: f32 = 400.0;
const CARD_WIDTH: f32 = 860.0;
const CARD_HEIGHT: f32 = 168.0;
const CARD_GAP: f32 = 16.0;

/// Whether the player holds finisher or hilt `id` (or `debug_collectibles` shows everything as
/// held).
fn held(inputs: &Inputs<'_>, id: &str) -> bool {
    inputs.holdings.debug() || inputs.holdings.unlock(id).is_some()
}

/// The finisher and the hilt worn: the settings', while they are held.
pub(super) fn worn(inputs: &Inputs<'_>) -> [Option<&'static str>; 2] {
    [
        crate::finishers::own(inputs.finisher, |id| held(inputs, id)),
        crate::sjk_hilts::own(inputs.hilt, |id| held(inputs, id)),
    ]
}

impl Panel {
    /// The kinds' pills over the Shaders tab: the saber's shaders, the finishers and the
    /// hilts (held of total; no pill while no hilt is listed), clickable to switch the
    /// page. They follow the view switches and end well before the stage's
    /// saber switch ([`super::view::SABER_AREA`]), which two sabers or a staff show at
    /// the same height.
    pub(super) fn kind_pills(&mut self, frame: &Frame, inputs: &Inputs<'_>, saber: (usize, usize)) {
        let s = frame.s;
        let x = super::shaders::SWITCH_X + PILLS_AFTER_SWITCHES;
        let y = LEAD_Y - 2.0;
        let pills = [
            ("Saber", saber, SABER_KIND_TOKEN, SaberPage::Shaders),
            (
                "Finishers",
                SaberPage::Finishers.counts(inputs),
                FINISHERS_KIND_TOKEN,
                SaberPage::Finishers,
            ),
            (
                "Hilts",
                SaberPage::Hilts.counts(inputs),
                HILTS_KIND_TOKEN,
                SaberPage::Hilts,
            ),
        ];
        let mut left = x;
        for (name, (held, total), token, page) in pills {
            if page == SaberPage::Hilts && total == 0 {
                continue;
            }
            let lit = self.saber_page == page;
            let width = pill_width(name);
            let rect = frame.rect(left, y, width, 36.0);
            let hovered = self.ui.token_hovered(token);
            let _ = self.ui.draw_list_mut().push(DrawCommand::Border {
                rect,
                radius: 18.0 * s,
                width: 1.2 * s,
                color: if lit {
                    color::gold()
                } else if hovered {
                    color::alpha(color::holo(), 0.6)
                } else {
                    color::alpha(color::holo(), 0.25)
                },
            });
            text(
                &mut self.ui,
                TextFamily::Display,
                format_args!("{name}"),
                frame.rect(left + 18.0, y + 5.0, width - 70.0, 26.0),
                19.0 * s,
                if lit {
                    color::gold_bright()
                } else {
                    color::text()
                },
                FontWeight::Semibold,
                TextAlign::Start,
            );
            text(
                &mut self.ui,
                TextFamily::Body,
                format_args!("{held}/{total}"),
                // Right-aligned 14 from the pill's end, room for "146/299".
                frame.rect(left + width - 84.0, y + 7.0, 70.0, 22.0),
                14.0 * s,
                if lit { color::gold() } else { color::quiet() },
                FontWeight::Regular,
                TextAlign::End,
            );
            self.ui.hit_region(token, rect);
            left += width + 12.0;
        }
    }

    /// The finishers' or the hilts' page in place of the shaders, with the saber's counts
    /// for its pill.
    pub(super) fn extras_page(
        &mut self,
        frame: &Frame,
        inputs: &Inputs<'_>,
        saber: (usize, usize),
    ) {
        let page = self.saber_page;
        // No headline, as the shaders' page: the count is the pill's.
        self.lead(
            frame,
            "",
            if page == SaberPage::Hilts {
                "The hilt in your hand, for every SJK player on your server. Others see the saber you chose; a staff keeps its own."
            } else {
                "What your saber kills do to the body, for every SJK player on your server. One at a time, with any blade."
            },
        );
        self.kind_pills(frame, inputs, saber);
        self.kind_new_count(frame, "", page.kind());
        // All shown at once: the New ones are seen once the page has stayed a second.
        self.watch_extras(page.kind());
        let worn = worn(inputs);
        let mut y = CARD_TOP;
        for (index, extra) in page.extras().iter().enumerate() {
            if !extra.listed(inputs) {
                continue;
            }
            self.extra_card(
                frame,
                inputs,
                index,
                extra,
                worn.contains(&Some(extra.id)),
                y,
            );
            y += CARD_HEIGHT + CARD_GAP;
        }
    }

    /// One finisher's or hilt's card at `y`.
    fn extra_card(
        &mut self,
        frame: &Frame,
        inputs: &Inputs<'_>,
        index: usize,
        extra: &Extra,
        is_worn: bool,
        y: f32,
    ) {
        let s = frame.s;
        let kind = self.saber_page.kind();
        let held = held(inputs, extra.id);
        let tier = extra.tier.colour();
        // A soft band over the whole card (no mark down its side).
        let _ = self.ui.draw_list_mut().push(DrawCommand::RoundedRect {
            rect: frame.rect(CARD_X, y, CARD_WIDTH, CARD_HEIGHT),
            radius: 14.0 * s,
            color: color::alpha(color::holo(), 0.09),
        });
        let _ = self.ui.draw_list_mut().push(DrawCommand::Border {
            rect: frame.rect(CARD_X, y, CARD_WIDTH, CARD_HEIGHT),
            radius: 14.0 * s,
            width: 1.4 * s,
            color: color::alpha(tier, if held { 0.9 } else { 0.4 }),
        });
        // A first look: the card's edge flashes once in its tier's colour.
        let flash = self.first_look(kind, extra.id);
        if flash > 0.0 {
            let out = 4.0 + 6.0 * (1.0 - flash);
            let _ = self.ui.draw_list_mut().push(DrawCommand::Border {
                rect: frame.rect(CARD_X, y, CARD_WIDTH, CARD_HEIGHT),
                radius: 14.0 * s,
                width: 2.6 * s,
                color: color::alpha(tier, flash),
            });
            let _ = self.ui.draw_list_mut().push(DrawCommand::Border {
                rect: frame.rect(
                    CARD_X - out,
                    y - out,
                    CARD_WIDTH + out * 2.0,
                    CARD_HEIGHT + out * 2.0,
                ),
                radius: (14.0 + out) * s,
                width: 3.0 * s,
                color: color::alpha(tier, 0.45 * flash),
            });
        }
        let left = CARD_X + 24.0;
        text(
            &mut self.ui,
            TextFamily::Display,
            format_args!("{}", extra.name),
            frame.rect(left, y + 16.0, 420.0, 34.0),
            26.0 * s,
            tier,
            FontWeight::Semibold,
            TextAlign::Start,
        );
        if self.is_new(kind, extra.id) {
            let name = super::view::label_width(extra.name, 26.0, self.widen);
            let _ = super::marks_view::new_sticker(
                &mut self.ui,
                frame,
                [left + name + 14.0, y + 21.0],
                22.0,
            );
        }
        let state = if is_worn {
            format!("{}  Worn", symbols::SABER)
        } else if held {
            format!("{}  Yours", symbols::TICK)
        } else {
            "Not owned".to_owned()
        };
        text(
            &mut self.ui,
            TextFamily::Body,
            format_args!("{}  ·  by {}  ·  {state}", extra.tier.label(), extra.smith),
            frame.rect(left, y + 52.0, 560.0, 22.0),
            15.0 * s,
            color::quiet(),
            FontWeight::Regular,
            TextAlign::Start,
        );
        let words = if held {
            extra.description.to_owned()
        } else {
            format!("{} {}", extra.description, extra.how_to_get)
        };
        super::shaders::paragraph(
            &mut self.ui,
            frame,
            &words,
            [left, y + 82.0, CARD_WIDTH - 260.0],
            68.0,
            3,
            15.0,
            color::text(),
            FontWeight::Regular,
        );
        if held {
            let label = if is_worn { "Unequip" } else { "Equip" };
            kit::button(
                &mut self.ui,
                frame,
                [
                    CARD_X + CARD_WIDTH - 204.0,
                    y + CARD_HEIGHT - 64.0,
                    180.0,
                    44.0,
                ],
                label,
                !is_worn,
                true,
                false,
                EXTRA_WEAR_BASE + index as u16,
            );
        }
    }

    /// Show the finishers' or the hilts' page, for the world shots.
    #[cfg(test)]
    pub(crate) fn show_extras(&mut self, page: SaberPage) {
        self.saber_page = page;
    }

    /// A click on the kinds' pills or the finishers' or hilts' cards, if it was one: the
    /// page switched, or the thing worn or taken off.
    pub(super) fn extras_click(&mut self, token: u16) -> Option<PanelAction> {
        let page = match token {
            SABER_KIND_TOKEN => SaberPage::Shaders,
            FINISHERS_KIND_TOKEN => SaberPage::Finishers,
            HILTS_KIND_TOKEN => SaberPage::Hilts,
            token if self.saber_page.is_extra() => {
                let index = usize::from(token.checked_sub(EXTRA_WEAR_BASE)?);
                let id = self.saber_page.extras().get(index)?.id;
                let choice = if self.extras_worn.contains(&Some(id)) {
                    ""
                } else {
                    id
                };
                return Some(if self.saber_page == SaberPage::Hilts {
                    PanelAction::WearHilt(choice)
                } else {
                    PanelAction::WearFinisher(choice)
                });
            }
            _ => return None,
        };
        if page != self.saber_page {
            self.saber_page = page;
            self.leave_news();
        }
        Some(PanelAction::None)
    }
}
