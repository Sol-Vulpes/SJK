//! The effects gallery's second page of flourishes (`docs/sjk-ui.md`, "Effects"): whole
//! elements that answer the pointer or move with a purpose, each cheap per frame and each
//! still while [`super::enabled`] is off.
//!
//! - [`glow_edge`]: a tile's edge glowing where the pointer is nearest.
//! - [`Shimmer`] and [`shimmer`]: a light sweeping across a button the pointer rests on.
//! - [`decrypt`]: a title resolving letter by letter out of changing glyphs.
//! - [`ticker`] and [`Ticker`]: a number counting to its new value, easing out.
//! - [`flip_words`]: one word of a line rolling up to the next.
//! - [`focus_dim`]: the tiles of a row the pointer is not on dimming.
//! - [`dock`]: a row of icons growing near the pointer, a label springing up over one.
//! - [`press_scale`], [`push_press`] and [`ripple`]: a button sinking when pressed and
//!   springing back, a ring spreading from where it was clicked.
//!
//! The glowing edge, the shimmer and the ripple are one [`DrawCommand::Effect`] each
//! (shaded by `ui_shapes.wgsl`); the rest are text runs, clips, opacity and transforms
//! tweened on the CPU, nothing allocated per frame.

use super::{effect, enabled, push};
use crate::menu::sjk::{Frame, color, text};
use crate::menu_widgets::{MenuCanvas, TextFamily};
use sjk_ui::{
    Color, DrawCommand, Easing, EffectKind, FontWeight, Rect, SHIMMER_SWEEP, TextAlign, Tween,
};
use std::fmt;

/// Seconds between two shimmers while the pointer stays on the button.
pub(crate) const SHIMMER_PERIOD: f32 = 2.4;
/// The decrypt: milliseconds before the first letter settles, between two letters
/// settling, and between two changes of an unsettled letter's glyph.
pub(crate) const DECRYPT_START_MS: u64 = 250;
pub(crate) const DECRYPT_STAGGER_MS: u64 = 55;
const DECRYPT_FLICKER_MS: u64 = 55;
/// What an unsettled letter shows: capitals and digits that read as code, no lower case
/// (their widths jump more).
const GLYPHS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ0123456789#%&*+=<>/";
/// The ticker's count, milliseconds, and how long its gain shows.
pub(crate) const TICKER_MS: u32 = 1_100;
const TICKER_GAIN_MS: u64 = 1_600;
/// Flip words: milliseconds a word stays and a roll takes.
pub(crate) const FLIP_HOLD_MS: u64 = 2_000;
const FLIP_ROLL_MS: u64 = 420;
/// How dark the tiles the pointer is not on go, at most.
const FOCUS_DIM: f32 = 0.6;
/// The dock: an icon's size at rest, the gap between two, how much the one under the
/// pointer grows, and how far (icon widths) its neighbours grow with it.
pub(crate) const DOCK_ICON: f32 = 40.0;
pub(crate) const DOCK_GAP: f32 = 10.0;
const DOCK_GROW: f32 = 0.65;
const DOCK_REACH: f32 = 1.6;
/// The press: milliseconds the sink takes, how deep it goes, and the ripple's spread.
const PRESS_SINK_MS: f32 = 90.0;
pub(crate) const PRESS_DEPTH: f32 = 0.05;
pub(crate) const RIPPLE_MS: f32 = 650.0;

/// A small integer hash, 0 to 1, for the decrypt's glyphs.
fn hash(a: u64, b: u64) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x % 10_000) as f32 / 10_000.0
}

/// Overshooting ease out: past 1 a little, then back (the tooltip's spring).
pub(crate) fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let (c1, c3) = (1.70158, 2.70158);
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// (9) The edge of the tile at `rect` (frame pixels, corners of `radius`) glowing where
/// it is nearest `light` (window pixels; the pointer, which may be just outside it) as
/// strongly as `hold`. Off: nothing, the tile keeps its own edge.
pub(crate) fn glow_edge(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    light: [f32; 2],
    hold: f32,
) {
    if !enabled() || hold <= 0.0 {
        return;
    }
    let [x, y, width, height] = rect;
    let area = frame.rect(x, y, width, height);
    let mut glow = effect(EffectKind::GlowEdge, 0.0, color::gold_bright());
    glow.radius = radius * frame.s;
    glow.focus = [light[0] - area.x, light[1] - area.y];
    glow.amount = hold.clamp(0.0, 1.0);
    push(
        canvas,
        DrawCommand::Effect {
            rect: area,
            effect: glow,
        },
    );
}

