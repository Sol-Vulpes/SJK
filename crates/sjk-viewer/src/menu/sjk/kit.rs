//! The SJK UI's controls, as the kit sheet of its design draws them: the focused
//! row's band, the switch, the tick box, the slider, segments, the field that
//! opens a list, the list itself, the reset arrow, the changed dot,
//! sub-headings, the search pill, the lit rail, and the pop-up card over its
//! scrim. Every position is in frame pixels ([`Frame`]); text
//! goes through [`text`] in the UI's families.
//!
//! The pieces carry the SJK UI's flourishes themselves (`docs/sjk-ui.md`, "Where the
//! menus use them"), so every screen drawn with them gets them: a lit row or entry is a
//! soft band with a glowing edge ([`lit_band`], never a bar at its side), buttons and
//! segments sink when pressed and light their edge near the pointer, tiles take the
//! spotlight ([`tile_light`]), headings can appear word by word ([`heading_revealed`]),
//! and the item of a list or grid under the pointer sits on one glass pill that slides
//! from item to item ([`Backdrop`]).

mod backdrop;
mod burst;

use super::effects::{self, elements, live};
pub(crate) use super::tier_frame::{
    TierLook, TierSize, card_tier, holocron_tier, tier_frame, tier_mark, tier_mark_width, tier_step,
};
use super::{Frame, color, text};
use crate::menu_widgets::{MenuCanvas, TextFamily};
pub(crate) use backdrop::{Backdrop, Slides, slid};
pub(crate) use burst::burst;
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

/// How far outside an area the pointer still lights its edge, frame pixels (the glowing
/// edge's own reach, `docs/sjk-ui.md`, "Effects", 9).
pub(crate) const LIGHT_REACH: f32 = 40.0;

/// Where the light of the lit area `area` (window pixels) falls: the pointer while it is
/// over the area or within `reach` (window pixels) of it, else the area's middle (the
/// keys lit it); and whether the pointer is over the area itself.
pub(crate) fn light_on(area: Rect, reach: f32) -> ([f32; 2], bool) {
    let middle = [area.x + area.width * 0.5, area.y + area.height * 0.5];
    match live::pointer() {
        Some([px, py])
            if px >= area.x - reach
                && px <= area.right() + reach
                && py >= area.y - reach
                && py <= area.bottom() + reach =>
        {
            let inside = px >= area.x && px <= area.right() && py >= area.y && py <= area.bottom();
            ([px, py], inside)
        }
        _ => (middle, false),
    }
}

/// Whether this canvas's kit pieces move (`ui_effects` on, and not the gallery's canvas,
/// which shows each flourish alone).
pub(crate) fn moves(canvas: &MenuCanvas) -> bool {
    effects::enabled() && canvas.flourish.kit_moves()
}

/// A lit row or entry over `rect` (frame pixels, corners of `radius`), as strong as
/// `strength` (0 to 1): a soft wash of the line-work and the theme's gold under a faint
/// gold edge, and with the effects on the edge glowing brightest nearest the pointer (or
/// round the row's middle when the keys lit it) and a soft light under the pointer while
/// it is on the row. Never a bar at its side (Sol, 10/12/2026: side stripes read as
/// "AI design"). Off: the wash and the faint edge.
pub(crate) fn lit_band(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    strength: f32,
) {
    let a = strength.clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let [x, y, width, height] = rect;
    let s = frame.s;
    let area = frame.rect(x, y, width, height);
    let (light, inside) = light_on(area, LIGHT_REACH * s);
    paint_band(
        canvas,
        frame,
        rect,
        BandLook {
            radius,
            washes: [
                color::alpha(color::holo(), 0.08 * a),
                color::alpha(color::gold(), 0.07 * a),
            ],
            edge: Some((color::alpha(color::gold(), 0.3 * a), s)),
            spot: inside.then_some((light, 0.7 * a)),
            glow: Some((light, a)),
        },
    );
}

/// What a lit band is made of ([`paint_band`]): its corners (frame pixels), up to two
/// washes laid one over the other (a clear one is left out), its edge (colour and width,
/// window pixels), and the spotlight and glowing edge from a light (window pixels) as
/// strong as given. The kit's [`lit_band`], the other pages' `lit::band` and the
/// Collection's `collection_fx::lit_row` are each one look of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BandLook {
    pub(crate) radius: f32,
    pub(crate) washes: [Color; 2],
    pub(crate) edge: Option<(Color, f32)>,
    pub(crate) spot: Option<([f32; 2], f32)>,
    pub(crate) glow: Option<([f32; 2], f32)>,
}

