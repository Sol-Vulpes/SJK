//! The hover backdrop (`docs/sjk-ui.md`, "Hover backdrop"; Sol, 10/12/2026: "make
//! backdrops of the things with hover in menu somehow, maybe something inspired by
//! aceternity, do an effect when we press it too"): one soft glass pill behind the item
//! of a list or grid the pointer rests on, which slides to the next item when the pointer
//! moves (a spring on its place and size) instead of each item lighting on its own. A
//! press squeezes it (the kit's press) and a ring and a flash run across it from the
//! click.
//!
//! A screen begins one before drawing a group's items ([`Backdrop::begin`]), offers each
//! item as it draws it ([`Backdrop::item`]) and finishes it after the last
//! ([`Backdrop::finish`]): the pill is drawn then and moved back in the canvas's commands
//! to where the group began, so it stands behind the items. The chosen item keeps its lit
//! band ([`super::lit_band`]); over it the pill fades to a trace, so the two never double
//! up. The pill hides while the keys moved last (their place is the lit band's).
//!
//! What each group remembers (its place, its speed, how far it shows) is the canvas's
//! ([`Slides`], fixed storage, a few groups a canvas). Off (`ui_effects 0`): the pill
//! stands still on the hovered item, no slide, glow or ring.

use super::{Frame, color, effects, elements, light_on, live, push};
use crate::menu_widgets::MenuCanvas;
use sjk_ui::{Color, DrawCommand, Gradient};

/// How many groups a canvas follows at once (Settings: its rail and its rows; the
/// Collection: its row of tabs, its page's tiles, the Forge's sections and their
/// chosen one).
const SLIDES: usize = 6;
/// A free slot's group.
const FREE: u16 = u16::MAX;
/// The spring pulling the pill to its item: its stiffness (per second squared) and its
/// damping ratio (a little under 1: it arrives with the faintest overshoot).
const STIFFNESS: f32 = 340.0;
const DAMPING: f32 = 0.8;
/// The spring's step, seconds: frames are cut into steps this long, so a slow frame
/// moves it as far as quick ones.
const STEP: f32 = 1.0 / 240.0;
/// How quickly the pill shows and fades, per second.
const SHOW_RATE: f32 = 16.0;
const FADE_RATE: f32 = 9.0;
/// Under this it counts as gone: the next item it is offered it appears on, not slides
/// to.
const GONE: f32 = 0.04;
/// How strong the pill is over the chosen item (whose lit band shows there).
const OVER_CHOSEN: f32 = 0.3;
/// The flash over the pill when it is pressed, milliseconds.
const FLASH_MS: f32 = 360.0;

/// One group's pill: where it stands (frame pixels, x, y, width, height), its speed,
/// how far it shows and how strong it is (0 to 1), and when it was last moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slide {
    group: u16,
    rect: [f32; 4],
    speed: [f32; 4],
    shown: f32,
    strength: f32,
    millis: u64,
}

impl Default for Slide {
    fn default() -> Self {
        Self {
            group: FREE,
            rect: [0.0; 4],
            speed: [0.0; 4],
            shown: 0.0,
            strength: 1.0,
            millis: 0,
        }
    }
}

