//! Light for the SJK UI's rows, pictures and numbers outside the kit's own controls
//! (`docs/sjk-ui.md`, "Where the menus use them"): the chosen or focused row lit as a
//! whole, never by a coloured stripe on its side (Sol, 10/12/2026: "avoid that coloured
//! bar on the side you often do"), the pointer's light on a row or a picture, a name
//! resolving with its colours, and numbers that tick to a new value. Built on the effects
//! kit ([`effects`], [`elements`]); each keeps its still fallback while
//! [`effects::enabled`] is off, and nothing here allocates a frame.

use super::effects::{self, elements, live};
use super::{Frame, color, text};
use crate::menu_widgets::{MenuCanvas, MenuToken, TextFamily};
use sjk_ui::{Color, DrawCommand, Easing, FontWeight, TextAlign, Tween};
use std::fmt;

/// A lit row's corners, frame pixels.
const ROW_RADIUS: f32 = 10.0;
/// How far outside a row the pointer still lights its edge, frame pixels (the glowing
/// edge's own reach).
const FELT: f32 = 40.0;
/// How strongly a lit row's edge glows round the light when the pointer is elsewhere.
const LIT_EDGE: f32 = 0.7;
/// How long a number that changed stays lit after its count, milliseconds.
const FLASH_AFTER_MS: u32 = 500;

fn push(canvas: &mut MenuCanvas, command: DrawCommand) {
    let _ = canvas.draw_list_mut().push(command);
}

/// Where the pointer lights a row at `rect` (frame pixels) from: the pointer itself
/// while it is on or near the row and moved last, else `None`.
fn pointer_near(frame: &Frame, rect: [f32; 4]) -> Option<[f32; 2]> {
    let [x, y, width, height] = rect;
    let area = frame.rect(x - FELT, y - FELT, width + FELT * 2.0, height + FELT * 2.0);
    live::pointer()
        .filter(|_| !live::keys())
        .filter(|[px, py]| {
            *px >= area.x && *px <= area.right() && *py >= area.y && *py <= area.bottom()
        })
}

/// The chosen or focused row's light over `rect` (frame pixels): a warm lit band under
/// a thin gold edge round the whole row, the edge glowing round the pointer while it is
/// near, else round the row's middle. In place of the kit's band and its gold bar on the
/// left; off ([`effects::enabled`]), the band and its thin edge, still.
pub(crate) fn band(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4]) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let area = frame.rect(x, y, width, height);
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect: area,
            radius: ROW_RADIUS * s,
            color: color::alpha(color::holo(), 0.08),
        },
    );
    // The warmth, brightest across the row's middle.
    super::fade(
        canvas,
        frame.rect(x, y, width, height * 0.5),
        color::alpha(color::gold(), 0.03),
        color::alpha(color::gold(), 0.09),
    );
    super::fade(
        canvas,
        frame.rect(x, y + height * 0.5, width, height * 0.5),
        color::alpha(color::gold(), 0.09),
        color::alpha(color::gold(), 0.03),
    );
    push(
        canvas,
        DrawCommand::Border {
            rect: area,
            radius: ROW_RADIUS * s,
            width: s.max(1.0),
            color: band_edge(),
        },
    );
    let (light, hold) = match pointer_near(frame, rect) {
        Some(at) => (at, 1.0),
        None => (
            [area.x + area.width * 0.5, area.y + area.height * 0.5],
            LIT_EDGE,
        ),
    };
    elements::glow_edge(canvas, frame, rect, ROW_RADIUS, light, hold);
}

/// The keyboard's row at `rect` (frame pixels): its lit [`band`], and a light running
/// round it once the keys moved last ([`keys_border`]).
pub(crate) fn focus_band(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4]) {
    band(canvas, frame, rect);
    keys_border(canvas, frame, rect, ROW_RADIUS);
}

/// The thin edge round a lit [`band`].
pub(crate) fn band_edge() -> Color {
    color::alpha(color::gold(), 0.32)
}

