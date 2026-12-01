//! Opening many holocrons at once (`docs/cards.md`, "The ceremony"): more than
//! [`super::opening::ONE_BY_ONE`] would take minutes one by one, so they crack open
//! together ([`super::unseal`], every holocron's gem drawn into the finest one as it
//! charges), then their strips run five at a time, stacked: each comes up, pulls back a
//! little and runs, stopping a beat after the one above with a pop in its prize's colour.
//! A grand prize's strip crawls on after the others while they dim, and lands in a burst.
//! At a round's rest the prizes fly up into a tray of every holocron opened, which counts
//! the credits brought so far. Last, everything found flies out of the tray into its
//! place, the finest first, with the totals counting up. Enter skips to the stops, then
//! to the next five, then ends it; Tab skips straight to the finds. All of it is worked
//! out from one clock ([`moment`]), so a world shot draws any moment.

use super::opening::{
    BAND, BAND_GAP, Prize, UNSEAL, credits_line, glow, marker, prize_light, shards_line, smooth,
    strip_ends,
};
use super::*;
use crate::audio::ui_cues::{self, Cue};
use crate::cards;
use crate::menu::sjk::{Frame, color, kit, text};
use crate::menu_widgets::TextFamily;
use sjk_ui::{Color, DrawCommand, FontWeight, TextAlign};
use std::f32::consts::{PI, TAU};

/// Strips at a time.
pub(super) const ROWS: usize = 5;
/// A round's strips coming up (each [`ENTER_STAGGER`] after the one above) and pulling
/// back [`WINDUP`] of a tile over the last [`WINDUP_TIME`] of it, before they run.
const ENTER: f32 = 0.5;
const ENTER_IN: f32 = 0.3;
const ENTER_STAGGER: f32 = 0.05;
const WINDUP: f32 = 0.35;
const WINDUP_TIME: f32 = 0.22;
/// The top strip's run (seconds); each below stops [`STAGGER`] later, and one holding a
/// grand prize crawls on [`GRAND_HOLD`] longer.
const RUN: f32 = 3.2;
const STAGGER: f32 = 0.3;
const GRAND_HOLD: f32 = 1.0;
/// A round's rest after its last stop: the prizes lit, then from [`REST_FLY`] flying into
/// the tray for [`FLY_TRAY`], the strips fading.
const REST: f32 = 1.35;
const REST_FLY: f32 = 0.55;
const FLY_TRAY: f32 = 0.5;
/// A prize's pop when its strip stops, and its ring's.
const POP: f32 = 0.35;
const RING: f32 = 0.45;
/// The strips' band (frame pixels): left and right, the top one's top, the gap between.
const LEFT: f32 = 230.0;
const RIGHT: f32 = 1_720.0;
const MIDDLE_X: f32 = 975.0;
const HEADER_Y: f32 = 56.0;
const TOP: f32 = 170.0;
const ROW_GAP: f32 = 22.0;
/// The tray of every holocron opened (frame pixels): its middle's height, the most it
/// spans, and a slot's widest pitch.
const TRAY_Y: f32 = 128.0;
/// Where the tray rises to once the finds are laid out, above their title, and how long
/// it takes.
const TRAY_FOUND_Y: f32 = 36.0;
const TRAY_RISE: f32 = 0.3;
const TRAY_SPAN: f32 = 900.0;
const TRAY_PITCH: f32 = 32.0;
/// The finds laid out at the end: at most this many a row, this wide, from this high.
const PER_ROW: usize = 10;
const FOUND_WIDTH: f32 = 140.0;
const FOUND_GAP: f32 = 24.0;
const FOUND_TOP: f32 = 230.0;
const FOUND_ROW: f32 = FOUND_WIDTH * cards::look::ASPECT + 92.0;
/// Each find's flight from the tray to its place, the beat between them (a grand one
/// waits [`GRAND_BEAT`] more, so it lands on its own), and its pop on arrival.
const FLY_FOUND: f32 = 0.4;
const FOUND_BEAT: f32 = 0.08;
const GRAND_BEAT: f32 = 0.3;
const FOUND_IN: f32 = 0.25;
/// The gems drawn into the holocron as it charges: how far out they start (frame pixels).
const GEMS_OUT: f32 = 300.0;

/// The strip's height for its tiles, and the step from one strip to the next.
fn strip_height() -> f32 {
    strip::STACKED.tile * cards::look::ASPECT
}

fn row_step() -> f32 {
    strip_height() + BAND_GAP + BAND + ROW_GAP
}

/// A pop's swell `t` seconds after it began, `length` long: up quickly, then settling
/// (0 before and after).
fn pop(t: f32, length: f32) -> f32 {
    if !(0.0..length).contains(&t) {
        return 0.0;
    }
    let u = t / length;
    (u * PI).sin() * (1.0 - u) * 1.6
}

/// Ease in (a flight's start is slow, its arrival quick).
fn ease_in(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// How the batch's clock is laid out: how many opened and which are grand (a bit each,
/// the first 64), which decide each round's length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Plan {
    count: usize,
    grand: u64,
}

impl Plan {
    pub(super) fn of(shown: &[Prize]) -> Self {
        let grand = shown
            .iter()
            .take(64)
            .enumerate()
            .filter(|(_, prize)| prize.item().grand())
            .fold(0, |mask, (at, _)| mask | 1 << at);
        Self {
            count: shown.len(),
            grand,
        }
    }

    fn is_grand(self, at: usize) -> bool {
        at < 64 && self.grand & (1 << at) != 0
    }

    /// The rounds of strips.
    fn rounds(self) -> usize {
        self.count.div_ceil(ROWS)
    }

    /// The strips in round `round`.
    fn rows(self, round: usize) -> usize {
        self.count.saturating_sub(round * ROWS).min(ROWS)
    }

    /// How long row `row` of round `round` runs once it is off.
    fn running(self, round: usize, row: usize) -> f32 {
        let hold = if self.is_grand(round * ROWS + row) {
            GRAND_HOLD
        } else {
            0.0
        };
        RUN + STAGGER * row as f32 + hold
    }

    /// When round `round`'s last strip stops, seconds into it.
    fn stop(self, round: usize) -> f32 {
        ENTER
            + (0..self.rows(round))
                .map(|row| self.running(round, row))
                .fold(0.0, f32::max)
    }

