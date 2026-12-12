//! The glow nameplate (`cg_nameplateStyle 3`, 10/12/2026, Sol: "a nameplate version too"
//! of the SJK UI's effects): the menus' look over a match. A plate of dark glass with a
//! faint sheen holds the round picture, the name with its mark and, for a sharer, the
//! bars as thin lines of light under the name, inside the same glass (no tray, no bar at
//! its side). Its edge is gold for an SJK player (the theme's gold), grey for a player
//! without SJK, the team's colour in team games and the duel's in a duel, and glows
//! brightest on the side facing the crosshair (the menus' glowing edge,
//! [`EffectKind::GlowEdge`]), fully on the player aimed at. A name resolves letter by
//! letter from flickering gold glyphs when its plate comes into view (the menus'
//! decrypt), and a player the hub vouches for (a mark after the name) has a soft light
//! sweeping across the plate every few seconds (the shimmer).
//!
//! The layout is the capsule's ([`Capsule`]): the picture, name, mark, duel badge, power
//! icons and bars stand where they do on the capsule, the glass covering the pill and
//! the tray as one rounded plate. Every moving part is one effect command or a clip and a
//! text run, nothing allocated; with `ui_effects 0`, or Tactical mode on in a match
//! ([`effects::enabled`]), the plate keeps a still gold edge and the name shows at once.

use super::math::Rows;
use super::{
    Entry, Meter, NEUTRAL_ACCENT, NPC_ACCENT, Place, State, capsule, classic::BarLook, name_opacity,
};
use crate::UiFont;
use crate::menu::sjk::{color, effects};
use capsule::{Capsule, CapsuleSpec};
use sjk_ui::{
    Color, DrawCommand, Effect, EffectKind, FontWeight, Gradient, Rect, TextAlign, TextId,
    TextOverflow, TextureId,
};

/// Text ids from this one up are the glyphs of a resolving name: [`scramble_id`].
pub(super) const SCRAMBLE_TEXT: u32 = 4096;
/// What an unsettled letter shows: capitals and digits that read as code, in an order
/// with no pattern, long enough for [`MAX_SCRAMBLE`] letters from any of
/// [`SCRAMBLE_OFFSETS`] starts.
const GLYPHS: &str = "X7K2Q9VZ4M8RJ3HT6WNB5YPC1DFG0LSE7Q3ZK9XV2MR8JH4TW6NB1YPC5DG0FLSEKZ7Q2X9VM3R8JH4WT6BN1PY5CDGF0MZK";
/// The most unsettled letters a plate shows, and how many starts in [`GLYPHS`] a run may
/// take (`SCRAMBLE_OFFSETS + MAX_SCRAMBLE <= GLYPHS.len()`).
const MAX_SCRAMBLE: usize = 63;
const SCRAMBLE_OFFSETS: usize = 32;
/// The reveal: milliseconds before the first letter settles, the most between two
/// letters settling (a long name goes faster, the whole within [`REVEAL_SPAN_MS`]), and
/// between two changes of the unsettled glyphs.
const REVEAL_START_MS: i64 = 80;
const REVEAL_STAGGER_MS: i64 = 45;
const REVEAL_SPAN_MS: i64 = 520;
const REVEAL_FLICKER_MS: i64 = 55;
/// The plate's corners, in the capsule's design pixels: a soft rectangle, not a pill.
const CORNER: f32 = 7.0;
/// The glass: the theme's glass at this opacity, and the sheen over its top half.
const GLASS_ALPHA: f32 = 0.62;
const SHEEN: Color = Color::new(1.0, 1.0, 1.0, 0.07);
/// The edge's opacity, with the glowing edge over it and without (still: stronger).
const EDGE_ALPHA: f32 = 0.55;
const STILL_EDGE_ALPHA: f32 = 0.8;
/// How strongly the edge glows towards the crosshair: on the player aimed at, on the
/// others, and on a player without SJK.
const AIMED_GLOW: f32 = 1.0;
const GLOW: f32 = 0.85;
const GREY_GLOW: f32 = 0.45;
/// A vouched player's shimmer: once every this many milliseconds, each plate on its own
/// phase (its slot), at this opacity.
const SHIMMER_PERIOD_MS: i64 = 5_000;
const SHIMMER_PHASE_MS: i64 = 733;
const SHIMMER_ALPHA: f32 = 0.55;
/// The crosshair stays on a player this long before the glow takes them as aimed at.
const AIMED_MILLIS: i64 = 250;
/// The unsettled glyphs' opacity, times the name's.
const SCRAMBLE_ALPHA: f32 = 0.85;

/// The run of [`GLYPHS`] a resolving name shows, `offset` letters in, `count` long: its
/// text id.
pub(super) fn scramble_id(offset: usize, count: usize) -> TextId {
    let offset = offset % SCRAMBLE_OFFSETS;
    let count = count.min(MAX_SCRAMBLE);
    TextId(SCRAMBLE_TEXT + (offset * 64 + count) as u32)
}

