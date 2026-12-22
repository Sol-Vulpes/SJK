//! Light snow over the SJK UI's main page while a season that has it is on
//! (`docs/sjk-ui.md`, "Seasonal menu"): the seasonal map edits' own table
//! ([`crate::map_edits::seasons`]) says from which day to which, so the menu and the maps
//! share one Christmas.
//!
//! A few dozen flakes, each a small round shape (the near ones a few, one over another,
//! so they fade out softly) whose place comes from its number and the menu clock alone:
//! nothing kept, nothing allocated, no shader, texture or pass of its own, and only the
//! pixels under the flakes are drawn. It lies under the page's words and pictures. Nothing falls with [`CVAR`] or the menus'
//! effects off (`ui_effects 0`), nor over a match.

use super::{enabled, live, push};
use crate::menu_widgets::MenuCanvas;
use sjk_ui::{Color, DrawCommand, Rect};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The setting that lets the season touch the main page.
pub(crate) const CVAR: &str = "ui_seasonalMenu";

/// Live [`CVAR`].
static ENABLED: AtomicBool = AtomicBool::new(true);

/// Flakes in the window at once, and how many of them, the first, are near.
const FLAKES: u32 = 60;
const NEAR: u32 = 16;
/// A near flake's discs, one over another: each one's width (of the flake's) and share of
/// its opacity. Wide and faint to small and clear, they read as one soft flake.
const SOFT: [(f32, f32); 5] = [
    (1.8, 0.10),
    (1.5, 0.14),
    (1.2, 0.18),
    (0.9, 0.24),
    (0.6, 0.34),
];
/// Seconds the nearest and the farthest flake take to cross the window.
const FALL_NEAR: f32 = 13.0;
const FALL_FAR: f32 = 30.0;
/// A near and a far flake's width (frame pixels) and opacity.
const SIZE_NEAR: f32 = 5.6;
const SIZE_FAR: f32 = 2.0;
const ALPHA_NEAR: f32 = 0.75;
const ALPHA_FAR: f32 = 0.36;
/// How far a flake sways to each side, frame pixels.
const SWAY: f32 = 26.0;
/// The share of the window's height a flake fades in over at the top and out at the foot.
const FADE: f32 = 0.12;

/// Register [`CVAR`] (default 1, archived, live).
pub(crate) fn register(cvars: &mut sjk_shell::CvarRegistry) -> Result<(), sjk_shell::CvarError> {
    cvars.register(sjk_shell::CvarDefinition::new(
        CVAR,
        1_i64,
        sjk_shell::CvarFlags::ARCHIVE,
        "Around Christmas (1 December to 6 January by this computer's clock) light snow falls \
         over the SJK UI's main page, never over a match; 0 keeps the page clear",
    ))?;
    let on = |value: &sjk_shell::CvarValue| !matches!(value, sjk_shell::CvarValue::Integer(0));
    ENABLED.store(
        on(&cvars.get(CVAR).expect("registered").value),
        Ordering::Relaxed,
    );
    cvars.on_change(CVAR, move |change| {
        ENABLED.store(on(&change.current), Ordering::Relaxed)
    })
}

#[cfg(test)]
thread_local! {
    /// The month and day a test or an off-screen picture stands on: summer until it asks
    /// for another, so no picture changes with the calendar.
    pub(crate) static DAY_FOR_SHOT: std::cell::Cell<(u8, u8)> = const { std::cell::Cell::new((7, 1)) };
}

/// This computer's month and day.
fn today() -> (u8, u8) {
    #[cfg(test)]
    {
        DAY_FOR_SHOT.get()
    }
    #[cfg(not(test))]
    {
        let now = sjk_shell::local_time::LocalTime::now();
        (now.month, now.day)
    }
}

/// Whether the season on today has snow, the clock read once a minute.
fn in_season() -> bool {
    /// The menu's minute the clock was last read in, plus one, and the answer in bit 0.
    static SEEN: AtomicU64 = AtomicU64::new(0);
    let minute = live::millis() / 60_000 + 1;
    let seen = SEEN.load(Ordering::Relaxed);
    if seen >> 1 == minute && !cfg!(test) {
        return seen & 1 == 1;
    }
    let (month, day) = today();
    let snow = crate::map_edits::seasons::on(month, day).is_some_and(|season| season.snow);
    SEEN.store(minute << 1 | u64::from(snow), Ordering::Relaxed);
    snow
}

