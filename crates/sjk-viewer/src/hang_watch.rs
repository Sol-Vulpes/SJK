//! The freeze watchdog (`docs/identity.md`, "Crash reports"): when the main thread
//! stops turning the event loop, every thread's stack is recorded through the crash
//! guard, so a report of a game Windows ended as not responding (`0xCFFFFFFF`) says
//! where it hung.
//!
//! The event loop beats ([`beat`]) at every `about_to_wait`, which winit calls after
//! each batch of events, also when the window is minimised or hidden: the loop then
//! still wakes at its frame deadline (`ControlFlow::WaitUntil`). A beat says until when
//! the loop may sleep; time asleep never counts. A thread ([`start`]) looks once a
//! second: [`FREEZE_AFTER`] past the last beat (or the end of the sleep it announced),
//! it asks the crash guard once for the stacks ([`crate::crash_guard::record_freeze`]),
//! and writes them in the session log at once. When beats come again the game
//! recovered: the session log says how long it stood, and the recorded stacks are
//! dropped, so no report carries them. A freeze that lasts until the game ends (Windows
//! closing it, the player ending it) leaves them in the guard's report.
//!
//! The watchdog starts with the first beat, just before the window and the graphics
//! device are made, so what comes earlier (reading the first map's files) is not
//! watched. When its own sleep overshoots by seconds the whole process was paused (the PC
//! asleep, a debugger): that time counts as a beat.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How long the loop may stand before its stacks are recorded: past Windows' own
/// "not responding" (5 s), and soon after it, as a player ends a game that looks frozen.
/// A slow swap that recovers costs one dump, and no report carries it.
pub(crate) const FREEZE_AFTER: Duration = Duration::from_secs(6);
/// How often the watchdog looks.
const TICK: Duration = Duration::from_secs(1);
/// A look this late means the whole process was paused, not the loop alone.
const PAUSED_AFTER: Duration = Duration::from_secs(4);

static CLOCK: OnceLock<Instant> = OnceLock::new();
/// Milliseconds since [`CLOCK`] (plus one, 0 meaning none yet) of the last beat.
static BEAT: AtomicU64 = AtomicU64::new(0);
/// Until when (same clock) the last beat said the loop may sleep.
static REST_UNTIL: AtomicU64 = AtomicU64::new(0);

fn clock() -> Instant {
    *CLOCK.get_or_init(Instant::now)
}

/// Milliseconds of `at` on the watchdog's clock, never 0.
fn millis(at: Instant) -> u64 {
    u64::try_from(at.saturating_duration_since(clock()).as_millis()).unwrap_or(u64::MAX) + 1
}

/// The event loop turned: called from `about_to_wait`, with the deadline it sleeps
/// until (`None` when it polls on at once).
pub(crate) fn beat(rest_until: Option<Instant>) {
    let now = millis(Instant::now());
    REST_UNTIL.store(rest_until.map_or(0, millis), Ordering::Relaxed);
    BEAT.store(now, Ordering::Relaxed);
}

/// What the watchdog saw at a look.
#[derive(Debug, PartialEq, Eq)]
enum Event {
    /// The loop has stood this long (not counting an announced sleep or a pause):
    /// record the stacks, once per freeze.
    Froze { frozen_ms: u64 },
    /// It turned again after a recorded freeze that lasted this long.
    Recovered { frozen_ms: u64 },
}

/// The watchdog's memory between looks; plain numbers, so tests drive it.
#[derive(Debug, Default)]
struct Watchdog {
    /// The beat a recorded freeze followed, and when its counted time began (after
    /// an announced sleep or a pause), while it lasts.
    recorded: Option<(u64, u64)>,
    /// A paused process counts as a beat until this time.
    excused: u64,
    /// When the last look was.
    looked: Option<u64>,
}

impl Watchdog {
    /// A look at `now`, the last beat at `beat` (0: none yet) announcing a sleep until
    /// `rest_until`.
    fn look(&mut self, now: u64, beat: u64, rest_until: u64) -> Option<Event> {
        let paused = self
            .looked
            .is_some_and(|looked| now.saturating_sub(looked) >= millis_of(PAUSED_AFTER));
        self.looked = Some(now);
        if paused {
            self.excused = now;
        }
        if beat == 0 {
            return None;
        }
        if let Some((last, from)) = self.recorded {
            if beat != last {
                self.recorded = None;
                return Some(Event::Recovered {
                    frozen_ms: beat.saturating_sub(from),
                });
            }
            return None;
        }
        let from = beat.max(rest_until).max(self.excused);
        let frozen_ms = now.saturating_sub(from);
        if frozen_ms >= millis_of(FREEZE_AFTER) {
            self.recorded = Some((beat, from));
            return Some(Event::Froze { frozen_ms });
        }
        None
    }
}

