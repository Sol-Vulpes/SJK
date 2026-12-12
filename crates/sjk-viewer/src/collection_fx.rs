//! The Collection's flourishes (`docs/sjk-ui.md`, "Where the menus use them"): the effects
//! kit ([`crate::menu::sjk::effects`]) put together the way the Collection's pages and
//! the Holocrons page use them, so every grid, list and count answers alike.
//!
//! - [`Lights`]: a grid's tiles lit by the pointer (a spotlight under it and the tile's
//!   edge glowing nearest it), leaning towards it, and the tiles it is not on veiled
//!   (focus cards), each eased in and out.
//! - [`lit_row`]: a list's row under the pointer or chosen: a soft band over the whole
//!   row, its edge lit round it (no mark down its side).
//! - [`Opening`]: when a page was shown, for its tiles rising in one after another
//!   ([`rise`]), its headings revealed and its counts ticking up from nothing
//!   ([`count_share`], [`Counting`]).
//!
//! Everything is still while [`effects::enabled`] is off (`ui_effects 0`, Tactical over a
//! match): no light, no veil, tiles in place, counts whole. Nothing is allocated a frame:
//! the eases live in fixed fields and [`Counting`] writes its digits straight out.

use crate::menu::sjk::effects::{self, live};
use crate::menu::sjk::{Frame, color};
use crate::menu_widgets::MenuCanvas;
use crate::tile_shine::{Hover, HoverEase};
use sjk_ui::{DrawCommand, Easing, Tween};
use std::fmt;

/// How dark the tiles the pointer is not on go under their veil, at most.
const VEIL: f32 = 0.55;
/// A page not drawn for this long (milliseconds) opens again when it shows: its tiles
/// rise in and its counts tick up once more.
const REOPEN_MS: u64 = 1_000;
/// The rise: milliseconds between two tiles, one tile's rise, and how far it comes up
/// from (frame pixels).
const RISE_STAGGER_MS: u64 = 45;
const RISE_MS: u32 = 420;
const RISE_FROM: f32 = 22.0;
/// The counts tick up over this long once the page opened, after this delay
/// (milliseconds).
const COUNT_DELAY_MS: u64 = 120;
const COUNT_MS: u32 = 1_100;

/// The pointer, while it moved last (the keys moving hide its light).
fn pointer() -> Option<[f32; 2]> {
    live::pointer().filter(|_| !live::keys())
}

/// A grid's tiles lit by the pointer: each tile's hover eased in and out, the strongest
/// one this frame and last, which the others' veils follow.
#[derive(Debug, Default)]
pub(crate) struct Lights {
    ease: HoverEase,
    /// The tile held most this frame so far: its key and hold.
    best: Option<(usize, f32)>,
    /// The one held most last frame: the veils follow it.
    last: Option<(usize, f32)>,
    /// The menu clock of this frame (milliseconds), to tell frames apart.
    frame_at: u64,
    /// The hover backdrop ([`Self::backdrop`]): where in the canvas's commands this
    /// frame's first tile began, and the tile the pointer is on (frame pixels) with its
    /// corners.
    backdrop_at: Option<usize>,
    backdrop_on: Option<([f32; 4], f32)>,
}

/// The Collection pages' hover backdrop's group on their canvas.
const BACKDROP_GROUP: u16 = 40;
/// How far the backdrop reaches round a tile or row, frame pixels.
const BACKDROP_PAD: f32 = 7.0;

impl Lights {
    /// Start a frame's lights at `millis` on the menu clock: last frame's strongest tile
    /// becomes the one the veils follow.
    fn roll(&mut self, millis: u64) {
        if millis != self.frame_at {
            self.last = self.best.take();
            self.frame_at = millis;
        }
    }

    /// Note tile `key` at `rect` (frame pixels, corners of `radius`) for the hover
    /// backdrop: the first of the frame marks where it goes, the one under the pointer
    /// is where it stands.
    fn note(&mut self, canvas: &MenuCanvas, frame: &Frame, rect: [f32; 4], radius: f32) {
        if self.backdrop_at.is_none() {
            self.backdrop_at = Some(canvas.draw_list().len());
        }
        let [x, y, width, height] = rect;
        let window = frame.rect(x, y, width, height);
        if let Some([px, py]) = pointer()
            && px >= window.x
            && px <= window.right()
            && py >= window.y
            && py <= window.bottom()
        {
            self.backdrop_on = Some((rect, radius));
        }
    }

