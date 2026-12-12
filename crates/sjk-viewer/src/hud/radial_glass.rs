//! "SJK radial" (`cg_hudStyle radialglass`, since 10/12/2026): the radial layout of
//! [`super::radial`] in the SJK UI's glass, the look of the menus' round-1 and round-2
//! refresh (`docs/sjk-ui.md`, "Effects"). The same document places the same meters; only
//! how they are drawn differs, so the spacing and height sliders, the HUD edit mode and
//! the overflow band work alike. "SJK radial classic" (`radial`) keeps the first look.
//!
//! - Each meter lies on a band of dark glass edged by two thin gold lines, a faint gold
//!   glow outside them; the readout pills are the same glass in a gold edge.
//! - A filled bar glows softly in its colour round a lighter core, and its leading end is
//!   a bright head with a halo, breathing gently.
//! - When a meter rises (a pickup, regeneration), a light runs up it from its start to
//!   its new end; when it falls (damage, a shot), what it lost flashes white and fades.
//! - The numbers (health, armour, Force, ammunition) count to a new value instead of
//!   jumping to it.
//!
//! Every moving part keeps still while [`effects::enabled`] is off (`ui_effects 0`, or
//! Tactical mode over a match): the glass, the gold edges, the glows and the head stay,
//! the numbers jump. Each meter is a handful of arc strokes, nothing allocated.

use super::ClientHudData;
use super::radial::{Ring, fill_color};
use super::widgets::EmitContext;
use crate::menu::sjk::{color, effects};
use sjk_ui::{
    Color, DrawCommand, DrawList, HudDataSource, HudWidget, Rect, Theme, arc_segments, arc_span,
};

/// The meters whose changes the look marks, in [`Glass`]'s order.
const METERS: [&str; 4] = ["health_ratio", "armor_ratio", "force_ratio", "ammo_ratio"];
/// How long the light runs up a rising meter, and how long a loss flashes, ms.
const RISE_MS: u64 = 650;
const FLASH_MS: u64 = 420;
/// How long a number counts to its new value, ms.
const COUNT_MS: u64 = 320;
/// A change smaller than this share of a meter is not marked (regeneration's ticks
/// still are: a point of Force is a hundredth).
const NOTICED: f32 = 0.004;
/// The glass under the bars and the pills: the ground at this opacity.
const GLASS_ALPHA: f32 = 0.6;

/// One meter's last change: when, from where, and which way.
#[derive(Clone, Copy, Debug, Default)]
struct Change {
    /// What the meter aims at; `None` before the first frame.
    target: Option<f32>,
    /// When it last changed (ms), what it aimed at before, and whether it rose.
    last: Option<(u64, f32, bool)>,
}

/// A number counting from what it showed to its value.
#[derive(Clone, Copy, Debug, Default)]
struct Count {
    from: i32,
    to: Option<i32>,
    at: u64,
}

impl Count {
    /// What it shows at `now`.
    fn shown(self, now: u64) -> i32 {
        let Some(to) = self.to else {
            return self.from;
        };
        let Some(since) = now.checked_sub(self.at) else {
            return to;
        };
        if since >= COUNT_MS || self.from == to {
            return to;
        }
        let t = since as f32 / COUNT_MS as f32;
        let eased = 1.0 - (1.0 - t).powi(3);
        (self.from as f32 + (to - self.from) as f32 * eased).round() as i32
    }

    /// Aim at `value` from `now`, from what it shows; the first value shows at once.
    fn aim(&mut self, value: i32, now: u64, moving: bool) {
        if self.to == Some(value) {
            return;
        }
        self.from = if self.to.is_some() && moving {
            self.shown(now)
        } else {
            value
        };
        self.to = Some(value);
        self.at = now;
    }

    fn counting(self, now: u64) -> bool {
        self.to.is_some_and(|to| self.shown(now) != to)
    }
}

/// What the glass look remembers between frames.
#[derive(Clone, Debug, Default)]
pub(super) struct Glass {
    changes: [Change; 4],
    counts: [Count; 4],
    /// The numbers' strings hold a count rather than their values.
    ticked: bool,
}

impl Glass {
    /// Note what the meters aim at this frame (`now` in ms): a meter whose aim moved
    /// starts its rise or its flash.
    pub(super) fn observe(&mut self, targets: [f32; 4], now: u64) {
        for (change, target) in self.changes.iter_mut().zip(targets) {
            match change.target {
                Some(before) if (target - before).abs() > NOTICED => {
                    change.last = Some((now, before, target > before));
                }
                Some(_) => continue,
                None => {}
            }
            change.target = Some(target);
        }
    }

