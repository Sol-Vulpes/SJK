//! What the real menus' flourishes read of the frame (`docs/sjk-ui.md`, "Effects"): the
//! menu clock, the real pointer, whether the keys or the pointer moved last, and whether
//! a match plays under the menus. Set once a frame and by the input handlers, read by the
//! kit's pieces wherever they draw, so a screen need not carry them through.
//!
//! The clock follows `GpuState::ui_epoch` ([`tick`]), so a world shot that moves that
//! epoch moves the flourishes with it.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// Milliseconds of menu time at the last frame.
static NOW_MS: AtomicU64 = AtomicU64::new(0);
/// The pointer in window pixels, both `f32`s' bits packed, and whether it is in the window.
static POINTER: AtomicU64 = AtomicU64::new(0);
static POINTER_IN: AtomicBool = AtomicBool::new(false);
/// Whether a key moved last (the keyboard's place is worth showing), not the pointer.
static KEYS: AtomicBool = AtomicBool::new(false);
/// Whether a match (or a demo) plays under the menus this frame.
static OVER_PLAY: AtomicBool = AtomicBool::new(false);

/// Note this frame's menu time (`since_epoch`) and whether a match plays under the menus.
pub(crate) fn tick(since_epoch: Duration, over_play: bool) {
    NOW_MS.store(since_epoch.as_millis() as u64, Ordering::Relaxed);
    OVER_PLAY.store(over_play, Ordering::Relaxed);
}

/// Menu time, milliseconds.
pub(crate) fn millis() -> u64 {
    NOW_MS.load(Ordering::Relaxed)
}

/// Menu time, seconds.
pub(crate) fn seconds() -> f32 {
    (millis() % 3_600_000) as f32 / 1_000.0
}

/// Whether a match plays under the menus (their flourishes then give way to Tactical mode).
pub(crate) fn over_play() -> bool {
    OVER_PLAY.load(Ordering::Relaxed)
}

/// The pointer moved to `at` (window pixels): the keyboard's place stops showing.
pub(crate) fn note_pointer(at: [f32; 2]) {
    POINTER.store(pack(at), Ordering::Relaxed);
    POINTER_IN.store(true, Ordering::Relaxed);
    KEYS.store(false, Ordering::Relaxed);
}

/// The pointer left the window.
pub(crate) fn note_pointer_left() {
    POINTER_IN.store(false, Ordering::Relaxed);
}

/// A key (or a controller's button) was pressed: the keyboard's place shows.
pub(crate) fn note_keys() {
    KEYS.store(true, Ordering::Relaxed);
}

/// Where the pointer is (window pixels), while it is in the window.
pub(crate) fn pointer() -> Option<[f32; 2]> {
    POINTER_IN
        .load(Ordering::Relaxed)
        .then(|| unpack(POINTER.load(Ordering::Relaxed)))
}

fn pack(at: [f32; 2]) -> u64 {
    u64::from(at[0].to_bits()) << 32 | u64::from(at[1].to_bits())
}

fn unpack(packed: u64) -> [f32; 2] {
    [
        f32::from_bits((packed >> 32) as u32),
        f32::from_bits(packed as u32),
    ]
}

/// Whether a key moved last, rather than the pointer.
pub(crate) fn keys() -> bool {
    KEYS.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pointer comes back as it was given (the shared state is left alone: other
    /// tests draw the kit meanwhile).
    #[test]
    fn the_pointer_packs_both_axes() {
        for at in [[123.5, -4.25], [0.0, 0.0], [3_840.0, 2_160.0]] {
            assert_eq!(unpack(pack(at)), at);
        }
    }
}
