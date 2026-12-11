//! The wheel's ring in the SJK UI's look (`docs/sjk-ui.md`): the choices on a
//! band of dark glass cut into one sector each by faint lines, each sector's rim a
//! thin gold line, the highlighted one's sector lit in gold, its picture grown and
//! lifted inside a gold ring, a gold arc on the middle disc pointing where the
//! mouse points, and in the middle the page's name, the highlighted choice's
//! name in gold over a gold line and a dot for each page. On the wheel itself the
//! previous and next pages' names stand beside the ring and a line under it says
//! how to change page. The in-game wheel and the Settings editor's preview both
//! draw it.
//!
//! Since 10/12/2026 it moves ([`Motion`], the SJK UI's effects): the sectors rise
//! in one after another as the wheel opens, the light slides from the sector left
//! to the one the mouse reaches while the picture there lifts, the name in the
//! middle rises in as its line draws out, and a picked choice sends a ring out
//! from its picture as the wheel fades. With the effects off (`ui_effects 0`, or
//! Tactical mode over a match) it stands still in its settled look.
//!
//! Sizes are pixels of a 1080-line window times [`Ring::unit`]; the band is dark
//! enough that every line reads over any scene.

use super::pages::MAX_CHOICES;
use crate::menu::sjk::{color, effects, text, wrap};
use crate::menu_widgets::{MenuCanvas, TextFamily};
use sjk_ui::{Color, DrawCommand, FontWeight, Rect, TextAlign, TextureId};
use std::f32::consts::{FRAC_PI_2, TAU};

/// Where the choices sit from the middle, and the band they sit on.
pub(crate) const RADIUS: f32 = 196.0;
const BAND: f32 = 128.0;
/// A choice's picture, and the highlighted one's.
const ICON: f32 = 84.0;
const ICON_LIT: f32 = 102.0;
/// The middle disc.
const HUB: f32 = 120.0;
/// The band's outer edge, and the farthest anything of the ring reaches.
const OUTER: f32 = RADIUS + BAND * 0.5;
pub(crate) const REACH: f32 = OUTER + 18.0;
/// How far a page's choices turn as they arrive, in radians.
const ARRIVAL_TURN: f32 = 0.38;
/// The opening: how long one sector takes to rise in, and how long after the one
/// before it it starts, seconds.
const RISE: f32 = 0.3;
const RISE_STAGGER: f32 = 0.022;
/// How far under its place a sector's picture starts as it rises in.
const RISE_DEPTH: f32 = 34.0;
/// How long the light takes to slide to another sector, and the picture to lift.
const SLIDE: f32 = 0.14;
const LIFT: f32 = 0.16;
/// How far the lit picture lifts outwards.
const LIFT_BY: f32 = 7.0;
/// How long the middle's name takes to come in.
const NAME_IN: f32 = 0.2;
/// How long a picked choice ripples while the wheel fades out, seconds.
pub(crate) const PICK: f32 = 0.3;
/// The gap between two sectors' rims, pixels.
const SECTOR_GAP: f32 = 10.0;
/// What an empty page says, on two lines.
pub(crate) const EMPTY: [&str; 2] = ["Nothing here yet", "Add choices in Settings"];

/// One choice as the ring shows it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Choice<'a> {
    pub(crate) label: &'a str,
    /// Its picture in the UI atlas (a wheel icon, a Force power's); without one,
    /// a disc with its name.
    pub(crate) icon: Option<TextureId>,
    /// The picture's size in pixels when it is not square (a favourite GIF): it is
    /// drawn whole inside the choice's square, on a dark disc.
    pub(crate) size: Option<[u32; 2]>,
    /// In effect: a gold dot outside the band.
    pub(crate) on: bool,
}