/// The glyphs of text id `id`, if it is a [`scramble_id`].
pub(super) fn scramble(id: TextId) -> Option<&'static str> {
    let code = id.0.checked_sub(SCRAMBLE_TEXT)? as usize;
    let (offset, count) = (code / 64, code % 64);
    (offset < SCRAMBLE_OFFSETS).then(|| &GLYPHS[offset..offset + count])
}

/// The letters a name shows, its colour codes (`^` and a digit) left out.
fn letters(name: &str) -> usize {
    let bytes = name.as_bytes();
    let (mut count, mut index) = (0, 0);
    while index < bytes.len() {
        if bytes[index] == b'^' && bytes.get(index + 1).is_some_and(u8::is_ascii_digit) {
            index += 2;
            continue;
        }
        // One letter per character, not per byte.
        if bytes[index] & 0xC0 != 0x80 {
            count += 1;
        }
        index += 1;
    }
    count
}

/// How far a name of `letters` letters has resolved `age` milliseconds after its plate
/// came into view: the letters settled and the glyphs' tick, or `None` once all have.
fn resolving(letters: usize, age: i64) -> Option<(usize, i64)> {
    if letters == 0 {
        return None;
    }
    let stagger = (REVEAL_SPAN_MS / letters as i64).clamp(1, REVEAL_STAGGER_MS);
    let settled = match age.checked_sub(REVEAL_START_MS) {
        Some(after) if after >= 0 => (after / stagger) as usize + 1,
        _ => 0,
    };
    (settled < letters).then_some((settled, age.max(0) / REVEAL_FLICKER_MS))
}

