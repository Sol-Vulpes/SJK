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
/// The key pressed last, as [`key_id`] names it (0: none yet), when it went down and when
/// it came back up ([`HELD`] while it is held), menu milliseconds.
static KEY: AtomicU64 = AtomicU64::new(0);
static KEY_DOWN: AtomicU64 = AtomicU64::new(0);
static KEY_UP: AtomicU64 = AtomicU64::new(HELD);
/// [`KEY_UP`] while the key is held.
const HELD: u64 = u64::MAX;
/// A key held longer than this is taken as let go then (a release the window never saw,
/// focus lost while it was down): its caps do not stay sunk.
const HELD_AT_MOST_MS: u64 = 8_000;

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

/// Key `label` (as a key cap shows it: "Esc", "Enter", "Up", "W") went down (`down`) or
/// came back up. A held key's repeats are not new presses: the caller leaves them out.
pub(crate) fn note_key(label: &str, down: bool) {
    note_key_at(label, down, millis());
}

/// [`note_key`] at menu time `at` (the off-screen shots set it).
pub(crate) fn note_key_at(label: &str, down: bool, at: u64) {
    let id = key_id(label);
    if down {
        KEY.store(id, Ordering::Relaxed);
        KEY_DOWN.store(at, Ordering::Relaxed);
        KEY_UP.store(HELD, Ordering::Relaxed);
    } else if KEY.load(Ordering::Relaxed) == id {
        KEY_UP.store(at, Ordering::Relaxed);
    }
}

/// How long ago key `label` went down, and how long ago it came back up (`None` while it
/// is held), menu milliseconds; `None` unless it is the key pressed last.
pub(crate) fn key_press(label: &str) -> Option<(u64, Option<u64>)> {
    let id = KEY.load(Ordering::Relaxed);
    if id == 0 || id != key_id(label) {
        return None;
    }
    let now = millis();
    let down = now.checked_sub(KEY_DOWN.load(Ordering::Relaxed))?;
    let up = match KEY_UP.load(Ordering::Relaxed) {
        HELD if down < HELD_AT_MOST_MS => None,
        HELD => Some(down - HELD_AT_MOST_MS),
        at => Some(now.saturating_sub(at)),
    };
    Some((down, up))
}

/// One number for a key's name however a cap or the bindings spell it: letters folded to
/// lower case, spaces left out, and the long names taken as the caps' short ones ("Escape"
/// is "Esc", "Page up" is "PgUp", "Up arrow" is "Up"). Never 0. No allocation: it runs
/// for every cap drawn.
pub(crate) fn key_id(label: &str) -> u64 {
    let mut folded = [0_u8; 24];
    let mut len = 0;
    for byte in label.bytes().filter(|byte| *byte != b' ') {
        if len == folded.len() {
            break;
        }
        folded[len] = byte.to_ascii_lowercase();
        len += 1;
    }
    let name: &[u8] = match &folded[..len] {
        b"escape" => b"esc",
        b"return" => b"enter",
        b"pageup" => b"pgup",
        b"pagedown" => b"pgdn",
        b"delete" => b"del",
        b"insert" => b"ins",
        b"uparrow" => b"up",
        b"downarrow" => b"down",
        b"leftarrow" => b"left",
        b"rightarrow" => b"right",
        b"control" => b"ctrl",
        b"spacebar" => b"space",
        name => name,
    };
    // FNV-1a.
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in name {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    }
    hash.max(1)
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
    fn a_key_is_one_name_however_it_is_spelled() {
        assert_eq!(key_id("Esc"), key_id("ESCAPE"));
        assert_eq!(key_id("Page up"), key_id("PgUp"));
        assert_eq!(key_id("Up"), key_id("UPARROW"));
        assert_eq!(key_id("w"), key_id("W"));
        assert_ne!(key_id("Up"), key_id("Down"));
        assert_ne!(key_id("Enter"), key_id("Esc"));
    }

    #[test]
    fn the_pointer_packs_both_axes() {
        for at in [[123.5, -4.25], [0.0, 0.0], [3_840.0, 2_160.0]] {
            assert_eq!(unpack(pack(at)), at);
        }
    }
}
