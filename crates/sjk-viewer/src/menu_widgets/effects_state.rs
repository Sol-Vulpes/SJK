//! What a canvas remembers for the SJK UI's flourishes on its controls (`docs/sjk-ui.md`,
//! "Effects"): the last press (the kit's buttons sink and ripple from it), the shimmer
//! of the main button the pointer rests on, a few hovers eased in and out (a row's
//! focus) and the hover backdrops' sliding pills. Fixed storage, nothing allocated a frame; the clock is the menus'
//! ([`live`]).

use super::MenuToken;
use crate::menu::sjk::effects::elements::Shimmer;
use crate::menu::sjk::effects::live;
use crate::menu::sjk::kit::Slides;

/// How long a press is remembered, milliseconds: past the press's spring and the ripple.
const PRESS_KEPT_MS: u64 = 1_200;
/// How many eased hovers a canvas keeps (a row of tabs).
const HOLDS: usize = 8;
/// How quickly a hover eases, per second (about a third of a second to settle).
const RATE: f32 = 9.0;
/// A free hover slot's token.
const FREE: MenuToken = MenuToken::MAX;
/// How many switches a canvas follows for their knob's slide, and how long it takes,
/// milliseconds.
const TOGGLES: usize = 4;
const TOGGLE_MS: f32 = 180.0;

/// A switch followed: its token, its state, when it last flipped and was last seen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Toggle {
    token: MenuToken,
    on: bool,
    flipped: u64,
    seen: u64,
}

/// A control pressed: its token, where (window pixels; `None` from the keys) and when.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    token: MenuToken,
    at: Option<[f32; 2]>,
    millis: u64,
}

/// One eased hover: its token, how far it holds (0 to 1) and when it was last eased.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hold {
    token: MenuToken,
    hold: f32,
    millis: u64,
}

/// A canvas's flourish memory.
#[derive(Clone, Debug)]
pub(crate) struct Flourish {
    press: Option<Press>,
    shimmer: Option<(MenuToken, Shimmer)>,
    holds: [Hold; HOLDS],
    toggles: [Toggle; TOGGLES],
    /// The hover backdrops' pills of this canvas's lists and grids
    /// ([`crate::menu::sjk::kit::Backdrop`]).
    pub(crate) slides: Slides,
    /// Whether the kit's buttons on this canvas take their flourishes (the effects
    /// gallery draws its own and keeps the kit's still).
    kit: bool,
}

impl Default for Flourish {
    fn default() -> Self {
        Self {
            press: None,
            shimmer: None,
            holds: [Hold {
                token: FREE,
                hold: 0.0,
                millis: 0,
            }; HOLDS],
            toggles: [Toggle {
                token: FREE,
                on: false,
                flipped: 0,
                seen: 0,
            }; TOGGLES],
            slides: Slides::default(),
            kit: true,
        }
    }
}

impl Flourish {
    /// Keep the kit's buttons on this canvas still: the effects gallery shows each
    /// flourish alone, by its own hand.
    pub(crate) fn keep_kit_still(&mut self) {
        self.kit = false;
    }

    /// Whether the kit's buttons on this canvas take their flourishes.
    pub(crate) fn kit_moves(&self) -> bool {
        self.kit
    }

    /// `token` was pressed at `at` (window pixels), or by the keys (`None`), now.
    pub(crate) fn pressed(&mut self, token: MenuToken, at: Option<[f32; 2]>) {
        self.press = Some(Press {
            token,
            at,
            millis: live::millis(),
        });
    }

    /// Where and how long ago (milliseconds) `token` was last pressed, while it is
    /// remembered.
    pub(crate) fn press_of(&self, token: MenuToken) -> Option<(Option<[f32; 2]>, f32)> {
        let press = self.press.filter(|press| press.token == token)?;
        let since = live::millis().checked_sub(press.millis)?;
        (since < PRESS_KEPT_MS).then_some((press.at, since as f32))
    }

    /// The shimmer of the main button `token` with the pointer `over` it or not: the
    /// seconds into its sweep, `None` while none runs ([`Shimmer::update`]). One main
    /// button a screen, so one shimmer a canvas.
    pub(crate) fn shimmer(&mut self, token: MenuToken, over: bool) -> Option<f32> {
        match &mut self.shimmer {
            Some((kept, _)) if *kept == token => {}
            _ if over => self.shimmer = Some((token, Shimmer::default())),
            _ => return None,
        }
        let (_, shimmer) = self.shimmer.as_mut()?;
        shimmer.update(over, live::seconds())
    }

    /// How far the knob of switch `token`, now `on`, has slid since it last flipped: 0
    /// just flipped to 1 settled. Follow only the switch the player is on (focused or
    /// hovered); one seen for the first time is settled.
    pub(crate) fn toggle(&mut self, token: MenuToken, on: bool) -> f32 {
        let now = live::millis();
        let slot = match self.toggles.iter().position(|kept| kept.token == token) {
            Some(slot) => slot,
            None => {
                let slot = self
                    .toggles
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, kept)| kept.seen)
                    .map_or(0, |(slot, _)| slot);
                self.toggles[slot] = Toggle {
                    token,
                    on,
                    flipped: 0,
                    seen: now,
                };
                return 1.0;
            }
        };
        let kept = &mut self.toggles[slot];
        kept.seen = now;
        if kept.on != on {
            kept.on = on;
            kept.flipped = now;
        }
        (now.saturating_sub(kept.flipped) as f32 / TOGGLE_MS).min(1.0)
    }

    /// How far `token`'s hover holds, eased in while the pointer is `over` it and out
    /// after: 0 to 1.
    pub(crate) fn hold(&mut self, token: MenuToken, over: bool) -> f32 {
        let now = live::millis();
        let slot = match self.holds.iter().position(|hold| hold.token == token) {
            Some(slot) => slot,
            None if !over => return 0.0,
            None => {
                // A free slot, or the one eased longest ago.
                let slot = self
                    .holds
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, hold)| (hold.token != FREE, hold.millis))
                    .map_or(0, |(slot, _)| slot);
                self.holds[slot] = Hold {
                    token,
                    hold: 0.0,
                    millis: now,
                };
                slot
            }
        };
        let hold = &mut self.holds[slot];
        let elapsed = (now.saturating_sub(hold.millis) as f32 / 1_000.0).min(0.1);
        hold.millis = now;
        let goal = if over { 1.0 } else { 0.0 };
        hold.hold += (goal - hold.hold) * (1.0 - (-elapsed * RATE).exp());
        if !over && hold.hold < 0.01 {
            hold.token = FREE;
            return 0.0;
        }
        hold.hold
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A press is the pressed control's only; another control's is not.
    #[test]
    fn a_press_belongs_to_its_control() {
        let mut flourish = Flourish::default();
        flourish.pressed(7, Some([10.0, 20.0]));
        assert!(flourish.press_of(8).is_none());
        let (at, since) = flourish.press_of(7).expect("just pressed");
        assert_eq!(at, Some([10.0, 20.0]));
        assert!(since < PRESS_KEPT_MS as f32);
    }

    /// A control never hovered holds nothing and takes no slot.
    #[test]
    fn an_unhovered_control_holds_nothing() {
        let mut flourish = Flourish::default();
        assert_eq!(flourish.hold(3, false), 0.0);
        assert!(flourish.holds.iter().all(|hold| hold.token == FREE));
        assert!(flourish.shimmer(3, false).is_none());
        assert!(flourish.shimmer.is_none());
    }
}
