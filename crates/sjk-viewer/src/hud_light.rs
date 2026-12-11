//! Light for what the SJK UI draws outside the menus' kit (`docs/sjk-ui.md`, "Where the
//! menus use them"): the HUD over a match (the chat feed, the feats' medals, banners)
//! and the Collection's rare things. The round-1 way, in window pixels on any
//! [`DrawList`]: a row or plate that stands out is lit as a whole, a warm band in a thin
//! gold edge whose edge glows ([`band`], [`glow`]), never a coloured stripe at its side
//! (Sol, 10/12/2026: side stripes read as "AI design"); a rare thing catches a slow
//! sheen every few seconds ([`sheen`]).
//!
//! Each piece is one or a few draw commands, nothing allocated; the moving ones keep
//! still while [`effects::enabled`] is off (`ui_effects 0`, or Tactical mode over a
//! match), leaving the band and its thin edge.

use crate::menu::sjk::effects::{self, elements, live};
use crate::menu::sjk::{Frame, color, lit as row_lit};
use crate::menu_widgets::{MenuCanvas, MenuToken};
use sjk_ui::{Color, DrawCommand, DrawList, Effect, EffectKind, Rect, SHIMMER_SWEEP};

/// How long one slow sheen takes to cross its area, seconds: slower than a button's
/// shimmer ([`SHIMMER_SWEEP`]), so it reads as light passing, not as a call to click.
pub(crate) const SHEEN_SWEEP: f32 = 1.6;

fn push(list: &mut DrawList, command: DrawCommand) {
    let _ = list.push(command);
}

fn effect(kind: EffectKind, time: f32, colour: Color, radius: f32, alpha: f32) -> Effect {
    Effect {
        kind,
        time,
        colour: [colour.r, colour.g, colour.b],
        radius,
        focus: [0.0; 2],
        amount: 1.0,
        alpha: alpha.clamp(0.0, 1.0),
    }
}

/// A lit band over `rect` (window pixels, corners of `radius`) at `alpha`: a soft wash of
/// the line-work and `tone` (the theme's gold, or a channel's colour) under a thin edge
/// of `tone` round the whole of it. Three commands, the same with the effects off.
pub(crate) fn band(list: &mut DrawList, rect: Rect, radius: f32, tone: Color, alpha: f32) {
    push(
        list,
        DrawCommand::RoundedRect {
            rect,
            radius,
            color: color::alpha(color::holo(), 0.08 * alpha),
        },
    );
    push(
        list,
        DrawCommand::RoundedRect {
            rect,
            radius,
            color: color::alpha(tone, 0.12 * alpha),
        },
    );
    push(
        list,
        DrawCommand::Border {
            rect,
            radius,
            width: (radius / 6.0).clamp(1.0, 2.0),
            color: color::alpha(tone, 0.42 * alpha),
        },
    );
}

/// The edge of `rect` (window pixels, corners of `radius`) glowing in `tone` where it is
/// nearest `light` (window pixels), as strongly as `amount`, at `alpha`; with no `light`
/// given, round its middle, or round the pointer while it is near. Off: nothing.
pub(crate) fn glow(
    list: &mut DrawList,
    rect: Rect,
    radius: f32,
    tone: Color,
    light: Option<[f32; 2]>,
    amount: f32,
    alpha: f32,
) {
    if !effects::enabled() || amount <= 0.0 || alpha <= 0.0 {
        return;
    }
    let light = light
        .or_else(|| pointer_near(rect))
        .unwrap_or([rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]);
    let mut glow = effect(EffectKind::GlowEdge, 0.0, tone, radius, alpha);
    glow.focus = [light[0] - rect.x, light[1] - rect.y];
    glow.amount = amount.clamp(0.0, 1.0);
    push(list, DrawCommand::Effect { rect, effect: glow });
}

/// The pointer while it is on or near `rect` (window pixels) and moved last.
fn pointer_near(rect: Rect) -> Option<[f32; 2]> {
    const FELT: f32 = 40.0;
    live::pointer().filter(|_| !live::keys()).filter(|[x, y]| {
        *x >= rect.x - FELT
            && *x <= rect.right() + FELT
            && *y >= rect.y - FELT
            && *y <= rect.bottom() + FELT
    })
}

/// A [`band`] in the theme's gold with its edge [`glow`]ing: the HUD's mark for a line
/// or plate that stands out (a mention, a chosen name), in place of a bar at its side.
pub(crate) fn lit(list: &mut DrawList, rect: Rect, radius: f32, alpha: f32) {
    band(list, rect, radius, color::gold(), alpha);
    glow(list, rect, radius, color::gold_bright(), None, 0.7, alpha);
}

/// Seconds into a slow sheen's sweep at `seconds` on the menu clock, for a sheen that
/// passes once every `period` seconds, shifted by `phase` seconds (so things side by
/// side do not all flash at once); `None` between two sweeps.
pub(crate) fn sheen_at(seconds: f32, period: f32, phase: f32) -> Option<f32> {
    let into = (seconds + phase).rem_euclid(period.max(SHEEN_SWEEP));
    (into < SHEEN_SWEEP).then_some(into)
}

