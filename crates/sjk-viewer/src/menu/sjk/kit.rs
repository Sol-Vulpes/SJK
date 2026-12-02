//! The SJK UI's controls, as the kit sheet of its design draws them: the focused
//! row's band, the switch, the tick box, the slider, segments, the field that
//! opens a list, the list itself, the reset arrow, the changed dot,
//! sub-headings, the search pill, the lit rail, and the pop-up card over its
//! scrim. Every position is in frame pixels ([`Frame`]); text
//! goes through [`text`] in the UI's families.

pub(crate) use super::tier_frame::{
    TierLook, TierSize, card_tier, holocron_tier, tier_frame, tier_mark, tier_mark_width, tier_step,
};
use super::{Frame, color, text};
use crate::menu_widgets::{MenuCanvas, TextFamily};
use sjk_ui::{Color, DrawCommand, FontWeight, Rect, TextAlign};

/// Height of a framed control (a field, segments, the search pill).
pub(crate) const CONTROL_HEIGHT: f32 = 38.0;
/// A switch's track.
const SWITCH: [f32; 2] = [52.0, 28.0];
/// A slider's knob and track thickness.
const KNOB: f32 = 20.0;
const TRACK: f32 = 4.0;
/// A tick box's side.
pub(crate) const TICK_BOX: f32 = 26.0;

fn push(canvas: &mut MenuCanvas, command: DrawCommand) {
    let _ = canvas.draw_list_mut().push(command);
}

/// A filled pill (radius half its height) over frame rectangle `rect`.
fn pill(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], colour: Color) {
    let [x, y, width, height] = rect;
    let rect = frame.rect(x, y, width, height);
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect,
            radius: rect.height * 0.5,
            color: colour,
        },
    );
}

/// A pill's outline over frame rectangle `rect`.
fn outline(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], colour: Color) {
    let [x, y, width, height] = rect;
    let rect = frame.rect(x, y, width, height);
    push(
        canvas,
        DrawCommand::Border {
            rect,
            radius: rect.height * 0.5,
            width: 1.5 * frame.s,
            color: colour,
        },
    );
}

/// A control's outline colour: white while focused, holo otherwise.
fn edge(focused: bool) -> Color {
    if focused {
        Color::new(1.0, 1.0, 1.0, 0.7)
    } else {
        color::alpha(color::holo(), 0.4)
    }
}

/// The focused row's band over `rect` (frame pixels), with its gold bar.
pub(crate) fn band(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4]) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect: frame.rect(x, y, width, height),
            radius: 10.0 * s,
            color: color::alpha(color::holo(), 0.09),
        },
    );
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect: frame.rect(x, y + height * 0.2, 4.0, height * 0.6),
            radius: 2.0 * s,
            color: color::gold_bright(),
        },
    );
}

/// Darkness over the whole window under a pop-up card, deep enough that the
/// card reads as the one thing on screen while the map still shows round it.
pub(crate) fn scrim(canvas: &mut MenuCanvas, viewport: [f32; 2]) {
    push(
        canvas,
        DrawCommand::SolidRect {
            rect: Rect::new(0.0, 0.0, viewport[0], viewport[1]),
            color: color::alpha(color::space(), 0.78),
        },
    );
}

/// A pop-up card over `rect` (frame pixels): its drop shadow, acrylic glass (the game
/// blurred behind it under most of the glass's tint, [`color::acrylic::CARD`]) and an
/// amber edge. Text draws over every shape, so whatever the card covers must be left out
/// by its screen.
pub(crate) fn card(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4]) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect: frame.rect(x + 4.0, y + 10.0, width, height),
            radius: 18.0 * s,
            color: color::alpha(color::space(), 0.6),
        },
    );
    push(
        canvas,
        DrawCommand::Backdrop {
            rect: frame.rect(x, y, width, height),
            radius: 18.0 * s,
            tint: color::alpha(color::glass(), color::acrylic::CARD),
        },
    );
    push(
        canvas,
        DrawCommand::Border {
            rect: frame.rect(x, y, width, height),
            radius: 18.0 * s,
            width: 1.5 * s,
            color: color::alpha(color::holo(), 0.45),
        },
    );
}

