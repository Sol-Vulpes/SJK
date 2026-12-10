//! Key caps (`docs/sjk-ui.md`, "Key caps"): the one piece every SJK UI screen draws a
//! key with, the hints along a page's foot ([`hint`], [`super::key_hint`]), the clickable
//! ones ([`hint_button`], the top bar's way back), and Settings' Key bindings ([`cap`]).
//!
//! A cap is a little glass key: a lighter top face with a glint along its top edge,
//! standing on a darker lip. With the effects on ([`effects::enabled`]) it answers the
//! real keys: the caps of the key the player holds sink onto their lip, their edge
//! flashes the theme's bright gold and a ring spreads from their middle; let go, they
//! spring back up. A clickable cap's edge glows nearest the pointer, and a click sinks
//! and ripples it from where it was clicked. A cap waiting for a key (Key bindings'
//! capture) listens: a light runs round its edge and its gold breathes. Off, every cap
//! stands still in the same glass.
//!
//! Plain rounded rectangles, a line, text and at most two effect commands (the glowing
//! edge, the ripple or the moving border); nothing allocated a frame.

use super::effects::{self, elements, live};
use super::{Frame, color, kit, text};
use crate::menu_widgets::{MenuCanvas, MenuToken, TextFamily};
use sjk_ui::{Color, DrawCommand, FontWeight, Rect, TextAlign};

/// How a cap reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Tone {
    /// A key, in its glass.
    Key,
    /// A key on the row the player is on: a brighter face and edge.
    Lit,
    /// A slot with no key: sunk flat into its lip, faint.
    Empty,
    /// Waiting for a key (Key bindings' capture): gold, a light running round its edge.
    Listening,
}

/// What else a cap shows besides its [`Tone`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Marks {
    /// The key also does something else: its edge in ember and an ember dot at its top
    /// right corner (never a bar at its side).
    pub(crate) shared: bool,
    /// How far the pointer's hover holds (0 to 1, eased by the caller): its edge glows
    /// nearest the pointer. Clickable caps only.
    pub(crate) hover: f32,
    /// A click on it: where (window pixels; `None` from the keys) and how long ago,
    /// milliseconds ([`crate::menu_widgets::effects_state::Flourish::press_of`]).
    pub(crate) click: Option<(Option<[f32; 2]>, f32)>,
}

/// A cap's lip, a share of its height.
const LIP: f32 = 0.17;
/// Milliseconds a cap takes to sink onto its lip when its key goes down.
const SINK_MS: f32 = 70.0;
/// Milliseconds the flash of a key going down takes to fade to a third.
const FLASH_MS: f32 = 420.0;
/// How bright a held key's edge stays.
const HELD_FLASH: f32 = 0.45;
/// Milliseconds after its key came up that a cap has settled; past it the cap is still.
const SETTLED_MS: u64 = 900;
/// Seconds a listening cap's gold takes to breathe in and out.
const LISTEN_BREATH: f32 = 1.4;

/// How a cap moves: how far it has sunk (1 on its lip, a little under 0 as it springs
/// back past its place), how bright its edge flashes (0 to 1), and its ring: where it
/// spreads from (`None`: the middle) and for how long, milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Motion {
    sink: f32,
    flash: f32,
    ring: Option<(Option<[f32; 2]>, f32)>,
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A key `down` milliseconds ago, back up `up` milliseconds ago (`None`: still held).
fn key_motion(down: u64, up: Option<u64>) -> Motion {
    let down_ms = down as f32;
    let fresh = (-down_ms / FLASH_MS).exp();
    let (sink, flash) = match up {
        None => (smoothstep(down_ms / SINK_MS), fresh.max(HELD_FLASH)),
        Some(up) if up >= SETTLED_MS => return Motion::default(),
        Some(up) => {
            let t = up as f32 / 1_000.0;
            // The press's damped spring (`elements::press_scale`), from the lip.
            let spring = (-t * 9.0).exp() * (t * 22.0).cos();
            let held = smoothstep(down.saturating_sub(up) as f32 / SINK_MS);
            (
                (held * spring).max(-0.35),
                fresh.max(HELD_FLASH * (-t * 6.0).exp()),
            )
        }
    };
    let ring = (down_ms < elements::RIPPLE_MS).then_some((None, down_ms));
    Motion { sink, flash, ring }
}