/// What to draw and where.
pub(crate) struct Ring<'a> {
    /// The middle, in window pixels.
    pub(crate) centre: [f32; 2],
    /// Window pixels per pixel of a 1080-line window.
    pub(crate) unit: f32,
    pub(crate) page: &'a str,
    pub(crate) choices: &'a [Choice<'a>],
    pub(crate) highlighted: Option<usize>,
    /// Where the pointer points (radians clockwise from straight up) and how far
    /// out it is, 0 in the middle to 1 past the dead zone.
    pub(crate) pointer: Option<(f32, f32)>,
    /// This page's index and how many pages there are.
    pub(crate) pages: (usize, usize),
    /// The previous and next pages' names, beside the ring.
    pub(crate) neighbours: Option<(&'a str, &'a str)>,
    /// How far this page's arrival has come (1 once settled) and which way the
    /// switch went (-1 back, 1 on).
    pub(crate) arrival: (f32, f32),
    /// The line under the ring saying how to change page.
    pub(crate) hint: bool,
    /// What the middle says when the page has no choices ([`EMPTY`]).
    pub(crate) empty: &'a [&'a str],
    /// How it moves this frame.
    pub(crate) motion: Motion,
}

/// How the wheel moves this frame: times in seconds. [`Motion::SETTLED`] is the look
/// at rest, which the ring keeps while the effects are off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Motion {
    /// Since the wheel opened: the sectors rise in one after another.
    pub(crate) opened: f32,
    /// The choice lit before the highlighted one, and since the light left it: the
    /// light slides from it, its picture settling back as the new one lifts.
    pub(crate) lit: (Option<usize>, f32),
    /// The choice picked and since: it ripples while the wheel fades out ([`PICK`]).
    pub(crate) picked: Option<(usize, f32)>,
}

impl Motion {
    /// At rest: opened long ago, the light where it is.
    pub(crate) const SETTLED: Self = Self {
        opened: 10.0,
        lit: (None, 10.0),
        picked: None,
    };

    /// How far sector `index` has risen in, 0 to 1 (a little past 1 as it springs).
    fn rise(self, index: usize) -> f32 {
        let since = self.opened - index as f32 * RISE_STAGGER;
        crate::menu::sjk::effects::elements::ease_out_back((since / RISE).clamp(0.0, 1.0))
    }

    /// How far the light has come to the highlighted choice, eased, 0 to 1.
    fn slid(self) -> f32 {
        ease(self.lit.1 / SLIDE)
    }

    /// How far the highlighted picture has lifted, eased, 0 to 1.
    fn lifted(self) -> f32 {
        ease(self.lit.1 / LIFT)
    }
}

/// Angle of choice `index` of `count`, clockwise from straight up.
pub(crate) fn angle(index: usize, count: usize) -> f32 {
    index as f32 * TAU / count.max(1) as f32
}

fn push(canvas: &mut MenuCanvas, command: DrawCommand) {
    let _ = canvas.draw_list_mut().push(command);
}

/// A ring (or part of one) of `width` at `radius` round `centre`, centred on
/// `angle` (clockwise from up) and `sweep` long.
fn arc(
    canvas: &mut MenuCanvas,
    centre: [f32; 2],
    radius: f32,
    width: f32,
    angle: f32,
    sweep: f32,
    colour: Color,
) {
    push(
        canvas,
        DrawCommand::Arc {
            center: centre,
            radius,
            width,
            // The renderer's angles run clockwise from the right.
            start: angle - FRAC_PI_2 - sweep * 0.5,
            sweep,
            color: colour,
            knockout: None,
        },
    );
}

/// A disc `size` across centred on `at`.
fn disc(canvas: &mut MenuCanvas, at: [f32; 2], size: f32, colour: Color) {
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect: Rect::new(at[0] - size * 0.5, at[1] - size * 0.5, size, size),
            radius: size * 0.5,
            color: colour,
        },
    );
}

/// The point `radius` out from `centre` at `angle` (clockwise from up).
fn towards(centre: [f32; 2], angle: f32, radius: f32) -> [f32; 2] {
    [
        centre[0] + angle.sin() * radius,
        centre[1] - angle.cos() * radius,
    ]
}

