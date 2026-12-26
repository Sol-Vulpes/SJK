//! The SJK UI's flourishes (`ui_effects`, `docs/sjk-ui.md`, "Effects"): small touches a
//! screen may lay over one of its fixed areas, each cheap per frame and each with a still
//! fallback when the setting is off.
//!
//! - [`lamp`]: a bright line over a title and a soft cone of light falling from it.
//! - [`meteors`]: a few thin streaks crossing an area over faint still stars.
//! - [`spotlight`]: a soft light under the pointer over a tile, its edge lit near it.
//! - [`moving_border`]: a light running round a button's edge.
//! - [`reveal`]: a title appearing word by word, each fading in as it rises into place.
//! - [`sparkles`]: small stars twinkling across an area.
//! - [`push_tilt`] and [`pop_tilt`]: a tile leaning towards the pointer, in perspective.
//!
//! The lamp, meteors, spotlight, moving border and sparkles are one
//! [`DrawCommand::Effect`] each, shaded per pixel by the renderer (`ui_shapes.wgsl`); the
//! reveal is text runs whose colour a [`Tween`] fades; the tilt maps the tile's corners
//! ([`DrawCommand::PushTransform`]). None draws a pass, a texture or a blur of its own.
//!
//! The gallery's second page's elements (a glowing edge, a shimmer, a decrypt, a ticker,
//! flip words, focus cards, a dock and a press with its ripple) are in [`elements`]; the
//! main page's snow around Christmas in [`snow`].

use super::{Frame, color, text};
use crate::menu_widgets::{MenuCanvas, TextFamily};
use sjk_ui::{Color, DrawCommand, Easing, Effect, EffectKind, FontWeight, Rect, TextAlign, Tween};
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) mod elements;
pub(crate) mod live;
pub(crate) mod snow;

/// The setting that turns the flourishes on or off.
pub(crate) const CVAR: &str = "ui_effects";

/// Live `ui_effects`.
static ENABLED: AtomicBool = AtomicBool::new(true);

/// The effects' clock wraps after this many seconds, so their motion keeps its precision
/// on a page left open.
const CLOCK: f32 = 3_600.0;

/// The reveal: milliseconds between two words starting, and one word's fade.
pub(crate) const REVEAL_STAGGER_MS: u32 = 160;
pub(crate) const REVEAL_MS: u32 = 420;
/// How far under its place a word starts, a share of the text's size.
const REVEAL_RISE: f32 = 0.22;

/// Register `ui_effects` (default 1, archived, live).
pub(crate) fn register(cvars: &mut sjk_shell::CvarRegistry) -> Result<(), sjk_shell::CvarError> {
    cvars.register(sjk_shell::CvarDefinition::new(
        CVAR,
        1_i64,
        sjk_shell::CvarFlags::ARCHIVE,
        "SJK UI flourishes: a lamp over titles, a spotlight and glowing edges under the \
         pointer, a light round the focused button, shimmers, titles fading in or \
         resolving, counting numbers, tiles leaning to the pointer and other touches; \
         0 keeps them still",
    ))?;
    let on = |value: &sjk_shell::CvarValue| !matches!(value, sjk_shell::CvarValue::Integer(0));
    ENABLED.store(
        on(&cvars.get(CVAR).expect("registered").value),
        Ordering::Relaxed,
    );
    cvars.on_change(CVAR, move |change| {
        ENABLED.store(on(&change.current), Ordering::Relaxed)
    })
}

/// The effects gallery's own switch (Space there): every flourish still while it shows,
/// to compare, without touching the setting.
static HELD_STILL: AtomicBool = AtomicBool::new(false);

/// Whether the flourishes draw (`ui_effects`, unless the gallery holds them still). Over
/// a match with Tactical mode on (any level) they keep still too: a player who asked for
/// nothing extra over the game gets the menus' still look there.
pub(crate) fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
        && !HELD_STILL.load(Ordering::Relaxed)
        && !(live::over_play() && crate::tactical::level() >= crate::tactical::Level::Minimal)
}