/// A small integer hash: which run of glyphs a plate shows at a tick.
fn pick(index: usize, tick: i64) -> usize {
    let mut x = (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (tick as u64);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (x >> 32) as usize
}

/// The point on `rect` nearest `point` (inside it, the point itself).
fn nearest(rect: Rect, [x, y]: [f32; 2]) -> [f32; 2] {
    [
        x.clamp(rect.x, rect.right()),
        y.clamp(rect.y, rect.bottom()),
    ]
}

impl State {
    /// One glow plate.
    pub(super) fn glow<'a>(
        &mut self,
        entry: &Entry,
        place: Place,
        label: &dyn Fn(TextId) -> &'a str,
        icons: &[Option<TextureId>],
        font: &UiFont,
        viewport: [f32; 2],
    ) -> [f32; 2] {
        let Place {
            index,
            id,
            x,
            bottom,
            size,
            unit,
            ..
        } = place;
        let scale = size / font.height.max(1.0);
        let duel_badge = entry.duelling && self.settings.duel_badge;
        let rows = if entry.withheld || duel_badge {
            Rows::default()
        } else {
            entry.rows()
        };
        let name = label(id);
        let plate = Capsule::new(&CapsuleSpec {
            centre_x: x,
            bottom,
            size,
            name_width: crate::text::visible_text_width(font, name, scale),
            picture: entry.picture != super::Picture::Nothing,
            mark: entry.mark.is_some(),
            client: entry.client.is_some(),
            duel: duel_badge,
            rows,
            detail: entry.detail,
            proximity: entry.proximity,
            least_bar: 2.0 * unit,
            viewport,
        });
        let moving = effects::enabled();
        let opacity = name_opacity(entry);
        if entry.proximity > 0.01 {
            let _ = self.list.push(DrawCommand::PushOpacity(entry.proximity));
            self.glass(entry, &plate, duel_badge, moving, viewport);
            let _ = self.list.push(DrawCommand::PopOpacity);
        }
        self.round_picture(entry, plate.picture, index, font, opacity);
        let count = letters(name);
        match resolving(count, self.last_update - entry.since).filter(|_| moving) {
            Some(progress) => self.resolving_name(entry, (id, count), &plate, progress, size, font),
            None => self.name_line(
                entry,
                id,
                [plate.name.x, plate.middle],
                plate.name.width,
                size,
                font,
            ),
        }
        self.badges(entry, [plate.mark, plate.client], plate.badge, opacity);
        let mut top = plate.pill.y;
        if entry.power_count > 0 && entry.proximity > 0.01 {
            let shown = entry.powers[..usize::from(entry.power_count)]
                .iter()
                .filter(|power| icons.get(usize::from(**power)).copied().flatten().is_some())
                .count();
            if shown > 0 {
                let (chip, step) = plate.chips(shown, viewport);
                let k = plate.k;
                let inset = (super::CHIP_INSET * k).max(1.0);
                self.chip_row(entry, icons, (chip, step), 3.0 * k, inset);
                top = chip.y;
            }
        }
        [plate.pill.x + plate.pill.width * 0.5, top]
    }

    /// The glass plate under the capsule's layout: its fill and sheen, its edge, the
    /// edge's glow towards the crosshair, a vouched player's shimmer and the bars.
    fn glass(
        &mut self,
        entry: &Entry,
        plate: &Capsule,
        duel_badge: bool,
        moving: bool,
        viewport: [f32; 2],
    ) {
        let k = plate.k;
        let pill = plate.pill;
        // The glass covers the pill and, as the bars fade in, the tray's room under it.
        let low = plate.tray.map_or(pill.bottom(), |tray| {
            pill.bottom() + (tray.frame.bottom() - pill.bottom()) * entry.detail.clamp(0.0, 1.0)
        });
        let body = Rect::new(pill.x, pill.y, pill.width, low - pill.y);
        let radius = (CORNER * k).min(body.height * 0.5);
        let fill = if entry.npc_class == 0 && entry.accent != NEUTRAL_ACCENT {
            capsule::team_fill(entry.accent)
        } else {
            color::alpha(color::glass(), GLASS_ALPHA)
        };
        let _ = self.list.push(DrawCommand::RoundedRect {
            rect: body,
            radius,
            color: fill,
        });
        // The sheen over the top half fades out before its own lower corners.
        let _ = self.list.push(DrawCommand::GradientRect {
            rect: Rect::new(body.x, body.y, body.width, body.height * 0.5),
            radius,
            gradient: Gradient {
                start: SHEEN,
                end: Color::new(1.0, 1.0, 1.0, 0.0),
                vertical: true,
            },
        });
        let (edge, glow) = self.glow_edge_colour(entry, duel_badge);
        let width = (k * if duel_badge { 1.5 } else { 1.0 }).max(1.0);
        let _ = self.list.push(DrawCommand::Border {
            rect: body,
            radius,
            width,
            color: color::alpha(edge, if moving { EDGE_ALPHA } else { STILL_EDGE_ALPHA }),
        });
        let aimed = entry.npc_class == 0
            && self.focus.is_some_and(|(number, at)| {
                number == entry.number && self.last_update - at < AIMED_MILLIS
            });
        if moving {
            // Lit on the side facing the crosshair, all round on the player aimed at.
            let crosshair = [viewport[0] * 0.5, viewport[1] * 0.5];
            let light = nearest(body, crosshair);
            let amount = if aimed { AIMED_GLOW } else { glow };
            let _ = self.list.push(DrawCommand::Effect {
                rect: body,
                effect: Effect {
                    kind: EffectKind::GlowEdge,
                    time: 0.0,
                    colour: [edge.r, edge.g, edge.b],
                    radius,
                    focus: [light[0] - body.x, light[1] - body.y],
                    amount,
                    alpha: 1.0,
                },
            });
            if entry.mark.is_some() {
                let into = (self.last_update + i64::from(entry.number) * SHIMMER_PHASE_MS)
                    .rem_euclid(SHIMMER_PERIOD_MS) as f32
                    / 1_000.0;
                if into < sjk_ui::SHIMMER_SWEEP {
                    let bright = color::gold_bright();
                    let _ = self.list.push(DrawCommand::Effect {
                        rect: body,
                        effect: Effect {
                            kind: EffectKind::Shimmer,
                            time: into,
                            colour: [bright.r, bright.g, bright.b],
                            radius,
                            focus: [0.0; 2],
                            amount: 1.0,
                            alpha: SHIMMER_ALPHA,
                        },
                    });
                }
            }
        }
        if aimed {
            // The aimed player's edge in full, moving or still.
            let _ = self.list.push(DrawCommand::Border {
                rect: body,
                radius,
                width: width * 1.5,
                color: color::alpha(edge, 1.0),
            });
        }
        if let Some(tray) = plate.tray
            && entry.detail > 0.01
        {
            let _ = self.list.push(DrawCommand::PushOpacity(entry.detail));
            let colors = self.colors;
            for (bar, range, color, meter) in [
                (tray.shield, entry.shield, colors.shield, Meter::Shield),
                (tray.health, entry.health, colors.health, Meter::Health),
                (tray.force, entry.force, colors.force, Meter::Force),
            ] {
                if let (Some(rect), Some(range)) = (bar, range) {
                    self.rounded_meter(rect, range, color, meter, k, BarLook::Tray);
                }
            }
            let _ = self.list.push(DrawCommand::PopOpacity);
        }
    }

    /// The edge's colour and how strongly it glows: a duel's colour, an NPC's pale gold,
    /// a team's colour, grey for a player without SJK, else the theme's gold.
    fn glow_edge_colour(&self, entry: &Entry, duel_badge: bool) -> (Color, f32) {
        if duel_badge {
            let colours = crate::ui_renderer::duel_badge::COLOURS;
            let [r, g, b] = colours[usize::from(entry.duel_colour) % colours.len()];
            (Color::new(r, g, b, 1.0), GLOW)
        } else if entry.npc_class != 0 {
            (NPC_ACCENT, GLOW)
        } else if entry.accent != NEUTRAL_ACCENT {
            (entry.accent, GLOW)
        } else if entry.sjk {
            (color::gold(), GLOW)
        } else {
            (capsule::NEUTRAL_EDGE, GREY_GLOW)
        }
    }

    /// A name resolving: its `settled` first letters (of `letters`) in place, cut at
    /// their share of its width, then gold glyphs changing every tick up to its end.
    fn resolving_name(
        &mut self,
        entry: &Entry,
        (id, letters): (TextId, usize),
        plate: &Capsule,
        (settled, tick): (usize, i64),
        size: f32,
        font: &UiFont,
    ) {
        let name = plate.name;
        let middle = plate.middle;
        let cut = name.x + name.width * settled as f32 / letters.max(1) as f32;
        let band = |left: f32, right: f32| {
            Rect::new(left, middle - size, (right - left).max(0.0), size * 2.0)
        };
        if settled > 0 {
            let _ = self
                .list
                .push(DrawCommand::PushClip(band(name.x - size, cut)));
            self.name_line(entry, id, [name.x, middle], name.width, size, font);
            let _ = self.list.push(DrawCommand::PopClip);
        }
        let scale = size / font.height.max(1.0);
        let gold = color::gold_bright();
        let _ = self
            .list
            .push(DrawCommand::PushClip(band(cut, name.right() + 0.5)));
        let _ = self.list.push(DrawCommand::Text {
            rect: Rect::new(
                cut,
                middle - font.capital_middle(scale),
                name.right() - cut + size,
                size * 1.15,
            ),
            text: scramble_id(pick(usize::from(entry.number), tick), letters - settled),
            size,
            color: Color::new(gold.r, gold.g, gold.b, SCRAMBLE_ALPHA * name_opacity(entry)),
            align: TextAlign::Start,
            overflow: TextOverflow::Clip,
            weight: FontWeight::Regular,
            letter_spacing: 0.0,
        });
        let _ = self.list.push(DrawCommand::PopClip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run's id gives the run back: in range, as long as asked (at most the cap).
    #[test]
    fn scramble_runs_round_trip() {
        const { assert!(SCRAMBLE_OFFSETS + MAX_SCRAMBLE <= GLYPHS.len()) };
        for (offset, count) in [(0, 1), (5, 12), (31, 63), (40, 200)] {
            let run = scramble(scramble_id(offset, count)).unwrap();
            assert_eq!(run.len(), count.min(MAX_SCRAMBLE));
            assert!(
                run.bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            );
        }
        assert_eq!(scramble(TextId(SCRAMBLE_TEXT - 1)), None);
        assert_eq!(scramble(TextId(SCRAMBLE_TEXT + 64 * 40)), None);
    }

    /// Colour codes are not letters; accented ones count once.
    #[test]
    fn letters_skip_colour_codes() {
        assert_eq!(letters("^1Sol^7Vulpes"), 9);
        assert_eq!(letters("Jaden"), 5);
        assert_eq!(letters("Zoë"), 3);
        assert_eq!(letters("^^1"), 1);
    }

    /// A name resolves left to right from a moment after it shows, a long one within the
    /// span, and is whole after.
    #[test]
    fn a_name_resolves_then_stays() {
        assert_eq!(resolving(5, 0).map(|(settled, _)| settled), Some(0));
        assert_eq!(
            resolving(5, REVEAL_START_MS).map(|(settled, _)| settled),
            Some(1)
        );
        let mut last = 0;
        for age in (0..1_000).step_by(10) {
            match resolving(5, age) {
                Some((settled, _)) => {
                    assert!(settled >= last);
                    last = settled;
                }
                None => assert!(age >= REVEAL_START_MS + 4 * REVEAL_STAGGER_MS),
            }
        }
        assert!(resolving(40, REVEAL_START_MS + REVEAL_SPAN_MS).is_none());
        assert!(resolving(5, 10_000).is_none());
        assert!(resolving(0, 0).is_none());
    }

    /// The light sits on the plate's edge facing the crosshair, or under it inside.
    #[test]
    fn the_glow_faces_the_crosshair() {
        let plate = Rect::new(100.0, 100.0, 200.0, 40.0);
        assert_eq!(nearest(plate, [960.0, 540.0]), [300.0, 140.0]);
        assert_eq!(nearest(plate, [150.0, 120.0]), [150.0, 120.0]);
        assert_eq!(nearest(plate, [200.0, 0.0]), [200.0, 100.0]);
    }
}