/// (10) When a button's shimmer runs: from the pointer's arrival on it, once every
/// [`SHIMMER_PERIOD`] while it stays; a sweep begun finishes after it leaves.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Shimmer {
    since: Option<f32>,
}

impl Shimmer {
    /// The seconds into the sweep at `seconds`, with the pointer `over` the button or
    /// not; `None` while none runs.
    pub(crate) fn update(&mut self, over: bool, seconds: f32) -> Option<f32> {
        if over && self.since.is_none() {
            self.since = Some(seconds);
        }
        let since = self.since?;
        let into = (seconds - since).max(0.0) % SHIMMER_PERIOD;
        if !over && into >= SHIMMER_SWEEP {
            self.since = None;
            return None;
        }
        Some(into)
    }
}

/// (10) The shimmer's band `into` seconds into its sweep across the button at `rect`
/// (frame pixels, corners of `radius`). Off: nothing.
pub(crate) fn shimmer(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    into: f32,
) {
    if !enabled() || !(0.0..SHIMMER_SWEEP).contains(&into) {
        return;
    }
    let [x, y, width, height] = rect;
    let mut sweep = effect(EffectKind::Shimmer, into, color::gold_bright());
    sweep.radius = radius * frame.s;
    push(
        canvas,
        DrawCommand::Effect {
            rect: frame.rect(x, y, width, height),
            effect: sweep,
        },
    );
}

/// The letters of `value` from the `from`th on, each a glyph picked by its place and
/// `tick` (spaces kept): what an unsettled decrypt shows, written without allocating.
struct Scrambled<'a> {
    value: &'a str,
    from: usize,
    tick: u64,
}

impl fmt::Display for Scrambled<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        use fmt::Write as _;
        for (index, letter) in self.value.chars().enumerate().skip(self.from) {
            if letter == ' ' {
                out.write_char(' ')?;
            } else {
                let pick = (hash(index as u64, self.tick) * GLYPHS.len() as f32) as usize;
                out.write_char(char::from(GLYPHS[pick.min(GLYPHS.len() - 1)]))?;
            }
        }
        Ok(())
    }
}

/// How many letters of a decrypt have settled `millis` after it began.
pub(crate) fn decrypt_settled(millis: u64) -> usize {
    match millis.checked_sub(DECRYPT_START_MS) {
        Some(after) => (after / DECRYPT_STAGGER_MS) as usize + 1,
        None => 0,
    }
}

/// How long a decrypt of `letters` letters takes, milliseconds.
#[cfg(test)]
pub(crate) fn decrypt_length(letters: usize) -> u64 {
    DECRYPT_START_MS + letters.saturating_sub(1) as u64 * DECRYPT_STAGGER_MS
}

/// (11) `value` in the display family at `size` over `rect` (frame pixels, centred),
/// resolving from changing glyphs letter by letter, left to right, from `millis` after
/// it began: settled letters in `colour`, the rest in the theme's gold. Off, or once
/// done, plain text.
pub(crate) fn decrypt(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    value: &str,
    rect: [f32; 4],
    size: f32,
    colour: Color,
    millis: u64,
) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let letters = value.chars().count();
    let settled = decrypt_settled(millis);
    if !enabled() || settled >= letters {
        text(
            canvas,
            TextFamily::Display,
            format_args!("{value}"),
            frame.rect(x, y, width, height),
            size * s,
            colour,
            FontWeight::Semibold,
            TextAlign::Center,
        );
        return;
    }
    // Placed where the whole title will stand, so only its unsettled end moves.
    let k = crate::text::style::current().scale.max(0.5);
    let left = x + (width - crate::text::display_width(value, size) * k) * 0.5;
    let cut = value
        .char_indices()
        .nth(settled)
        .map_or(value.len(), |(at, _)| at);
    let done = &value[..cut];
    let done_width = crate::text::display_width(done, size) * k;
    if !done.is_empty() {
        text(
            canvas,
            TextFamily::Display,
            format_args!("{done}"),
            frame.rect(left, y, done_width + size, height),
            size * s,
            colour,
            FontWeight::Semibold,
            TextAlign::Start,
        );
    }
    let scrambled = Scrambled {
        value,
        from: settled,
        tick: millis / DECRYPT_FLICKER_MS,
    };
    text(
        canvas,
        TextFamily::Display,
        format_args!("{scrambled}"),
        frame.rect(left + done_width, y, width, height),
        size * s,
        color::alpha(color::gold(), 0.8),
        FontWeight::Semibold,
        TextAlign::Start,
    );
}