    /// When round `round`'s last plain (not grand) strip stops, seconds into its run; 0
    /// with none.
    fn plain_stop(self, round: usize) -> f32 {
        (0..self.rows(round))
            .filter(|row| !self.is_grand(round * ROWS + row))
            .map(|row| self.running(round, row))
            .fold(0.0, f32::max)
    }

    /// When round `round` begins, seconds into the batch.
    fn start(self, round: usize) -> f32 {
        UNSEAL + (0..round).map(|r| self.stop(r) + REST).sum::<f32>()
    }

    /// When the finds are laid out, seconds into the batch.
    fn found_start(self) -> f32 {
        self.start(self.rounds())
    }

    /// When holocron `at`'s prize reaches the tray, seconds into the batch.
    fn in_tray(self, at: usize) -> f32 {
        let round = at / ROWS;
        self.start(round) + self.stop(round) + REST_FLY + FLY_TRAY
    }
}

/// Where the batch is `elapsed` seconds in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Moment {
    /// The holocrons cracking open, seconds in.
    Unseal(f32),
    /// Strips of round `round` (from 0), seconds into it.
    Round { round: usize, within: f32 },
    /// Everything found laid out, seconds since.
    Found(f32),
}

pub(super) fn moment(elapsed: f32, plan: Plan) -> Moment {
    if elapsed < UNSEAL {
        return Moment::Unseal(elapsed.max(0.0));
    }
    let mut start = UNSEAL;
    for round in 0..plan.rounds() {
        let length = plan.stop(round) + REST;
        if elapsed < start + length {
            return Moment::Round {
                round,
                within: elapsed - start,
            };
        }
        start += length;
    }
    Moment::Found(elapsed - start)
}

/// Whether the finds are laid out (Enter is Done).
pub(super) fn summing_up(elapsed: f32, plan: Plan) -> bool {
    matches!(moment(elapsed, plan), Moment::Found(_))
}

/// Where Enter takes the batch from `elapsed`: out of the unseal to the first round's
/// stops, a running round to its stops, a round at rest to the next (or to the finds),
/// the finds coming in to all in place; `None` ends it.
pub(super) fn skip(elapsed: f32, plan: Plan, order: &[usize]) -> Option<f32> {
    match moment(elapsed, plan) {
        Moment::Unseal(_) => Some(plan.start(0) + plan.stop(0)),
        Moment::Round { round, within } if within < plan.stop(round) => {
            Some(plan.start(round) + plan.stop(round))
        }
        Moment::Round { round, .. } => Some(plan.start(round + 1)),
        Moment::Found(since) if since < found_settled(plan, order) => {
            Some(plan.found_start() + found_settled(plan, order))
        }
        Moment::Found(_) => None,
    }
}

/// Where Tab takes the batch from `elapsed`: straight to the finds flying out of the
/// tray, else as Enter.
pub(super) fn skip_all(elapsed: f32, plan: Plan, order: &[usize]) -> Option<f32> {
    if summing_up(elapsed, plan) {
        skip(elapsed, plan, order)
    } else {
        Some(plan.found_start())
    }
}

/// When the find laid out `slot`th (in `order`, the finest first) leaves the tray,
/// seconds after the finds begin: a beat after the one before, a grand one a longer beat.
fn departs(plan: Plan, order: &[usize], slot: usize) -> f32 {
    let grand_before = order[..slot.min(order.len())]
        .iter()
        .filter(|&&at| plan.is_grand(at))
        .count();
    FOUND_BEAT * slot as f32 + GRAND_BEAT * grand_before as f32
}

/// Seconds until the last find is in, after the finds begin.
fn found_settled(plan: Plan, order: &[usize]) -> f32 {
    departs(plan, order, order.len().saturating_sub(1)) + FLY_FOUND + FOUND_IN
}

/// The order the finds are laid out in: the finest first, else as opened.
pub(super) fn finest_first(shown: &[Prize]) -> [usize; sjk_identity::OPEN_MAX] {
    let mut order = [0; sjk_identity::OPEN_MAX];
    let count = shown.len().min(order.len());
    for (at, slot) in order.iter_mut().enumerate().take(count) {
        *slot = at;
    }
    order[..count].sort_by_key(|&at| std::cmp::Reverse(shown[at].item().grade()));
    order
}

/// The finds' order for `shown`, cut to how many are laid out.
fn laid_out(shown: &[Prize]) -> ([usize; sjk_identity::OPEN_MAX], usize) {
    (finest_first(shown), shown.len().min(sjk_identity::OPEN_MAX))
}

/// Where Enter takes the batch of `shown` from `elapsed` ([`skip`]).
pub(super) fn skip_shown(elapsed: f32, shown: &[Prize]) -> Option<f32> {
    let (order, count) = laid_out(shown);
    skip(elapsed, Plan::of(shown), &order[..count])
}

/// Where Tab takes the batch of `shown` from `elapsed` ([`skip_all`]).
pub(super) fn skip_all_shown(elapsed: f32, shown: &[Prize]) -> Option<f32> {
    let (order, count) = laid_out(shown);
    skip_all(elapsed, Plan::of(shown), &order[..count])
}

/// For a world shot: the batch of `shown`'s clock `from_stop` seconds after round
/// `round`'s last strip stops (negative: before).
#[cfg(test)]
pub(crate) fn round_at(shown: &[Prize], round: usize, from_stop: f32) -> f32 {
    let plan = Plan::of(shown);
    plan.start(round) + plan.stop(round) + from_stop
}

/// For a world shot: the batch of `shown`'s clock `since` seconds into its finds (past
/// their settling with `settled`).
#[cfg(test)]
pub(crate) fn found_at(shown: &[Prize], since: f32, settled: bool) -> f32 {
    let (order, count) = laid_out(shown);
    let plan = Plan::of(shown);
    let after = if settled {
        found_settled(plan, &order[..count])
    } else {
        0.0
    };
    plan.found_start() + after + since
}

/// The tier the batch cracks open in: its finest holocron's (a kyber crystal's only when
/// no holocron is among them).
pub(super) fn lead_tier(shown: &[Prize]) -> usize {
    shown
        .iter()
        .map(Prize::tier)
        .filter(|&tier| tier < holocrons::COUNT)
        .max()
        .or_else(|| shown.first().map(Prize::tier))
        .unwrap_or(0)
}