/// A picture of `pixels` drawn whole in the middle of `square`, keeping its shape.
fn fit_inside(square: Rect, pixels: [u32; 2]) -> Rect {
    let [w, h] = [pixels[0].max(1) as f32, pixels[1].max(1) as f32];
    let scale = (square.width / w).min(square.height / h);
    let [w, h] = [w * scale, h * scale];
    Rect::new(
        square.x + (square.width - w) * 0.5,
        square.y + (square.height - h) * 0.5,
        w,
        h,
    )
}

/// The ease of a page arriving: quick, then settling.
fn ease(progress: f32) -> f32 {
    let rest = 1.0 - progress.clamp(0.0, 1.0);
    1.0 - rest * rest * rest
}

/// How much smaller the pictures are drawn for `count` choices: as large as for
/// ten up to ten, then shrunk with their share of the ring (the Force page's
/// twelve), so the gap between them stays.
fn icon_scale(count: usize) -> f32 {
    (MAX_CHOICES as f32 / count.max(1) as f32).min(1.0)
}

/// The angle halfway from `from` to `to` by `amount`, the short way round.
fn towards_angle(from: f32, to: f32, amount: f32) -> f32 {
    let difference = (to - from + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI;
    from + difference * amount
}

/// The sector of the band from `inner` to `outer` (window pixels from `centre`) centred
/// on `angle` (clockwise from up), `sweep` wide, filled with `colour`: convex pieces of
/// at most a sixteenth of a turn, each a polygon of five corners (its outer edge bent
/// once on the circle), so the band's curve holds.
#[allow(clippy::too_many_arguments)]
fn sector(
    canvas: &mut MenuCanvas,
    centre: [f32; 2],
    inner: f32,
    outer: f32,
    angle: f32,
    sweep: f32,
    colour: Color,
) {
    if sweep <= 0.0 || colour.a <= 0.0 {
        return;
    }
    let pieces = (sweep / (TAU / 16.0)).ceil().max(1.0) as usize;
    let step = sweep / pieces as f32;
    let first = angle - sweep * 0.5;
    for piece in 0..pieces {
        let from = first + step * piece as f32;
        let to = from + step;
        let mut points = [[0.0; 2]; sjk_ui::POLYGON_POINTS];
        points[0] = towards(centre, from, outer);
        points[1] = towards(centre, (from + to) * 0.5, outer);
        points[2] = towards(centre, to, outer);
        points[3] = towards(centre, to, inner);
        points[4] = towards(centre, from, inner);
        push(
            canvas,
            DrawCommand::Polygon {
                points,
                count: 5,
                color: colour,
                texture: None,
            },
        );
    }
}

/// Draw `ring` into `canvas`.
pub(crate) fn draw(canvas: &mut MenuCanvas, ring: &Ring<'_>) {
    let u = ring.unit;
    let centre = ring.centre;
    let count = ring.choices.len();
    let step = TAU / count.max(1) as f32;
    let arrived = ease(ring.arrival.0);
    let turn = -ring.arrival.1 * (1.0 - arrived) * ARRIVAL_TURN;
    let fit = icon_scale(count);
    let motion = if effects::enabled() {
        ring.motion
    } else {
        Motion::SETTLED
    };
    // The wheel fades in as it opens and out once a choice is picked.
    let shown = ease(motion.opened / 0.14)
        * motion
            .picked
            .map_or(1.0, |(_, since)| 1.0 - ease(since / PICK));
    canvas.push_opacity(shown);
    // The ground: a soft halo round the outside, the glass band from the middle
    // disc's rim to the outer edge, the middle disc darker still.
    arc(
        canvas,
        centre,
        (OUTER + 6.0) * u,
        16.0 * u,
        0.0,
        TAU,
        color::alpha(color::space(), 0.24),
    );
    arc(
        canvas,
        centre,
        (OUTER + HUB) * 0.5 * u,
        (OUTER - HUB) * u,
        0.0,
        TAU,
        color::alpha(color::space(), 0.62),
    );
    disc(
        canvas,
        centre,
        HUB * 2.0 * u,
        color::alpha(color::space(), 0.82),
    );
    let hairline = (1.5 * u).max(1.0);
    arc(
        canvas,
        centre,
        HUB * u,
        hairline,
        0.0,
        TAU,
        color::alpha(color::holo(), 0.34),
    );
    // The glass cut into one sector a choice: a faint line between two, each
    // sector's rim a thin gold line with a little gap at its ends, rising in with
    // its choice.
    let gap = SECTOR_GAP / OUTER;
    let highlighted = ring.highlighted.filter(|index| *index < count);
    if count > 1 {
        for index in 0..count {
            let rise = motion.rise(index).min(1.0) * arrived;
            let at = angle(index, count) + turn;
            let edge = at + step * 0.5;
            push(
                canvas,
                DrawCommand::Line {
                    from: towards(centre, edge, (HUB + 6.0) * u),
                    to: towards(centre, edge, (OUTER - 4.0) * u),
                    width: hairline,
                    color: color::alpha(color::holo(), 0.26 * rise),
                },
            );
            arc(
                canvas,
                centre,
                (OUTER - 1.0) * u,
                hairline,
                at,
                (step - gap).max(0.0),
                color::alpha(color::gold(), 0.55 * rise),
            );
        }
    } else {
        arc(
            canvas,
            centre,
            (OUTER - 1.0) * u,
            hairline,
            0.0,
            TAU,
            color::alpha(color::gold(), 0.55),
        );
    }
    // The highlighted choice's sector, lit: a gold wash over it, brighter towards
    // its rim, and a gold arc on the rim; the light slides there from the sector
    // lit before. At most a choice's share of a ring of five, so a page of two
    // does not light half the ring.
    if let Some(index) = highlighted {
        let to = angle(index, count) + turn;
        let (at, strength) = match motion.lit.0.filter(|before| *before < count) {
            Some(before) if count > 1 => (
                towards_angle(angle(before, count) + turn, to, motion.slid()),
                1.0,
            ),
            _ => (to, motion.slid().max(0.35)),
        };
        let width = (step - gap).min(TAU / 5.0);
        let picked = motion
            .picked
            .filter(|(choice, _)| *choice == index)
            .map_or(0.0, |(_, since)| 1.0 - (since / PICK).clamp(0.0, 1.0));
        sector(
            canvas,
            centre,
            (HUB + 3.0) * u,
            (OUTER - 2.0) * u,
            at,
            width,
            color::alpha(color::gold(), (0.1 + 0.22 * picked) * strength),
        );
        sector(
            canvas,
            centre,
            (OUTER - 30.0) * u,
            (OUTER - 2.0) * u,
            at,
            width,
            color::alpha(color::gold(), 0.1 * strength),
        );
        arc(
            canvas,
            centre,
            (OUTER + 3.0) * u,
            12.0 * u,
            at,
            (width * 0.8).min(TAU / 8.0 * 0.72),
            color::alpha(color::gold(), 0.12 * strength),
        );
        arc(
            canvas,
            centre,
            (OUTER + 3.0) * u,
            4.0 * u,
            at,
            (step * 0.72).min(TAU / 8.0 * 0.72),
            color::alpha(color::gold_bright(), strength),
        );
    }
    // The pointer: a gold arc on the disc's rim, brighter as it leaves the middle.
    if let Some((direction, strength)) = ring.pointer.filter(|(_, strength)| *strength > 0.05) {
        arc(
            canvas,
            centre,
            HUB * u,
            4.0 * u,
            direction,
            0.46,
            color::alpha(color::gold(), 0.3 + 0.7 * strength.min(1.0)),
        );
    }
    canvas.push_opacity(0.2 + 0.8 * arrived);
    let lifted = motion.lifted();
    for (index, choice) in ring.choices.iter().enumerate() {
        let rise = motion.rise(index);
        let at = angle(index, count) + turn;
        let lit = highlighted == Some(index);
        // The lit picture grows and lifts outwards; the one left settles back.
        let grown = if lit {
            lifted
        } else if motion.lit.0 == Some(index) && highlighted.is_some() {
            1.0 - lifted
        } else {
            0.0
        };
        let base = towards(centre, at, (RADIUS - RISE_DEPTH * (1.0 - rise)) * u);
        let spot = towards(
            centre,
            at,
            (RADIUS - RISE_DEPTH * (1.0 - rise) + LIFT_BY * grown) * u,
        );
        let size = (ICON + (ICON_LIT - ICON) * grown) * fit * u;
        canvas.push_opacity((rise * 1.4).min(1.0));
        if grown > 0.0 {
            // A soft shadow where it lifted from.
            disc(
                canvas,
                [base[0], base[1] + 4.0 * u],
                size * 0.92,
                color::alpha(color::space(), 0.42 * grown),
            );
        }
        if lit {
            arc(
                canvas,
                spot,
                size * 0.5 + 5.0 * u,
                2.5 * u,
                0.0,
                TAU,
                color::alpha(color::gold_bright(), lifted.max(0.4)),
            );
        }
        let rect = Rect::new(spot[0] - size * 0.5, spot[1] - size * 0.5, size, size);
        match choice.icon {
            Some(texture) => {
                let rect = match choice.size {
                    Some(pixels) => {
                        disc(canvas, spot, size, color::alpha(color::space(), 0.75));
                        fit_inside(rect, pixels)
                    }
                    // An emote's own picture has no disc of its own, as the wheel's do.
                    None if crate::emote_icons::is_emote_texture(texture) => {
                        disc(canvas, spot, size, color::alpha(color::space(), 0.75));
                        rect
                    }
                    None => rect,
                };
                push(
                    canvas,
                    DrawCommand::TexturedQuad {
                        rect,
                        texture,
                        color: Color::new(1.0, 1.0, 1.0, if lit { 1.0 } else { 0.86 }),
                    },
                );
            }
            None => name_disc(canvas, choice.label, rect, lit, u),
        }
        if choice.on {
            disc(
                canvas,
                towards(centre, at, (OUTER + 14.0) * u),
                9.0 * u,
                color::gold_bright(),
            );
        }
        // Picked: a ring spreading from the picture as the wheel fades.
        if let Some((_, since)) = motion.picked.filter(|(picked, _)| *picked == index) {
            let spread = ease(since / PICK);
            let fade = 1.0 - (since / PICK).clamp(0.0, 1.0);
            arc(
                canvas,
                spot,
                size * 0.5 + (6.0 + 64.0 * spread) * u,
                ((4.0 - 3.0 * spread) * u).max(1.0),
                0.0,
                TAU,
                color::alpha(color::gold_bright(), fade),
            );
            arc(
                canvas,
                spot,
                size * 0.5 + (6.0 + 40.0 * spread) * u,
                14.0 * u,
                0.0,
                TAU,
                color::alpha(color::gold(), 0.16 * fade),
            );
        }
        canvas.pop_opacity();
    }
    canvas.pop_opacity();
    middle(canvas, ring, arrived, motion);
    if let Some((previous, next)) = ring.neighbours.filter(|_| ring.pages.1 > 1) {
        neighbours(canvas, ring, previous, next);
    }
    if ring.hint && ring.pages.1 > 1 {
        let y = centre[1] + (REACH + 24.0) * u;
        let width = 230.0 * u;
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect: Rect::new(centre[0] - width * 0.5, y - 15.0 * u, width, 30.0 * u),
                radius: 15.0 * u,
                color: color::alpha(color::space(), 0.6),
            },
        );
        text(
            canvas,
            TextFamily::Body,
            format_args!("Scroll to change page"),
            Rect::new(centre[0] - width * 0.5, y - 12.0 * u, width, 24.0 * u),
            15.0 * u,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Center,
        );
    }
    canvas.pop_opacity();
}