impl Slide {
    /// Move the pill on to `now` (menu milliseconds) towards `target` (frame pixels, as
    /// strong as `strength`), or fade it where it is for `None`; `moving` false puts it
    /// there at once. Returns where it stands and how far it shows.
    fn step(&mut self, target: Option<([f32; 4], f32)>, now: u64, moving: bool) -> ([f32; 4], f32) {
        let elapsed = (now.saturating_sub(self.millis) as f32 / 1_000.0).min(0.1);
        self.millis = now;
        if !moving {
            match target {
                Some((rect, strength)) => {
                    self.rect = rect;
                    self.speed = [0.0; 4];
                    self.shown = 1.0;
                    self.strength = strength;
                }
                None => self.shown = 0.0,
            }
            return (self.rect, self.shown * self.strength);
        }
        match target {
            Some((rect, strength)) => {
                if self.shown < GONE {
                    // Gone: it appears on the item rather than sliding from where it
                    // faded.
                    self.rect = rect;
                    self.speed = [0.0; 4];
                    self.strength = strength;
                }
                let damping = 2.0 * DAMPING * STIFFNESS.sqrt();
                let mut left = elapsed;
                while left > 0.0 {
                    let dt = left.min(STEP);
                    left -= dt;
                    for axis in 0..4 {
                        let pull =
                            STIFFNESS * (rect[axis] - self.rect[axis]) - damping * self.speed[axis];
                        self.speed[axis] += pull * dt;
                        self.rect[axis] += self.speed[axis] * dt;
                    }
                }
                self.shown += (1.0 - self.shown) * (1.0 - (-elapsed * SHOW_RATE).exp());
                self.strength += (strength - self.strength) * (1.0 - (-elapsed * SHOW_RATE).exp());
                // Shown the first time it is offered (no time passed yet), a little.
                self.shown = self.shown.max(GONE);
            }
            None => {
                self.shown -= self.shown * (1.0 - (-elapsed * FADE_RATE).exp());
                if self.shown < GONE {
                    self.shown = 0.0;
                }
            }
        }
        (self.rect, self.shown * self.strength)
    }
}

/// The pills of a canvas's groups ([`Slide`]), each kept while its group is drawn; a new
/// group takes a free slot or the one moved longest ago.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Slides {
    slides: [Slide; SLIDES],
}

impl Slides {
    fn of(&mut self, group: u16) -> &mut Slide {
        let slot = match self.slides.iter().position(|slide| slide.group == group) {
            Some(slot) => slot,
            None => {
                let slot = self
                    .slides
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, slide)| (slide.group != FREE, slide.millis))
                    .map_or(0, |(slot, _)| slot);
                self.slides[slot] = Slide {
                    group,
                    millis: live::millis(),
                    ..Slide::default()
                };
                slot
            }
        };
        &mut self.slides[slot]
    }
}

/// The item the pointer is on: where (frame pixels), its token, whether it is the chosen
/// one.
#[derive(Clone, Copy, Debug)]
struct Target {
    rect: [f32; 4],
    token: Option<u16>,
    chosen: bool,
}

/// One group's hover backdrop being drawn this frame ([`Backdrop::begin`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Backdrop {
    group: u16,
    /// Where in the canvas's commands the group began: the pill goes there.
    at: usize,
    radius: f32,
    /// How far the pill reaches past its item, frame pixels (x, y).
    pad: [f32; 2],
    target: Option<Target>,
}

impl Backdrop {
    /// Begin group `group` (any number the screen keeps for it, unique on its canvas) of
    /// pills with corners of `radius` (frame pixels), before its items are drawn.
    pub(crate) fn begin(canvas: &MenuCanvas, group: u16, radius: f32) -> Self {
        Self {
            group,
            at: canvas.draw_list().len(),
            radius,
            pad: [0.0; 2],
            target: None,
        }
    }

    /// [`Self::begin`] for a group that began at index `at` of the canvas's commands
    /// (noted by a screen that learns where its items start as it draws the first).
    pub(crate) fn began_at(group: u16, at: usize, radius: f32) -> Self {
        Self {
            group,
            at,
            radius,
            pad: [0.0; 2],
            target: None,
        }
    }

    /// The pill reaching `x` and `y` frame pixels past each item (a tile's halo).
    pub(crate) fn padded(mut self, x: f32, y: f32) -> Self {
        self.pad = [x, y];
        self
    }

    /// Offer the item at `rect` (frame pixels) answering to `token`: the pill goes to it
    /// while the pointer rests on it. Returns whether it does.
    pub(crate) fn item(&mut self, canvas: &MenuCanvas, rect: [f32; 4], token: u16) -> bool {
        self.item_chosen(canvas, rect, token, false)
    }

    /// [`Self::item`] for an item that may be the `chosen` one, whose lit band shows:
    /// over it the pill fades to a trace.
    pub(crate) fn item_chosen(
        &mut self,
        canvas: &MenuCanvas,
        rect: [f32; 4],
        token: u16,
        chosen: bool,
    ) -> bool {
        let over = canvas.token_hovered(token);
        self.over(rect, token, over, chosen);
        over
    }