/// Whether `ui_effects` is on, whatever the gallery holds.
pub(crate) fn setting_on() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Hold every flourish still (the gallery's comparison), or let them move again.
pub(crate) fn hold_still(still: bool) {
    HELD_STILL.store(still, Ordering::Relaxed);
}

fn rgb(colour: Color) -> [f32; 3] {
    [colour.r, colour.g, colour.b]
}

fn push(canvas: &mut MenuCanvas, command: DrawCommand) {
    let _ = canvas.draw_list_mut().push(command);
}

fn effect(kind: EffectKind, seconds: f32, colour: Color) -> Effect {
    Effect {
        kind,
        time: seconds.rem_euclid(CLOCK),
        colour: rgb(colour),
        radius: 0.0,
        focus: [0.0; 2],
        amount: 1.0,
        alpha: colour.a,
    }
}

/// The lamp over `rect` (frame pixels): its line `line_y` frame pixels under the area's
/// top, `half_width` each side of the middle, in the theme's gold, opening out over its
/// first second (`seconds` from when the screen opened). Off: the line alone, still.
pub(crate) fn lamp(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    line_y: f32,
    half_width: f32,
    seconds: f32,
) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    if !enabled() {
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect: frame.rect(
                    x + width * 0.5 - half_width,
                    y + line_y - 1.0,
                    half_width * 2.0,
                    2.0,
                ),
                radius: s,
                color: color::gold_bright(),
            },
        );
        return;
    }
    let mut lamp = effect(EffectKind::Lamp, seconds, color::gold());
    lamp.focus = [line_y * s, half_width * s];
    push(
        canvas,
        DrawCommand::Effect {
            rect: frame.rect(x, y, width, height),
            effect: lamp,
        },
    );
}

/// Meteors crossing `rect` (frame pixels) in the theme's gold; nothing while off.
pub(crate) fn meteors(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], seconds: f32) {
    if !enabled() {
        return;
    }
    let [x, y, width, height] = rect;
    push(
        canvas,
        DrawCommand::Effect {
            rect: frame.rect(x, y, width, height),
            effect: effect(EffectKind::Meteors, seconds, color::gold_bright()),
        },
    );
}

/// Sparkles twinkling across `rect` (frame pixels) in the theme's bright gold; nothing
/// while off.
pub(crate) fn sparkles(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], seconds: f32) {
    if !enabled() {
        return;
    }
    let [x, y, width, height] = rect;
    push(
        canvas,
        DrawCommand::Effect {
            rect: frame.rect(x, y, width, height),
            effect: effect(EffectKind::Sparkles, seconds, color::gold_bright()),
        },
    );
}

/// The spotlight over the tile at `rect` (frame pixels, corners of `radius`), centred on
/// `light` (window pixels) as strongly as `hold` (0 to 1, eased by the caller); nothing
/// while off.
pub(crate) fn spotlight(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    light: [f32; 2],
    hold: f32,
    seconds: f32,
) {
    if !enabled() || hold <= 0.0 {
        return;
    }
    let [x, y, width, height] = rect;
    let area = frame.rect(x, y, width, height);
    let mut spot = effect(EffectKind::Spotlight, seconds, color::gold());
    spot.radius = radius * frame.s;
    spot.focus = [light[0] - area.x, light[1] - area.y];
    spot.amount = hold.clamp(0.0, 1.0);
    push(
        canvas,
        DrawCommand::Effect {
            rect: area,
            effect: spot,
        },
    );
}

/// A light running round the edge of `rect` (frame pixels, corners of `radius`), for the
/// focused button; off, the edge in gold, still.
pub(crate) fn moving_border(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    seconds: f32,
) {
    let [x, y, width, height] = rect;
    let area = frame.rect(x, y, width, height);
    if !enabled() {
        push(
            canvas,
            DrawCommand::Border {
                rect: area,
                radius: radius * frame.s,
                width: 1.5 * frame.s,
                color: color::gold(),
            },
        );
        return;
    }
    let mut border = effect(EffectKind::MovingBorder, seconds, color::gold());
    border.radius = radius * frame.s;
    push(
        canvas,
        DrawCommand::Effect {
            rect: area,
            effect: border,
        },
    );
}

/// How far word `index` of a reveal has come in at `millis` after it began: 0 unseen to
/// 1 in place.
pub(crate) fn reveal_progress(index: usize, millis: u64) -> f32 {
    let start = index as u64 * u64::from(REVEAL_STAGGER_MS);
    Tween::new(0.0, 1.0, start, REVEAL_MS, Easing::EaseOutCubic).sample(millis)
}