/// The pointer's light on the row at `rect` (frame pixels) answering to `token`, eased in
/// while it rests there and out after it leaves: a faint wash, a soft spotlight under it
/// and the row's edge lit nearest it. Nothing while off, or for a row never hovered.
pub(crate) fn hover(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    token: MenuToken,
    over: bool,
) {
    let over = over && !live::keys();
    if !effects::enabled() {
        if over {
            wash(canvas, frame, rect, 1.0);
        }
        return;
    }
    let hold = canvas.flourish.hold(token, over);
    if hold <= 0.0 {
        return;
    }
    wash(canvas, frame, rect, hold);
    let [x, y, width, height] = rect;
    let area = frame.rect(x, y, width, height);
    let at = live::pointer()
        .filter(|_| over)
        .unwrap_or([area.x + area.width * 0.5, area.y + area.height * 0.5]);
    let seconds = live::seconds();
    effects::spotlight(canvas, frame, rect, ROW_RADIUS, at, hold * 0.8, seconds);
    elements::glow_edge(canvas, frame, rect, ROW_RADIUS, at, hold * 0.55);
}

/// The pointer's light on a picture at `rect` (frame pixels, corners of `radius`): a
/// soft spotlight under it and the picture's edge lit nearest it, eased in and out under
/// `key` (a token of the canvas's own, not one of its controls'). Nothing while off.
pub(crate) fn picture(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    key: MenuToken,
) {
    if !effects::enabled() {
        return;
    }
    let [x, y, width, height] = rect;
    let area = frame.rect(x, y, width, height);
    let pointer = live::pointer().filter(|_| !live::keys());
    let inside = pointer.filter(|[px, py]| {
        *px >= area.x && *px <= area.right() && *py >= area.y && *py <= area.bottom()
    });
    let hold = canvas.flourish.hold(key, inside.is_some());
    if hold <= 0.0 {
        return;
    }
    let at = pointer.unwrap_or([area.x + area.width * 0.5, area.y + area.height * 0.5]);
    effects::spotlight(canvas, frame, rect, radius, at, hold, live::seconds());
    elements::glow_edge(canvas, frame, rect, radius, at, hold);
}

/// A hovered row's faint wash, as strong as `hold`.
fn wash(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], hold: f32) {
    let [x, y, width, height] = rect;
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect: frame.rect(x, y, width, height),
            radius: ROW_RADIUS * frame.s,
            color: color::alpha(color::holo(), 0.05 * hold),
        },
    );
}

/// A press [`begin_press`] began: where, how far its light has faded (1 at once, 0 once
/// gone) and whether it pushed a scale to undo.
pub(crate) struct Pressed {
    at: [f32; 2],
    light: f32,
    pushed: bool,
}

/// A control at `rect` (frame pixels) answering to `token` sinking when pressed and
/// springing back ([`elements::press_scale`]): what is drawn until [`end_press`] sinks
/// with it. Off, or long after a press: nothing.
pub(crate) fn begin_press(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    token: MenuToken,
) -> Option<Pressed> {
    if !effects::enabled() {
        return None;
    }
    let [x, y, width, height] = rect;
    let window = frame.rect(x, y, width, height);
    let (at, since) = canvas.flourish.press_of(token)?;
    let pushed = elements::push_press(canvas, window, elements::press_scale(Some(since)));
    Some(Pressed {
        at: at.unwrap_or([
            window.x + window.width * 0.5,
            window.y + window.height * 0.5,
        ]),
        light: 1.0 - (since / elements::RIPPLE_MS).clamp(0.0, 1.0),
        pushed,
    })
}

/// End what [`begin_press`] began for the control at `rect` (corners of `radius`): its
/// edge lit round where it was pressed, fading as it springs back.
pub(crate) fn end_press(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    began: Option<Pressed>,
) {
    let Some(pressed) = began else {
        return;
    };
    elements::glow_edge(canvas, frame, rect, radius, pressed.at, pressed.light);
    effects::pop_tilt(canvas, pressed.pushed);
}