    /// Offer an item whose hover the screen tells itself (`over`).
    pub(crate) fn over(&mut self, rect: [f32; 4], token: u16, over: bool, chosen: bool) {
        if over {
            self.target = Some(Target {
                rect,
                token: Some(token),
                chosen,
            });
        }
    }

    /// Offer the item at `rect` the pointer is on, which answers to no token of its own:
    /// a press on whatever the pointer rests on squeezes it.
    pub(crate) fn pointed(&mut self, rect: [f32; 4]) {
        self.target = Some(Target {
            rect,
            token: None,
            chosen: false,
        });
    }

    /// Draw the pill, behind the group's items. Call once its items are drawn.
    pub(crate) fn finish(self, canvas: &mut MenuCanvas, frame: &Frame) {
        let moving = super::moves(canvas);
        let [px, py] = self.pad;
        let target = self.target.filter(|_| !live::keys()).map(|target| {
            let [x, y, width, height] = target.rect;
            (
                [x - px, y - py, width + px * 2.0, height + py * 2.0],
                if target.chosen { OVER_CHOSEN } else { 1.0 },
            )
        });
        let (rect, shown) =
            canvas
                .flourish
                .slides
                .of(self.group)
                .step(target, live::millis(), moving);
        if shown <= 0.0 {
            return;
        }
        let tail = canvas.draw_list().len();
        let token = self
            .target
            .and_then(|target| target.token.or_else(|| canvas.hovered()));
        let press = token
            .filter(|_| moving)
            .and_then(|token| canvas.flourish.press_of(token));
        pill(canvas, frame, rect, self.radius, shown, press);
        canvas.draw_list_mut().move_tail(tail, self.at);
    }
}

/// Where something chosen that slides from place to place stands this frame (a
/// segmented control's lit segment): `rect` (frame pixels) is where it belongs, group
/// `group` of the canvas remembers where it was. It springs there as the hover
/// backdrop's pill does; at once while the effects are off, or the first time.
pub(crate) fn slid(canvas: &mut MenuCanvas, group: u16, rect: [f32; 4]) -> [f32; 4] {
    let moving = super::moves(canvas);
    canvas
        .flourish
        .slides
        .of(group)
        .step(Some((rect, 1.0)), live::millis(), moving)
        .0
}

