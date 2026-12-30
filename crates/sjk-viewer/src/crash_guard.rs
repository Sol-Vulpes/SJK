//! The crash guard (`docs/client.md`, "Crash reports"): native crashes on Windows
//! reported with their exception code and the crashing stack, through
//! [`sjk_crash_guard`].
//!
//! When the game knows its crash folder ([`start`], from
//! `crash_report::set_directory`), a thread starts this same program again, hidden,
//! as the guard (`sjk --crash-guard <crash folder> <game pid> <socket> <uptime>`), then
//! connects to it and attaches the crash handler; the game's start does not wait for
//! either. The guard ([`serve_if_asked`], the first thing `main` does) runs nothing of
//! the game. It waits for the game to end:
//!
//! - on a crash it writes a minidump, reads it, deletes it and keeps an `unclean`
//!   report: message `Exception 0xC0000005 in nvoglv64.dll: ...` with the exact place
//!   on the next line, and the stack as `module+0xoffset` frames for a backtrace. The
//!   game waits for that, so the report is on disk before the game ends and neither
//!   the launcher nor the next start writes a second, vaguer one;
//! - when the game ended with its marker still there and no report of its own (a fast
//!   fail, which no handler sees, or the game killed), it keeps one with the exit code,
//!   unless Windows was shutting down or logging off, which closes the game like any
//!   other program (the guard asks to be ended after it);
//! - when the game froze (its freeze watchdog, `hang_watch`, asked through
//!   [`record_freeze`]), the guard writes a dump of the running game, walks every
//!   thread's stack, deletes the dump and writes the stacks to `freeze-<pid>.txt`
//!   (the game puts them in its session log). If the game then ends without
//!   recovering (Windows ending a game that does not respond, `0xCFFFFFFF`), its
//!   report from the exit code carries them as its backtrace, with how long the game
//!   stood; if it recovers, the game removes the file ([`forget_freeze`]);
//! - either way it removes the dead game's marker.
//!
//! Reports are kept to be sent only while `cl_crashReports` is on: the guard reads it
//! from `config.cfg` at first and the game tells it each change ([`follow`]).

use std::path::Path;

/// The argument that starts this program as the guard of another.
const ARG: &str = "--crash-guard";
/// The game's message saying whether reports are kept to be sent: one byte, 0 or 1.
#[cfg(windows)]
const SEND: u32 = 1;

#[cfg(windows)]
static GUARD: std::sync::OnceLock<sjk_crash_guard::Guard> = std::sync::OnceLock::new();
/// What the guard was last told of `cl_crashReports`: 0, 1, or 2 for nothing yet.
#[cfg(windows)]
static TOLD: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);

/// The file where the guard leaves the stacks of game `pid`'s ongoing freeze.
#[cfg(any(windows, test))] // the crash guard runs on Windows only
fn freeze_path(crash_dir: &Path, pid: u32) -> std::path::PathBuf {
    crash_dir.join(format!("freeze-{pid}.txt"))
}