/// The middle of holocron `at`'s slot in the tray of `count` (frame pixels), and a
/// slot's size.
fn tray_slot(at: usize, count: usize) -> ([f32; 2], f32) {
    let pitch = (TRAY_SPAN / count.max(1) as f32).min(TRAY_PITCH);
    let x = MIDDLE_X - pitch * (count.saturating_sub(1)) as f32 * 0.5 + at as f32 * pitch;
    ([x, TRAY_Y], pitch * 0.75)
}

/// The tray's height `since` seconds into the finds (`None`: before them): it rises
/// clear of the finds' title and totals.
fn tray_y(since: Option<f32>) -> f32 {
    since.map_or(TRAY_Y, |since| {
        lerp(TRAY_Y, TRAY_FOUND_Y, smooth(since / TRAY_RISE))
    })
}

/// Where the find laid out `slot`th of `count` stands (its left and top, frame pixels).
fn found_place(slot: usize, count: usize) -> [f32; 2] {
    let row = slot / PER_ROW;
    let in_row = (count - row * PER_ROW).min(PER_ROW);
    let row_width = in_row as f32 * (FOUND_WIDTH + FOUND_GAP) - FOUND_GAP;
    [
        MIDDLE_X - row_width * 0.5 + (slot % PER_ROW) as f32 * (FOUND_WIDTH + FOUND_GAP),
        FOUND_TOP + row as f32 * FOUND_ROW,
    ]
}

/// What a prize brought in credits and kyber shards.
fn brought(prize: &Prize) -> (u64, u64) {
    match prize {
        Prize::Card(card) => (card.credits, card.shards),
        Prize::Shards(pile) => (0, pile.shards),
        Prize::Shader(_) => (0, 0),
    }
}

fn batch_label(shown: &[Prize], opened: bool) -> String {
    crate::terms::say_owned(format!(
        "{} holocrons{}",
        shown.len(),
        if opened { " opened" } else { "" }
    ))
}

impl Panel {
    /// The batch `elapsed` seconds in.
    pub(super) fn draw_batch(
        &mut self,
        frame: &Frame,
        viewport: [f32; 2],
        shown: &[Prize],
        elapsed: f32,
        seconds: f32,
    ) {
        let plan = Plan::of(shown);
        match moment(elapsed, plan) {
            Moment::Unseal(within) => {
                self.draw_unseal(
                    frame,
                    viewport,
                    lead_tier(shown),
                    within,
                    format_args!("{}", batch_label(shown, false)),
                    None,
                );
                self.draw_gems(frame, shown, within);
            }
            Moment::Round { round, within } => {
                if self.played.round != round {
                    self.played.round = round;
                    self.played.tick = [0; ROWS];
                    self.played.landed = 0;
                    self.played.flown = false;
                }
                self.draw_round(frame, viewport, shown, plan, round, within, seconds);
                self.draw_tray(frame, shown, plan, elapsed, None, seconds);
            }
            Moment::Found(since) => {
                let (order, count) = laid_out(shown);
                self.draw_tray(
                    frame,
                    shown,
                    plan,
                    elapsed,
                    Some((&order[..count], since)),
                    seconds,
                );
                self.draw_found(
                    frame,
                    viewport,
                    shown,
                    plan,
                    &order[..count],
                    since,
                    seconds,
                );
            }
        }
    }

    /// Every holocron's gem in its tier's colour, `within` seconds into the unseal:
    /// circling the one cracking open and drawn into it as it charges.
    fn draw_gems(&mut self, frame: &Frame, shown: &[Prize], within: f32) {
        let s = frame.s;
        let charge = (within / UNSEAL).clamp(0.0, 1.0);
        let pull = smooth(charge * 1.15);
        let radius = GEMS_OUT * (1.0 - pull) + 40.0 * pull;
        let alpha = smooth(within / 0.3) * (1.0 - smooth((charge - 0.75) / 0.15));
        if alpha <= 0.0 {
            return;
        }
        let [cx, cy] = frame.point(super::unseal::MIDDLE[0], super::unseal::MIDDLE[1]);
        let count = shown.len().min(sjk_identity::OPEN_MAX * 2);
        let turn = within * (0.8 + 3.0 * charge * charge);
        let size = 14.0 * s;
        for (at, prize) in shown.iter().take(count).enumerate() {
            let angle = at as f32 / count as f32 * TAU + turn;
            let (sin, cos) = angle.sin_cos();
            let [x, y] = [cx + cos * radius * s, cy + sin * radius * s * 0.8];
            let colour = holocrons::slot(prize.tier()).colour;
            let list = self.ui.draw_list_mut();
            // Its streak back along its path, longer as it speeds up.
            let back = angle - 0.12 - 0.25 * charge;
            let (back_sin, back_cos) = back.sin_cos();
            let _ = list.push(DrawCommand::Line {
                from: [cx + back_cos * radius * s, cy + back_sin * radius * s * 0.8],
                to: [x, y],
                width: 4.0 * s,
                color: color::alpha(colour, 0.35 * alpha),
            });
            let _ = list.push(DrawCommand::RoundedRect {
                rect: sjk_ui::Rect::new(x - size * 1.1, y - size * 1.1, size * 2.2, size * 2.2),
                radius: size * 1.1,
                color: color::alpha(colour, 0.22 * alpha),
            });
            let _ = list.push(DrawCommand::RoundedRect {
                rect: sjk_ui::Rect::new(x - size * 0.5, y - size * 0.5, size, size),
                radius: size * 0.25,
                color: color::alpha(colour, alpha),
            });
        }
    }