/// A choice without a picture: a dark disc with an amber rim (gold when lit) and
/// its name on up to two lines.
fn name_disc(canvas: &mut MenuCanvas, label: &str, rect: Rect, lit: bool, u: f32) {
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect,
            radius: rect.width * 0.5,
            color: color::alpha(color::glass(), 0.95),
        },
    );
    push(
        canvas,
        DrawCommand::Border {
            rect,
            radius: rect.width * 0.5,
            width: (1.5 * u).max(1.0),
            color: if lit {
                color::gold_bright()
            } else {
                color::alpha(color::holo(), 0.55)
            },
        },
    );
    let lines = wrap(label, 10).take(3).count();
    let shown = lines.min(2);
    let size = 15.0 * u;
    let line = size * 1.15;
    let top = rect.y + rect.height * 0.5 - line * shown as f32 * 0.5;
    for (index, part) in wrap(label, 10).take(shown).enumerate() {
        // A third line's words stay on the second, cut short: from where the
        // second line starts in the name (the lines are slices of it).
        let rest = if index + 1 == shown && lines > shown {
            let at = (part.as_ptr() as usize).saturating_sub(label.as_ptr() as usize);
            label.get(at..).unwrap_or(part)
        } else {
            part
        };
        text(
            canvas,
            TextFamily::Display,
            format_args!("{rest}"),
            Rect::new(
                rect.x + 6.0 * u,
                top + index as f32 * line,
                rect.width - 12.0 * u,
                line,
            ),
            size,
            if lit {
                color::gold_bright()
            } else {
                color::text()
            },
            FontWeight::Semibold,
            TextAlign::Center,
        );
    }
}