/// A click `since` milliseconds ago at `at`: the press's sink and spring.
fn click_motion(at: Option<[f32; 2]>, since: f32) -> Motion {
    let scale = elements::press_scale(Some(since));
    Motion {
        sink: ((1.0 - scale) / elements::PRESS_DEPTH).max(-0.35),
        flash: (-since / FLASH_MS).exp(),
        ring: (since < elements::RIPPLE_MS).then_some((at, since)),
    }
}

/// How the cap of `label` moves now: its key's press, or a click on it, whichever is
/// later; still while the effects are off.
fn motion(label: &str, click: Option<(Option<[f32; 2]>, f32)>) -> Motion {
    if !effects::enabled() {
        return Motion::default();
    }
    let key = live::key_press(label).map(|(down, up)| (down, key_motion(down, up)));
    match (key, click) {
        (Some((down, key)), Some((_, since))) if (down as f32) < since => key,
        (_, Some((at, since))) => click_motion(at, since),
        (Some((_, key)), None) => key,
        (None, None) => Motion::default(),
    }
}

/// Window pixels as a frame, for the effects that take frame pixels.
const WINDOW: Frame = Frame {
    s: 1.0,
    origin: [0.0, 0.0],
};

fn push(canvas: &mut MenuCanvas, command: DrawCommand) {
    let _ = canvas.draw_list_mut().push(command);
}

/// Mix `a` towards `b` by `t`.
fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