/// A tick box whose left edge is `x`, centred on `y`: an outlined square, gold
/// with a dark tick when `ticked`, ringed while `focused`. Returns its right
/// edge.
pub(crate) fn tick(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    x: f32,
    y: f32,
    ticked: bool,
    focused: bool,
) -> f32 {
    let size = TICK_BOX;
    let s = frame.s;
    let rect = frame.rect(x, y - size * 0.5, size, size);
    if ticked {
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect,
                radius: 6.0 * s,
                color: color::gold(),
            },
        );
        // The tick, a short stroke down then a long one up, laid as
        // overlapping dots along its two strokes.
        let ink = Color::new(0.078, 0.063, 0.02, 1.0);
        let corner = [x + size * 0.42, y + size * 0.24];
        let strokes = [
            ([x + size * 0.2, y - size * 0.02], corner),
            (corner, [x + size * 0.8, y - size * 0.26]),
        ];
        let dot = 3.6;
        for (from, to) in strokes {
            let steps = ((to[0] - from[0]).hypot(to[1] - from[1]) / 0.8).ceil() as usize;
            for step in 0..=steps {
                let t = step as f32 / steps as f32;
                let [cx, cy] = [
                    from[0] + (to[0] - from[0]) * t,
                    from[1] + (to[1] - from[1]) * t,
                ];
                pill(
                    canvas,
                    frame,
                    [cx - dot * 0.5, cy - dot * 0.5, dot, dot],
                    ink,
                );
            }
        }
    } else {
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect,
                radius: 6.0 * s,
                color: color::alpha(color::space(), 0.85),
            },
        );
        push(
            canvas,
            DrawCommand::Border {
                rect,
                radius: 6.0 * s,
                width: 1.5 * s,
                color: color::alpha(color::holo(), 0.7),
            },
        );
    }
    if focused {
        push(
            canvas,
            DrawCommand::Border {
                rect: frame.rect(x - 4.0, y - size * 0.5 - 4.0, size + 8.0, size + 8.0),
                radius: 9.0 * s,
                width: 1.5 * s,
                color: edge(true),
            },
        );
    }
    x + size
}

/// A switch ending at `right`, centred on `y`: a pill, gold with its knob right
/// when on, dark with its knob left when off, then On or Off after it. Returns
/// its left edge.
pub(crate) fn switch(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    right: f32,
    y: f32,
    on: bool,
    focused: bool,
) -> f32 {
    let label_width = 34.0;
    let x = right - label_width - 12.0 - SWITCH[0];
    let track = [x, y - SWITCH[1] * 0.5, SWITCH[0], SWITCH[1]];
    if on {
        pill(canvas, frame, track, color::gold());
    } else {
        pill(canvas, frame, track, color::alpha(color::space(), 0.85));
        outline(canvas, frame, track, color::alpha(color::holo(), 0.45));
    }
    if focused {
        let [tx, ty, tw, th] = track;
        outline(
            canvas,
            frame,
            [tx - 3.0, ty - 3.0, tw + 6.0, th + 6.0],
            edge(true),
        );
    }
    let knob = if on {
        x + SWITCH[0] - 4.0 - KNOB
    } else {
        x + 4.0
    };
    pill(
        canvas,
        frame,
        [knob, y - KNOB * 0.5, KNOB, KNOB],
        if on {
            Color::new(1.0, 1.0, 1.0, 1.0)
        } else {
            color::muted()
        },
    );
    text(
        canvas,
        TextFamily::Body,
        format_args!("{}", if on { "On" } else { "Off" }),
        frame.rect(right - label_width, y - 12.0, label_width, 24.0),
        17.0 * frame.s,
        if on || focused {
            color::text()
        } else {
            color::muted()
        },
        FontWeight::Regular,
        TextAlign::End,
    );
    x
}

/// A slider's track from `x`, `width` long, centred on `y`, filled gold up to
/// `ratio`, its round knob ringed while `focused`.
pub(crate) fn slider(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    x: f32,
    y: f32,
    width: f32,
    ratio: f32,
    focused: bool,
) {
    let ratio = ratio.clamp(0.0, 1.0);
    pill(
        canvas,
        frame,
        [x, y - TRACK * 0.5, width, TRACK],
        color::alpha(color::holo(), 0.22),
    );
    if ratio > 0.0 {
        pill(
            canvas,
            frame,
            [x, y - TRACK * 0.5, width * ratio, TRACK],
            color::gold(),
        );
    }
    let knob = x + width * ratio;
    if focused {
        pill(
            canvas,
            frame,
            [
                knob - KNOB * 0.5 - 5.0,
                y - KNOB * 0.5 - 5.0,
                KNOB + 10.0,
                KNOB + 10.0,
            ],
            color::alpha(color::gold(), 0.35),
        );
    }
    pill(
        canvas,
        frame,
        [knob - KNOB * 0.5, y - KNOB * 0.5, KNOB, KNOB],
        color::text(),
    );
}

/// The mark of a slider's default on its track (see [`slider`], drawn after this
/// so its knob covers the mark when the value is the default): a short tick across
/// the track at `ratio`, so the player sees where stock is and how far they are
/// from it.
pub(crate) fn slider_mark(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    x: f32,
    y: f32,
    width: f32,
    ratio: f32,
) {
    const TICK: [f32; 2] = [3.0, 14.0];
    let at = x + width * ratio.clamp(0.0, 1.0);
    pill(
        canvas,
        frame,
        [at - TICK[0] * 0.5, y - TICK[1] * 0.5, TICK[0], TICK[1]],
        color::alpha(color::holo(), 0.55),
    );
}