/// The middle: the page's name, the highlighted choice's name over a gold line,
/// rising in as the line draws out from its middle, and the page dots.
fn middle(canvas: &mut MenuCanvas, ring: &Ring<'_>, arrived: f32, motion: Motion) {
    let u = ring.unit;
    let [x, y] = ring.centre;
    let width = HUB * 1.7 * u;
    let slide = ring.arrival.1 * (1.0 - arrived) * 26.0 * u;
    canvas.push_opacity(0.2 + 0.8 * arrived);
    text(
        canvas,
        TextFamily::Display,
        format_args!("{}", ring.page),
        Rect::new(x - width * 0.5 + slide, y - 58.0 * u, width, 28.0 * u),
        21.0 * u,
        color::muted(),
        FontWeight::Semibold,
        TextAlign::Center,
    );
    canvas.pop_opacity();
    let label = ring
        .highlighted
        .and_then(|index| ring.choices.get(index))
        .map(|choice| choice.label);
    match label {
        Some(label) => {
            let shown = ease(motion.lit.1 / NAME_IN);
            let line = width * 0.62 * shown;
            push(
                canvas,
                DrawCommand::RoundedRect {
                    rect: Rect::new(x - line * 0.5, y + 19.0 * u, line, 6.0 * u),
                    radius: 3.0 * u,
                    color: color::alpha(color::gold(), 0.18 * shown),
                },
            );
            push(
                canvas,
                DrawCommand::RoundedRect {
                    rect: Rect::new(x - line * 0.5, y + 21.0 * u, line, 2.0 * u),
                    radius: u,
                    color: color::alpha(color::gold_bright(), 0.85 * shown),
                },
            );
            text(
                canvas,
                TextFamily::Display,
                format_args!("{label}"),
                Rect::new(
                    x - width * 0.5,
                    y - 20.0 * u + (1.0 - shown) * 10.0 * u,
                    width,
                    40.0 * u,
                ),
                30.0 * u,
                color::alpha(color::gold_bright(), shown),
                FontWeight::Semibold,
                TextAlign::Center,
            );
        }
        None if ring.choices.is_empty() => {
            for (line, words) in ring.empty.iter().enumerate() {
                text(
                    canvas,
                    TextFamily::Body,
                    format_args!("{words}"),
                    Rect::new(
                        x - width * 0.5,
                        y - 16.0 * u + line as f32 * 22.0 * u,
                        width,
                        22.0 * u,
                    ),
                    15.0 * u,
                    color::muted(),
                    FontWeight::Regular,
                    TextAlign::Center,
                );
            }
        }
        None => {}
    }
    let (page, pages) = ring.pages;
    if pages > 1 {
        let gap = 15.0 * u;
        let lit = 20.0 * u;
        let dot = 7.0 * u;
        let total = lit + (pages - 1) as f32 * gap;
        let mut left = x - total * 0.5;
        let dots_y = y + 46.0 * u;
        for index in 0..pages {
            if index == page {
                push(
                    canvas,
                    DrawCommand::RoundedRect {
                        rect: Rect::new(left, dots_y - dot * 0.5, lit, dot),
                        radius: dot * 0.5,
                        color: color::gold_bright(),
                    },
                );
                left += lit + gap - dot;
            } else {
                disc(
                    canvas,
                    [left + dot * 0.5, dots_y],
                    dot,
                    color::alpha(color::holo(), 0.5),
                );
                left += gap;
            }
        }
    }
}