    /// Count the numbers towards `values`, writing what they show into `strings`
    /// (health, armour, Force, ammunition) while any counts, and the values once done.
    /// With the effects still, the values at once.
    pub(super) fn count(&mut self, values: ClientHudData, now: u64, strings: [&mut String; 4]) {
        use std::fmt::Write as _;
        let moving = effects::enabled();
        let ammo = values.ammo.filter(|_| values.saber_style.is_none());
        let wanted = [
            Some(values.health),
            Some(values.armor),
            Some(i32::from(values.force)),
            ammo,
        ];
        let mut counting = false;
        for (count, value) in self.counts.iter_mut().zip(wanted) {
            match value {
                Some(value) => count.aim(value, now, moving),
                None => *count = Count::default(),
            }
            counting |= count.counting(now);
        }
        if !counting && !self.ticked {
            return;
        }
        for (count, string) in self.counts.iter().zip(strings) {
            if count.to.is_some() {
                string.clear();
                let _ = write!(string, "{}", count.shown(now));
            }
        }
        self.ticked = counting;
    }

    /// Another look draws: forget the counts. True when the numbers' strings held a
    /// count, so the caller writes the values back.
    pub(super) fn forget(&mut self) -> bool {
        let ticked = self.ticked;
        *self = Self::default();
        ticked
    }

    /// The light running up `binding`'s meter: how far it has come, 0 to 1.
    fn rise(&self, binding: &str, now: u64) -> Option<f32> {
        let (at, _, rising) = self.last(binding)?;
        let since = now.checked_sub(at)?;
        (rising && since < RISE_MS).then(|| since as f32 / RISE_MS as f32)
    }

    /// The flash on what `binding`'s meter lost: how far it has faded, 0 to 1, and what
    /// the meter held before.
    fn flash(&self, binding: &str, now: u64) -> Option<(f32, f32)> {
        let (at, before, rising) = self.last(binding)?;
        let since = now.checked_sub(at)?;
        (!rising && since < FLASH_MS).then(|| (since as f32 / FLASH_MS as f32, before))
    }

    fn last(&self, binding: &str) -> Option<(u64, f32, bool)> {
        let index = METERS.iter().position(|meter| *meter == binding)?;
        self.changes[index].last
    }
}

/// The glass's colour, which the pills and the bands share so that they read as one
/// shape where the band passes under a pill (the arc's knockout).
fn glass() -> Color {
    color::alpha(color::space(), GLASS_ALPHA)
}

/// `colour` lifted towards white by `amount`.
fn lighter(colour: Color, amount: f32) -> Color {
    Color::new(
        colour.r + (1.0 - colour.r) * amount,
        colour.g + (1.0 - colour.g) * amount,
        colour.b + (1.0 - colour.b) * amount,
        colour.a,
    )
}

/// A readout pill of the glass look: the glass in a thin gold edge.
pub(super) fn emit_pill(draw_list: &mut DrawList, rect: Rect, radius: f32) {
    let _ = draw_list.push(DrawCommand::RoundedRect {
        rect,
        radius,
        color: glass(),
    });
    let _ = draw_list.push(DrawCommand::Border {
        rect,
        radius,
        width: (rect.height / 30.0).clamp(1.0, 2.0),
        color: color::alpha(color::gold(), 0.42),
    });
}