/// A colour swatch: a disc of `colour` centred on (`x`, `y`) in a thin ring of the
/// line-work, as the Settings theme rows show the colour their slider gives.
pub(crate) fn swatch(canvas: &mut MenuCanvas, frame: &Frame, x: f32, y: f32, colour: Color) {
    const SIDE: f32 = 24.0;
    const RING: f32 = 2.0;
    let outer = SIDE + 2.0 * RING;
    pill(
        canvas,
        frame,
        [x - outer * 0.5, y - outer * 0.5, outer, outer],
        color::alpha(color::holo(), 0.5),
    );
    pill(
        canvas,
        frame,
        [x - SIDE * 0.5, y - SIDE * 0.5, SIDE, SIDE],
        color::alpha(colour, 1.0),
    );
}

/// The width a segment of `label` takes: Rajdhani SemiBold at 18 is about 8.6
/// pixels a character, with padding either side.
fn segment_width(label: &str) -> f32 {
    32.0 + 8.6 * label.chars().count() as f32
}

/// The width of [`segments`] showing `labels`.
pub(crate) fn segments_width(labels: &[&str]) -> f32 {
    labels.iter().map(|label| segment_width(label)).sum::<f32>() + 6.0
}

/// Segments ending at `right`, centred on `y`: every choice side by side in
/// one pill, the one in use filled gold; choice `i` answers to
/// `token_base + i`. `labels` are shown in sentence case.
#[allow(clippy::too_many_arguments)]
pub(crate) fn segments(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    right: f32,
    y: f32,
    labels: &[&str],
    current: usize,
    focused: bool,
    token_base: u16,
) {
    let inset = 3.0;
    let total: f32 = labels.iter().map(|label| segment_width(label)).sum::<f32>() + inset * 2.0;
    let mut x = right - total;
    let top = y - CONTROL_HEIGHT * 0.5;
    outline(
        canvas,
        frame,
        [x, top, total, CONTROL_HEIGHT],
        edge(focused),
    );
    x += inset;
    for (index, label) in labels.iter().enumerate() {
        let width = segment_width(label);
        let token = token_base + index as u16;
        let segment = [x, top + inset, width, CONTROL_HEIGHT - inset * 2.0];
        let hovered = canvas.token_hovered(token);
        if index == current {
            pill(canvas, frame, segment, color::gold());
        } else if hovered {
            pill(canvas, frame, segment, color::alpha(color::holo(), 0.16));
        }
        let colour = match (index == current, hovered) {
            (true, _) => Color::new(0.078, 0.063, 0.02, 1.0),
            (false, true) => color::text(),
            (false, false) => color::muted(),
        };
        text(
            canvas,
            TextFamily::Display,
            format_args!("{}", crate::menu::classic::view::Sentence(label)),
            frame.rect(x, y - 13.0, width, 26.0),
            20.0 * frame.s,
            colour,
            FontWeight::Regular,
            TextAlign::Center,
        );
        let [sx, sy, sw, sh] = segment;
        canvas.hit_region(token, frame.rect(sx, sy, sw, sh));
        x += width;
    }
}

/// A field over `rect` showing `value`, with a chevron when it opens a list
/// (`caret`), outlined white while focused.
pub(crate) fn field(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    value: std::fmt::Arguments<'_>,
    focused: bool,
    caret: bool,
) {
    let [x, y, width, height] = rect;
    pill(canvas, frame, rect, color::alpha(color::space(), 0.6));
    outline(canvas, frame, rect, edge(focused));
    if focused && !caret && crate::text_entry::selection_shown() {
        // Ctrl+A: the field's text is selected.
        let _ = canvas.draw_list_mut().push(DrawCommand::SolidRect {
            rect: frame.rect(x + 10.0, y + 6.0, width - 20.0, height - 12.0),
            color: color::alpha(color::holo(), 0.32),
        });
    }
    text(
        canvas,
        TextFamily::Body,
        value,
        frame.rect(
            x + 16.0,
            y + (height - 24.0) * 0.5,
            width - if caret { 44.0 } else { 28.0 },
            24.0,
        ),
        17.0 * frame.s,
        if focused {
            color::text()
        } else {
            color::alpha(color::text(), 0.9)
        },
        FontWeight::Regular,
        TextAlign::Start,
    );
    if caret {
        chevron(
            canvas,
            frame,
            x + width - 22.0,
            y + height * 0.5,
            if focused {
                color::text()
            } else {
                color::muted()
            },
        );
    }
}

/// A small downward caret centred on (`x`, `y`): the lower quarter of a ring,
/// one stroke with round ends.
fn chevron(canvas: &mut MenuCanvas, frame: &Frame, x: f32, y: f32, colour: Color) {
    caret(canvas, frame, x, y, std::f32::consts::FRAC_PI_2, colour);
}