/// `value` with its thousands grouped by commas, written without allocating.
pub(crate) struct Grouped(pub(crate) i64);

impl fmt::Display for Grouped {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = self.0.unsigned_abs();
        if self.0 < 0 {
            out.write_str("-")?;
        }
        let mut divisor = 1_u64;
        while divisor.saturating_mul(1_000) <= value {
            divisor *= 1_000;
        }
        write!(out, "{}", value / divisor)?;
        while divisor > 1 {
            divisor /= 1_000;
            write!(out, ",{:03}", value / divisor % 1_000)?;
        }
        Ok(())
    }
}

/// (12) A number counting from one value to the next: what it shows when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ticker {
    pub(crate) from: i64,
    pub(crate) to: i64,
    /// Milliseconds on the caller's clock when the count began.
    pub(crate) start: u64,
}

impl Ticker {
    /// The value shown at `millis`: eased out from `from` to `to` over [`TICKER_MS`].
    pub(crate) fn value(&self, millis: u64) -> i64 {
        let shown =
            Tween::new(0.0, 1.0, self.start, TICKER_MS, Easing::EaseOutCubic).sample(millis);
        self.from + ((self.to - self.from) as f64 * f64::from(shown)).round() as i64
    }

    /// How much the gain (`+1,375`) shows at `millis`, 0 to 1: at once, then fading
    /// out after the count.
    pub(crate) fn gain(&self, millis: u64) -> f32 {
        let after = millis.saturating_sub(self.start);
        if after >= TICKER_GAIN_MS {
            return 0.0;
        }
        1.0 - smoothstep(TICKER_MS as f32, TICKER_GAIN_MS as f32, after as f32)
    }
}

/// (12) A balance that counts up to each larger value it is given (a reward, a refund),
/// from what it showed, and shows a smaller one (a spend) at once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Counted {
    last: Option<i64>,
    count: Option<Ticker>,
}

impl Counted {
    /// Follow `value` at `millis` (menu time): the value to show, and the gain with how
    /// much it shows (0 to 1, [`Ticker::gain`]) while it does. Off, the value at once.
    pub(crate) fn follow(&mut self, value: i64, millis: u64) -> (i64, Option<(i64, f32)>) {
        self.follow_as(value, millis, enabled())
    }

    /// [`Self::follow`] with the effects `on` or not.
    fn follow_as(&mut self, value: i64, millis: u64, on: bool) -> (i64, Option<(i64, f32)>) {
        match self.last {
            Some(last) if value > last => {
                let from = self.count.map_or(last, |count| count.value(millis));
                self.count = Some(Ticker {
                    from,
                    to: value,
                    start: millis,
                });
            }
            Some(last) if value < last => self.count = None,
            _ => {}
        }
        self.last = Some(value);
        let count = self.count.filter(|_| on);
        let Some(count) = count else {
            return (value, None);
        };
        let gain = count.gain(millis);
        if gain <= 0.0 && count.value(millis) == value {
            self.count = None;
        }
        (
            count.value(millis),
            (gain > 0.0).then_some((count.to - count.from, gain)),
        )
    }
}