fn millis_of(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// Start the watchdog of the calling thread, which must be the one that runs the
/// event loop (`main`). Nothing is watched before the loop's first [`beat`].
pub(crate) fn start() {
    let _ = clock();
    let main_thread = crate::crash_guard::current_thread_id();
    let started = std::thread::Builder::new()
        .name("freeze watchdog".to_owned())
        .spawn(move || {
            let mut watchdog = Watchdog::default();
            loop {
                std::thread::sleep(TICK);
                let event = watchdog.look(
                    millis(Instant::now()),
                    BEAT.load(Ordering::Relaxed),
                    REST_UNTIL.load(Ordering::Relaxed),
                );
                match event {
                    Some(Event::Froze { frozen_ms }) => froze(main_thread, frozen_ms),
                    Some(Event::Recovered { frozen_ms }) => recovered(frozen_ms),
                    None => {}
                }
            }
        });
    if let Err(error) = started {
        crate::log::progress(format_args!("freeze watchdog off: {error}"));
    }
}

/// The main thread stands: record every thread's stack and show it in the session log.
fn froze(main_thread: Option<u32>, frozen_ms: u64) {
    let seconds = frozen_ms / 1000;
    let Some(main_thread) = main_thread else {
        crate::log::progress(format_args!(
            "the game has not responded for {seconds} s (no stacks on this system)"
        ));
        return;
    };
    crate::log::progress(format_args!(
        "the game has not responded for {seconds} s: recording every thread's stack"
    ));
    match crate::crash_guard::record_freeze(main_thread, Duration::from_millis(frozen_ms)) {
        Ok(stacks) => {
            // Straight into the session log: in the trail it would push out the lines
            // before the freeze, which the report's log is for.
            crate::session_log::write("Stacks of the frozen game:");
            for line in stacks.lines() {
                crate::session_log::write(line);
            }
            crate::log::progress(format_args!(
                "freeze stacks recorded (in the session log above, and in the crash \
                 report if the game does not recover)"
            ));
        }
        Err(error) => crate::log::progress(format_args!("freeze stacks not recorded: {error}")),
    }
}

/// The loop turned again after a recorded freeze: no report carries it.
fn recovered(frozen_ms: u64) {
    crate::crash_guard::forget_freeze();
    crate::log::progress(format_args!(
        "main thread froze for {:.1} s, stack recorded; it recovered, so no report is sent",
        frozen_ms as f64 / 1000.0
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1000;

    #[test]
    fn nothing_is_watched_before_the_first_beat() {
        let mut watchdog = Watchdog::default();
        for second in 1..60 {
            assert_eq!(watchdog.look(second * S, 0, 0), None);
        }
    }

    #[test]
    fn a_freeze_is_recorded_once_after_six_seconds() {
        let mut watchdog = Watchdog::default();
        let beat = 10 * S;
        let mut events = Vec::new();
        for second in 11..40 {
            if let Some(event) = watchdog.look(second * S, beat, 0) {
                events.push((second, event));
            }
        }
        assert_eq!(events, [(16, Event::Froze { frozen_ms: 6 * S })]);
    }

    #[test]
    fn beats_coming_again_end_the_freeze_and_a_new_one_is_recorded_again() {
        let mut watchdog = Watchdog::default();
        assert_eq!(
            watchdog.look(19 * S, 10 * S, 0),
            Some(Event::Froze { frozen_ms: 9 * S })
        );
        assert_eq!(watchdog.look(20 * S, 10 * S, 0), None);
        // The loop turned at 21.5 s: it stood 11.5 s.
        assert_eq!(
            watchdog.look(22 * S, 21_500, 0),
            Some(Event::Recovered { frozen_ms: 11_500 })
        );
        for second in 23..29 {
            assert_eq!(watchdog.look(second * S, 22_900, 0), None, "{second}");
        }
        // A second freeze is a new one.
        assert_eq!(
            watchdog.look(29 * S, 22_900, 0),
            Some(Event::Froze { frozen_ms: 6_100 })
        );
    }

    #[test]
    fn a_loop_that_keeps_beating_is_never_recorded() {
        let mut watchdog = Watchdog::default();
        for second in 1..120 {
            assert_eq!(watchdog.look(second * S, second * S - 300, 0), None);
        }
    }

    #[test]
    fn an_announced_sleep_does_not_count() {
        let mut watchdog = Watchdog::default();
        // A minimised window's loop said it sleeps until 30 s.
        for second in 11..36 {
            assert_eq!(watchdog.look(second * S, 10 * S, 30 * S), None, "{second}");
        }
        assert_eq!(
            watchdog.look(36 * S, 10 * S, 30 * S),
            Some(Event::Froze { frozen_ms: 6 * S })
        );
    }

    #[test]
    fn a_paused_process_is_not_a_freeze() {
        let mut watchdog = Watchdog::default();
        assert_eq!(watchdog.look(11 * S, 10 * S, 0), None);
        // The PC slept: the next look comes an hour later, the loop had no turn yet.
        assert_eq!(watchdog.look(3_611 * S, 10 * S, 0), None);
        for second in 3_612..3_617 {
            assert_eq!(watchdog.look(second * S, 10 * S, 0), None, "{second}");
        }
        // Still standing 6 s after the wake: that is a freeze.
        assert_eq!(
            watchdog.look(3_617 * S, 10 * S, 0),
            Some(Event::Froze { frozen_ms: 6 * S })
        );
    }

    #[test]
    fn a_beat_keeps_its_sleep_deadline() {
        let before = BEAT.load(Ordering::Relaxed);
        beat(Some(Instant::now() + Duration::from_secs(5)));
        let beat_at = BEAT.load(Ordering::Relaxed);
        assert!(beat_at > 0 && beat_at >= before);
        assert!(REST_UNTIL.load(Ordering::Relaxed) >= beat_at + 4_000);
        beat(None);
        assert_eq!(REST_UNTIL.load(Ordering::Relaxed), 0);
    }
}