/// A small caret centred on (`x`, `y`) pointing at angle `towards` (radians,
/// clockwise from right on screen: 0 right, π/2 down, π left): a quarter of a
/// ring bulging that way.
fn caret(canvas: &mut MenuCanvas, frame: &Frame, x: f32, y: f32, towards: f32, colour: Color) {
    let radius = 8.0;
    let back = radius * 0.75;
    push(
        canvas,
        DrawCommand::Arc {
            center: frame.point(x - towards.cos() * back, y - towards.sin() * back),
            radius: radius * frame.s,
            width: 2.4 * frame.s,
            start: towards - std::f32::consts::FRAC_PI_4,
            sweep: std::f32::consts::FRAC_PI_2,
            color: colour,
            knockout: None,
        },
    );
}

/// A sorted column's mark centred on (`x`, `y`): three short bars stacked
/// flush left, the longest on top while the column runs `descending` (the
/// most first) and at the bottom otherwise, as sort icons draw it.
pub(crate) fn sort_mark(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    x: f32,
    y: f32,
    descending: bool,
    colour: Color,
) {
    let widths = if descending {
        [13.0, 9.0, 5.0]
    } else {
        [5.0, 9.0, 13.0]
    };
    for (row, width) in widths.into_iter().enumerate() {
        pill(
            canvas,
            frame,
            [x - 6.5, y - 6.2 + row as f32 * 5.0, width, 2.4],
            colour,
        );
    }
}

/// A small caret pointing left (`left`) or right centred on (`x`, `y`), as a
/// cycler's ends are.
pub(crate) fn caret_mark(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    x: f32,
    y: f32,
    left: bool,
    colour: Color,
) {
    // The guillemet reads as an arrow where an arc reads as a bracket.
    text(
        canvas,
        TextFamily::Display,
        format_args!("{}", if left { '\u{2039}' } else { '\u{203a}' }),
        frame.rect(x - 14.0, y - 25.0, 28.0, 44.0),
        42.0 * frame.s,
        colour,
        FontWeight::Semibold,
        TextAlign::Center,
    );
}

/// A value stepped with Left and Right over `rect`: its outline, a caret at
/// each end and the value between them, after a colour `swatch` when given.
/// A click on its left half steps back, on its right half on.
pub(crate) fn cycler(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    value: std::fmt::Arguments<'_>,
    swatch: Option<Color>,
    focused: bool,
) {
    let [x, y, width, height] = rect;
    pill(canvas, frame, rect, color::alpha(color::space(), 0.6));
    outline(canvas, frame, rect, edge(focused));
    let middle = y + height * 0.5;
    let tint = if focused {
        color::text()
    } else {
        color::muted()
    };
    caret_mark(canvas, frame, x + 20.0, middle, true, tint);
    caret_mark(canvas, frame, x + width - 20.0, middle, false, tint);
    let mut left = x + 38.0;
    if let Some(swatch) = swatch {
        pill(canvas, frame, [left, middle - 7.0, 14.0, 14.0], swatch);
        left += 20.0;
    }
    text(
        canvas,
        TextFamily::Body,
        value,
        frame.rect(left, middle - 12.0, x + width - 38.0 - left, 24.0),
        17.0 * frame.s,
        if focused {
            color::text()
        } else {
            color::alpha(color::text(), 0.9)
        },
        FontWeight::Regular,
        TextAlign::Center,
    );
}

/// Colour chips across `rect`, one circle centred in each equal share of it
/// (so a click's share is its chip), the `active` one ringed gold. A chip with a
/// non-empty entry in `labels` carries that word (the saber page's custom chip says
/// "RGB"), dark on a light chip and light on a dark one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn chips(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    colours: &[Color],
    labels: &[&str],
    active: usize,
    focused: bool,
) {
    let [x, y, width, height] = rect;
    let share = width / colours.len().max(1) as f32;
    let middle = y + height * 0.5;
    let size = (share - 10.0).min(height - 8.0).min(26.0);
    for (index, colour) in colours.iter().enumerate() {
        let centre = x + share * (index as f32 + 0.5);
        if index == active {
            let ring = size + 10.0;
            pill(
                canvas,
                frame,
                [centre - ring * 0.5, middle - ring * 0.5, ring, ring],
                if focused {
                    color::gold_bright()
                } else {
                    color::gold()
                },
            );
            let gap = size + 4.0;
            pill(
                canvas,
                frame,
                [centre - gap * 0.5, middle - gap * 0.5, gap, gap],
                color::space(),
            );
        }
        pill(
            canvas,
            frame,
            [centre - size * 0.5, middle - size * 0.5, size, size],
            *colour,
        );
        if let Some(label) = labels.get(index).filter(|label| !label.is_empty()) {
            let light = 0.2126 * colour.r + 0.7152 * colour.g + 0.0722 * colour.b > 0.5;
            text(
                canvas,
                TextFamily::Body,
                format_args!("{label}"),
                frame.rect(centre - size * 0.5, middle - size * 0.5, size, size),
                size * 0.36 * frame.s,
                if light { color::space() } else { color::text() },
                FontWeight::Semibold,
                TextAlign::Center,
            );
        }
    }
}