    /// Round `round`'s strips, `within` seconds in.
    #[allow(clippy::too_many_arguments)]
    fn draw_round(
        &mut self,
        frame: &Frame,
        viewport: [f32; 2],
        shown: &[Prize],
        plan: Plan,
        round: usize,
        within: f32,
        seconds: f32,
    ) {
        let s = frame.s;
        let first = round * ROWS;
        let these = &shown[first..(first + ROWS).min(shown.len())];
        text(
            &mut self.ui,
            TextFamily::Display,
            format_args!(
                "{}",
                crate::terms::say(&format!(
                    "{} {} to {} of {}",
                    "Holocrons",
                    first + 1,
                    first + these.len(),
                    shown.len()
                ))
            ),
            frame.rect(MIDDLE_X - 500.0, HEADER_Y, 1_000.0, 40.0),
            28.0 * s,
            color::text(),
            FontWeight::Semibold,
            TextAlign::Center,
        );
        let geometry = strip::STACKED;
        let height = strip_height();
        let stop = plan.stop(round);
        let spin = within - ENTER;
        // While a grand prize's strip crawls on alone, the others dim.
        let plain = plan.plain_stop(round);
        let hush = if stop - ENTER > plain && plain > 0.0 {
            smooth((spin - plain) / 0.4) * (1.0 - smooth((spin - (stop - ENTER)) / 0.3))
        } else {
            0.0
        };
        // The strips fade as their prizes fly to the tray.
        let fly = ease_in((within - stop - REST_FLY) / FLY_TRAY);
        let leaving = smooth((within - stop - REST_FLY) / (REST - REST_FLY));
        for (row, prize) in these.iter().enumerate() {
            let at = first + row;
            let grand_row = plan.is_grand(at);
            let enter = smooth((within - row as f32 * ENTER_STAGGER) / ENTER_IN);
            let top = TOP + row as f32 * row_step() + 24.0 * (1.0 - enter);
            let tier = holocrons::slot(prize.tier());
            let item = prize.item();
            let running = plan.running(round, row);
            let run = strip::run(prize.holocron(), geometry);
            let windup = WINDUP * geometry.pitch();
            let (distance, speed) = if spin < 0.0 {
                let back = smooth((within - (ENTER - WINDUP_TIME)) / WINDUP_TIME);
                (-windup * back, 0.0)
            } else {
                let t = spin / running;
                (
                    -windup + (run + windup) * strip::travelled(t),
                    (run + windup) * strip::speed(t, running),
                )
            };
            let under = strip::under_marker(distance, geometry);
            if spin >= 0.0 && under != self.played.tick[row] {
                self.played.tick[row] = under;
                ui_cues::post(Cue::CrateTick);
            }
            let landed = spin - running;
            let settled = landed >= 0.0;
            if settled && self.played.landed & (1 << row) == 0 {
                self.played.landed |= 1 << row;
                if item.grand() {
                    ui_cues::post(Cue::Medal);
                    ui_cues::post(Cue::HolocronOpen);
                } else {
                    ui_cues::post(Cue::CrateLand);
                }
            }
            let lit = if settled { smooth(landed / 0.3) } else { 0.0 };
            let quiet = if grand_row { 1.0 } else { 1.0 - 0.55 * hush };
            let opacity = enter * quiet * (1.0 - 0.9 * leaving);
            if opacity <= 0.0 {
                continue;
            }
            let _ = self
                .ui
                .draw_list_mut()
                .push(DrawCommand::PushOpacity(opacity));
            let middle = [MIDDLE_X, top + height * 0.5];
            // The holocron's tier at the strip's left.
            text(
                &mut self.ui,
                TextFamily::Body,
                format_args!("{}", tier.label),
                frame.rect(40.0, middle[1] - 14.0, LEFT - 60.0, 28.0),
                19.0 * s,
                tier.colour,
                FontWeight::Semibold,
                TextAlign::End,
            );
            if lit > 0.0 && fly < 1.0 {
                prize_light(
                    &mut self.ui,
                    frame,
                    middle,
                    item,
                    lit * (1.0 - fly),
                    seconds,
                    if item.grand() { 0.6 } else { 0.45 },
                );
            }
            let tiles = strip::strip(prize.tier(), prize.holocron(), item);
            let _ = self
                .ui
                .draw_list_mut()
                .push(DrawCommand::PushClip(frame.rect(
                    LEFT,
                    top - 20.0,
                    RIGHT - LEFT,
                    height + 40.0,
                )));
            let swell = 1.0 + 0.16 * pop(landed, POP);
            let mut winner = None;
            for (index, tile) in tiles.iter().enumerate() {
                let x = MIDDLE_X - geometry.tile * 0.5 + index as f32 * geometry.pitch() - distance;
                if x + geometry.tile * 2.0 < LEFT || x > RIGHT {
                    continue;
                }
                let won = index == strip::WIN;
                if won {
                    winner = Some(x);
                    if fly > 0.0 {
                        continue;
                    }
                }
                let lift = if won { 8.0 * lit } else { 0.0 };
                let dim = if won { 1.0 } else { 1.0 - 0.65 * lit };
                let width = if won {
                    geometry.tile * swell
                } else {
                    geometry.tile
                };
                let grow = width - geometry.tile;
                self.strip_tile(
                    frame,
                    *tile,
                    [
                        x - grow * 0.5,
                        top - lift - grow * cards::look::ASPECT * 0.5,
                        width,
                    ],
                    if won { lit } else { 0.0 },
                    dim,
                    speed,
                    seconds,
                );
            }
            let _ = self.ui.draw_list_mut().push(DrawCommand::PopClip);
            strip_ends(
                &mut self.ui,
                frame,
                [LEFT, RIGHT],
                top - 20.0,
                height + 40.0,
            );
            let marker_alpha = if grand_row && !settled {
                0.95 * (1.0 - hush) + hush * (0.75 + 0.25 * (seconds * 9.0).sin())
            } else {
                0.95
            };
            marker(
                &mut self.ui,
                frame,
                MIDDLE_X,
                // Its points stay clear of the strips above and below.
                [top - 4.0, top + height + BAND_GAP + BAND + 4.0],
                color::alpha(tier.colour, marker_alpha),
                0.4,
            );
            if let Some(x) = winner {
                self.landing_pop(frame, viewport, item, [x, top], landed);
            }
            let _ = self.ui.draw_list_mut().push(DrawCommand::PopOpacity);
            // The prize flies up into its slot of the tray.
            // Only once it has left: at 0 the strip still draws it, lifted and swollen.
            if let Some(x) = winner.filter(|_| fly > 0.0 && fly < 1.0) {
                let (to, chip) = tray_slot(at, shown.len());
                let from = [x + geometry.tile * 0.5, top + height * 0.5];
                let width = lerp(geometry.tile, chip, fly);
                let centre = [
                    lerp(from[0], to[0], fly),
                    lerp(from[1], to[1], fly) - (fly * PI).sin() * 70.0,
                ];
                let fade = 1.0 - smooth((fly - 0.75) / 0.25);
                let _ = self.ui.draw_list_mut().push(DrawCommand::PushOpacity(fade));
                self.tile(
                    frame,
                    item,
                    [
                        centre[0] - width * 0.5,
                        centre[1] - width * cards::look::ASPECT * 0.5,
                        width,
                    ],
                    1.0,
                    seconds,
                );
                let _ = self.ui.draw_list_mut().push(DrawCommand::PopOpacity);
            }
        }
        if fly > 0.0 && !self.played.flown {
            self.played.flown = true;
            ui_cues::post(Cue::Reveal);
        }
        // The holocrons' flash fades over the first round.
        if round == 0 {
            super::unseal::flash(
                &mut self.ui,
                viewport,
                holocrons::slot(lead_tier(shown)).colour,
                1.0 - within / super::unseal::FLASH_OUT,
            );
        }
    }