/// The glass pill over `rect` (frame pixels, corners of `radius`) as far as `shown`,
/// squeezed and rippling after `press` (where, window pixels, and milliseconds since).
fn pill(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    shown: f32,
    press: Option<(Option<[f32; 2]>, f32)>,
) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let area = frame.rect(x, y, width, height);
    let corner = (radius * s).min(area.height * 0.5);
    let a = shown.clamp(0.0, 1.0);
    let pushed = elements::push_press(
        canvas,
        area,
        elements::press_scale(press.map(|(_, since)| since)),
    );
    let white = |alpha: f32| Color::new(1.0, 1.0, 1.0, alpha);
    // A faint gold halo just outside it, then the glass: lighter at its top.
    push(
        canvas,
        DrawCommand::RoundedRect {
            rect: frame.rect(x - 2.0, y - 2.0, width + 4.0, height + 4.0),
            radius: corner + 2.0 * s,
            color: color::alpha(color::gold(), 0.05 * a),
        },
    );
    push(
        canvas,
        DrawCommand::GradientRect {
            rect: area,
            radius: corner,
            gradient: Gradient {
                start: white(0.085 * a),
                end: color::alpha(color::holo(), 0.035 * a),
                vertical: true,
            },
        },
    );
    push(
        canvas,
        DrawCommand::Border {
            rect: area,
            radius: corner,
            width: s,
            color: white(0.16 * a),
        },
    );
    // A glint along its top edge.
    let inset = (radius + 4.0).min(width * 0.3);
    push(
        canvas,
        DrawCommand::Line {
            from: [area.x + inset * s, area.y + 1.5 * s],
            to: [area.right() - inset * s, area.y + 1.5 * s],
            width: s,
            color: white(0.14 * a),
        },
    );
    if effects::enabled() {
        let (light, _) = light_on(area, super::LIGHT_REACH * s);
        elements::glow_edge(canvas, frame, rect, radius, light, 0.7 * a);
    }
    if let Some((at, since)) = press {
        let middle = [area.x + area.width * 0.5, area.y + area.height * 0.5];
        let flash = (1.0 - since / FLASH_MS).clamp(0.0, 1.0);
        if flash > 0.0 {
            push(
                canvas,
                DrawCommand::RoundedRect {
                    rect: area,
                    radius: corner,
                    color: color::alpha(color::gold_bright(), 0.12 * flash * flash * a),
                },
            );
        }
        elements::ripple(canvas, frame, rect, radius, at.unwrap_or(middle), since);
    }
    effects::pop_tilt(canvas, pushed);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Offered an item for the first time, the pill appears on it, not sliding in.
    #[test]
    fn a_pill_appears_on_its_first_item() {
        let mut slide = Slide::default();
        let item = [100.0, 200.0, 300.0, 50.0];
        let (rect, _) = slide.step(Some((item, 1.0)), 1_000, true);
        assert_eq!(rect, item);
        let (_, shown) = slide.step(Some((item, 1.0)), 1_200, true);
        assert!(shown > 0.9, "{shown}");
    }

    /// Moved to another item, the pill slides there over a few frames and settles on it,
    /// passing through the places between.
    #[test]
    fn a_pill_slides_to_the_next_item_and_settles() {
        let mut slide = Slide::default();
        let first = [100.0, 200.0, 300.0, 50.0];
        let next = [100.0, 300.0, 300.0, 50.0];
        let mut now = 1_000;
        for _ in 0..20 {
            now += 16;
            let _ = slide.step(Some((first, 1.0)), now, true);
        }
        now += 16;
        let (rect, _) = slide.step(Some((next, 1.0)), now, true);
        assert!(rect[1] > 200.0 && rect[1] < 300.0, "{rect:?}");
        for _ in 0..60 {
            now += 16;
            let _ = slide.step(Some((next, 1.0)), now, true);
        }
        let (rect, shown) = slide.step(Some((next, 1.0)), now + 16, true);
        assert!((rect[1] - 300.0).abs() < 0.5, "{rect:?}");
        assert!(shown > 0.99);
    }

    /// Left, the pill fades where it is; then gone, it appears on the next item.
    #[test]
    fn a_pill_fades_then_appears_afresh() {
        let mut slide = Slide::default();
        let first = [0.0, 0.0, 100.0, 40.0];
        let mut now = 1_000;
        for _ in 0..20 {
            now += 16;
            let _ = slide.step(Some((first, 1.0)), now, true);
        }
        for _ in 0..60 {
            now += 16;
            let _ = slide.step(None, now, true);
        }
        let (_, shown) = slide.step(None, now + 16, true);
        assert_eq!(shown, 0.0);
        let far = [0.0, 600.0, 100.0, 40.0];
        let (rect, _) = slide.step(Some((far, 1.0)), now + 32, true);
        assert_eq!(rect, far);
    }

    /// Still (effects off), the pill stands on the item at once, and goes at once.
    #[test]
    fn a_still_pill_stands_at_once() {
        let mut slide = Slide::default();
        let item = [10.0, 20.0, 30.0, 40.0];
        assert_eq!(slide.step(Some((item, 1.0)), 5, false), (item, 1.0));
        assert_eq!(slide.step(None, 6, false).1, 0.0);
    }

    /// Over the chosen item, the pill is a trace.
    #[test]
    fn over_the_chosen_item_the_pill_is_faint() {
        let mut slide = Slide::default();
        let item = [10.0, 20.0, 30.0, 40.0];
        let (_, shown) = slide.step(Some((item, OVER_CHOSEN)), 5, false);
        assert!((shown - OVER_CHOSEN).abs() < 1e-6);
    }

    /// The groups keep their own pills; a fifth takes the slot moved longest ago.
    #[test]
    fn groups_keep_their_own_pills() {
        let mut slides = Slides::default();
        for group in 0..SLIDES as u16 {
            let slide = slides.of(group);
            slide.millis = u64::from(group) + 10;
        }
        assert_eq!(slides.of(2).group, 2);
        assert_eq!(slides.of(2).millis, 12);
        let _ = slides.of(9);
        assert!(slides.slides.iter().all(|slide| slide.group != 0));
    }
}