/// A button over `rect` answering to `token`: gold with dark text when it is
/// the screen's one main action (`primary`), outlined otherwise; dimmed and
/// inert-looking when not `enabled`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn button(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    label: &str,
    primary: bool,
    enabled: bool,
    focused: bool,
    token: u16,
) {
    let [x, y, width, height] = rect;
    let hovered = canvas.token_hovered(token);
    if primary && enabled {
        pill(
            canvas,
            frame,
            rect,
            if focused || hovered {
                color::gold_bright()
            } else {
                color::gold()
            },
        );
    } else {
        pill(
            canvas,
            frame,
            rect,
            color::alpha(
                color::holo(),
                if enabled && (focused || hovered) {
                    0.14
                } else {
                    0.05
                },
            ),
        );
        outline(
            canvas,
            frame,
            rect,
            if enabled {
                edge(focused || hovered)
            } else {
                color::alpha(color::holo(), 0.18)
            },
        );
    }
    let ink = match (primary && enabled, enabled) {
        (true, _) => Color::new(0.078, 0.063, 0.02, 1.0),
        (false, true) => color::text(),
        (false, false) => color::quiet(),
    };
    text(
        canvas,
        TextFamily::Display,
        format_args!("{label}"),
        frame.rect(x, y + (height - 26.0) * 0.5, width, 26.0),
        20.0 * frame.s,
        ink,
        FontWeight::Regular,
        TextAlign::Center,
    );
    canvas.hit_region(token, frame.rect(x, y, width, height));
}

/// `level` of `most` rank pips from (`x`, `y`) (their centre line), gold
/// filled up to the level and outlined after; dimmed when not `available`.
pub(crate) fn pips(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    x: f32,
    y: f32,
    level: u8,
    most: u8,
    available: bool,
) {
    let size = 10.0;
    for pip in 0..most {
        let left = x + f32::from(pip) * (size + 7.0);
        let rect = [left, y - size * 0.5, size, size];
        if pip < level {
            pill(
                canvas,
                frame,
                rect,
                if available {
                    color::gold_bright()
                } else {
                    color::alpha(color::gold(), 0.35)
                },
            );
        } else {
            outline(
                canvas,
                frame,
                rect,
                color::alpha(color::holo(), if available { 0.45 } else { 0.2 }),
            );
        }
    }
}

/// A list of `labels` over `rect` (frame pixels), each row `row` tall: the
/// `highlighted` one on a band, the one in use (`current`) in gold with a dot;
/// choice `i` answers to `token_base + i`. `scroll` is the first label's place
/// in the whole list and the list's length: a list longer than `labels` shows
/// a thumb on its right edge, which answers to `bar_token` for dragging.
///
/// A label that `marks` gives a colour has a mark before it (the graphics presets'
/// rating for this PC); the labels of a list with marks are indented past them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn list_marked(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    row: f32,
    labels: &[&str],
    marks: &[Option<Color>],
    highlighted: usize,
    current: usize,
    token_base: u16,
    scroll: (usize, usize),
    bar_token: u16,
) {
    let [x, y, width, height] = rect;
    // Marked lists indent their labels past the mark.
    let indent = if marks.iter().any(Option::is_some) {
        18.0
    } else {
        0.0
    };
    let s = frame.s;
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect: frame.rect(x + 3.0, y + 6.0, width, height),
            radius: 14.0 * s,
            color: color::alpha(color::space(), 0.6),
        },
    );
    push(
        canvas,
        DrawCommand::Backdrop {
            rect: frame.rect(x, y, width, height),
            radius: 14.0 * s,
            tint: color::alpha(color::glass(), color::acrylic::CARD),
        },
    );
    push(
        canvas,
        DrawCommand::Border {
            rect: frame.rect(x, y, width, height),
            radius: 14.0 * s,
            width: 1.5 * s,
            color: color::alpha(color::holo(), 0.45),
        },
    );
    for (index, label) in labels.iter().enumerate() {
        let top = y + 8.0 + index as f32 * row;
        let token = token_base + index as u16;
        let hovered = canvas.token_hovered(token);
        if index == highlighted || hovered {
            push(
                canvas,
                DrawCommand::RoundedRect {
                    rect: frame.rect(x + 6.0, top, width - 12.0, row),
                    radius: 8.0 * s,
                    color: color::alpha(color::holo(), 0.12),
                },
            );
        }
        if index == current {
            pill(
                canvas,
                frame,
                [x + width - 26.0, top + row * 0.5 - 4.0, 8.0, 8.0],
                color::gold_bright(),
            );
        }
        let colour = match (index == highlighted || hovered, index == current) {
            (true, _) => color::text(),
            (false, true) => color::gold_bright(),
            (false, false) => color::muted(),
        };
        if let Some(Some(mark)) = marks.get(index) {
            pill(
                canvas,
                frame,
                [x + 18.0, top + row * 0.5 - 5.0, 10.0, 10.0],
                *mark,
            );
        }
        text(
            canvas,
            TextFamily::Body,
            format_args!("{}", crate::menu::classic::view::Sentence(label)),
            frame.rect(
                x + 20.0 + indent,
                top + (row - 24.0) * 0.5,
                width - 56.0 - indent,
                24.0,
            ),
            17.0 * s,
            colour,
            FontWeight::Regular,
            TextAlign::Start,
        );
        canvas.hit_region(token, frame.rect(x + 6.0, top, width - 12.0, row));
    }
    let (first, total) = scroll;
    if total > labels.len() {
        // The thumb, which a press and a drag move ([`MenuCanvas::scrollbar_drag`],
        // answering to `bar_token`), as the wheel does.
        let track = frame.rect(x + width - 9.0, y + 12.0, 4.0, height - 24.0);
        canvas.scrollbar_area(bar_token, track, first, labels.len(), total);
        let (top, thumb) = crate::menu_widgets::scrollbar_thumb(track, first, labels.len(), total);
        let (top, thumb) = ((top - track.y) / s + y + 12.0, thumb / s);
        let lit = canvas.token_hovered(bar_token);
        pill(
            canvas,
            frame,
            [x + width - 9.0, top, 4.0, thumb],
            color::alpha(color::holo(), if lit { 0.85 } else { 0.5 }),
        );
    }
}