/// One key cap over `rect` (window pixels) showing `label` at `size` (window pixels) in
/// `tone`, with `marks`; `s` is the layout scale (for its strokes).
pub(crate) fn cap(
    canvas: &mut MenuCanvas,
    rect: Rect,
    label: &str,
    size: f32,
    s: f32,
    tone: Tone,
    marks: Marks,
) {
    let radius = (rect.height * 0.24).min(8.0 * s);
    let lip = (rect.height * LIP).max(2.0);
    let stroke = s.max(1.0);
    let moving = match tone {
        Tone::Key | Tone::Lit => motion(label, marks.click),
        Tone::Empty | Tone::Listening => Motion::default(),
    };
    let sink = if tone == Tone::Empty {
        1.0
    } else {
        moving.sink
    };
    // The body: the darker lip the face stands on.
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect,
            radius,
            color: Color::new(0.0, 0.0, 0.0, if tone == Tone::Empty { 0.22 } else { 0.62 }),
        },
    );
    push(
        canvas,
        DrawCommand::Border {
            rect,
            radius,
            width: stroke,
            color: color::alpha(color::holo(), if tone == Tone::Empty { 0.12 } else { 0.22 }),
        },
    );
    let face = Rect::new(rect.x, rect.y + sink * lip, rect.width, rect.height - lip);
    let hover = marks.hover.clamp(0.0, 1.0);
    let (fill, edge, ink) = match tone {
        Tone::Key => (
            color::alpha(color::holo(), 0.15 + 0.08 * hover),
            color::alpha(color::holo(), 0.5 + 0.25 * hover),
            color::text(),
        ),
        Tone::Lit => (
            color::alpha(color::holo(), 0.24),
            color::alpha(color::text(), 0.75),
            Color::new(1.0, 1.0, 1.0, 1.0),
        ),
        Tone::Empty => (
            color::alpha(color::holo(), 0.04),
            color::alpha(color::holo(), 0.16),
            color::quiet(),
        ),
        Tone::Listening => (
            color::alpha(color::gold(), 0.24),
            color::gold(),
            color::gold_bright(),
        ),
    };
    let edge = if marks.shared && tone != Tone::Listening {
        color::alpha(color::ember(), 0.85)
    } else {
        edge
    };
    // The face, a glint along its top edge, its own edge.
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect: face,
            radius,
            color: fill,
        },
    );
    if tone != Tone::Empty {
        push(
            canvas,
            DrawCommand::Line {
                from: [face.x + radius, face.y + stroke],
                to: [face.right() - radius, face.y + stroke],
                width: stroke,
                color: Color::new(1.0, 1.0, 1.0, 0.16 + 0.1 * hover),
            },
        );
    }
    let flash = moving.flash;
    if flash > 0.0 {
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect: face,
                radius,
                color: color::alpha(color::gold(), 0.28 * flash),
            },
        );
    }
    push(
        canvas,
        DrawCommand::Border {
            rect: face,
            radius,
            width: stroke,
            color: mix(edge, color::gold_bright(), flash),
        },
    );
    let area = [face.x, face.y, face.width, face.height];
    if let Some((at, since)) = moving.ring {
        let middle = [face.x + face.width * 0.5, face.y + face.height * 0.5];
        elements::ripple(canvas, &WINDOW, area, radius, at.unwrap_or(middle), since);
    }
    if hover > 0.0 {
        let (light, _) = kit::light_on(face, kit::LIGHT_REACH * s);
        elements::glow_edge(canvas, &WINDOW, area, radius, light, hover);
    }
    let ink = if tone == Tone::Listening {
        // The waiting cap's gold breathes; its light runs round it.
        let breath = if effects::enabled() {
            0.5 + 0.5 * (live::seconds() * std::f32::consts::TAU / LISTEN_BREATH).sin()
        } else {
            1.0
        };
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect: face,
                radius,
                color: color::alpha(color::gold(), 0.14 * breath),
            },
        );
        effects::moving_border(canvas, &WINDOW, area, radius, live::seconds());
        color::alpha(ink, 0.7 + 0.3 * breath)
    } else {
        mix(ink, color::gold_bright(), flash * 0.6)
    };
    if marks.shared && tone != Tone::Listening {
        let dot = 5.0 * s;
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect: Rect::new(
                    face.right() - dot * 0.5 - 1.0 * s,
                    face.y - dot * 0.5 + 1.0 * s,
                    dot,
                    dot,
                ),
                radius: dot * 0.5,
                color: color::ember(),
            },
        );
    }
    text(
        canvas,
        TextFamily::Display,
        format_args!("{label}"),
        face,
        size,
        ink,
        FontWeight::Semibold,
        TextAlign::Center,
    );
}

/// A hint cap's height, frame pixels.
pub(crate) const HINT_HEIGHT: f32 = 24.0;

/// A hint cap's width for `key`, window pixels: room for its characters, which grows
/// with the menu text size (`ui_textScale`).
fn hint_cap_width(key: &str, s: f32) -> f32 {
    let k = crate::text::style::current().scale.max(0.5);
    // Rajdhani Bold at 15 is about 8 pixels a character.
    (18.0 + 8.2 * k * key.len() as f32) * s
}

/// The action's width, window pixels.
fn hint_action_width(action: &str, s: f32) -> f32 {
    let k = crate::text::style::current().scale.max(0.5);
    (12.0 + 7.6 * k * action.len() as f32) * s
}

/// Width [`hint`] takes for `keys` and `action`, to right-align a row.
pub(crate) fn hint_width(keys: &[&str], action: &str, s: f32) -> f32 {
    let caps: f32 = keys
        .iter()
        .map(|key| hint_cap_width(key, s) + 6.0 * s)
        .sum();
    caps + 4.0 * s + hint_action_width(action, s)
}

/// Key caps and what they do, from `x` (window pixels) on the line whose top is `y`;
/// returns the x after it. `s` is the layout scale.
pub(crate) fn hint(
    canvas: &mut MenuCanvas,
    keys: &[&str],
    action: &str,
    x: f32,
    y: f32,
    s: f32,
) -> f32 {
    hint_marked(canvas, keys, action, x, y, s, Marks::default())
}