    /// A prize's strip coming to rest, `landed` seconds since, its tile at `[x, top]`
    /// (frame pixels): a white flash over the tile and a ring running out in its colour;
    /// a grand one's ring twice and the window lit in its colour.
    fn landing_pop(
        &mut self,
        frame: &Frame,
        viewport: [f32; 2],
        item: strip::Item,
        [x, top]: [f32; 2],
        landed: f32,
    ) {
        if !(0.0..1.0).contains(&landed) {
            return;
        }
        let s = frame.s;
        let tile = strip::STACKED.tile;
        let height = strip_height();
        let colour = item.colour();
        let white = (1.0 - landed / 0.25).max(0.0);
        if white > 0.0 {
            let _ = self.ui.draw_list_mut().push(DrawCommand::RoundedRect {
                rect: frame.rect(x, top, tile, height),
                radius: 8.0 * s,
                color: color::alpha(Color::new(1.0, 1.0, 1.0, 1.0), 0.55 * white),
            });
        }
        let [cx, cy] = frame.point(x + tile * 0.5, top + height * 0.5);
        let rings: &[(f32, f32)] = if item.grand() {
            &[(0.0, 1.2), (0.12, 2.0)]
        } else {
            &[(0.0, 0.9)]
        };
        for &(delay, reach) in rings {
            let u = (landed - delay) / RING;
            if !(0.0..1.0).contains(&u) {
                continue;
            }
            let eased = 1.0 - (1.0 - u) * (1.0 - u);
            let _ = self.ui.draw_list_mut().push(DrawCommand::Arc {
                center: [cx, cy],
                radius: (height * 0.45 + height * reach * 0.5 * eased) * s,
                width: (7.0 * (1.0 - u) + 1.0) * s,
                start: 0.0,
                sweep: TAU,
                color: color::alpha(colour, 0.85 * (1.0 - u)),
                knockout: None,
            });
        }
        if item.grand() {
            let lit = (1.0 - landed / 0.6).max(0.0);
            if lit > 0.0 {
                let _ = self.ui.draw_list_mut().push(DrawCommand::SolidRect {
                    rect: sjk_ui::Rect::new(0.0, 0.0, viewport[0], viewport[1]),
                    color: color::alpha(colour, 0.22 * lit * lit),
                });
            }
        }
    }

    /// The tray of every holocron opened at `elapsed`: an empty slot each, filled in its
    /// prize's colour with a pop when its prize flies in (a grand one ringed in gold),
    /// and the credits and shards in so far at its right. Once the finds are laid out
    /// (`found`: their order and seconds since), each leaves its slot on its beat and the
    /// empty slots fade.
    fn draw_tray(
        &mut self,
        frame: &Frame,
        shown: &[Prize],
        plan: Plan,
        elapsed: f32,
        found: Option<(&[usize], f32)>,
        seconds: f32,
    ) {
        let s = frame.s;
        let count = shown.len();
        let fade = found.map_or(1.0, |(_, since)| 1.0 - smooth(since / 0.4));
        let (mut credits, mut shards) = (0_u64, 0_u64);
        let y = tray_y(found.map(|(_, since)| since));
        for (at, prize) in shown.iter().enumerate() {
            let ([x, _], chip) = tray_slot(at, count);
            let since = elapsed - plan.in_tray(at);
            let gone = found.is_some_and(|(order, since)| {
                order
                    .iter()
                    .position(|&laid| laid == at)
                    .is_none_or(|slot| since >= departs(plan, order, slot))
            });
            let list = self.ui.draw_list_mut();
            if fade > 0.0 {
                let _ = list.push(DrawCommand::Border {
                    rect: frame.rect(x - chip * 0.5, y - chip * 0.5, chip, chip),
                    radius: chip * 0.25 * s,
                    width: 1.5 * s,
                    color: color::alpha(color::quiet(), 0.35 * fade),
                });
            }
            if since < 0.0 || gone {
                continue;
            }
            let (brought_credits, brought_shards) = brought(prize);
            credits += brought_credits;
            shards += brought_shards;
            let item = prize.item();
            let colour = item.colour();
            let size = chip * (1.0 + 0.45 * pop(since, 0.3));
            if item.grand() {
                let breath = 0.5 + 0.5 * (seconds * 4.0 + at as f32).sin();
                glow(
                    &mut self.ui,
                    frame,
                    [x, y],
                    chip * 1.2,
                    colour,
                    0.35 + 0.2 * breath,
                );
            }
            let list = self.ui.draw_list_mut();
            let _ = list.push(DrawCommand::RoundedRect {
                rect: frame.rect(x - size * 0.5, y - size * 0.5, size, size),
                radius: size * 0.25 * s,
                color: color::alpha(colour, 0.9),
            });
            if item.grand() {
                let _ = list.push(DrawCommand::Border {
                    rect: frame.rect(x - size * 0.5, y - size * 0.5, size, size),
                    radius: size * 0.25 * s,
                    width: 2.0 * s,
                    color: color::gold_bright(),
                });
            }
            let white = (1.0 - since / 0.2).max(0.0);
            if white > 0.0 {
                let _ = list.push(DrawCommand::RoundedRect {
                    rect: frame.rect(x - size * 0.5, y - size * 0.5, size, size),
                    radius: size * 0.25 * s,
                    color: color::alpha(Color::new(1.0, 1.0, 1.0, 1.0), 0.7 * white),
                });
            }
        }
        // What came in so far, at the tray's right (the finds count their own).
        if found.is_some() {
            return;
        }
        let ([right, _], chip) = tray_slot(count.saturating_sub(1), count);
        let mut x = right + chip + 90.0;
        if credits > 0 {
            credits_line(
                &mut self.ui,
                frame,
                x,
                TRAY_Y - 15.0,
                &format!("+{}", cards::credits_text(credits)),
                24.0,
                1.0,
            );
            x += 170.0;
        }
        if shards > 0 {
            shards_line(
                &mut self.ui,
                frame,
                x,
                TRAY_Y - 15.0,
                &format!("+{}", crate::economy::shards_text(shards)),
                24.0,
                1.0,
            );
        }
    }