    /// The hover backdrop ([`crate::menu::sjk::kit::Backdrop`]) behind this frame's tiles
    /// and rows: a glass halo round the one under the pointer, sliding from one to the
    /// next. Call once a page drew them (the Collection does, after every page).
    pub(crate) fn backdrop(&mut self, canvas: &mut MenuCanvas, frame: &Frame) {
        let Some(at) = self.backdrop_at.take() else {
            return;
        };
        let on = self.backdrop_on.take();
        let radius = on.map_or(16.0, |(_, radius)| radius) + BACKDROP_PAD;
        let mut backdrop = crate::menu::sjk::kit::Backdrop::began_at(BACKDROP_GROUP, at, radius)
            .padded(BACKDROP_PAD, BACKDROP_PAD);
        if let Some((rect, _)) = on {
            backdrop.pointed(rect);
        }
        backdrop.finish(canvas, frame);
    }

    /// Tile `key`'s eased hover at `rect` (frame pixels) without drawing anything (a
    /// tile that draws its own light, or only leans).
    pub(crate) fn hover(&mut self, frame: &Frame, key: usize, rect: [f32; 4]) -> Option<Hover> {
        if !effects::enabled() {
            return None;
        }
        let millis = live::millis();
        self.roll(millis);
        let [x, y, width, height] = rect;
        let window = frame.rect(x, y, width, height);
        let hover = self.ease.update(key, window, pointer(), live::seconds())?;
        if self.best.is_none_or(|(_, hold)| hover.hold > hold) {
            self.best = Some((key, hover.hold));
        }
        Some(hover)
    }

    /// How far tile `key` is veiled: as far as another tile holds the pointer, 0 on the
    /// one it rests on or with none held.
    pub(crate) fn veiled(&self, key: usize) -> f32 {
        match self.last {
            Some((held, hold)) if held != key && effects::enabled() => hold.clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    /// Begin item `key` that is not a tile (a medallion, a hanging medal), whose pointer
    /// area is `rect` (frame pixels), the `order`th to rise in: risen and, while another
    /// holds the pointer, faded (focus cards without a tile to veil). Returns its hover
    /// and what to give [`Self::end_item`].
    pub(crate) fn begin_item(
        &mut self,
        canvas: &mut MenuCanvas,
        frame: &Frame,
        key: usize,
        rect: [f32; 4],
        (order, since): (usize, u64),
    ) -> (Option<Hover>, [bool; 2]) {
        self.note(canvas, frame, rect, 18.0);
        let risen = push_rise(canvas, frame, rise(order, since));
        let hover = self.hover(frame, key, rect);
        let veiled = self.veiled(key);
        let faded = veiled > 0.0;
        if faded {
            let _ = canvas
                .draw_list_mut()
                .push(DrawCommand::PushOpacity(1.0 - 0.55 * veiled));
        }
        (hover, [risen, faded])
    }

    /// End an item [`Self::begin_item`] began.
    pub(crate) fn end_item(&self, canvas: &mut MenuCanvas, [risen, faded]: [bool; 2]) {
        if faded {
            let _ = canvas.draw_list_mut().push(DrawCommand::PopOpacity);
        }
        pop_rise(canvas, risen);
    }

    /// Veil tile `key` at `rect` (frame pixels, corners of `radius`) while another holds
    /// the pointer: a dark glass over it, drawn after its contents (focus cards).
    pub(crate) fn veil(
        &self,
        canvas: &mut MenuCanvas,
        frame: &Frame,
        key: usize,
        rect: [f32; 4],
        radius: f32,
    ) {
        let amount = self.veiled(key);
        if amount <= 0.0 {
            return;
        }
        let [x, y, width, height] = rect;
        let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
            rect: frame.rect(x, y, width, height),
            radius: radius * frame.s,
            color: color::alpha(color::space(), VEIL * amount),
        });
    }
}