/// A lit band over `rect` (frame pixels) in `look`: its washes, its edge, then with the
/// effects on its spotlight and glowing edge (each still, left out, while off).
pub(crate) fn paint_band(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], look: BandLook) {
    let [x, y, width, height] = rect;
    let area = frame.rect(x, y, width, height);
    let radius = look.radius * frame.s;
    for wash in look.washes {
        if wash.a > 0.0 {
            push(
                canvas,
                DrawCommand::RoundedRect {
                    rect: area,
                    radius,
                    color: wash,
                },
            );
        }
    }
    if let Some((colour, width)) = look.edge {
        push(
            canvas,
            DrawCommand::Border {
                rect: area,
                radius,
                width,
                color: colour,
            },
        );
    }
    if let Some((light, hold)) = look.spot {
        effects::spotlight(
            canvas,
            frame,
            rect,
            look.radius,
            light,
            hold,
            live::seconds(),
        );
    }
    if let Some((light, hold)) = look.glow {
        elements::glow_edge(canvas, frame, rect, look.radius, light, hold);
    }
}

/// The focused row's band over `rect` (frame pixels): a [`lit_band`].
pub(crate) fn band(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4]) {
    lit_band(canvas, frame, rect, 10.0, 1.0);
}

/// [`band`] for the row answering to `token`, `lit` or not, eased in and out (about a
/// third of a second): the band follows the keys or the pointer down a list, the row
/// left fading behind it. Draw it for every row, lit or not. Off: lit rows only, at once.
pub(crate) fn band_eased(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    token: u16,
    lit: bool,
) {
    band_eased_by(canvas, frame, rect, token, lit, 1.0);
}

/// [`band_eased`] at most as strong as `strength` (0 to 1): a fainter band for what the
/// pointer merely rests on beside a chosen entry.
pub(crate) fn band_eased_by(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    token: u16,
    lit: bool,
    strength: f32,
) {
    let hold = if moves(canvas) {
        canvas.flourish.hold(token, lit)
    } else if lit {
        1.0
    } else {
        0.0
    };
    lit_band(canvas, frame, rect, 10.0, hold * strength);
}

/// A tile's light, for any tile or card the pointer can rest on (the Collection hall's
/// look): the spotlight under the pointer and the tile's edge glowing nearest it, eased in
/// and out with the pointer on `token`, over the tile at `rect` (frame pixels, corners of
/// `radius`). A `selected` tile keeps its edge lit round its middle while the pointer is
/// elsewhere. Draw it after the tile's ground and before its pictures. Off: nothing (the
/// tile keeps its own frame).
pub(crate) fn tile_light(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    token: u16,
    selected: bool,
) {
    if !moves(canvas) {
        return;
    }
    let hovered = canvas.token_hovered(token);
    let hold = canvas.flourish.hold(token, hovered);
    let [x, y, width, height] = rect;
    let area = frame.rect(x, y, width, height);
    let (light, _) = light_on(area, LIGHT_REACH * frame.s);
    effects::spotlight(canvas, frame, rect, radius, light, hold, live::seconds());
    let edge = if selected { hold.max(0.75) } else { hold };
    elements::glow_edge(canvas, frame, rect, radius, light, edge);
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
    // The pointer over the card: a soft light under it, the edge lit nearest it.
    if effects::enabled() {
        let area = frame.rect(x, y, width, height);
        if let (light, true) = light_on(area, 0.0) {
            effects::spotlight(canvas, frame, rect, 18.0, light, 0.55, live::seconds());
            elements::glow_edge(canvas, frame, rect, 18.0, light, 0.8);
        }
    }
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
    switch_for(canvas, frame, right, y, on, focused, None)
}