    /// Everything found, `since` seconds after the last round: each flying out of the
    /// tray to its place on its beat (the finest first, a grand one on its own with a
    /// burst), popping in; the credits and shards they brought counting up; Done.
    #[allow(clippy::too_many_arguments)]
    fn draw_found(
        &mut self,
        frame: &Frame,
        viewport: [f32; 2],
        shown: &[Prize],
        plan: Plan,
        order: &[usize],
        since: f32,
        seconds: f32,
    ) {
        let s = frame.s;
        let count = order.len();
        let settled = found_settled(plan, order);
        if since >= settled && !self.played.entered {
            self.played.entered = true;
            ui_cues::post(Cue::Achievement);
        }
        text(
            &mut self.ui,
            TextFamily::Display,
            format_args!("{}", batch_label(shown, true)),
            frame.rect(MIDDLE_X - 500.0, 80.0, 1_000.0, 50.0),
            40.0 * s,
            color::text(),
            FontWeight::Semibold,
            TextAlign::Center,
        );
        let (credits, shards) = shown
            .iter()
            .map(brought)
            .fold((0, 0), |(c, h), (a, b)| (c + a, h + b));
        // The totals count up as the finds come in.
        let counted = {
            let t = ((since - FLY_FOUND) / (settled - FLY_FOUND).max(0.1)).clamp(0.0, 1.0);
            1.0 - (1.0 - t) * (1.0 - t)
        };
        let part = |total: u64| (total as f64 * f64::from(counted)).round() as u64;
        // Side by side when both came.
        let apart = if credits > 0 && shards > 0 {
            170.0
        } else {
            0.0
        };
        let words_in = (since / 0.4).min(1.0);
        if credits > 0 {
            credits_line(
                &mut self.ui,
                frame,
                MIDDLE_X - apart,
                142.0,
                &format!("+{}", cards::credits_text(part(credits))),
                32.0,
                words_in,
            );
        }
        if shards > 0 {
            shards_line(
                &mut self.ui,
                frame,
                MIDDLE_X + apart,
                142.0,
                &format!("+{}", crate::economy::shards_text(part(shards))),
                32.0,
                words_in,
            );
        }
        let faces = cards::faces::current();
        let height = FOUND_WIDTH * cards::look::ASPECT;
        let mut arrived = 0;
        let mut grand_arrived = false;
        for (slot, &at) in order.iter().enumerate() {
            let prize = &shown[at];
            let item = prize.item();
            let [x, y] = found_place(slot, count);
            let flight = (since - departs(plan, order, slot)) / FLY_FOUND;
            if flight < 0.0 {
                continue;
            }
            if flight < 1.0 {
                // On its way: a gem of its colour growing as it comes.
                let ([from_x, _], chip) = tray_slot(at, shown.len());
                let from = [from_x, tray_y(Some(since))];
                let f = smooth(flight);
                let to = [x + FOUND_WIDTH * 0.5, y + height * 0.5];
                let size = lerp(chip, 64.0, f);
                let centre = [lerp(from[0], to[0], f), lerp(from[1], to[1], f)];
                let colour = item.colour();
                glow(&mut self.ui, frame, centre, size * 0.9, colour, 0.45);
                let _ = self.ui.draw_list_mut().push(DrawCommand::RoundedRect {
                    rect: frame.rect(centre[0] - size * 0.5, centre[1] - size * 0.5, size, size),
                    radius: size * 0.25 * s,
                    color: color::alpha(colour, 0.9),
                });
                continue;
            }
            let landed = (flight - 1.0) * FLY_FOUND;
            arrived += 1;
            grand_arrived |= item.grand() && arrived > self.played.arrived;
            let come = smooth(landed / FOUND_IN);
            if item.grand() {
                // Its rays stay in its own column, above its band: never over a
                // neighbour or the words under it.
                let _ = self
                    .ui
                    .draw_list_mut()
                    .push(DrawCommand::PushClip(frame.rect(
                        x - FOUND_GAP * 0.5,
                        y - 50.0,
                        FOUND_WIDTH + FOUND_GAP,
                        height + BAND_GAP + BAND + 50.0,
                    )));
                prize_light(
                    &mut self.ui,
                    frame,
                    [x + FOUND_WIDTH * 0.5, y + height * 0.5],
                    item,
                    come,
                    seconds,
                    0.5,
                );
                let _ = self.ui.draw_list_mut().push(DrawCommand::PopClip);
                let lit = (1.0 - landed / 0.5).max(0.0);
                if lit > 0.0 {
                    let _ = self.ui.draw_list_mut().push(DrawCommand::SolidRect {
                        rect: sjk_ui::Rect::new(0.0, 0.0, viewport[0], viewport[1]),
                        color: color::alpha(item.colour(), 0.18 * lit * lit),
                    });
                }
            }
            let swell = 1.0 + 0.12 * pop(landed, 0.35);
            let width = FOUND_WIDTH * swell;
            let [px, py] = [
                x - (width - FOUND_WIDTH) * 0.5,
                y - (width - FOUND_WIDTH) * cards::look::ASPECT * 0.5,
            ];
            let _ = self.ui.draw_list_mut().push(DrawCommand::PushOpacity(come));
            match prize {
                Prize::Card(card) => cards::look::draw(
                    &mut self.ui,
                    frame,
                    [px, py, width],
                    cards::look::Card {
                        rarity: card.rarity,
                        finish: card.finish,
                        edition: "",
                        face: cards::shown(&faces, card.card.as_deref()),
                        tilt: None,
                        dim: false,
                        label: false,
                    },
                    seconds,
                    1.0,
                    1.0,
                ),
                Prize::Shader(_) | Prize::Shards(_) => {
                    self.tile(frame, item, [px, py, width], 1.0, seconds);
                }
            }
            let white = (1.0 - landed / 0.25).max(0.0);
            if white > 0.0 {
                let _ = self.ui.draw_list_mut().push(DrawCommand::RoundedRect {
                    rect: frame.rect(px, py, width, width * cards::look::ASPECT),
                    radius: 10.0 * s,
                    color: color::alpha(Color::new(1.0, 1.0, 1.0, 1.0), 0.5 * white),
                });
            }
            // The finest find, when it is a grand one, is named so above it.
            if slot == 0 && item.grand() {
                text(
                    &mut self.ui,
                    TextFamily::Body,
                    format_args!("Best find"),
                    frame.rect(x - 20.0, y - 28.0, FOUND_WIDTH + 40.0, 22.0),
                    15.0 * s,
                    color::gold_bright(),
                    FontWeight::Semibold,
                    TextAlign::Center,
                );
            }
            // A card found in the packs takes its rank's or rarity's colour.
            let colour = match prize {
                Prize::Card(card) => {
                    cards::tone_in(&faces, card.rarity, card.card.as_deref()).colour
                }
                Prize::Shader(_) | Prize::Shards(_) => item.colour(),
            };
            let _ = self.ui.draw_list_mut().push(DrawCommand::RoundedRect {
                rect: frame.rect(x, y + height + BAND_GAP, FOUND_WIDTH, BAND),
                radius: BAND * 0.5 * s,
                color: color::alpha(colour, 0.9),
            });
            self.found_words(
                frame,
                prize,
                item,
                colour,
                [x, y + height + BAND_GAP + BAND + 8.0],
            );
            let _ = self.ui.draw_list_mut().push(DrawCommand::PopOpacity);
        }
        // A blip a find coming in, the fanfare for a grand one.
        if arrived > self.played.arrived {
            self.played.arrived = arrived;
            ui_cues::post(if grand_arrived {
                Cue::Medal
            } else {
                Cue::Reveal
            });
        }
        let done = smooth((since - settled) / 0.3);
        text(
            &mut self.ui,
            TextFamily::Body,
            format_args!(
                "Cards are on the Collection's Cards tab, kybers on its Kybers tab; kyber shards craft kybers."
            ),
            frame.rect(MIDDLE_X - 600.0, 836.0, 1_200.0, 26.0),
            17.0 * s,
            color::alpha(color::quiet(), done),
            FontWeight::Regular,
            TextAlign::Center,
        );
        kit::button(
            &mut self.ui,
            frame,
            [MIDDLE_X - 110.0, 880.0, 220.0, 48.0],
            "Done",
            true,
            true,
            true,
            super::opening::NEXT_TOKEN,
        );
    }