/// (12) `ticker`'s number at `millis` in the display family at `size`, centred over
/// `rect` (frame pixels), and its gain in gold rising over its right end while it shows.
/// Off: the new value at once, no gain.
pub(crate) fn ticker(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    ticker: &Ticker,
    rect: [f32; 4],
    size: f32,
    millis: u64,
) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let on = enabled();
    let value = if on { ticker.value(millis) } else { ticker.to };
    text(
        canvas,
        TextFamily::Display,
        format_args!("{}", Grouped(value)),
        frame.rect(x, y, width, height),
        size * s,
        color::text(),
        FontWeight::Semibold,
        TextAlign::Center,
    );
    let gain = if on { ticker.gain(millis) } else { 0.0 };
    if gain <= 0.0 {
        return;
    }
    let k = crate::text::style::current().scale.max(0.5);
    // The final number's width: the gain stands past its end, still while it counts.
    let digits = (ticker.to.unsigned_abs().max(1) as f64).log10().floor() as usize + 1;
    let wide = crate::text::display_width("0", size) * k * (digits + (digits - 1) / 3) as f32;
    let rise = (1.0 - gain) * size * 0.4;
    text(
        canvas,
        TextFamily::Display,
        format_args!("+{}", Grouped(ticker.to - ticker.from)),
        frame.rect(
            x + (width + wide) * 0.5 + 8.0,
            y - size * 0.25 - rise,
            width,
            height,
        ),
        size * 0.45 * s,
        color::alpha(color::gold_bright(), gain),
        FontWeight::Semibold,
        TextAlign::Start,
    );
}

/// (13) Which word of `count` shows at `millis` and how far the roll to the next has
/// come, 0 to 1 (0 while it holds).
pub(crate) fn flip_state(count: usize, millis: u64) -> (usize, f32) {
    let count = count.max(1) as u64;
    let step = FLIP_HOLD_MS + FLIP_ROLL_MS;
    let word = (millis / step % count) as usize;
    let into = millis % step;
    let roll = into.saturating_sub(FLIP_HOLD_MS) as f32 / FLIP_ROLL_MS as f32;
    (
        word,
        Tween::new(0.0, 1.0, 0, 1_000, Easing::EaseOutCubic).sample((roll * 1_000.0) as u64),
    )
}

/// (13) `lead` then one of `words` in the display family at `size`, the line centred over
/// `rect` (frame pixels) on its widest word; the word rolls up to the next every
/// [`FLIP_HOLD_MS`], the old one leaving upwards as the new one rises from below, cut to
/// the line. Off: the first word, still.
#[allow(clippy::too_many_arguments)]
pub(crate) fn flip_words(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    lead: &str,
    words: &[&str],
    rect: [f32; 4],
    size: f32,
    millis: u64,
) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let k = crate::text::style::current().scale.max(0.5);
    let measure = |value: &str| crate::text::display_width(value, size) * k;
    let widest = words.iter().map(|word| measure(word)).fold(0.0, f32::max);
    let lead_width = measure(lead);
    let gap = measure(" ");
    let left = x + (width - lead_width - gap - widest) * 0.5;
    text(
        canvas,
        TextFamily::Display,
        format_args!("{lead}"),
        frame.rect(left, y, lead_width + size, height),
        size * s,
        color::text(),
        FontWeight::Semibold,
        TextAlign::Start,
    );
    let (word, roll) = if enabled() {
        flip_state(words.len(), millis)
    } else {
        (0, 0.0)
    };
    let word_left = left + lead_width + gap;
    let at = |offset: f32| frame.rect(word_left, y + offset, widest + size, height);
    push(
        canvas,
        DrawCommand::PushClip(frame.rect(word_left - 4.0, y, widest + size, height)),
    );
    let mut draw = |index: usize, offset: f32, alpha: f32| {
        if let Some(value) = words.get(index) {
            text(
                canvas,
                TextFamily::Display,
                format_args!("{value}"),
                at(offset),
                size * s,
                color::alpha(color::gold_bright(), alpha),
                FontWeight::Semibold,
                TextAlign::Start,
            );
        }
    };
    draw(word, -roll * height, 1.0 - roll);
    if roll > 0.0 {
        draw((word + 1) % words.len().max(1), (1.0 - roll) * height, roll);
    }
    push(canvas, DrawCommand::PopClip);
}

/// (14) The opacity of a tile in a row while the others hold the pointer as `holds`
/// (each 0 to 1): it dims as far as the strongest other's hold. The caller leaves it
/// out while the effects are off.
pub(crate) fn focus_dim(index: usize, holds: &[f32]) -> f32 {
    let others = holds
        .iter()
        .enumerate()
        .filter(|(other, _)| *other != index)
        .map(|(_, hold)| hold.clamp(0.0, 1.0))
        .fold(0.0, f32::max);
    1.0 - FOCUS_DIM * others
}

/// (15) One icon of a [`dock`]: its picture (a settings icon's name) and its label.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DockIcon {
    pub(crate) picture: &'static str,
    pub(crate) label: &'static str,
}