/// A small hash, 0 to 1, for the `salt`th number of `flake` on its `lap`th fall.
fn hash(flake: u32, lap: u32, salt: u32) -> f32 {
    let mut x = flake
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(lap.wrapping_mul(0xC2B2_AE35))
        .wrapping_add(salt.wrapping_mul(0x85EB_CA6B));
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x % 10_000) as f32 / 10_000.0
}

/// Flake `index` in a `window` of frame scale `s`, `millis` into the menu's clock: its
/// middle, its width and its opacity.
fn flake(index: u32, window: [f32; 2], s: f32, millis: u64) -> ([f32; 2], f32, f32) {
    // Nearness, 0 far to 1 near: the first ones near, the rest thinning out behind.
    let near = if index < NEAR {
        0.7 + 0.3 * hash(index, 0, 1)
    } else {
        0.6 * hash(index, 0, 1)
    };
    let mix = |far: f32, close: f32| far + (close - far) * near;
    let fall = f64::from(mix(FALL_FAR, FALL_NEAR));
    let falls = millis as f64 / 1_000.0 / fall + f64::from(hash(index, 0, 2));
    // Each fall starts at another place along the top.
    let lap = falls as u32;
    let down = falls.fract() as f32;
    let turns = 1.5 + 1.5 * hash(index, lap, 3);
    let sway = (std::f32::consts::TAU * (down * turns + hash(index, lap, 4))).sin();
    let size = mix(SIZE_FAR, SIZE_NEAR) * s;
    let x = hash(index, lap, 5) * window[0] + sway * SWAY * mix(0.4, 1.0) * s;
    let y = down * (window[1] + size * 2.0) - size;
    let edge = (down / FADE).min((1.0 - down) / FADE).clamp(0.0, 1.0);
    ([x, y], size, mix(ALPHA_FAR, ALPHA_NEAR) * edge)
}

/// The snow over the main page's `window` (pixels), at frame scale `s`.
pub(crate) fn snow(canvas: &mut MenuCanvas, window: [f32; 2], s: f32) {
    if !ENABLED.load(Ordering::Relaxed) || !enabled() || live::over_play() || !in_season() {
        return;
    }
    fall(window, s, live::millis(), |command| push(canvas, command));
}

/// Every flake's shapes at `millis`, given to `draw`.
pub(crate) fn fall(window: [f32; 2], s: f32, millis: u64, mut draw: impl FnMut(DrawCommand)) {
    let mut disc = |[x, y]: [f32; 2], width: f32, alpha: f32| {
        draw(DrawCommand::RoundedRect {
            rect: Rect::new(x - width * 0.5, y - width * 0.5, width, width),
            radius: width * 0.5,
            color: Color::new(0.93, 0.96, 1.0, alpha),
        });
    };
    for index in 0..FLAKES {
        let (at, size, alpha) = flake(index, window, s, millis);
        if index < NEAR {
            for (width, share) in SOFT {
                disc(at, size * width, alpha * share);
            }
        } else {
            disc(at, size, alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every flake stays by the window, comes in and goes out unseen, and falls: at 1080p
    /// and in a 4K window, an hour into the menu.
    #[test]
    fn flakes_fall_through_the_window_and_fade_at_its_ends() {
        for (window, s) in [([1920.0, 1080.0], 1.0), ([3840.0, 2160.0], 2.0)] {
            for index in 0..FLAKES {
                let mut last: Option<([f32; 2], f32)> = None;
                for step in 0..1_200_u64 {
                    let ([x, y], size, alpha) = flake(index, window, s, 3_600_000 + step * 50);
                    assert!(x > -SWAY * s - size && x < window[0] + SWAY * s + size);
                    assert!(y >= -size && y <= window[1] + size);
                    assert!((0.0..=ALPHA_NEAR).contains(&alpha));
                    if let Some((before, seen)) = last {
                        // It falls, or starts again from the top, unseen both times.
                        assert!(y > before[1] || (alpha < 0.03 && seen < 0.03));
                    }
                    last = Some(([x, y], alpha));
                }
            }
        }
    }

    #[test]
    fn it_falls_in_its_season_alone() {
        assert!(!in_season(), "the tests stand in summer");
        for (day, falls) in [
            ((11, 30), false),
            ((12, 1), true),
            ((12, 31), true),
            ((1, 1), true),
            ((1, 6), true),
            ((1, 7), false),
        ] {
            DAY_FOR_SHOT.set(day);
            assert_eq!(in_season(), falls, "{day:?}");
        }
        let mut flakes = 0;
        fall([1920.0, 1080.0], 1.0, 5_000, |_| flakes += 1);
        assert_eq!(flakes, FLAKES + NEAR * (SOFT.len() as u32 - 1));
    }
}