/// The pointer's light on a control at `rect` (frame pixels, corners of `radius`)
/// answering to `token`: its edge lit nearest the pointer, eased in and out. Nothing
/// while off.
pub(crate) fn edge(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    token: MenuToken,
    over: bool,
) {
    if !effects::enabled() {
        return;
    }
    let over = over && !live::keys();
    let hold = canvas.flourish.hold(token, over);
    if hold <= 0.0 {
        return;
    }
    let [x, y, width, height] = rect;
    let area = frame.rect(x, y, width, height);
    let at = live::pointer()
        .filter(|_| over)
        .unwrap_or([area.x + area.width * 0.5, area.y]);
    elements::glow_edge(canvas, frame, rect, radius, at, hold);
}

/// The keyboard's row or control at `rect` (frame pixels, corners of `radius`): a light
/// running round its edge once the keys moved last ([`effects::moving_border`]).
/// Nothing while the pointer moved last; off, nothing (the band already marks it).
pub(crate) fn keys_border(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], radius: f32) {
    if effects::enabled() && live::keys() {
        effects::moving_border(canvas, frame, rect, radius, live::seconds());
    }
}

/// The visible letters of a name with `^<digit>` colour codes: each with where it
/// starts in the name.
fn letters(value: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut code = false;
    value.char_indices().filter(move |(at, letter)| {
        if code {
            code = false;
            return false;
        }
        if *letter == '^' && value.as_bytes().get(at + 1).is_some_and(u8::is_ascii_digit) {
            code = true;
            return false;
        }
        true
    })
}

/// How many letters show in `value`, its colour codes left out.
pub(crate) fn letter_count(value: &str) -> usize {
    letters(value).count()
}

/// The letters of `value` from the `from`th on, each a changing glyph (spaces kept):
/// a name's unsettled end, written without allocating.
struct Scrambled<'a> {
    value: &'a str,
    from: usize,
    tick: u64,
}

/// What an unsettled letter shows, as the kit's decrypt.
const GLYPHS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ0123456789#%&*+=<>/";

impl fmt::Display for Scrambled<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        use fmt::Write as _;
        for (index, (_, letter)) in letters(self.value).enumerate().skip(self.from) {
            if letter == ' ' {
                out.write_char(' ')?;
            } else {
                let mut x = (index as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    ^ self.tick.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
                x ^= x >> 29;
                x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
                x ^= x >> 32;
                out.write_char(char::from(GLYPHS[(x % GLYPHS.len() as u64) as usize]))?;
            }
        }
        Ok(())
    }
}

/// How the [`decrypt`] of a name draws: its family's size, weight and base colour, and
/// the colour code it goes on in (a wrapped name's second line).
pub(crate) struct Look<'a> {
    pub(crate) size: f32,
    pub(crate) colour: Color,
    pub(crate) carried: &'a str,
}

/// `value` (a name with its colour codes) in the display family's semibold at
/// `look.size`, from the left of `rect` (frame pixels), resolving letter by letter as the
/// kit's decrypt ([`elements::decrypt`]) does, `millis` after it began, its first `skip`
/// letters already counted (a second line goes on after the first): the settled letters
/// in their colours, the rest changing glyphs in the theme's gold. Off, or once done,
/// the name as it is.
pub(crate) fn decrypt(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    value: &str,
    rect: [f32; 4],
    look: &Look<'_>,
    skip: usize,
    millis: u64,
) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let settled = elements::decrypt_settled(millis).saturating_sub(skip);
    let draw = |canvas: &mut MenuCanvas, shown: &str, left: f32, colour: Color| {
        text(
            canvas,
            TextFamily::Display,
            format_args!("{}{shown}", look.carried),
            frame.rect(left, y, width - (left - x), height),
            look.size * s,
            colour,
            FontWeight::Semibold,
            TextAlign::Start,
        );
    };
    let cut = letters(value).nth(settled).map(|(at, _)| at);
    let (Some(cut), true) = (cut, effects::enabled()) else {
        draw(canvas, value, x, look.colour);
        return;
    };
    let done = &value[..cut];
    let k = crate::text::style::current().scale.max(0.5);
    let mut letter = [0_u8; 4];
    let done_width: f32 = letters(done)
        .map(|(_, c)| crate::text::display_width(c.encode_utf8(&mut letter), look.size))
        .sum::<f32>()
        * k;
    if settled > 0 {
        draw(canvas, done, x, look.colour);
    }
    let scrambled = Scrambled {
        value,
        from: settled,
        tick: millis / elements::DECRYPT_STAGGER_MS,
    };
    text(
        canvas,
        TextFamily::Display,
        format_args!("{scrambled}"),
        frame.rect(x + done_width, y, (width - done_width).max(0.0), height),
        look.size * s,
        color::alpha(color::gold(), 0.8),
        FontWeight::Semibold,
        TextAlign::Start,
    );
}