/// (15) How much each of `count` icons of a dock laid from `left` (frame pixels) grows
/// with the pointer at frame x `pointer` held as `hold`: 0 at rest to 1 under it.
pub(crate) fn dock_growth(left: f32, count: usize, pointer: f32, hold: f32, index: usize) -> f32 {
    if index >= count {
        return 0.0;
    }
    let centre = left + index as f32 * (DOCK_ICON + DOCK_GAP) + DOCK_ICON * 0.5;
    let d = (pointer - centre) / (DOCK_ICON * DOCK_REACH);
    (-d * d).exp() * hold.clamp(0.0, 1.0)
}

/// The width a dock of `count` icons takes at rest, frame pixels.
pub(crate) fn dock_width(count: usize) -> f32 {
    count as f32 * DOCK_ICON + count.saturating_sub(1) as f32 * DOCK_GAP
}

/// (15) A dock of `icons` standing on the frame line `base`, centred on frame x `middle`:
/// each grows near `pointer` (frame x, held as `hold`), its neighbours spreading to make
/// room, and the label of the one under it springs up over it. Off: all at rest.
pub(crate) fn dock(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    icons: &[DockIcon],
    middle: f32,
    base: f32,
    pointer: Option<(f32, f32)>,
) {
    let s = frame.s;
    let count = icons.len();
    let rest_left = middle - dock_width(count) * 0.5;
    let (at, hold) = pointer.filter(|_| enabled()).unwrap_or((0.0, 0.0));
    let size = |index: usize| {
        DOCK_ICON * (1.0 + DOCK_GROW * dock_growth(rest_left, count, at, hold, index))
    };
    let total = (0..count).map(size).sum::<f32>() + count.saturating_sub(1) as f32 * DOCK_GAP;
    let mut left = middle - total * 0.5;
    // Only the icon most under the pointer wears its label.
    let labelled = (0..count)
        .map(|index| (index, dock_growth(rest_left, count, at, hold, index)))
        .fold(
            (0, 0.0),
            |best, each| if each.1 > best.1 { each } else { best },
        )
        .0;
    for (index, icon) in icons.iter().enumerate() {
        let side = size(index);
        let top = base - side;
        let rect = frame.rect(left, top, side, side);
        let grown = dock_growth(rest_left, count, at, hold, index);
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect,
                radius: side * 0.26 * s,
                color: color::alpha(color::glass_lit(), 0.9),
            },
        );
        push(
            canvas,
            DrawCommand::Border {
                rect,
                radius: side * 0.26 * s,
                width: s,
                color: color::alpha(color::gold(), 0.25 + 0.5 * grown),
            },
        );
        if let Some(picture) = crate::settings_icons::picture(icon.picture) {
            let inner = side * 0.62;
            push(
                canvas,
                picture.quad(frame.rect(
                    left + (side - inner) * 0.5,
                    top + (side - inner) * 0.5,
                    inner,
                    inner,
                )),
            );
        }
        // The label springs up over the icon most under the pointer.
        let shown = smoothstep(0.55, 0.92, grown);
        if index == labelled && shown > 0.0 {
            tooltip(
                canvas,
                frame,
                icon.label,
                left + side * 0.5,
                top - 10.0,
                shown,
            );
        }
        left += side + DOCK_GAP;
    }
}

/// A small label in a pill centred on frame x `middle`, its foot at frame y `foot`,
/// sprung in as far as `shown` (0 to 1): it rises and grows past its size a little
/// before settling.
fn tooltip(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    label: &str,
    middle: f32,
    foot: f32,
    shown: f32,
) {
    let s = frame.s;
    let spring = ease_out_back(shown);
    let size = 16.0 * (0.7 + 0.3 * spring);
    let k = crate::text::style::current().scale.max(0.5);
    let width = crate::text::display_width(label, size) * k + 22.0;
    let height = size + 12.0;
    let top = foot - height + (1.0 - spring) * 10.0;
    let alpha = shown.clamp(0.0, 1.0);
    let pill = frame.rect(middle - width * 0.5, top, width, height);
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect: pill,
            radius: height * 0.5 * s,
            color: color::alpha(color::space(), 0.92 * alpha),
        },
    );
    push(
        canvas,
        DrawCommand::Border {
            rect: pill,
            radius: height * 0.5 * s,
            width: s,
            color: color::alpha(color::gold(), 0.7 * alpha),
        },
    );
    text(
        canvas,
        TextFamily::Display,
        format_args!("{label}"),
        frame.rect(middle - width * 0.5, top + 4.0, width, height - 6.0),
        size * s,
        color::alpha(color::text(), alpha),
        FontWeight::Semibold,
        TextAlign::Center,
    );
}