fn hint_marked(
    canvas: &mut MenuCanvas,
    keys: &[&str],
    action: &str,
    x: f32,
    y: f32,
    s: f32,
    marks: Marks,
) -> f32 {
    let height = HINT_HEIGHT * s;
    let mut x = x;
    for key in keys {
        let width = hint_cap_width(key, s);
        cap(
            canvas,
            Rect::new(x, y, width, height),
            key,
            16.0 * s,
            s,
            Tone::Key,
            marks,
        );
        x += width + 6.0 * s;
    }
    let action_width = hint_action_width(action, s);
    text(
        canvas,
        TextFamily::Body,
        format_args!("{action}"),
        Rect::new(x + 4.0 * s, y, action_width, height),
        15.0 * s,
        mix(color::muted(), color::text(), marks.hover),
        FontWeight::Regular,
        TextAlign::Start,
    );
    x + 4.0 * s + action_width
}

/// A [`hint`] that is also a button answering to `token` (the top bar's way back): it
/// registers its own region, its caps' edge glows nearest the pointer resting on it, and
/// a click sinks them and ripples from where it landed. Returns the x after it.
pub(crate) fn hint_button(
    canvas: &mut MenuCanvas,
    token: MenuToken,
    keys: &[&str],
    action: &str,
    x: f32,
    y: f32,
    s: f32,
) -> f32 {
    let mut marks = Marks::default();
    if kit::moves(canvas) {
        let hovered = canvas.token_hovered(token);
        marks.hover = canvas.flourish.hold(token, hovered);
        marks.click = canvas.flourish.press_of(token);
    }
    let end = hint_marked(canvas, keys, action, x, y, s, marks);
    canvas.hit_region(token, Rect::new(x, y, end - x, HINT_HEIGHT * s));
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key held sinks onto its lip and stays there, its edge lit; let go, it springs
    /// back past its place and settles still.
    #[test]
    fn a_held_key_sinks_and_springs_back() {
        let pressing = key_motion(10, None);
        assert!(pressing.sink > 0.0 && pressing.sink < 1.0);
        assert!(pressing.ring.is_some());
        let held = key_motion(2_000, None);
        assert_eq!(held.sink, 1.0);
        assert!(held.flash >= HELD_FLASH && held.ring.is_none());
        let let_go = key_motion(2_000, Some(0));
        assert!((let_go.sink - 1.0).abs() < 1e-3);
        let overshoot = (40..300)
            .map(|up| key_motion(2_000 + up, Some(up)).sink)
            .fold(f32::MAX, f32::min);
        assert!(overshoot < 0.0 && overshoot >= -0.35, "{overshoot}");
        assert_eq!(
            key_motion(2_000 + SETTLED_MS, Some(SETTLED_MS)),
            Motion::default()
        );
    }

    /// A tap shorter than the sink springs back from as far as it got.
    #[test]
    fn a_tap_springs_back_from_where_it_got() {
        let tap = key_motion(30, Some(0));
        assert!(tap.sink < 1.0 && tap.sink > 0.0, "{}", tap.sink);
    }

    /// The hints measure what they draw.
    #[test]
    fn hints_measure_what_they_draw() {
        let mut canvas = MenuCanvas::new();
        canvas.begin_transparent([1920.0, 1080.0]);
        let end = hint(&mut canvas, &["Up", "Down"], "choose", 100.0, 900.0, 1.5);
        assert!((end - 100.0 - hint_width(&["Up", "Down"], "choose", 1.5)).abs() < 1e-3);
        let end = hint_button(&mut canvas, 7, &["Esc"], "Back", 100.0, 40.0, 1.0);
        assert!((end - 100.0 - hint_width(&["Esc"], "Back", 1.0)).abs() < 1e-3);
    }
}