/// A slow band of light sweeping across `rect` (window pixels, corners of `radius`) in
/// `tone` at `alpha`, `into` seconds into its [`SHEEN_SWEEP`]: a rare thing's sheen.
/// Off, or between two sweeps: nothing.
pub(crate) fn sheen(
    list: &mut DrawList,
    rect: Rect,
    radius: f32,
    tone: Color,
    into: Option<f32>,
    alpha: f32,
) {
    let Some(into) = into else {
        return;
    };
    if !effects::enabled() || alpha <= 0.0 || !(0.0..SHEEN_SWEEP).contains(&into) {
        return;
    }
    // The shader's sweep runs over SHIMMER_SWEEP seconds: slowed to SHEEN_SWEEP.
    let time = into / SHEEN_SWEEP * SHIMMER_SWEEP;
    push(
        list,
        DrawCommand::Effect {
            rect,
            effect: effect(EffectKind::Shimmer, time, tone, radius, alpha),
        },
    );
}

/// A frame whose pixels are the window's, for the kit's pieces drawn in window pixels.
const WINDOW: Frame = Frame {
    s: 1.0,
    origin: [0.0; 2],
};

/// A small card's button at `rect` (window pixels, corners of `radius`) answering to
/// `token`, drawn by `draw`: it sinks when pressed and springs back with a ring spreading
/// from the click ([`elements::press_scale`], [`elements::ripple`]), and its edge lights
/// nearest the pointer while it is `over` it, eased. Off: `draw` alone.
pub(crate) fn button(
    canvas: &mut MenuCanvas,
    rect: Rect,
    radius: f32,
    token: MenuToken,
    over: bool,
    draw: impl FnOnce(&mut MenuCanvas),
) {
    let area = [rect.x, rect.y, rect.width, rect.height];
    let press = if effects::enabled() {
        canvas.flourish.press_of(token)
    } else {
        None
    };
    let pushed = press.is_some_and(|(_, since)| {
        elements::push_press(canvas, rect, elements::press_scale(Some(since)))
    });
    draw(canvas);
    if let Some((at, since)) = press {
        let at = at.unwrap_or([rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]);
        elements::ripple(canvas, &WINDOW, area, radius, at, since);
    }
    row_lit::edge(canvas, &WINDOW, area, radius, token, over);
    effects::pop_tilt(canvas, pushed);
}

/// A small card at `rect` (window pixels, corners of `radius`) lit by the pointer: a
/// soft spotlight under it while it is on the card, and the card's edge glowing in
/// `tone` nearest it (or round the card's top, as if lit from above, while it is
/// elsewhere). Off: nothing.
pub(crate) fn card(canvas: &mut MenuCanvas, rect: Rect, radius: f32, tone: Color) {
    if !effects::enabled() {
        return;
    }
    let area = [rect.x, rect.y, rect.width, rect.height];
    let pointer = live::pointer().filter(|_| !live::keys());
    if let Some(at) = pointer.filter(|[x, y]| rect.contains(sjk_ui::Vec2::new(*x, *y))) {
        effects::spotlight(canvas, &WINDOW, area, radius, at, 0.7, live::seconds());
    }
    let light = pointer_near(rect).unwrap_or([rect.x + rect.width * 0.3, rect.y]);
    glow(
        canvas.draw_list_mut(),
        rect,
        radius,
        tone,
        Some(light),
        0.85,
        1.0,
    );
}

/// The grand reveal's lamp over a prize at `prize` (frame pixels): a white-hot line just
/// above it, half as wide again as the prize, and a cone of `tone` falling on it,
/// opening out over its first second from `since` seconds after it lit (the prize's
/// arrival), at `alpha`. Off: nothing (the prize keeps its own glow).
pub(crate) fn reveal_lamp(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    prize: [f32; 4],
    tone: Color,
    since: f32,
    alpha: f32,
) {
    if !effects::enabled() || since < 0.0 || alpha <= 0.0 {
        return;
    }
    const ABOVE: f32 = 70.0;
    let [x, y, width, height] = prize;
    let half = width * 0.75;
    let area = frame.rect(x - half * 0.5, y - ABOVE, width + half, height + ABOVE);
    let mut lamp = effect(EffectKind::Lamp, since, tone, 0.0, alpha);
    lamp.focus = [(ABOVE - 18.0) * frame.s, half * frame.s];
    push(
        canvas.draw_list_mut(),
        DrawCommand::Effect {
            rect: area,
            effect: lamp,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheen_passes_once_a_period() {
        assert_eq!(sheen_at(0.0, 5.0, 0.0), Some(0.0));
        assert!(sheen_at(1.0, 5.0, 0.0).is_some());
        assert_eq!(sheen_at(2.0, 5.0, 0.0), None);
        assert!(sheen_at(5.5, 5.0, 0.0).is_some());
        // Shifted by its phase.
        assert_eq!(sheen_at(0.0, 5.0, 2.0), None);
        assert!(sheen_at(3.5, 5.0, 2.0).is_some());
    }

    #[test]
    fn a_band_is_three_commands_and_no_stripe() {
        let mut list = DrawList::new(8);
        band(
            &mut list,
            Rect::new(10.0, 20.0, 300.0, 30.0),
            6.0,
            color::gold(),
            1.0,
        );
        assert_eq!(list.len(), 3);
        for command in list.commands() {
            let rect = match command {
                DrawCommand::RoundedRect { rect, .. } | DrawCommand::Border { rect, .. } => *rect,
                other => panic!("unexpected {other:?}"),
            };
            assert_eq!(rect.width, 300.0, "covers the whole row");
        }
    }
}