/// One tile of a grid as [`Lights::begin`] began it, for [`Lights::shine`] and
/// [`Lights::end`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lit {
    key: usize,
    rect: [f32; 4],
    radius: f32,
    /// The pointer's eased hover on it, while it holds.
    hover: Option<Hover>,
    risen: bool,
    tilted: bool,
}

impl Lights {
    /// Begin tile `key` at `rect` (frame pixels, corners of `radius`), the `order`th to
    /// rise in `since` milliseconds after its page opened, leaning towards the pointer
    /// `lean` of a card's lean (0: flat): what follows is drawn risen and leaning, until
    /// [`Self::end`]. Draw its glass, then [`Self::shine`], then its contents.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin(
        &mut self,
        canvas: &mut MenuCanvas,
        frame: &Frame,
        key: usize,
        rect: [f32; 4],
        radius: f32,
        (order, since): (usize, u64),
        lean: f32,
    ) -> Lit {
        self.note(canvas, frame, rect, radius);
        let risen = push_rise(canvas, frame, rise(order, since));
        let hover = self.hover(frame, key, rect);
        let tilted = lean > 0.0
            && tilt(
                canvas,
                frame,
                rect,
                hover.map(|hover| Hover {
                    at: hover.at.map(|at| at * lean),
                    hold: hover.hold,
                }),
            );
        Lit {
            key,
            rect,
            radius,
            hover,
            risen,
            tilted,
        }
    }

    /// The pointer's light over a tile begun: the spotlight under it and its edge
    /// glowing nearest it.
    pub(crate) fn shine(&self, canvas: &mut MenuCanvas, frame: &Frame, lit: &Lit) {
        let Some(hover) = lit.hover else {
            return;
        };
        let [x, y, width, height] = lit.rect;
        let window = frame.rect(x, y, width, height);
        let [across, down] = hover.light();
        let at = [
            window.x + across * window.width,
            window.y + down * window.height,
        ];
        effects::spotlight(
            canvas,
            frame,
            lit.rect,
            lit.radius,
            at,
            hover.hold,
            live::seconds(),
        );
        effects::elements::glow_edge(canvas, frame, lit.rect, lit.radius, at, hover.hold);
    }

    /// The edge of a tile begun glowing nearest the pointer, without the spotlight (a
    /// card, which has its own glare).
    pub(crate) fn edge(&self, canvas: &mut MenuCanvas, frame: &Frame, lit: &Lit) {
        let Some(hover) = lit.hover else {
            return;
        };
        let [x, y, width, height] = lit.rect;
        let window = frame.rect(x, y, width, height);
        let [across, down] = hover.light();
        let at = [
            window.x + across * window.width,
            window.y + down * window.height,
        ];
        effects::elements::glow_edge(canvas, frame, lit.rect, lit.radius, at, hover.hold);
    }

    /// End a tile begun: its veil while another holds the pointer, then back flat and in
    /// place.
    pub(crate) fn end(&self, canvas: &mut MenuCanvas, frame: &Frame, lit: Lit) {
        self.veil(canvas, frame, lit.key, lit.rect, lit.radius);
        effects::pop_tilt(canvas, lit.tilted);
        pop_rise(canvas, lit.risen);
    }
}

/// Lean what is drawn next, the tile at `rect` (frame pixels), towards the pointer as
/// `hover` holds it ([`effects::push_tilt`]); returns whether it pushed, for
/// [`effects::pop_tilt`].
pub(crate) fn tilt(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    hover: Option<Hover>,
) -> bool {
    let [x, y, width, height] = rect;
    effects::push_tilt(canvas, frame.rect(x, y, width, height), hover)
}

/// The edge of a control at `rect` (frame pixels, corners of `radius`) the pointer is on
/// glowing nearest it (a chip, a segment of a strip); nothing with the keys moving last
/// or the effects off.
pub(crate) fn edge_under_pointer(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
) {
    if let Some(at) = pointer() {
        effects::elements::glow_edge(canvas, frame, rect, radius, at, 1.0);
    }
}