    /// A find's words under it from `[x, y]` (frame pixels): its name in `colour`, then
    /// its credits (and shards, and a Solar blade card's blade) or how many are held.
    fn found_words(
        &mut self,
        frame: &Frame,
        prize: &Prize,
        item: strip::Item,
        colour: Color,
        [x, words_y]: [f32; 2],
    ) {
        let faces = cards::faces::current();
        match prize {
            Prize::Card(card) => {
                match cards::shown(&faces, card.card.as_deref()) {
                    Some(face) => found_line(
                        self,
                        frame,
                        format_args!("{}", face.face.name),
                        [x, words_y],
                        colour,
                    ),
                    None if card.finish.index > 0 => found_line(
                        self,
                        frame,
                        format_args!("{} card, {}", card.rarity.name, card.finish.name),
                        [x, words_y],
                        item.colour(),
                    ),
                    None => found_line(
                        self,
                        frame,
                        format_args!("{} card", card.rarity.name),
                        [x, words_y],
                        item.colour(),
                    ),
                }
                found_note(
                    self,
                    frame,
                    format_args!(
                        "+{} credits{}",
                        card.credits,
                        if card.shards > 0 {
                            format!(
                                ", +{} shard{}",
                                crate::economy::shards_text(card.shards),
                                if card.shards == 1 { "" } else { "s" }
                            )
                        } else {
                            String::new()
                        }
                    ),
                    [x, words_y + 22.0],
                );
                // A Solar blade card's blade, under it in its colour (20/10/2026).
                if let Some(found) = &card.bonus {
                    found_line(
                        self,
                        frame,
                        format_args!("+{}", found.name),
                        [x, words_y + 42.0],
                        found.colour(),
                    );
                }
            }
            Prize::Shards(pile) => {
                found_line(
                    self,
                    frame,
                    format_args!("{} kyber shards", crate::economy::shards_text(pile.shards)),
                    [x, words_y],
                    item.colour(),
                );
                found_note(
                    self,
                    frame,
                    format_args!("For crafting"),
                    [x, words_y + 22.0],
                );
            }
            Prize::Shader(found) => {
                found_line(
                    self,
                    frame,
                    format_args!("{}", found.name),
                    [x, words_y],
                    item.colour(),
                );
                // Its kind, capitalized ("Tag", "Kyber", "Card").
                let kind = found.kind();
                let (first, rest) = kind.split_at(1);
                let kind = format!("{}{rest}", first.to_ascii_uppercase());
                if found.count > 1 {
                    found_note(
                        self,
                        frame,
                        format_args!("{kind}, x{}", found.count),
                        [x, words_y + 22.0],
                    );
                } else {
                    found_note(
                        self,
                        frame,
                        format_args!("{kind}, new"),
                        [x, words_y + 22.0],
                    );
                }
            }
        }
    }
}

/// A find's name under it at `[x, y]` (frame pixels), cut to its width.
fn found_line(
    panel: &mut Panel,
    frame: &Frame,
    words: std::fmt::Arguments<'_>,
    [x, y]: [f32; 2],
    colour: sjk_ui::Color,
) {
    text(
        &mut panel.ui,
        TextFamily::Body,
        words,
        frame.rect(x - 8.0, y, FOUND_WIDTH + 16.0, 22.0),
        15.0 * frame.s,
        colour,
        FontWeight::Semibold,
        TextAlign::Center,
    );
}