/// (16) A pressed button's scale `millis` after the press: it sinks a twentieth in
/// [`PRESS_SINK_MS`], then springs back past its size a little and settles. 1 before
/// any press; the caller leaves it out while the effects are off.
pub(crate) fn press_scale(millis: Option<f32>) -> f32 {
    let Some(millis) = millis.filter(|millis| *millis >= 0.0) else {
        return 1.0;
    };
    if millis < PRESS_SINK_MS {
        return 1.0 - PRESS_DEPTH * smoothstep(0.0, 1.0, millis / PRESS_SINK_MS);
    }
    let t = (millis - PRESS_SINK_MS) / 1_000.0;
    1.0 - PRESS_DEPTH * (-t * 9.0).exp() * (t * 22.0).cos()
}

/// (16) Draw what follows scaled by `scale` about the middle of `rect` (window pixels);
/// returns whether it pushed a transform, for [`super::pop_tilt`].
pub(crate) fn push_press(canvas: &mut MenuCanvas, rect: Rect, scale: f32) -> bool {
    if (scale - 1.0).abs() < 1e-4 {
        return false;
    }
    let (cx, cy) = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    push(
        canvas,
        DrawCommand::PushTransform([
            scale,
            0.0,
            cx * (1.0 - scale),
            0.0,
            scale,
            cy * (1.0 - scale),
            0.0,
            0.0,
            1.0,
        ]),
    );
    true
}