/// A number following its value: each change counts to the new one from what showed,
/// up or down, easing out over the kit's ticker time ([`elements::TICKER_MS`]), and the
/// number stays lit a moment after. The first value shows at once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Follow {
    last: Option<i64>,
    count: Option<elements::Ticker>,
}

impl Follow {
    /// Follow `value` at `millis` (menu time): the value to show, and how lit it is (0 to
    /// 1) while it counts and a moment after. Off, the value at once, unlit.
    pub(crate) fn follow(&mut self, value: i64, millis: u64) -> (i64, f32) {
        self.follow_as(value, millis, effects::enabled())
    }

    /// [`Self::follow`] with the effects `on` or not.
    fn follow_as(&mut self, value: i64, millis: u64, on: bool) -> (i64, f32) {
        if self.last.is_some_and(|last| last != value) {
            let from = self
                .count
                .map_or(self.last.unwrap_or(value), |count| count.value(millis));
            self.count = Some(elements::Ticker {
                from,
                to: value,
                start: millis,
            });
        }
        self.last = Some(value);
        let Some(count) = self.count.filter(|_| on) else {
            self.count = None;
            return (value, 0.0);
        };
        let after = millis.saturating_sub(count.start);
        let total = u64::from(elements::TICKER_MS + FLASH_AFTER_MS);
        if after >= total {
            self.count = None;
            return (value, 0.0);
        }
        let lit = 1.0
            - Tween::new(
                0.0,
                1.0,
                u64::from(elements::TICKER_MS),
                FLASH_AFTER_MS,
                Easing::EaseOutCubic,
            )
            .sample(after);
        (count.value(millis), lit)
    }

    /// Forget the value: the next one shows at once (another server's numbers).
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}

/// `colour` lit towards the theme's bright gold as far as `lit` (0 to 1): a number that
/// just changed.
pub(crate) fn lit_colour(colour: Color, lit: f32) -> Color {
    let gold = color::gold_bright();
    let t = lit.clamp(0.0, 1.0);
    Color::new(
        colour.r + (gold.r - colour.r) * t,
        colour.g + (gold.g - colour.g) * t,
        colour.b + (gold.b - colour.b) * t,
        colour.a,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Colour codes are not letters; a lone `^` is.
    #[test]
    fn colour_codes_are_left_out_of_the_letters() {
        assert_eq!(letter_count("^4JoF ^7FFA"), 7);
        assert_eq!(letter_count("a^b"), 3);
        let starts: Vec<usize> = letters("^1Si").map(|(at, _)| at).collect();
        assert_eq!(starts, [2, 3]);
        let scrambled = Scrambled {
            value: "^4Jo F",
            from: 1,
            tick: 3,
        }
        .to_string();
        assert_eq!(scrambled.chars().count(), 3);
        assert_eq!(scrambled.chars().nth(1), Some(' '));
    }

    /// A number counts both ways from what showed, then rests unlit; the first value and
    /// any while off show at once.
    #[test]
    fn a_number_counts_to_each_new_value_both_ways() {
        let mut follow = Follow::default();
        assert_eq!(follow.follow_as(10, 0, true), (10, 0.0));
        let (shown, lit) = follow.follow_as(20, 1_000, true);
        assert_eq!(shown, 10);
        assert_eq!(lit, 1.0);
        let (middle, _) = follow.follow_as(20, 1_300, true);
        assert!(middle > 10 && middle < 20, "{middle}");
        let (down, _) = follow.follow_as(5, 1_400, true);
        assert_eq!(down, middle);
        let end = 1_400 + u64::from(elements::TICKER_MS + FLASH_AFTER_MS);
        assert_eq!(follow.follow_as(5, end, true), (5, 0.0));
        assert_eq!(follow.follow_as(9, end + 10, false), (9, 0.0));
    }
}
