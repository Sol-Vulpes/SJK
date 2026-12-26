//! Keep a busy graphics card from closing the game (`docs/rendering.md`, "GPU memory"):
//! ask for the window's next image only once the card is done with the frames it hangs on.
//!
//! On Windows wgpu-hal 30 waits at most a second for the image it was promised, and takes
//! a wait that ran out for a lost device, which ends the game ("GPU device lost ...
//! Unexpected error variant"; fixed after wgpu 31 by gfx-rs/wgpu#11000). With the three
//! images SJK asks for (`desired_maximum_frame_latency: 2`), that image is free once the
//! frame shown two before it is off the card. SJK waits for that frame itself first, in
//! short turns ([`TURN`]) that may run out: such a frame is not shown, the event loop
//! turns, and the next one looks again before it draws anything, so a card far behind is
//! not given more work. A card that keeps up is waited for as before, only earlier in the
//! same call.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// The next image hangs on the frame shown this many before it.
const BEHIND: usize = 2;
/// How long a frame waits for the card before it gives its image up.
const TURN: Duration = Duration::from_millis(250);

#[derive(Default)]
struct State {
    /// The submissions of the frames shown last, the newest first.
    shown: [Option<wgpu::SubmissionIndex>; BEHIND],
    /// The last look found the card still busy.
    behind: bool,
}

/// The frames shown last on the window.
#[derive(Default)]
pub(crate) struct Shown(Mutex<State>);

impl Shown {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A frame whose work ends with submission `index` was given to the window.
    pub(crate) fn push(&self, index: wgpu::SubmissionIndex) {
        let mut state = self.state();
        state.shown.rotate_right(1);
        state.shown[0] = Some(index);
    }

    /// Whether the last frame gave its image up: look again before drawing the next.
    pub(crate) fn behind(&self) -> bool {
        self.state().behind
    }

    /// Whether the next image may be asked for: the card is done with the frame shown
    /// [`BEHIND`] before it, or got done within [`TURN`].
    pub(crate) fn caught_up(&self, device: &wgpu::Device) -> bool {
        // Not held over the wait: the submit thread pushes.
        let awaited = self.state().shown[BEHIND - 1].clone();
        let done = awaited.is_none_or(|index| {
            let wait = wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: Some(TURN),
            };
            !matches!(device.poll(wait), Err(wgpu::PollError::Timeout))
        });
        self.state().behind = !done;
        done
    }
}
