//! The browser's filter toggles: their pointer tokens and the archived cvars
//! they flip.
use super::*;

/// Independent hit tokens, outside row/header/modal namespaces: the four switches of
/// [`NAMES`], then the game type ([`MODE_TOKEN`]), the mod ([`MOD_TOKEN`]) and the ping
/// ([`PING_TOKEN`]) cyclers.
pub(super) const BASE: u16 = 50;
/// The game type cycler.
pub(super) const MODE_TOKEN: u16 = BASE + 4;
/// The mod cycler (`ui_browserMod`, the SJK UI's Show column).
pub(super) const MOD_TOKEN: u16 = BASE + 5;
/// The ping cycler (`ui_browserMaxPing`, the SJK UI's Show column).
pub(super) const PING_TOKEN: u16 = BASE + 6;
const NAMES: [&str; 4] = [
    "ui_browserShowEmpty",
    "ui_browserShowFull",
    "ui_browserShowPasswordProtected",
    "ui_browserFilterInvalidInfo",
];

impl ClientMenu {
    /// Sample cvars into the browser policy without rebuilding unchanged rows.
    pub(crate) fn configure_browser(&mut self, console: &mut ViewerConsole) {
        self.browser.configure(console);
    }

    /// Apply a filter-strip activation, persisting through the ordinary archived cvar path.
    pub(super) fn activate_filter(&mut self, token: u16, console: &mut ViewerConsole) -> bool {
        if !(BASE..=PING_TOKEN).contains(&token) {
            return false;
        }
        let index = usize::from(token - BASE);
        if let Some(name) = NAMES.get(index) {
            let value = console.integer_cvar(name).unwrap_or(1) == 0;
            console.set_cvar(name, if value { "1" } else { "0" });
        } else {
            self.step_browser_cycler(token, 1, console);
        }
        self.configure_browser(console);
        true
    }

    /// Step the cycler answering to `token` (game type, mod or ping) forward (`step`
    /// 1) or back (-1).
    pub(super) fn step_browser_cycler(
        &mut self,
        token: u16,
        step: i32,
        console: &mut ViewerConsole,
    ) {
        use crate::server_browser::filters::{MAX_PINGS, MODS};
        match token {
            MOD_TOKEN => {
                let next = next_choice(self.browser.filters().mod_choice, MODS.len(), step);
                console.set_cvar("ui_browserMod", &next.to_string());
                self.configure_browser(console);
            }
            PING_TOKEN => {
                let current = self.browser.filters().max_ping;
                // A limit set by hand between the steps steps from the nearest one below.
                let at = MAX_PINGS
                    .iter()
                    .rposition(|ping| *ping <= current)
                    .unwrap_or(0);
                let next = MAX_PINGS[next_choice(at, MAX_PINGS.len(), step)];
                console.set_cvar("ui_browserMaxPing", &next.to_string());
                self.configure_browser(console);
            }
            _ => self.step_browser_mode(step, console),
        }
    }

    /// Show the next game type (`step` 1) or the one before (-1): all of them
    /// (-1), then each of 0 to 9, round again.
    pub(super) fn step_browser_mode(&mut self, step: i32, console: &mut ViewerConsole) {
        let mode = next_mode(self.browser.filters().mode, step);
        console.set_cvar("ui_actualNetGametype", &mode.to_string());
        self.configure_browser(console);
    }
}

/// The choice `step` after `at` of `count`, round again past either end.
fn next_choice(at: usize, count: usize, step: i32) -> usize {
    (at as i32 + step).rem_euclid(count as i32) as usize
}

/// The game type `step` after `mode` in -1 (all), 0 to 9.
fn next_mode(mode: i32, step: i32) -> i32 {
    (mode + 1 + step).rem_euclid(11) - 1
}

#[cfg(test)]
mod tests {
    #[test]
    fn game_types_step_round_both_ways() {
        assert_eq!(super::next_mode(-1, 1), 0);
        assert_eq!(super::next_mode(9, 1), -1);
        assert_eq!(super::next_mode(-1, -1), 9);
        assert_eq!(super::next_mode(0, -1), -1);
        assert_eq!(super::next_mode(4, 1), 5);
    }

    #[test]
    fn choices_step_round_both_ways() {
        assert_eq!(super::next_choice(0, 5, 1), 1);
        assert_eq!(super::next_choice(4, 5, 1), 0);
        assert_eq!(super::next_choice(0, 5, -1), 4);
    }
}