/// A list's row at `rect` (frame pixels, corners of `radius`) lit: a soft holo band over
/// the whole row, gold-washed and ringed when `chosen`; under the pointer its edge glows
/// nearest it. No mark down its side (Sol, 10/12/2026: the side bar read as "AI design").
pub(crate) fn lit_row(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    chosen: bool,
    hovered: bool,
) {
    if !chosen && !hovered {
        return;
    }
    let wash = if chosen {
        color::alpha(color::gold(), 0.11)
    } else {
        color::alpha(color::holo(), 0.08)
    };
    let clear = color::alpha(wash, 0.0);
    crate::menu::sjk::kit::paint_band(
        canvas,
        frame,
        rect,
        crate::menu::sjk::kit::BandLook {
            radius,
            washes: [wash, clear],
            edge: chosen.then(|| (color::alpha(color::gold_bright(), 0.55), 1.3 * frame.s)),
            spot: None,
            glow: pointer().filter(|_| hovered).map(|at| (at, 1.0)),
        },
    );
}

/// When a page was shown, on the menu clock: its tiles rise in after it, its headings
/// come in word by word and its counts tick up. A page left (not drawn a second) or
/// another shown in its place opens again.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Opening {
    /// What showed (the caller's number for its page) and since when.
    since: Option<(u32, u64)>,
    /// When it was drawn last.
    last: u64,
}

impl Opening {
    /// Page `page` drawn now: milliseconds since it opened.
    pub(crate) fn update(&mut self, page: u32) -> u64 {
        self.update_at(page, live::millis())
    }

    fn update_at(&mut self, page: u32, now: u64) -> u64 {
        let reopened = match self.since {
            Some((shown, _)) => shown != page || now < self.last || now - self.last > REOPEN_MS,
            None => true,
        };
        if reopened {
            self.since = Some((page, now));
        }
        self.last = now;
        now - self.since.map_or(now, |(_, at)| at)
    }
}

/// Tile `index`'s rise `millis` after its page opened: its opacity and how far below its
/// place it still is (frame pixels). In place at once while the effects are off.
pub(crate) fn rise(index: usize, millis: u64) -> (f32, f32) {
    if !effects::enabled() {
        return (1.0, 0.0);
    }
    let shown = Tween::new(
        0.0,
        1.0,
        index as u64 * RISE_STAGGER_MS,
        RISE_MS,
        Easing::EaseOutCubic,
    )
    .sample(millis);
    (shown, (1.0 - shown) * RISE_FROM)
}

/// Draw what follows `rise` along: faded and moved down as [`rise`] says; returns whether
/// it pushed, for [`pop_rise`].
pub(crate) fn push_rise(canvas: &mut MenuCanvas, frame: &Frame, (alpha, down): (f32, f32)) -> bool {
    if alpha >= 1.0 && down <= 0.0 {
        return false;
    }
    let list = canvas.draw_list_mut();
    let _ = list.push(DrawCommand::PushOpacity(alpha));
    let _ = list.push(DrawCommand::PushTransform([
        1.0,
        0.0,
        0.0,
        0.0,
        1.0,
        down * frame.s,
        0.0,
        0.0,
        1.0,
    ]));
    true
}

/// End what [`push_rise`] began (`pushed` is what it returned).
pub(crate) fn pop_rise(canvas: &mut MenuCanvas, pushed: bool) {
    if pushed {
        let list = canvas.draw_list_mut();
        let _ = list.push(DrawCommand::PopTransform);
        let _ = list.push(DrawCommand::PopOpacity);
    }
}

/// How far a page's counts have ticked up `millis` after it opened: 0 to 1, eased out;
/// 1 at once while the effects are off.
pub(crate) fn count_share(millis: u64) -> f32 {
    if !effects::enabled() {
        return 1.0;
    }
    Tween::new(0.0, 1.0, COUNT_DELAY_MS, COUNT_MS, Easing::EaseOutCubic).sample(millis)
}