/// A gold reset arrow centred on (`x`, `y`) answering to `token`: a turning
/// stroke with a dot for its head, on a gold disc while hovered.
pub(crate) fn reset(canvas: &mut MenuCanvas, frame: &Frame, x: f32, y: f32, token: u16) {
    let s = frame.s;
    let hovered = canvas.token_hovered(token);
    let target = frame.rect(x - 16.0, y - 16.0, 32.0, 32.0);
    if hovered {
        pill(
            canvas,
            frame,
            [x - 16.0, y - 16.0, 32.0, 32.0],
            color::alpha(color::gold(), 0.22),
        );
    }
    let centre = frame.point(x, y);
    let radius = 8.0 * s;
    let start = -std::f32::consts::FRAC_PI_2;
    let sweep = std::f32::consts::PI * 1.55;
    let colour = if hovered {
        color::text()
    } else {
        color::gold_bright()
    };
    push(
        canvas,
        DrawCommand::Arc {
            center: centre,
            radius,
            width: 2.2 * s,
            start,
            sweep,
            color: colour,
            knockout: None,
        },
    );
    let end = start + sweep;
    let head = 5.0 * s;
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect: Rect::new(
                centre[0] + radius * end.cos() - head * 0.5,
                centre[1] + radius * end.sin() - head * 0.5,
                head,
                head,
            ),
            radius: head * 0.5,
            color: colour,
        },
    );
    canvas.hit_region(token, target);
}

/// [`changed_dot`]'s radius, in frame pixels.
pub(crate) const CHANGED_DOT_RADIUS: f32 = 3.5;

/// The gold dot after a label whose setting differs from its default, centred
/// on (`x`, `y`).
pub(crate) fn changed_dot(canvas: &mut MenuCanvas, frame: &Frame, x: f32, y: f32) {
    let r = CHANGED_DOT_RADIUS;
    pill(
        canvas,
        frame,
        [x - r, y - r, r * 2.0, r * 2.0],
        color::gold_bright(),
    );
}

/// The gold dot that says something waits behind a chip or a button (10/11/2026), centred
/// on `[x, y]` (frame pixels).
pub(crate) fn attention_dot(canvas: &mut MenuCanvas, frame: &Frame, [x, y]: [f32; 2]) {
    let r = 5.0;
    let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
        rect: frame.rect(x - r - 1.5, y - r - 1.5, (r + 1.5) * 2.0, (r + 1.5) * 2.0),
        radius: (r + 1.5) * frame.s,
        color: color::alpha(color::space(), 0.9),
    });
    let _ = canvas.draw_list_mut().push(DrawCommand::RoundedRect {
        rect: frame.rect(x - r, y - r, r * 2.0, r * 2.0),
        radius: r * frame.s,
        color: color::gold_bright(),
    });
}

/// A sub-heading at (`x`, `y`) with a rule after it to `x + width`.
pub(crate) fn heading(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    x: f32,
    y: f32,
    width: f32,
    label: &str,
) {
    heading_in(canvas, frame, x, y, width, label, color::holo());
}

/// [`heading`] in `colour` (its rule too, fainter).
pub(crate) fn heading_in(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    x: f32,
    y: f32,
    width: f32,
    label: &str,
    colour: Color,
) {
    // Rajdhani SemiBold at 22 is about 8.5 pixels a character.
    let label_width = 8.5 * label.chars().count() as f32 + 22.0;
    text(
        canvas,
        TextFamily::Display,
        format_args!("{label}"),
        frame.rect(x, y - 15.0, label_width + 40.0, 30.0),
        22.0 * frame.s,
        colour,
        FontWeight::Regular,
        TextAlign::Start,
    );
    let rule = x + label_width;
    if rule < x + width {
        push(
            canvas,
            DrawCommand::SolidRect {
                rect: frame.rect(rule, y, x + width - rule, 1.0),
                color: color::alpha(colour, 0.22),
            },
        );
    }
}