/// How long a reveal of `words` words takes, milliseconds.
pub(crate) fn reveal_length(words: usize) -> u64 {
    words.saturating_sub(1) as u64 * u64::from(REVEAL_STAGGER_MS) + u64::from(REVEAL_MS)
}

/// `value` in the display family at `size` over `rect` (both frame pixels, centred
/// across it), appearing word by word from `millis` after it began: each word fades in
/// as it rises a little into place, one after another. Off, or once done, it is plain
/// text.
#[allow(clippy::too_many_arguments)]
pub(crate) fn reveal(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    value: &str,
    rect: [f32; 4],
    size: f32,
    colour: Color,
    millis: u64,
) {
    reveal_in(
        canvas,
        frame,
        value,
        rect,
        (size, FontWeight::Semibold, TextAlign::Center),
        colour,
        millis,
    );
}

/// [`reveal`] in `weight`, centred across `rect` or from its left (`align`), for a title
/// that is not semibold or not centred (the main page's servers' heading).
pub(crate) fn reveal_in(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    value: &str,
    rect: [f32; 4],
    (size, weight, align): (f32, FontWeight, TextAlign),
    colour: Color,
    millis: u64,
) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let words = value.split(' ').filter(|word| !word.is_empty());
    let count = words.clone().count();
    if !enabled() || millis >= reveal_length(count) {
        text(
            canvas,
            TextFamily::Display,
            format_args!("{value}"),
            frame.rect(x, y, width, height),
            size * s,
            colour,
            weight,
            align,
        );
        return;
    }
    // Widths in the player's text scale, as the runs draw.
    let k = crate::text::style::current().scale.max(0.5);
    let measure = |word: &str| crate::text::display_width(word, size) * k;
    let space = measure(" ");
    let total = words.clone().map(measure).sum::<f32>() + space * count.saturating_sub(1) as f32;
    let mut left = if align == TextAlign::Start {
        x
    } else {
        x + (width - total) * 0.5
    };
    for (index, word) in words.enumerate() {
        let word_width = measure(word);
        let shown = reveal_progress(index, millis);
        if shown > 0.0 {
            let rise = (1.0 - shown) * size * REVEAL_RISE;
            text(
                canvas,
                TextFamily::Display,
                format_args!("{word}"),
                // A little wider than the word, so its last letter is never clipped.
                frame.rect(left, y + rise, word_width + size, height),
                size * s,
                color::alpha(colour, colour.a * shown),
                weight,
                TextAlign::Start,
            );
        }
        left += word_width + space;
    }
}

/// Lean what is drawn next, the tile at `rect` (window pixels), towards the pointer as
/// `hover` holds it, in perspective (the Collection cards' tilt,
/// [`crate::cards::look::tilt_matrix`]); returns whether it pushed a transform, to give
/// to [`pop_tilt`]. Off, or with nothing held, the tile stays flat.
pub(crate) fn push_tilt(
    canvas: &mut MenuCanvas,
    rect: Rect,
    hover: Option<crate::tile_shine::Hover>,
) -> bool {
    let Some(hover) = hover.filter(|hover| enabled() && hover.hold > 0.0) else {
        return false;
    };
    let centre = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    push(
        canvas,
        DrawCommand::PushTransform(crate::cards::look::tilt_matrix(centre, rect.height, hover)),
    );
    true
}

/// End a tilt [`push_tilt`] began (`pushed` is what it returned).
pub(crate) fn pop_tilt(canvas: &mut MenuCanvas, pushed: bool) {
    if pushed {
        push(canvas, DrawCommand::PopTransform);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words come in one after another, each in its own time, all in place at the
    /// reveal's end.
    #[test]
    fn the_reveal_brings_the_words_in_one_after_another() {
        assert_eq!(reveal_progress(0, 0), 0.0);
        assert!(reveal_progress(0, 200) > reveal_progress(1, 200));
        assert_eq!(reveal_progress(1, 100), 0.0);
        let end = reveal_length(5);
        for index in 0..5 {
            assert_eq!(reveal_progress(index, end), 1.0, "word {index}");
        }
        assert_eq!(reveal_length(1), u64::from(REVEAL_MS));
    }
}