/// The calling thread's id, as the crash guard names threads; `None` where there is
/// no crash guard.
pub(crate) fn current_thread_id() -> Option<u32> {
    #[cfg(windows)]
    {
        Some(sjk_crash_guard::current_thread_id())
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Have the guard record every thread's stack of this game, whose main thread
/// (`main_thread`) showed no frame for `frozen`: the stacks as the report will carry
/// them. Waits while the guard writes and reads the dump (the game is paused for the
/// writing).
pub(crate) fn record_freeze(
    main_thread: u32,
    frozen: std::time::Duration,
) -> Result<String, String> {
    #[cfg(windows)]
    {
        let guard = GUARD.get().ok_or("the crash guard is off")?;
        let dir = crate::crash_report::directory().ok_or("no crash folder")?;
        let path = freeze_path(&dir, std::process::id());
        let _ = std::fs::remove_file(&path);
        guard
            .record_freeze(main_thread, frozen)
            .map_err(|error| error.to_string())?;
        std::fs::read_to_string(&path).map_err(|_| {
            "the crash guard wrote no stacks (it could not write or read the dump)".to_owned()
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (main_thread, frozen);
        Err("no crash guard on this system".to_owned())
    }
}

/// The game recovered from the freeze it recorded: no report carries its stacks.
pub(crate) fn forget_freeze() {
    #[cfg(windows)] // only the crash guard writes the file
    if let Some(dir) = crate::crash_report::directory() {
        let _ = std::fs::remove_file(freeze_path(&dir, std::process::id()));
    }
}

/// Run as the guard when this process was started as one, and say so: `main` then
/// returns at once.
pub(crate) fn serve_if_asked() -> bool {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_none_or(|first| first != ARG) {
        return false;
    }
    #[cfg(windows)]
    guard::run(&args.collect::<Vec<_>>());
    true
}

/// Start the guard of this game, which keeps its reports in `crash_dir`, and attach
/// the crash handler once the guard listens; in the background. Windows only.
pub(crate) fn start(crash_dir: &Path) {
    #[cfg(windows)]
    {
        let dir = crash_dir.to_owned();
        let uptime = crate::crash_report::uptime();
        let started = std::thread::Builder::new()
            .name("crash guard".to_owned())
            .spawn(move || match connect(&dir, uptime) {
                Ok(guard) => {
                    let _ = GUARD.set(guard);
                    crate::log::progress(format_args!("crash guard on"));
                }
                Err(error) => {
                    crate::log::progress(format_args!("crash guard off: {error}"));
                }
            });
        if let Err(error) = started {
            crate::log::progress(format_args!("crash guard off: {error}"));
        }
    }
    #[cfg(not(windows))]
    let _ = crash_dir;
}

/// Tell the guard whether reports are kept to be sent (`cl_crashReports`), when it
/// changed since it was last told.
pub(crate) fn follow(send: bool) {
    #[cfg(windows)]
    if let Some(guard) = GUARD.get() {
        let value = u8::from(send);
        if TOLD.swap(value, std::sync::atomic::Ordering::Relaxed) != value {
            let _ = guard.message(SEND, &[value]);
        }
    }
    #[cfg(not(windows))]
    let _ = send;
}

/// Start the guard and connect to it: it listens within a moment of starting.
#[cfg(windows)]
fn connect(crash_dir: &Path, uptime: u64) -> std::io::Result<sjk_crash_guard::Guard> {
    use std::process::Stdio;
    use std::time::Duration;
    let pid = std::process::id();
    // A short path: a Unix socket's name has at most 108 bytes.
    let socket = std::env::temp_dir().join(format!("sjk-crash-guard-{pid}.sock"));
    let mut helper = crate::platform::hidden_command(std::env::current_exe()?)
        .arg(ARG)
        .arg(crash_dir)
        .arg(pid.to_string())
        .arg(&socket)
        .arg(uptime.to_string())
        // Nothing inherited: the launcher reads the game's output to its end.
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut last = None;
    for _ in 0..200 {
        match sjk_crash_guard::attach(&socket) {
            Ok(guard) => return Ok(guard),
            Err(error) => last = Some(error),
        }
        if let Some(status) = helper.try_wait()? {
            return Err(std::io::Error::other(format!("the guard ended ({status})")));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("the guard did not listen")))
}

/// Whether `config` (a `config.cfg`) turns `cl_crashReports` off: its last line
/// setting it, as when the game runs the file.
#[cfg(any(windows, test))] // the crash guard runs on Windows only
fn reports_off(config: &str) -> bool {
    let value = config.lines().rev().find_map(|line| {
        let rest = ["seta ", "set "]
            .iter()
            .find_map(|command| line.trim().strip_prefix(command))?;
        let (name, value) = rest.trim_start().split_once(char::is_whitespace)?;
        name.eq_ignore_ascii_case(crate::crash_report::CVAR)
            .then(|| value.trim().trim_matches('"').to_owned())
    });
    value.is_some_and(|value| value == "0")
}

/// The report text for a game that ended without a crash the guard caught.
#[cfg(any(windows, test))] // the crash guard runs on Windows only
fn exit_message(code: u32, uptime: u64, no_dump: Option<&str>) -> String {
    let mut message = format!(
        "SJK closed with {}, caught by the crash guard after {uptime} s",
        sjk_crash_guard::exit_text(code)
    );
    if let Some(reason) = no_dump {
        message.push_str(&format!("\nNo crash dump: {reason}"));
    }
    message
}

/// What an exit report adds when the game was frozen: it showed no frame for
/// `frozen` s before it ended, and its stacks were taken `taken` s in.
#[cfg(any(windows, test))] // the crash guard runs on Windows only
fn freeze_line(frozen: u64, taken: u64) -> String {
    format!(
        "\nIt had stopped responding: a freeze of {frozen} s, the main thread showing no frame \
         until the end. Every thread's stack, taken {taken} s into the freeze, is the backtrace."
    )
}

#[cfg(windows)]
mod guard {
    use super::{SEND, exit_message, freeze_line, freeze_path, reports_off};
    use crate::crash_report;
    use sjk_crash_guard::{Crash, Freeze, Watcher};
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    struct Guard {
        /// The game's crash folder.
        dir: PathBuf,
        pid: u32,
        /// The game's uptime when it started the guard, and when that was.
        uptime: u64,
        started: Instant,
        /// `cl_crashReports` as the game last said: 0, 1, or 2 for not yet.
        send: AtomicU8,
        /// A report was kept from a dump.
        reported: AtomicBool,
        /// Why a dump asked for gave nothing.
        failed: Mutex<Option<String>>,
        /// The last freeze recorded: how long the game had stood then, and when.
        froze: Mutex<Option<(u64, Instant)>>,
    }

    impl Guard {
        fn uptime(&self) -> u64 {
            self.uptime + self.started.elapsed().as_secs()
        }

        fn send(&self) -> bool {
            match self.send.load(Ordering::Relaxed) {
                0 => false,
                1 => true,
                _ => !self.dir.parent().is_some_and(|config| {
                    std::fs::read_to_string(config.join("config.cfg"))
                        .is_ok_and(|text| reports_off(&text))
                }),
            }
        }
    }

    impl Watcher for Guard {
        fn dump_path(&self) -> PathBuf {
            self.dir.join(format!("guard-{}.dmp", self.pid))
        }

        fn crashed(&self, crash: Result<Crash, String>) {
            match crash {
                Ok(crash) => {
                    let mut report =
                        crash_report::guarded_report(&self.dir, self.pid, self.uptime());
                    report.message = crash.message();
                    report.backtrace = crash.backtrace();
                    report.thread = crash.thread_name.clone().unwrap_or_default();
                    crash_report::keep(&self.dir, &report, self.send());
                    self.reported.store(true, Ordering::Relaxed);
                }
                Err(reason) => {
                    *self.failed.lock().unwrap_or_else(|e| e.into_inner()) = Some(reason);
                }
            }
        }

        fn froze(&self, freeze: Result<Freeze, String>) {
            let path = freeze_path(&self.dir, self.pid);
            match freeze {
                Ok(freeze) => {
                    let home = std::env::var("USERPROFILE").unwrap_or_default();
                    let text = sjk_identity::crash::without_home(&freeze.backtrace(), &home);
                    if std::fs::write(&path, text).is_ok() {
                        *self.froze.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some((freeze.frozen_ms / 1000, Instant::now()));
                    }
                }
                // No stacks: the game's watchdog says so in its session log.
                Err(_) => {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }

        fn message(&self, kind: u32, bytes: &[u8]) {
            if kind == SEND
                && let [value @ (0 | 1)] = bytes
            {
                self.send.store(*value, Ordering::Relaxed);
            }
        }
    }

    /// The guard's whole run: `args` are the crash folder, the game's process id, the
    /// socket and the game's uptime in seconds.
    pub(super) fn run(args: &[OsString]) {
        let [dir, pid, socket, uptime] = args else {
            return;
        };
        let (Some(pid), Some(uptime)) = (
            pid.to_str().and_then(|pid| pid.parse().ok()),
            uptime.to_str().and_then(|uptime| uptime.parse().ok()),
        ) else {
            return;
        };
        let guard = Arc::new(Guard {
            dir: PathBuf::from(dir),
            pid,
            uptime,
            started: Instant::now(),
            send: AtomicU8::new(2),
            reported: AtomicBool::new(false),
            failed: Mutex::new(None),
            froze: Mutex::new(None),
        });
        sjk_crash_guard::end_after_the_game();
        let exit = sjk_crash_guard::watch(Path::new(socket), pid, guard.clone());
        finish(&guard, exit.ok(), sjk_crash_guard::session_ending());
    }

    /// After the game ended with `exit`: a report from its exit code when it left its
    /// marker and no report, and its marker gone. No report when Windows was `ending` the
    /// session (a shutdown, a restart, logging off) and closed the game with everything
    /// else, unless the exit code is an error's: that game was crashing or frozen.
    fn finish(guard: &Guard, exit: Option<u32>, ending: bool) {
        // Still there: the game had not recovered from the freeze it recorded.
        let freeze_file = freeze_path(&guard.dir, guard.pid);
        let stacks = std::fs::read_to_string(&freeze_file).ok();
        let _ = std::fs::remove_file(&freeze_file);
        let marker = crash_report::marker_path(&guard.dir, guard.pid);
        if !marker.exists() {
            // A clean exit, or the launcher already turned it into a report.
            return;
        }
        let reported = guard.reported.load(Ordering::Relaxed)
            || sjk_identity::crash::written_by(&guard.dir, guard.pid);
        let closed = ending && exit.is_none_or(|code| code < 0xC000_0000);
        if !reported && !closed {
            // Without an exit code the next start's look at the marker says what it can.
            let Some(code) = exit else {
                return;
            };
            let failed = guard
                .failed
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            let mut report = crash_report::guarded_report(&guard.dir, guard.pid, guard.uptime());
            report.message = exit_message(code, report.uptime, failed.as_deref());
            let froze = *guard.froze.lock().unwrap_or_else(|e| e.into_inner());
            if let (Some(stacks), Some((taken, when))) = (stacks, froze) {
                report
                    .message
                    .push_str(&freeze_line(taken + when.elapsed().as_secs(), taken));
                report.backtrace = stacks;
                "main".clone_into(&mut report.thread);
            }
            crash_report::keep(&guard.dir, &report, guard.send());
        }
        let _ = std::fs::remove_file(marker);
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use sjk_identity::crash::{CrashReport, Kind};

        fn guard(dir: &Path, pid: u32) -> Guard {
            Guard {
                dir: dir.to_owned(),
                pid,
                uptime: 7,
                started: Instant::now(),
                send: AtomicU8::new(1),
                reported: AtomicBool::new(false),
                failed: Mutex::new(None),
                froze: Mutex::new(None),
            }
        }

        fn pending(dir: &Path) -> Vec<CrashReport> {
            sjk_identity::crash::pending(dir)
                .iter()
                .map(|path| serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap())
                .collect()
        }

        /// A crash folder in a configuration folder with a session log, and a marker
        /// for game `pid`.
        fn session(pid: u32) -> (tempfile::TempDir, PathBuf) {
            let config = tempfile::tempdir().unwrap();
            let dir = config.path().join("crashes");
            std::fs::create_dir_all(config.path().join("logs")).unwrap();
            std::fs::write(
                config.path().join("logs/session.log"),
                format!(
                    "SJK dev session started 22/12/2026 12:00 UTC (pid {pid})\n\
                     [      0.1] first\n[      9.0] newest line\n"
                ),
            )
            .unwrap();
            std::fs::create_dir_all(&dir).unwrap();
            let marker = CrashReport {
                gpu: "NVIDIA GeForce RTX 5070".to_owned(),
                map: "maps/mp/ffa3.bsp".to_owned(),
                log: "stale marker line".to_owned(),
                pid,
                ..CrashReport::default()
            };
            std::fs::write(
                crash_report::marker_path(&dir, pid),
                serde_json::to_vec(&marker).unwrap(),
            )
            .unwrap();
            (config, dir)
        }

        #[test]
        fn a_crash_becomes_a_report_with_the_marker_and_the_session_log() {
            let (_config, dir) = session(51);
            let guard = guard(&dir, 51);
            let crash = Crash {
                code: 0xC000_0005,
                thread_id: 3,
                thread_name: Some("main".to_owned()),
                frames: vec![sjk_crash_guard::Frame {
                    module: Some("nvoglv64.dll".to_owned()),
                    offset: 0x1234,
                    scanned: false,
                }],
                ..Crash::default()
            };
            guard.crashed(Ok(crash));
            finish(&guard, Some(0xC000_0005), false);
            let reports = pending(&dir);
            assert_eq!(
                reports.len(),
                1,
                "one report, not a second from the exit code"
            );
            let report = &reports[0];
            assert_eq!(report.kind, Kind::Unclean);
            assert!(report.message.starts_with(
                "Exception 0xC0000005 in nvoglv64.dll: a memory error (access violation)\n"
            ));
            assert!(report.backtrace.contains("  0: nvoglv64.dll+0x1234\n"));
            assert_eq!(report.thread, "main");
            assert_eq!(report.gpu, "NVIDIA GeForce RTX 5070");
            assert_eq!(report.map, "maps/mp/ffa3.bsp");
            assert!(report.log.ends_with("newest line"), "{}", report.log);
            assert_eq!(report.pid, 51);
            assert!(report.uptime >= 7);
            assert!(!crash_report::marker_path(&dir, 51).exists());
            assert!(!dir.join("guard-51.dmp").exists());
        }

        #[test]
        fn an_end_without_a_crash_is_reported_with_its_exit_code_once() {
            let (_config, dir) = session(52);
            let guard = guard(&dir, 52);
            finish(&guard, Some(0xC000_0409), false);
            let reports = pending(&dir);
            assert_eq!(reports.len(), 1);
            assert!(
                reports[0]
                    .message
                    .starts_with("SJK closed with exit code 0xC0000409: it stopped itself")
            );
            assert!(!crash_report::marker_path(&dir, 52).exists());
            // A clean exit leaves no marker: nothing more.
            finish(&guard, Some(0), false);
            assert_eq!(pending(&dir).len(), 1);
        }

        #[test]
        fn another_sessions_log_stays_out_of_the_report() {
            let (config, dir) = session(62);
            std::fs::write(
                config.path().join("logs/session.log"),
                "SJK dev session started 18/12/2026 12:00 UTC (pid 5)\n[   1854.4] days old\n",
            )
            .unwrap();
            finish(&guard(&dir, 62), Some(0xCFFF_FFFF), false);
            let reports = pending(&dir);
            assert_eq!(reports.len(), 1);
            assert_eq!(
                reports[0].log, "stale marker line",
                "the marker's own lines"
            );
        }

        #[test]
        fn a_game_windows_closed_with_the_session_is_no_crash() {
            // Shutting down: whatever code Windows ended it with, and its marker goes.
            for (pid, exit) in [(58, Some(0)), (59, Some(0x4001_0004)), (60, None)] {
                let (_config, dir) = session(pid);
                finish(&guard(&dir, pid), exit, true);
                assert!(pending(&dir).is_empty(), "{exit:?}");
                assert!(!crash_report::marker_path(&dir, pid).exists());
            }
            // A game that stopped answering first is still reported.
            let (_config, dir) = session(61);
            finish(&guard(&dir, 61), Some(0xCFFF_FFFF), true);
            assert_eq!(pending(&dir).len(), 1);
        }

        #[test]
        fn a_game_that_wrote_its_own_report_gets_no_second() {
            let (_config, dir) = session(53);
            let own = CrashReport {
                kind: Kind::Panic,
                pid: 53,
                crashed: 1,
                ..CrashReport::default()
            };
            sjk_identity::crash::write_pending(&dir, &own).unwrap();
            let guard = guard(&dir, 53);
            finish(&guard, Some(101), false);
            assert_eq!(pending(&dir).len(), 1);
            assert!(!crash_report::marker_path(&dir, 53).exists());
        }

        fn freeze() -> Freeze {
            Freeze {
                frozen_ms: 8_200,
                main: Some(sjk_crash_guard::Stack {
                    thread_id: 3,
                    thread_name: None,
                    frames: vec![sjk_crash_guard::Frame {
                        module: Some("sjk.exe".to_owned()),
                        offset: 0x4242,
                        scanned: false,
                    }],
                }),
                ..Freeze::default()
            }
        }

        #[test]
        fn a_game_ended_while_frozen_is_reported_with_every_threads_stack() {
            let (_config, dir) = session(55);
            let guard = guard(&dir, 55);
            guard.froze(Ok(freeze()));
            let stacks = std::fs::read_to_string(freeze_path(&dir, 55)).unwrap();
            assert!(
                stacks.starts_with("Main thread 3, no frame for 8 s:\n"),
                "{stacks}"
            );
            finish(&guard, Some(0xCFFF_FFFF), false);
            let reports = pending(&dir);
            assert_eq!(reports.len(), 1);
            let report = &reports[0];
            eprintln!("{}\n{}", report.message, report.backtrace);
            assert!(
                report
                    .message
                    .starts_with("SJK closed with exit code 0xCFFFFFFF, caught by the crash guard"),
                "{}",
                report.message
            );
            assert!(
                report
                    .message
                    .contains("\nIt had stopped responding: a freeze of 8 s"),
                "{}",
                report.message
            );
            assert!(report.message.contains("taken 8 s into the freeze"));
            assert_eq!(report.backtrace, stacks);
            assert!(report.backtrace.contains("  0: sjk.exe+0x4242\n"));
            assert_eq!(report.thread, "main");
            assert!(!freeze_path(&dir, 55).exists());
        }

        #[test]
        fn a_freeze_the_game_recovered_from_stays_out_of_its_report() {
            let (_config, dir) = session(56);
            let guard = guard(&dir, 56);
            guard.froze(Ok(freeze()));
            // The game recovered: it removed the stacks (`forget_freeze`).
            std::fs::remove_file(freeze_path(&dir, 56)).unwrap();
            finish(&guard, Some(1), false);
            let reports = pending(&dir);
            assert_eq!(reports.len(), 1);
            assert!(!reports[0].message.contains("stopped responding"));
            assert!(reports[0].backtrace.is_empty());
        }

        #[test]
        fn a_clean_exit_after_a_freeze_leaves_nothing() {
            let (_config, dir) = session(57);
            let guard = guard(&dir, 57);
            guard.froze(Ok(freeze()));
            std::fs::remove_file(crash_report::marker_path(&dir, 57)).unwrap();
            finish(&guard, Some(0), false);
            assert!(pending(&dir).is_empty());
            assert!(!freeze_path(&dir, 57).exists());
        }

        #[test]
        fn with_reports_off_only_the_text_is_kept() {
            let (_config, dir) = session(54);
            let guard = guard(&dir, 54);
            guard.message(SEND, &[0]);
            finish(&guard, Some(1), false);
            assert!(pending(&dir).is_empty());
            assert!(dir.join("last-crash.txt").exists());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_can_turn_reports_off() {
        assert!(reports_off("seta cl_crashReports \"0\"\n"));
        assert!(reports_off(
            "seta cl_crashreports 1\nseta cl_crashReports 0\n"
        ));
        assert!(!reports_off(
            "seta cl_crashReports \"0\"\nseta cl_crashReports \"1\"\n"
        ));
        assert!(!reports_off("seta name Sol\n"));
        assert!(!reports_off(""));
    }

    #[test]
    fn an_exit_message_names_the_code_like_the_launcher() {
        assert_eq!(
            exit_message(0xC000_0409, 12, None),
            "SJK closed with exit code 0xC0000409: it stopped itself on an error it could \
             not recover from, caught by the crash guard after 12 s"
        );
        assert_eq!(
            exit_message(1, 3, Some("the dump could not be written")),
            "SJK closed with exit code 1: ended from outside (Task Manager or another \
             program), caught by the crash guard after 3 s\n\
             No crash dump: the dump could not be written"
        );
    }

    #[test]
    fn a_freeze_line_says_how_long_and_when_the_stacks_were_taken() {
        assert_eq!(
            freeze_line(40, 8),
            "\nIt had stopped responding: a freeze of 40 s, the main thread showing no frame \
             until the end. Every thread's stack, taken 8 s into the freeze, is the backtrace."
        );
        assert_eq!(
            freeze_path(Path::new("crashes"), 12),
            Path::new("crashes").join("freeze-12.txt")
        );
    }

    #[test]
    fn only_the_guard_argument_makes_a_guard() {
        // The test program was not started as a guard.
        assert!(!serve_if_asked());
    }
}