/// The quiet line under a find's name.
fn found_note(panel: &mut Panel, frame: &Frame, words: std::fmt::Arguments<'_>, [x, y]: [f32; 2]) {
    text(
        &mut panel.ui,
        TextFamily::Body,
        words,
        frame.rect(x - 8.0, y, FOUND_WIDTH + 16.0, 20.0),
        14.0 * frame.s,
        color::muted(),
        FontWeight::Regular,
        TextAlign::Center,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(count: usize) -> Plan {
        Plan { count, grand: 0 }
    }

    fn order(count: usize) -> Vec<usize> {
        (0..count).collect()
    }

    /// A plain round of five: the strips come up, the last stops, the rest.
    const ROUND: f32 = ENTER + RUN + STAGGER * (ROWS - 1) as f32 + REST;

    #[test]
    fn a_batch_cracks_them_runs_five_at_a_time_then_lays_them_out() {
        let twelve = plain(12);
        assert_eq!(moment(0.5, twelve), Moment::Unseal(0.5));
        assert_eq!(
            moment(UNSEAL + 1.0, twelve),
            Moment::Round {
                round: 0,
                within: 1.0
            }
        );
        assert!(matches!(
            moment(UNSEAL + ROUND * 2.0 + 0.5, twelve),
            Moment::Round { round: 2, .. }
        ));
        // The last round holds two strips: it ends sooner.
        let last = ENTER + RUN + STAGGER + REST;
        assert!(matches!(
            moment(UNSEAL + ROUND * 2.0 + last + 0.1, twelve),
            Moment::Found(_)
        ));
        assert!(summing_up(UNSEAL + ROUND * 2.0 + last + 0.1, twelve));
        // Twenty: four rounds.
        assert!(matches!(
            moment(UNSEAL + ROUND * 3.5, plain(20)),
            Moment::Round { round: 3, .. }
        ));
    }

    #[test]
    fn a_grand_prize_crawls_on_alone_and_lengthens_its_round() {
        // The third holocron is grand.
        let grand = Plan {
            count: 7,
            grand: 1 << 2,
        };
        assert!(grand.running(0, 2) > grand.running(0, 4));
        assert!((grand.stop(0) - (ENTER + RUN + STAGGER * 2.0 + GRAND_HOLD)).abs() < 1e-4);
        assert!((grand.plain_stop(0) - (RUN + STAGGER * 4.0)).abs() < 1e-4);
        assert!(grand.start(1) > plain(7).start(1));
        // The second round's plain.
        assert!((grand.stop(1) - plain(7).stop(1)).abs() < 1e-4);
        // Its prize waits its beat among the finds, the one after it too.
        let finest = [2, 0, 1, 3, 4, 5, 6];
        assert!((departs(grand, &finest, 1) - (FOUND_BEAT + GRAND_BEAT)).abs() < 1e-4);
        assert!(departs(grand, &finest, 0).abs() < 1e-4);
    }

    #[test]
    fn enter_skips_to_the_stops_then_on_then_ends_it_and_tab_goes_to_the_finds() {
        let count = 7;
        let plan = plain(count);
        let order = order(count);
        let to = skip(0.3, plan, &order).unwrap();
        assert!(
            matches!(moment(to, plan), Moment::Round { round: 0, within } if (within - plan.stop(0)).abs() < 1e-4)
        );
        let to = skip(to, plan, &order).unwrap();
        assert!(
            matches!(moment(to, plan), Moment::Round { round: 1, within } if within.abs() < 1e-4)
        );
        let to = skip(to, plan, &order).unwrap();
        let to = skip(to, plan, &order).unwrap();
        assert!(matches!(moment(to, plan), Moment::Found(since) if since.abs() < 1e-4));
        let to = skip(to, plan, &order).unwrap();
        assert!(
            matches!(moment(to, plan), Moment::Found(since) if since >= found_settled(plan, &order) - 1e-4)
        );
        assert_eq!(skip(to, plan, &order), None, "Done");
        // Tab: from anywhere before the finds, straight to them.
        for from in [0.2, UNSEAL + 1.0, plan.start(1) + 2.0] {
            let to = skip_all(from, plan, &order).unwrap();
            assert!(matches!(moment(to, plan), Moment::Found(since) if since.abs() < 1e-4));
        }
    }

    #[test]
    fn every_prize_is_in_the_tray_before_the_finds_and_leaves_it_in_order() {
        let plan = Plan {
            count: 20,
            grand: 1 << 7 | 1 << 13,
        };
        for at in 0..20 {
            assert!(plan.in_tray(at) <= plan.found_start() + 1e-4, "{at}");
            // Not before its own round stops.
            assert!(plan.in_tray(at) > plan.start(at / ROWS) + plan.stop(at / ROWS));
        }
        let order = order(20);
        assert!(
            order
                .windows(2)
                .all(|pair| departs(plan, &order, pair[0]) < departs(plan, &order, pair[1]))
        );
        // Every slot in the tray fits between the strips' ends.
        let ([first, _], _) = tray_slot(0, 20);
        let ([last, _], chip) = tray_slot(19, 20);
        assert!(first > LEFT && last + chip + 90.0 + 170.0 + 80.0 < RIGHT);
        // Forty (extras with their holocrons) still fit the tray's span.
        let ([wide, _], _) = tray_slot(39, 40);
        assert!(wide - MIDDLE_X <= TRAY_SPAN * 0.5);
    }

    #[test]
    fn every_strip_stops_inside_its_round_and_the_rows_fit_the_frame() {
        let bottom = TOP + (ROWS - 1) as f32 * row_step() + strip_height() + BAND_GAP + BAND;
        assert!(bottom < super::view::KEYS_Y - 20.0, "{bottom}");
        // The tray sits between the header and the top strip's clip, its slots at their
        // biggest pop; over the finds it stands above their title (at 80).
        let half = TRAY_PITCH * 0.75 * 0.5 * 1.45;
        assert!(TRAY_FOUND_Y + half < 80.0 && TRAY_FOUND_Y - half > 0.0);
        assert_eq!(tray_y(None), TRAY_Y);
        assert_eq!(tray_y(Some(TRAY_RISE)), TRAY_FOUND_Y);
        assert!(TRAY_Y + half < TOP - 20.0);
        assert!(HEADER_Y + 40.0 < TRAY_Y - half);
        let found_bottom = FOUND_TOP + FOUND_ROW * 2.0;
        assert!(found_bottom < 836.0, "{found_bottom}");
        let widest = PER_ROW as f32 * (FOUND_WIDTH + FOUND_GAP) - FOUND_GAP;
        assert!(widest < 1_840.0);
    }

    #[test]
    fn a_pop_swells_and_settles() {
        assert_eq!(pop(-0.1, POP), 0.0);
        assert_eq!(pop(POP, POP), 0.0);
        let peak = (0..35)
            .map(|step| pop(step as f32 * 0.01, POP))
            .fold(0.0, f32::max);
        assert!(peak > 0.4 && peak < 1.0, "{peak}");
    }
}