/// (16) The ring spreading from `at` (window pixels) over the button at `rect` (frame
/// pixels, corners of `radius`), `millis` after the click. Off, or once spread: nothing.
pub(crate) fn ripple(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    at: [f32; 2],
    millis: f32,
) {
    let amount = millis / RIPPLE_MS;
    if !enabled() || !(0.0..1.0).contains(&amount) {
        return;
    }
    let [x, y, width, height] = rect;
    let area = frame.rect(x, y, width, height);
    let mut ring = effect(EffectKind::Ripple, 0.0, color::gold_bright());
    ring.radius = radius * frame.s;
    ring.focus = [at[0] - area.x, at[1] - area.y];
    ring.amount = amount;
    push(
        canvas,
        DrawCommand::Effect {
            rect: area,
            effect: ring,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_grouped_by_thousands() {
        assert_eq!(Grouped(0).to_string(), "0");
        assert_eq!(Grouped(999).to_string(), "999");
        assert_eq!(Grouped(1_000).to_string(), "1,000");
        assert_eq!(Grouped(12_480).to_string(), "12,480");
        assert_eq!(Grouped(1_002_003).to_string(), "1,002,003");
        assert_eq!(Grouped(-4_050).to_string(), "-4,050");
    }

    /// The ticker eases out to its value and keeps it.
    #[test]
    fn the_ticker_counts_up_and_settles() {
        let ticker = Ticker {
            from: 1_000,
            to: 2_000,
            start: 500,
        };
        assert_eq!(ticker.value(500), 1_000);
        let half = ticker.value(500 + u64::from(TICKER_MS) / 2);
        // Eased out: past halfway at half the time.
        assert!(half > 1_500 && half < 2_000, "{half}");
        assert_eq!(ticker.value(500 + u64::from(TICKER_MS)), 2_000);
        assert!(ticker.gain(600) > 0.9);
        assert_eq!(ticker.gain(500 + TICKER_GAIN_MS), 0.0);
    }

    /// A balance counts up after a gain, from what it showed, and drops at once after a
    /// spend; the first value it is given shows at once.
    #[test]
    fn a_balance_counts_its_gains_and_not_its_spends() {
        let mut balance = Counted::default();
        assert_eq!(balance.follow_as(100, 0, true), (100, None));
        let (shown, gain) = balance.follow_as(200, 1_000, true);
        assert_eq!(shown, 100);
        assert_eq!(gain.map(|(amount, _)| amount), Some(100));
        let (shown, _) = balance.follow_as(200, 1_000 + u64::from(TICKER_MS) / 2, true);
        assert!(shown > 100 && shown < 200, "{shown}");
        assert_eq!(balance.follow_as(200, 5_000, true), (200, None));
        assert_eq!(balance.follow_as(50, 5_100, true), (50, None));
    }

    #[test]
    fn the_decrypt_settles_left_to_right() {
        assert_eq!(decrypt_settled(0), 0);
        assert_eq!(decrypt_settled(DECRYPT_START_MS), 1);
        assert_eq!(decrypt_settled(decrypt_length(10)), 10);
        let scrambled = Scrambled {
            value: "AB CD",
            from: 1,
            tick: 3,
        }
        .to_string();
        assert_eq!(scrambled.chars().count(), 4);
        assert_eq!(scrambled.chars().nth(1), Some(' '));
        assert!(scrambled.bytes().all(|b| b == b' ' || GLYPHS.contains(&b)));
    }

    #[test]
    fn the_flip_rolls_between_holds() {
        assert_eq!(flip_state(3, 0), (0, 0.0));
        assert_eq!(flip_state(3, FLIP_HOLD_MS - 1), (0, 0.0));
        let (word, roll) = flip_state(3, FLIP_HOLD_MS + FLIP_ROLL_MS / 2);
        assert_eq!(word, 0);
        assert!(roll > 0.5 && roll < 1.0, "{roll}");
        assert_eq!(flip_state(3, FLIP_HOLD_MS + FLIP_ROLL_MS).0, 1);
        assert_eq!(flip_state(3, 3 * (FLIP_HOLD_MS + FLIP_ROLL_MS)).0, 0);
    }

    #[test]
    fn the_others_dim_as_one_is_held() {
        let holds = [0.0, 1.0, 0.0];
        assert_eq!(focus_dim(1, &holds), 1.0);
        assert!((focus_dim(0, &holds) - (1.0 - FOCUS_DIM)).abs() < 1e-6);
        assert_eq!(focus_dim(2, &[0.0; 3]), 1.0);
    }

    #[test]
    fn the_dock_grows_most_under_the_pointer() {
        let left = 100.0;
        let under = left + 2.0 * (DOCK_ICON + DOCK_GAP) + DOCK_ICON * 0.5;
        let growth = |index| dock_growth(left, 6, under, 1.0, index);
        assert!((growth(2) - 1.0).abs() < 1e-6);
        assert!(growth(1) < growth(2) && growth(1) > growth(0));
        assert!(growth(5) < 0.05);
        assert_eq!(dock_growth(left, 6, under, 0.0, 2), 0.0);
    }

    /// The press sinks, springs past its size and settles.
    #[test]
    fn the_press_sinks_and_springs_back() {
        assert_eq!(press_scale(None), 1.0);
        let deepest = press_scale(Some(PRESS_SINK_MS));
        assert!((deepest - (1.0 - PRESS_DEPTH)).abs() < 1e-4, "{deepest}");
        let over = (0..60)
            .map(|step| press_scale(Some(PRESS_SINK_MS + step as f32 * 10.0)))
            .fold(0.0, f32::max);
        assert!(over > 1.0 && over < 1.0 + PRESS_DEPTH, "{over}");
        assert!((press_scale(Some(1_500.0)) - 1.0).abs() < 1e-3);
        assert!(ease_out_back(0.7) > 1.0);
        assert_eq!(ease_out_back(1.0), 1.0);
    }

    #[test]
    fn the_shimmer_repeats_while_held_and_ends_when_left() {
        let mut shimmer = Shimmer::default();
        assert_eq!(shimmer.update(false, 0.0), None);
        assert_eq!(shimmer.update(true, 1.0), Some(0.0));
        let again = shimmer.update(true, 1.0 + SHIMMER_PERIOD + 0.1).unwrap();
        assert!((again - 0.1).abs() < 1e-4, "{again}");
        // Left mid-sweep: it finishes, then stops.
        assert!(shimmer.update(false, 1.0 + SHIMMER_PERIOD + 0.2).is_some());
        assert_eq!(shimmer.update(false, 1.0 + SHIMMER_PERIOD + 1.5), None);
        assert_eq!(shimmer.update(false, 9.0), None);
    }
}