/// One arc widget in the glass look.
pub(super) fn emit(
    draw_list: &mut DrawList,
    theme: Theme,
    widget: &HudWidget,
    rect: Rect,
    context: &EmitContext<'_>,
    glass_state: &Glass,
) {
    let Some(style) = widget.style.arc else {
        return;
    };
    let binding = widget.binding.as_deref().unwrap_or_default();
    let ratio = context.data.number(binding).unwrap_or(0.0);
    let shown = ratio.clamp(0.0, 1.0);
    let scale = context.dpi_scale;
    let ring = Ring::inscribed(rect, style.width * scale);
    let fill = fill_color(theme, widget, context);
    let moving = effects::enabled();
    let now = context.time_ms;
    let stroke = |draw_list: &mut DrawList,
                  radius: f32,
                  start: f32,
                  sweep: f32,
                  width: f32,
                  color: Color,
                  knockout: Option<Rect>| {
        let _ = draw_list.push(DrawCommand::Arc {
            center: ring.center,
            radius,
            width,
            start,
            sweep,
            color,
            knockout,
        });
    };
    let (start, sweep) = arc_span(&style, ring.cap_inset());
    let direction = sweep.signum();
    // Where a share of the meter lies along it (the segments' gaps left aside).
    let at = |share: f32| start + sweep * share.clamp(0.0, 1.0);
    // The glass band under the bars, edged by two thin gold lines with a faint glow
    // outside them. Like the classic look's shadow, it skips its side's pill.
    let margin = widget.style.border_width.unwrap_or(5.0) * scale;
    let knockout = style.knockout.map(|band| {
        Rect::new(
            ring.center[0] + band.from_x * scale,
            ring.center[1] - band.half_height * scale,
            (band.to_x - band.from_x) * scale,
            2.0 * band.half_height * scale,
        )
    });
    let half = ring.width * 0.5 + margin;
    stroke(
        draw_list,
        ring.radius,
        start,
        sweep,
        half * 2.0,
        glass(),
        knockout,
    );
    let hairline = (1.2 * scale).max(1.0);
    for side in [-1.0, 1.0] {
        let radius = ring.radius + side * (half - hairline * 0.5);
        stroke(
            draw_list,
            radius,
            start,
            sweep,
            hairline * 4.0,
            color::alpha(color::gold(), 0.16),
            knockout,
        );
        stroke(
            draw_list,
            radius,
            start,
            sweep,
            hairline,
            color::alpha(color::gold_bright(), 0.72),
            knockout,
        );
    }
    // The segments: a faint track, the bar glowing in its colour round a lighter core.
    let track = Color::new(1.0, 1.0, 1.0, 0.07);
    let flash = glass_state.flash(binding, now).filter(|_| moving);
    let mut head = None;
    for segment in arc_segments(&style, shown, ring.cap_inset()) {
        stroke(
            draw_list,
            ring.radius,
            segment.start,
            segment.sweep,
            ring.width,
            track,
            None,
        );
        if segment.amount <= 0.0 {
            continue;
        }
        let (from, length) = (segment.fill_start, segment.fill_sweep);
        stroke(
            draw_list,
            ring.radius,
            from,
            length,
            ring.width * 2.6,
            color::alpha(fill, fill.a * 0.18),
            None,
        );
        stroke(draw_list, ring.radius, from, length, ring.width, fill, None);
        stroke(
            draw_list,
            ring.radius,
            from,
            length,
            ring.width * 0.34,
            color::alpha(lighter(fill, 0.55), fill.a * 0.8),
            None,
        );
        if let Some((faded, _)) = flash {
            // The whole bar lights up a moment with the hit.
            stroke(
                draw_list,
                ring.radius,
                from,
                length,
                ring.width,
                Color::new(1.0, 1.0, 1.0, 0.4 * (1.0 - faded)),
                None,
            );
        }
        head = Some(if style.reversed {
            head.unwrap_or(from)
        } else {
            from + length
        });
    }
    // Over the maximum: the classic look's deeper inner band.
    let over = (ratio - 1.0).clamp(0.0, 1.0);
    if over > 0.0 {
        let deep = super::nameplate_math::saturated(fill);
        for segment in arc_segments(&style, over, ring.cap_inset()) {
            if segment.amount > 0.0 {
                stroke(
                    draw_list,
                    ring.radius,
                    segment.fill_start,
                    segment.fill_sweep,
                    ring.width * 0.55,
                    deep,
                    None,
                );
            }
        }
    }
    // What the hit took: a white light over the lost stretch, fading fast.
    if let Some((faded, before)) = flash {
        let lost = (before.clamp(0.0, 1.0) - shown).max(0.0);
        if lost > 0.0 {
            let fade = 1.0 - faded;
            stroke(
                draw_list,
                ring.radius,
                at(shown),
                sweep * lost,
                ring.width * 2.4,
                Color::new(1.0, 0.95, 0.9, 0.22 * fade),
                None,
            );
            stroke(
                draw_list,
                ring.radius,
                at(shown),
                sweep * lost,
                ring.width,
                Color::new(1.0, 1.0, 1.0, 0.9 * fade * fade),
                None,
            );
        }
    }
    // The head: a bright short stroke at the bar's leading end with a halo, breathing.
    if let Some(head) = head.filter(|_| shown > 0.01) {
        let breath = if moving {
            0.82 + 0.18 * (now as f32 * 0.005).sin()
        } else {
            1.0
        };
        let reach = (ring.width * 1.4 / ring.radius.max(1.0)).min(sweep.abs() * shown);
        let back = if style.reversed { 1.0 } else { -1.0 } * direction * reach;
        stroke(
            draw_list,
            ring.radius,
            head,
            back * 0.2,
            ring.width * 3.2,
            color::alpha(lighter(fill, 0.3), 0.28 * breath * fill.a),
            None,
        );
        stroke(
            draw_list,
            ring.radius,
            head,
            back,
            ring.width * 0.9,
            color::alpha(lighter(fill, 0.75), breath * fill.a),
            None,
        );
    }
    // A rising meter: a light running from its start to its new end.
    if let Some(run) = glass_state.rise(binding, now).filter(|_| moving) {
        let eased = 1.0 - (1.0 - run).powi(2);
        let position = shown * eased;
        let fade = (1.0 - run).min(run * 6.0).clamp(0.0, 1.0);
        let reach = (ring.width * 4.0 / ring.radius.max(1.0)).min(sweep.abs() * position);
        if reach > 0.0 {
            let end = at(position);
            stroke(
                draw_list,
                ring.radius,
                end,
                -direction * reach,
                ring.width * 3.0,
                Color::new(1.0, 0.97, 0.88, 0.4 * fade),
                None,
            );
            stroke(
                draw_list,
                ring.radius,
                end,
                -direction * reach,
                ring.width,
                Color::new(1.0, 1.0, 1.0, fade),
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_counts_to_its_value_and_the_first_shows_at_once() {
        let mut count = Count::default();
        count.aim(100, 1_000, true);
        assert_eq!(count.shown(1_000), 100);
        count.aim(40, 2_000, true);
        assert_eq!(count.shown(2_000), 100);
        let half = count.shown(2_000 + COUNT_MS / 2);
        assert!(half < 100 && half > 40, "{half}");
        assert_eq!(count.shown(2_000 + COUNT_MS), 40);
        // Still: at once.
        count.aim(90, 3_000, false);
        assert_eq!(count.shown(3_000), 90);
        // A clock that went back shows the value.
        count.aim(10, 5_000, true);
        assert_eq!(count.shown(4_000), 10);
    }

    #[test]
    fn a_rise_runs_and_a_fall_flashes_only_after_a_change() {
        let mut glass = Glass::default();
        glass.observe([1.0, 0.5, 1.0, 0.2], 0);
        assert!(glass.flash("health_ratio", 10).is_none(), "first frame");
        glass.observe([0.6, 0.9, 1.0, 0.2], 100);
        let (faded, before) = glass.flash("health_ratio", 150).unwrap();
        assert!(faded < 0.2 && (before - 1.0).abs() < 1e-6);
        assert!(glass.rise("health_ratio", 150).is_none());
        assert!(glass.rise("armor_ratio", 150).is_some());
        assert!(glass.flash("health_ratio", 100 + FLASH_MS).is_none());
        assert!(glass.rise("armor_ratio", 100 + RISE_MS).is_none());
        // A meter left alone marks nothing, nor one the HUD does not follow.
        assert!(glass.rise("force_ratio", 150).is_none());
        assert!(glass.rise("vehicle_ratio", 150).is_none());
    }

    #[test]
    fn the_strings_hold_a_count_only_while_it_counts() {
        let values = |health| ClientHudData {
            health,
            armor: 50,
            force: 100,
            weapon: 5,
            ammo: Some(300),
            saber_style: None,
        };
        let mut glass = Glass::default();
        let mut strings: [String; 4] = Default::default();
        let run = |glass: &mut Glass, health, now, strings: &mut [String; 4]| {
            let [a, b, c, d] = strings;
            glass.count(values(health), now, [a, b, c, d]);
        };
        run(&mut glass, 100, 0, &mut strings);
        // Nothing counts: the HUD's own strings are left as they are.
        assert!(strings.iter().all(String::is_empty));
        run(&mut glass, 20, 1_000, &mut strings);
        assert_eq!(strings[0], "100");
        assert_eq!(strings[3], "300");
        run(&mut glass, 20, 1_000 + COUNT_MS / 3, &mut strings);
        let mid: i32 = strings[0].parse().unwrap();
        assert!(mid < 100 && mid > 20);
        run(&mut glass, 20, 1_000 + COUNT_MS, &mut strings);
        assert_eq!(strings[0], "20");
        assert!(!glass.forget(), "done counting");
    }
}