/// [`switch`] for the control answering to `token` (its row's, when a click on the row
/// flips it): it sinks when pressed, its knob slides across when it flips, and its edge
/// glows near the pointer while focused or hovered.
pub(crate) fn switch_for(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    right: f32,
    y: f32,
    on: bool,
    focused: bool,
    token: Option<u16>,
) -> f32 {
    let label_width = 34.0;
    let x = right - label_width - 12.0 - SWITCH[0];
    let track = [x, y - SWITCH[1] * 0.5, SWITCH[0], SWITCH[1]];
    let flourish = token.filter(|_| moves(canvas));
    let lit = flourish.is_some_and(|token| focused || canvas.token_hovered(token));
    let press = flourish.and_then(|token| canvas.flourish.press_of(token));
    // Only the switch the player is on is followed, so its flip slides.
    let slide = match flourish {
        Some(token) if lit => canvas.flourish.toggle(token, on),
        _ => 1.0,
    };
    let [tx, ty, tw, th] = track;
    let window = frame.rect(tx, ty, tw, th);
    let pressed = elements::push_press(
        canvas,
        window,
        elements::press_scale(press.map(|(_, since)| since)),
    );
    if on {
        pill(canvas, frame, track, color::gold());
    } else {
        pill(canvas, frame, track, color::alpha(color::space(), 0.85));
        outline(canvas, frame, track, color::alpha(color::holo(), 0.45));
    }
    if focused {
        outline(
            canvas,
            frame,
            [tx - 3.0, ty - 3.0, tw + 6.0, th + 6.0],
            edge(true),
        );
    }
    if lit {
        let (light, _) = light_on(window, LIGHT_REACH * frame.s);
        elements::glow_edge(canvas, frame, track, th * 0.5, light, 1.0);
    }
    let (right_knob, left_knob) = (x + SWITCH[0] - 4.0 - KNOB, x + 4.0);
    // Eased out across from where it stood before the flip.
    let eased = 1.0 - (1.0 - slide) * (1.0 - slide) * (1.0 - slide);
    let knob = if on {
        left_knob + (right_knob - left_knob) * eased
    } else {
        right_knob + (left_knob - right_knob) * eased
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
    effects::pop_tilt(canvas, pressed);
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

/// A progress bar over `rect` (frame pixels): a slider's track, gold up to `ratio`,
/// without a knob.
pub(crate) fn progress(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], ratio: f32) {
    let [x, y, width, height] = rect;
    pill(canvas, frame, rect, color::alpha(color::holo(), 0.22));
    let ratio = ratio.clamp(0.0, 1.0);
    if ratio > 0.0 {
        pill(
            canvas,
            frame,
            [x, y, (width * ratio).max(height), height],
            color::gold(),
        );
    }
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
    let flourish = moves(canvas);
    for (index, label) in labels.iter().enumerate() {
        let width = segment_width(label);
        let token = token_base + index as u16;
        let segment = [x, top + inset, width, CONTROL_HEIGHT - inset * 2.0];
        let hovered = canvas.token_hovered(token);
        let [sx, sy, sw, sh] = segment;
        let window = frame.rect(sx, sy, sw, sh);
        // Pressed, it sinks and springs back, rippling from the click as it lights.
        let press = flourish.then(|| canvas.flourish.press_of(token)).flatten();
        let pressed = elements::push_press(
            canvas,
            window,
            elements::press_scale(press.map(|(_, since)| since)),
        );
        if index == current {
            pill(canvas, frame, segment, color::gold());
            if let Some((at, since)) = press {
                let middle = [
                    window.x + window.width * 0.5,
                    window.y + window.height * 0.5,
                ];
                elements::ripple(
                    canvas,
                    frame,
                    segment,
                    sh * 0.5,
                    at.unwrap_or(middle),
                    since,
                );
            }
        } else if hovered {
            pill(canvas, frame, segment, color::alpha(color::holo(), 0.16));
        }
        if flourish {
            let hold = canvas.flourish.hold(token, hovered);
            if hold > 0.0 {
                let (light, _) = light_on(window, LIGHT_REACH * frame.s);
                elements::glow_edge(canvas, frame, segment, sh * 0.5, light, hold);
            }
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
        effects::pop_tilt(canvas, pressed);
        canvas.hit_region(token, window);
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
    control_glow(canvas, frame, rect, focused);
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

/// The glowing edge of a framed control (a pill) at `rect` (frame pixels): bright near
/// the pointer while it is over the control, softer round its middle while the keys
/// focus it. Off: nothing (its outline says it).
fn control_glow(canvas: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], focused: bool) {
    if !moves(canvas) {
        return;
    }
    let [x, y, width, height] = rect;
    let area = frame.rect(x, y, width, height);
    let (light, inside) = light_on(area, 0.0);
    if inside || focused {
        elements::glow_edge(
            canvas,
            frame,
            rect,
            height * 0.5,
            light,
            if inside { 1.0 } else { 0.7 },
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
    control_glow(canvas, frame, rect, focused);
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
    // The chip under the pointer: its ring glows nearest it.
    let under = moves(canvas)
        .then(|| light_on(frame.rect(x, y, width, height), 0.0))
        .filter(|(_, inside)| *inside)
        .map(|(light, _)| {
            let share_at = ((light[0] - frame.point(x, y)[0]) / (share * frame.s)).floor();
            (share_at.max(0.0) as usize, light)
        });
    for (index, colour) in colours.iter().enumerate() {
        let centre = x + share * (index as f32 + 0.5);
        if let Some((_, light)) = under.filter(|(chip, _)| *chip == index) {
            let ring = size + 10.0;
            elements::glow_edge(
                canvas,
                frame,
                [centre - ring * 0.5, middle - ring * 0.5, ring, ring],
                ring * 0.5,
                light,
                1.0,
            );
        }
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
    icon_button(
        canvas, frame, rect, label, None, primary, enabled, focused, token,
    );
}

/// The size of a button's picture against its height, and the gap after it.
const BUTTON_PICTURE: f32 = 0.62;
const BUTTON_PICTURE_GAP: f32 = 8.0;

/// [`button`] with `picture` (a settings icon's name, `settings_icons::picture`) before
/// its label, the two centred together; the picture dims with the label.
#[allow(clippy::too_many_arguments)]
pub(crate) fn icon_button(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    label: &str,
    picture: Option<&str>,
    primary: bool,
    enabled: bool,
    focused: bool,
    token: u16,
) {
    let look = match (primary, enabled) {
        (true, true) => Look::Primary,
        (_, true) => Look::Plain,
        (_, false) => Look::Off,
    };
    look_button(canvas, frame, rect, label, picture, look, focused, token);
}

/// How a [`look_button`] reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Look {
    /// The screen's one main action: gold, dark words.
    Primary,
    /// Outlined.
    Plain,
    /// Dimmed, inert.
    Off,
    /// What the player already is or has (Playing, Watching): gold words on a faint
    /// gold pill, passed over by the keys.
    Current,
}

/// [`icon_button`] in `look`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn look_button(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    label: &str,
    picture: Option<&str>,
    look: Look,
    focused: bool,
    token: u16,
) {
    let [x, y, width, height] = rect;
    let hovered = canvas.token_hovered(token);
    let primary = look == Look::Primary;
    let enabled = matches!(look, Look::Primary | Look::Plain);
    // The flourishes (`docs/sjk-ui.md`, "Effects"): a press sinks the button and springs
    // it back, the main one rippling from where it was pressed.
    let flourish = enabled && super::effects::enabled() && canvas.flourish.kit_moves();
    let press = flourish.then(|| canvas.flourish.press_of(token)).flatten();
    let window = frame.rect(x, y, width, height);
    let pressed = super::effects::elements::push_press(
        canvas,
        window,
        super::effects::elements::press_scale(press.map(|(_, since)| since)),
    );
    if look == Look::Current {
        pill(canvas, frame, rect, color::alpha(color::gold(), 0.16));
        outline(canvas, frame, rect, color::alpha(color::gold(), 0.5));
    } else if primary {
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
    // Its edge lights near the pointer resting on it, eased in and out.
    if flourish {
        let hold = canvas.flourish.hold(token, hovered);
        if hold > 0.0 {
            let (light, _) = light_on(window, LIGHT_REACH * frame.s);
            elements::glow_edge(canvas, frame, rect, height * 0.5, light, hold);
        }
    }
    if flourish && primary {
        if let Some((at, since)) = press {
            let middle = [
                window.x + window.width * 0.5,
                window.y + window.height * 0.5,
            ];
            super::effects::elements::ripple(
                canvas,
                frame,
                rect,
                height * 0.5,
                at.unwrap_or(middle),
                since,
            );
        }
        // The main button the pointer rests on catches a sweep of light.
        if let Some(into) = canvas.flourish.shimmer(token, hovered) {
            super::effects::elements::shimmer(canvas, frame, rect, height * 0.5, into);
        }
    }
    let ink = match look {
        Look::Primary => Color::new(0.078, 0.063, 0.02, 1.0),
        Look::Plain => color::text(),
        Look::Off => color::quiet(),
        Look::Current => color::gold_bright(),
    };
    let side = height * BUTTON_PICTURE;
    let k = crate::text::style::current().scale.max(0.5);
    // The word's real width, so the picture and the word stand centred together (the
    // letter estimate ran about a quarter wide and pushed them left).
    let words = crate::text::display_width(label, 20.0) * k;
    // A narrow button keeps its word whole and leaves the picture out.
    let fits = side + BUTTON_PICTURE_GAP + words <= width - 16.0;
    let picture = picture
        .filter(|_| fits)
        .and_then(crate::settings_icons::picture);
    let (label_x, label_width) = match picture {
        Some(picture) => {
            let whole = side + BUTTON_PICTURE_GAP + words;
            let start = x + (width - whole) * 0.5;
            let mut quad = picture.quad(frame.rect(start, y + (height - side) * 0.5, side, side));
            if let DrawCommand::TexturedQuadUv { color, .. } = &mut quad {
                color.a = if look == Look::Off { 0.45 } else { 1.0 };
            }
            push(canvas, quad);
            let label_x = start + side + BUTTON_PICTURE_GAP;
            (label_x, x + width - 8.0 - label_x)
        }
        None => (x, width),
    };
    text(
        canvas,
        TextFamily::Display,
        format_args!("{label}"),
        frame.rect(label_x, y + (height - 26.0) * 0.5, label_width, 26.0),
        20.0 * frame.s,
        ink,
        FontWeight::Regular,
        if picture.is_some() {
            TextAlign::Start
        } else {
            TextAlign::Center
        },
    );
    // The keyboard's button, once the keys moved last: a light runs round its edge.
    if flourish && focused && super::effects::live::keys() {
        super::effects::moving_border(
            canvas,
            frame,
            rect,
            height * 0.5,
            super::effects::live::seconds(),
        );
    }
    super::effects::pop_tilt(canvas, pressed);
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
            lit_band(canvas, frame, [x + 6.0, top, width - 12.0, row], 8.0, 1.0);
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

/// A [`heading`]'s words and the room before its rule, in frame pixels: measured at the
/// player's text size and letter spacing, so the rule never touches the words.
pub(crate) fn heading_width(label: &str) -> f32 {
    crate::text::styled_display_width(label, 22.0) + 22.0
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
    let label_width = heading_width(label);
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

/// [`heading`] appearing `millis` after its page opened: its words rise into place one
/// after another ([`effects::reveal_in`]) and its rule draws out after them. Off, or once
/// in place, the plain heading.
#[allow(clippy::too_many_arguments)]
pub(crate) fn heading_revealed(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    x: f32,
    y: f32,
    width: f32,
    label: &str,
    millis: u64,
) {
    let words = label.split(' ').filter(|word| !word.is_empty()).count();
    if !effects::enabled() || millis >= effects::reveal_length(words) {
        heading(canvas, frame, x, y, width, label);
        return;
    }
    let colour = color::holo();
    let label_width = heading_width(label);
    effects::reveal_in(
        canvas,
        frame,
        label,
        [x, y - 15.0, label_width + 40.0, 30.0],
        (22.0, FontWeight::Regular, TextAlign::Start),
        colour,
        millis,
    );
    let rule = x + label_width;
    let drawn = effects::reveal_progress(words.saturating_sub(1), millis);
    if rule < x + width && drawn > 0.0 {
        push(
            canvas,
            DrawCommand::SolidRect {
                rect: frame.rect(rule, y, (x + width - rule) * drawn, 1.0),
                color: color::alpha(colour, 0.22),
            },
        );
    }
}

/// `prompt` where it fits in `room` (frame pixels), else its first word ("Search" for
/// "Search kybers"): a narrow search pill never cuts a word.
fn fitting_prompt(prompt: &str, room: f32) -> &str {
    // The body family runs about a seventh wider than the display one measured here.
    if crate::text::styled_display_width(prompt, 17.0) * 1.15 <= room {
        prompt
    } else {
        prompt.split(' ').next().unwrap_or(prompt)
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
        // Up to the `/` cap: no count stands there before a search.
        let room = width - 102.0;
        text(
            canvas,
            TextFamily::Body,
            format_args!("{}", fitting_prompt(prompt, room)),
            frame.rect(x + 48.0, y + (height - 24.0) * 0.5, room, 24.0),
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

/// The lit rail down a list of entries: a holo line at `x` from `top` to `bottom`, fading at
/// its ends, and the lit entry's own area `lit` (frame pixels) on a [`lit_band`]; no gold
/// segment by the line (10/12/2026). Each rail passes its entries' size.
pub(crate) fn rail_lit(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    x: f32,
    top: f32,
    bottom: f32,
    lit: Option<[f32; 4]>,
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
    if let Some(entry) = lit {
        lit_band(canvas, frame, entry, 12.0, 1.0);
    }
}

/// The SJK UI's letters on average as a share of their size, to fit a panel to text
/// before it is drawn: Rajdhani's (the display family) and Exo 2's (the body).
pub(crate) const DISPLAY_LETTER: f32 = 0.47;
pub(crate) const BODY_LETTER: f32 = 0.52;

/// The fades the SJK UI's pages over a live match lay over it (Sol's "Fades", round 4 of
/// the Esc menu, 03/12/2026): the same on every page whatever it shows, never fitted to
/// the content. From the left edge, deep there and clear by [`LEFT_CLEAR`]; from the
/// right, clear until [`RIGHT_CLEAR`] and deep at the edge; short ones at the top and
/// bottom. Each eases in and out (no corner where it starts or ends) and is drawn in
/// [`FADE_STEPS`] thin bands, so it shows no banding. Outside the 16:9 frame (a 4:3
/// window's bands above and below, an ultrawide's sides) each fade keeps its edge's
/// depth.
const LEFT_CLEAR: f32 = 1040.0;
const RIGHT_CLEAR: f32 = 1190.0;
const TOP_CLEAR: f32 = 140.0;
const BOTTOM_CLEAR: f32 = 929.0;
/// Each fade's depth at its edge (the ground's share), and how its depth falls off
/// towards its clear end: `depth * (1 - t^shape)^2`, `t` from 0 at the edge to 1 where
/// it is clear. The right one puts about 0.74 of the ground a quarter of the way in, as
/// the mock-up's stops; the left one holds deeper over the entries (about 0.86 at x
/// 460), so they read over a bright sky, and reaches to x 1040 (since 04/12/2026, the
/// main page's ring moved left), so the main page's entries start over its darker
/// part too.
const LEFT_DEPTH: f32 = 0.92;
const LEFT_SHAPE: f32 = 4.2;
const RIGHT_DEPTH: f32 = 0.92;
const RIGHT_SHAPE: f32 = 4.5;
const TOP_DEPTH: f32 = 0.78;
const BOTTOM_DEPTH: f32 = 0.82;
const END_SHAPE: f32 = 2.0;
const FADE_STEPS: usize = 24;

/// How deep the left fade is at frame x `x`.
#[cfg(test)]
pub(super) fn left_fade_at(x: f32) -> f32 {
    fade_depth(LEFT_DEPTH, LEFT_SHAPE, x / LEFT_CLEAR)
}

/// How deep a fade is `t` of the way from its edge (0) to where it is clear (1).
fn fade_depth(depth: f32, shape: f32, t: f32) -> f32 {
    let falling = 1.0 - t.clamp(0.0, 1.0).powf(shape);
    depth * falling * falling
}

/// Lay the page's fades over the match ([`LEFT_CLEAR`] and the others), in `frame`
/// and to the window's edges round it.
pub(crate) fn fades(canvas: &mut MenuCanvas, frame: &Frame) {
    let s = frame.s;
    let [left, top] = frame.origin;
    let (width, height) = (1920.0 * s, 1080.0 * s);
    let (window_w, window_h) = (left * 2.0 + width, top * 2.0 + height);
    let ground = |depth: f32| color::alpha(color::space(), depth);
    // The window beyond the frame keeps each edge's depth.
    if left > 0.5 {
        push(
            canvas,
            DrawCommand::SolidRect {
                rect: Rect::new(0.0, 0.0, left, window_h),
                color: ground(LEFT_DEPTH),
            },
        );
        push(
            canvas,
            DrawCommand::SolidRect {
                rect: Rect::new(left + width, 0.0, window_w - left - width, window_h),
                color: ground(RIGHT_DEPTH),
            },
        );
    }
    if top > 0.5 {
        push(
            canvas,
            DrawCommand::SolidRect {
                rect: Rect::new(0.0, 0.0, window_w, top),
                color: ground(TOP_DEPTH),
            },
        );
        push(
            canvas,
            DrawCommand::SolidRect {
                rect: Rect::new(0.0, top + height, window_w, window_h - top - height),
                color: ground(BOTTOM_DEPTH),
            },
        );
    }
    // One fade: from frame coordinate `edge` (deep) to `clear`, across or down, over
    // the whole window's other way.
    let mut ramp = |edge: f32, clear: f32, depth: f32, shape: f32, across: bool| {
        for step in 0..FADE_STEPS {
            let (t0, t1) = (
                step as f32 / FADE_STEPS as f32,
                (step + 1) as f32 / FADE_STEPS as f32,
            );
            let (a, b) = (edge + (clear - edge) * t0, edge + (clear - edge) * t1);
            let (start, end) = (
                ground(fade_depth(depth, shape, t0)),
                ground(fade_depth(depth, shape, t1)),
            );
            // Bands run from the lower coordinate up.
            let (low, high, first, last) = if a < b {
                (a, b, start, end)
            } else {
                (b, a, end, start)
            };
            let rect = if across {
                Rect::new(left + low * s, 0.0, (high - low) * s, window_h)
            } else {
                Rect::new(0.0, top + low * s, window_w, (high - low) * s)
            };
            push(
                canvas,
                DrawCommand::GradientRect {
                    rect,
                    radius: 0.0,
                    gradient: sjk_ui::Gradient {
                        start: first,
                        end: last,
                        vertical: !across,
                    },
                },
            );
        }
    };
    ramp(0.0, LEFT_CLEAR, LEFT_DEPTH, LEFT_SHAPE, true);
    ramp(1920.0, RIGHT_CLEAR, RIGHT_DEPTH, RIGHT_SHAPE, true);
    ramp(0.0, TOP_CLEAR, TOP_DEPTH, END_SHAPE, false);
    ramp(1080.0, BOTTOM_CLEAR, BOTTOM_DEPTH, END_SHAPE, false);
}

#[cfg(test)]
mod fade_tests {
    use super::*;

    #[test]
    fn the_fades_are_the_pages_own_and_ease_out() {
        // Deep at the edges, the left one deeper over the entries for a bright sky,
        // the right one at the mock-up's 0.74 a quarter in, clear in the middle.
        assert!((fade_depth(LEFT_DEPTH, LEFT_SHAPE, 460.0 / LEFT_CLEAR) - 0.86).abs() < 0.03);
        assert!(fade_depth(LEFT_DEPTH, LEFT_SHAPE, 620.0 / LEFT_CLEAR) > 0.6);
        let right = (1920.0 - 1478.0) / (1920.0 - RIGHT_CLEAR);
        assert!((fade_depth(RIGHT_DEPTH, RIGHT_SHAPE, right) - 0.74).abs() < 0.03);
        assert_eq!(fade_depth(LEFT_DEPTH, LEFT_SHAPE, 1.0), 0.0);
        // Falling all the way, never rising.
        let mut last = f32::MAX;
        for step in 0..=100 {
            let depth = fade_depth(LEFT_DEPTH, LEFT_SHAPE, step as f32 / 100.0);
            assert!(depth <= last);
            last = depth;
        }
        // The same commands whatever the page holds: only the frame decides.
        let draw = |viewport: [f32; 2]| {
            let mut canvas = MenuCanvas::new();
            canvas.begin_transparent(viewport);
            fades(&mut canvas, &Frame::new(viewport));
            canvas.draw_list_mut().len()
        };
        assert_eq!(draw([1920.0, 1080.0]), FADE_STEPS * 4);
        // A 4:3 window's bands above and below take the edges' depth.
        assert_eq!(draw([1440.0, 1080.0]), FADE_STEPS * 4 + 2);
    }
}

#[cfg(test)]
mod search_tests {
    use super::fitting_prompt;

    #[test]
    fn a_narrow_search_pill_asks_in_one_word() {
        assert_eq!(fitting_prompt("Search kybers", 218.0), "Search kybers");
        assert_eq!(fitting_prompt("Search kybers", 60.0), "Search");
    }
}