/// `count` ticked up to `share` of itself (rounded), for a count drawn as a number.
pub(crate) fn counted(count: u64, share: f32) -> u64 {
    if share >= 1.0 {
        return count;
    }
    (count as f64 * f64::from(share.clamp(0.0, 1.0))).round() as u64
}

/// `text` with its first number ticked up to `shown` of itself ("7 of 389 collected" at a
/// half shows "4 of 389 collected"; "0/61", "1,375"): the number's commas kept, the
/// rest of the words as they are. Written without allocating.
pub(crate) struct Counting<'a> {
    pub(crate) text: &'a str,
    pub(crate) shown: f32,
}

impl fmt::Display for Counting<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bytes = self.text.as_bytes();
        let Some(start) = bytes.iter().position(u8::is_ascii_digit) else {
            return out.write_str(self.text);
        };
        if self.shown >= 1.0 {
            return out.write_str(self.text);
        }
        // The number runs over digits and the groups of three after a comma or a space
        // ("1,375", "12 340").
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let mut separator = None;
        while end + 3 < bytes.len()
            && matches!(bytes[end], b',' | b' ')
            && bytes[end + 1..end + 4].iter().all(u8::is_ascii_digit)
            && !bytes.get(end + 4).is_some_and(u8::is_ascii_digit)
        {
            separator = Some(char::from(bytes[end]));
            end += 4;
        }
        let value = self.text[start..end]
            .bytes()
            .filter(u8::is_ascii_digit)
            .fold(0_u64, |value, digit| {
                value
                    .saturating_mul(10)
                    .saturating_add(u64::from(digit - b'0'))
            });
        out.write_str(&self.text[..start])?;
        let shown = counted(value, self.shown);
        match separator {
            Some(separator) => {
                let mut divisor = 1_u64;
                while divisor.saturating_mul(1_000) <= shown {
                    divisor *= 1_000;
                }
                write!(out, "{}", shown / divisor)?;
                while divisor > 1 {
                    divisor /= 1_000;
                    write!(out, "{separator}{:03}", shown / divisor % 1_000)?;
                }
            }
            None => write!(out, "{shown}")?,
        }
        out.write_str(&self.text[end..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first number ticks up, its commas kept; the words and any later number stay.
    #[test]
    fn the_first_number_ticks_up() {
        let at = |text: &str, shown: f32| Counting { text, shown }.to_string();
        assert_eq!(at("7 of 389 collected", 0.0), "0 of 389 collected");
        assert_eq!(at("7 of 389 collected", 0.5), "4 of 389 collected");
        assert_eq!(at("7 of 389 collected", 1.0), "7 of 389 collected");
        assert_eq!(at("12,340 credits", 0.5), "6,170 credits");
        assert_eq!(at("12 340", 0.5), "6 170");
        assert_eq!(at("12 340", 0.01), "123");
        assert_eq!(at("30/61", 0.5), "15/61");
        assert_eq!(at("None worn", 0.2), "None worn");
        assert_eq!(at("Next up, 2", 0.5), "Next up, 1");
    }

    /// A page opens when first drawn, when another shows in its place, and when it is
    /// drawn again after a while away; drawn on, it keeps its time.
    #[test]
    fn a_page_opens_when_it_shows_again() {
        let mut opening = Opening::default();
        assert_eq!(opening.update_at(1, 5_000), 0);
        assert_eq!(opening.update_at(1, 5_300), 300);
        assert_eq!(opening.update_at(2, 5_316), 0, "another page");
        assert_eq!(opening.update_at(2, 5_600), 284);
        assert_eq!(opening.update_at(2, 9_000), 0, "back after a while");
    }

    /// The tiles rise one after another and all stand in place at the end.
    #[test]
    fn the_tiles_rise_one_after_another() {
        let first = Tween::new(0.0, 1.0, 0, RISE_MS, Easing::EaseOutCubic).sample(100);
        let second =
            Tween::new(0.0, 1.0, RISE_STAGGER_MS, RISE_MS, Easing::EaseOutCubic).sample(100);
        assert!(first > second);
        assert_eq!(counted(389, 0.5), 195);
        assert_eq!(counted(389, 1.0), 389);
    }
}