/// The search pill over `rect` answering to `token`: a lens, the typed
/// `query` (with a cursor while `active`) or `prompt`, and at its end how many
/// were `found` while a search is typed, or else the `/` key that opens it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn search(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    query: &str,
    active: bool,
    prompt: &str,
    found: Option<usize>,
    token: u16,
) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let hovered = canvas.token_hovered(token);
    pill(canvas, frame, rect, color::alpha(color::space(), 0.6));
    outline(canvas, frame, rect, edge(active || hovered));
    if active && !query.is_empty() && crate::text_entry::selection_shown() {
        // Ctrl+A: the typed words are selected.
        push(
            canvas,
            DrawCommand::SolidRect {
                rect: frame.rect(x + 42.0, y + 6.0, width - 160.0, height - 12.0),
                color: color::alpha(color::holo(), 0.32),
            },
        );
    }
    // The lens: a ring and a short handle of dots.
    let lens = frame.point(x + 26.0, y + height * 0.5 - 1.0);
    push(
        canvas,
        DrawCommand::Arc {
            center: lens,
            radius: 7.0 * s,
            width: 2.0 * s,
            start: 0.0,
            sweep: std::f32::consts::TAU,
            color: color::holo(),
            knockout: None,
        },
    );
    for step in 0..4 {
        let at = 6.0 + step as f32 * 1.6;
        let dot = Rect::new(
            lens[0] + at * s - 1.1 * s,
            lens[1] + at * s - 1.1 * s,
            2.2 * s,
            2.2 * s,
        );
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect: dot,
                radius: dot.width * 0.5,
                color: color::holo(),
            },
        );
    }
    let text_rect = frame.rect(x + 48.0, y + (height - 24.0) * 0.5, width - 150.0, 24.0);
    if query.is_empty() && !active {
        text(
            canvas,
            TextFamily::Body,
            format_args!("{prompt}"),
            text_rect,
            17.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Start,
        );
    } else {
        text(
            canvas,
            TextFamily::Body,
            format_args!("{query}{}", if active { "_" } else { "" }),
            text_rect,
            17.0 * s,
            color::text(),
            FontWeight::Regular,
            TextAlign::Start,
        );
    }
    if let Some(found) = found {
        text(
            canvas,
            TextFamily::Body,
            format_args!("{found} found"),
            frame.rect(x + width - 110.0, y + (height - 22.0) * 0.5, 92.0, 22.0),
            15.0 * s,
            if found == 0 {
                color::quiet()
            } else {
                color::gold_bright()
            },
            FontWeight::Regular,
            TextAlign::End,
        );
    } else if !active {
        let [cap_x, cap_y] = frame.point(x + width - 46.0, y + (height - 24.0) * 0.5);
        super::key_hint(canvas, &["/"], "", cap_x, cap_y, s);
    }
    canvas.hit_region(token, frame.rect(x, y, width, height));
}

/// The lit rail down a list of entries: a holo line at `x` from `top` to
/// `bottom`, fading at its ends, with a gold segment beside the entry centred
/// on `lit` (frame pixels), when one is lit.
pub(crate) fn rail(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    x: f32,
    top: f32,
    bottom: f32,
    lit: Option<f32>,
) {
    let height = bottom - top;
    let line = color::alpha(color::holo(), 0.5);
    let clear = color::alpha(color::holo(), 0.0);
    super::fade(canvas, frame.rect(x, top, 2.0, height * 0.08), clear, line);
    push(
        canvas,
        DrawCommand::SolidRect {
            rect: frame.rect(x, top + height * 0.08, 2.0, height * 0.84),
            color: line,
        },
    );
    super::fade(
        canvas,
        frame.rect(x, top + height * 0.92, 2.0, height * 0.08),
        line,
        clear,
    );
    if let Some(y) = lit {
        pill(
            canvas,
            frame,
            [x - 3.0, y - 20.0, 8.0, 40.0],
            color::gold_bright(),
        );
    }
}

/// The SJK UI's letters on average as a share of their size, to fit a scrim to text
/// before it is drawn: Rajdhani's (the display family) and Exo 2's (the body).
pub(crate) const DISPLAY_LETTER: f32 = 0.47;
pub(crate) const BODY_LETTER: f32 = 0.52;

/// How far a scrim's shade falls off past what it darkens, and the room it keeps
/// round it at full strength, in frame pixels.
const SCRIM_FEATHER: f32 = 150.0;
const SCRIM_MARGIN: f32 = 30.0;
/// The scrims' strength (the deep space colour's alpha) behind content.
const SCRIM_ALPHA: f32 = 0.8;
/// How quickly a scrim follows its content, per second (about a fifth of a second).
const SCRIM_EASE: f32 = 12.0;

/// One block's shade: its frame rectangle and how strong it is (0 to 1).
#[derive(Clone, Copy, Debug, Default)]
struct Shade {
    rect: [f32; 4],
    alpha: f32,
}