/// The previous page's name left of the ring and the next one's right of it,
/// each with the mouse button that goes there, on a dark pill.
fn neighbours(canvas: &mut MenuCanvas, ring: &Ring<'_>, previous: &str, next: &str) {
    let u = ring.unit;
    let [x, y] = ring.centre;
    let gap = (REACH + 14.0) * u;
    for (name, button, left) in [(previous, "Left click", true), (next, "Right click", false)] {
        // Rajdhani SemiBold at 22 is about 10 pixels a character.
        let width = ((name.chars().count() as f32 * 10.5 + 44.0).clamp(130.0, 250.0)) * u;
        let rect_x = if left { x - gap - width } else { x + gap };
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect: Rect::new(rect_x, y - 30.0 * u, width, 60.0 * u),
                radius: 14.0 * u,
                color: color::alpha(color::space(), 0.62),
            },
        );
        let inset = 16.0 * u;
        let (align, caret) = if left {
            (TextAlign::End, "\u{2039} ")
        } else {
            (TextAlign::Start, "")
        };
        let after = if left { "" } else { " \u{203a}" };
        text(
            canvas,
            TextFamily::Display,
            format_args!("{caret}{name}{after}"),
            Rect::new(rect_x + inset, y - 24.0 * u, width - inset * 2.0, 28.0 * u),
            22.0 * u,
            color::text(),
            FontWeight::Semibold,
            align,
        );
        text(
            canvas,
            TextFamily::Body,
            format_args!("{button}"),
            Rect::new(rect_x + inset, y + 3.0 * u, width - inset * 2.0, 22.0 * u),
            14.0 * u,
            color::muted(),
            FontWeight::Regular,
            align,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::pages::MAX_FORCE_CHOICES;
    use super::*;

    #[test]
    fn choices_go_clockwise_from_the_top() {
        let centre = [100.0, 100.0];
        let top = towards(centre, angle(0, 4), 10.0);
        let right = towards(centre, angle(1, 4), 10.0);
        let bottom = towards(centre, angle(2, 4), 10.0);
        assert!((top[0] - 100.0).abs() < 1e-4 && (top[1] - 90.0).abs() < 1e-4);
        assert!((right[0] - 110.0).abs() < 1e-4 && (right[1] - 100.0).abs() < 1e-4);
        assert!((bottom[1] - 110.0).abs() < 1e-4);
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert!(ease(0.5) > 0.8, "quick, then settling");
    }

    #[test]
    fn ten_choices_fit_the_ring_with_room_between_them() {
        // Ten round icons round the ring leave a gap, the grown one included;
        // the Force page's twelve, drawn smaller, as much.
        for count in [MAX_CHOICES, MAX_FORCE_CHOICES] {
            let room = TAU * RADIUS / count as f32;
            let fit = icon_scale(count);
            assert!(
                room - (ICON + ICON_LIT) * 0.5 * fit > 12.0,
                "{count}: {room}"
            );
        }
        assert_eq!(icon_scale(MAX_CHOICES), 1.0);
        assert!(icon_scale(MAX_FORCE_CHOICES) > 0.8, "still readable");
    }

    // The middle disc stays inside the band's inner edge.
    const _: () = assert!(HUB < RADIUS - BAND * 0.5);
}