/// The darkness an SJK page keeps behind its content over a live backdrop (the main
/// page's, the Esc menu's): one soft-edged shade fitted to each block of content and
/// growing and shrinking with it, the rest of the screen left clear. A block that
/// comes or goes fades, one that changes size eases. Kept from frame to frame.
#[derive(Debug, Default)]
pub(crate) struct Scrims {
    shades: Vec<Shade>,
    last: Option<f64>,
}

impl Scrims {
    /// Darken behind `blocks` at menu time `seconds`: frame rectangles `[x, y, width,
    /// height]` of the page's content, one slot each, `None` for a block not on show.
    /// A slot keeps its meaning from frame to frame (the list, the card, the chat...).
    /// Blocks that stand one above the other (a card and the chat under it) go as one,
    /// so their shades do not overlap; where two do, the darkness only deepens softly.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut MenuCanvas,
        frame: &Frame,
        blocks: &[Option<[f32; 4]>],
        seconds: f64,
    ) {
        let elapsed = self.last.map_or(f64::INFINITY, |last| seconds - last);
        self.last = Some(seconds);
        // A first frame, or one after the page was away, shows the scrims as they are.
        let t = if (0.0..0.5).contains(&elapsed) {
            1.0 - (-(elapsed as f32) * SCRIM_EASE).exp()
        } else {
            1.0
        };
        self.shades.resize(blocks.len(), Shade::default());
        for (shade, block) in self.shades.iter_mut().zip(blocks) {
            match block {
                Some(rect) => {
                    if shade.alpha <= 0.001 {
                        shade.rect = *rect;
                    } else {
                        for (now, to) in shade.rect.iter_mut().zip(rect) {
                            *now += (to - *now) * t;
                        }
                    }
                    shade.alpha += (1.0 - shade.alpha) * t;
                }
                None => shade.alpha -= shade.alpha * t,
            }
        }
        for shade in self.shades.iter().filter(|shade| shade.alpha > 0.003) {
            let [x, y, width, height] = shade.rect;
            let m = SCRIM_MARGIN;
            soft_rect(
                canvas,
                frame.rect(x - m, y - m, width + m * 2.0, height + m * 2.0),
                SCRIM_FEATHER * frame.s,
                color::alpha(color::space(), SCRIM_ALPHA * shade.alpha),
            );
        }
    }
}

/// `colour` over window rectangle `core`, falling off smoothly to nothing `feather`
/// pixels past it: the round shade picture cut in nine, its quarters at the corners,
/// its middle lines stretched along the sides, its centre over the core.
pub(crate) fn soft_rect(canvas: &mut MenuCanvas, core: Rect, feather: f32, colour: Color) {
    let texture = crate::menu::emblem::EmblemLayer::Shade.texture();
    let f = feather;
    let (x0, x1, x2, x3) = (core.x - f, core.x, core.right(), core.right() + f);
    let (y0, y1, y2, y3) = (core.y - f, core.y, core.bottom(), core.bottom() + f);
    let xs = [(x0, x1, 0.0, 0.5), (x1, x2, 0.5, 0.5), (x2, x3, 0.5, 1.0)];
    let ys = [(y0, y1, 0.0, 0.5), (y1, y2, 0.5, 0.5), (y2, y3, 0.5, 1.0)];
    for (top, bottom, v0, v1) in ys {
        for (left, right, u0, u1) in xs {
            if right <= left || bottom <= top {
                continue;
            }
            push(
                canvas,
                DrawCommand::TexturedQuadUv {
                    rect: Rect::new(left, top, right - left, bottom - top),
                    texture,
                    color: colour,
                    uv: [[u0, v0], [u1, v0], [u1, v1], [u0, v1]],
                },
            );
        }
    }
}

#[cfg(test)]
mod scrim_tests {
    use super::*;

    #[test]
    fn scrims_ease_towards_their_blocks() {
        let mut canvas = MenuCanvas::new();
        canvas.begin_transparent([1920.0, 1080.0]);
        let frame = Frame::new([1920.0, 1080.0]);
        let mut scrims = Scrims::default();
        let block = [100.0, 100.0, 200.0, 200.0];
        scrims.draw(&mut canvas, &frame, &[Some(block), None], 1.0);
        // The first frame shows them as they are.
        assert_eq!(scrims.shades[0].alpha, 1.0);
        assert_eq!(scrims.shades[1].alpha, 0.0);
        scrims.draw(&mut canvas, &frame, &[None, Some(block)], 1.05);
        let (going, coming) = (scrims.shades[0].alpha, scrims.shades[1].alpha);
        assert!(going > 0.3 && going < 0.9, "{going}");
        assert!(coming > 0.1 && coming < 0.7, "{coming}");
        scrims.draw(
            &mut canvas,
            &frame,
            &[Some([100.0, 100.0, 400.0, 200.0]), None],
            1.1,
        );
        let width = scrims.shades[0].rect[2];
        assert!(width > 200.0 && width < 400.0, "{width}");
    }
}
