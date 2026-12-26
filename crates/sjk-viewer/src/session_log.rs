//! The session log (`docs/client.md`, "Log requests"): every line of the crash trail
//! ([`crate::crash_report::trail`]: the console's lines without chat, colour codes
//! removed, and the `log::progress` diagnostics) is also written to `logs/session.log`
//! beside the configuration, and a start keeps the session before as
//! `logs/previous-session.log`. So when the game froze or closed, the lines of that
//! session are still there after a restart.
//!
//! The logs leave the PC only when the player sends them, answering a request of the
//! SJK team ([`gather`], `log_request_card`).

use std::fs::File;
use std::io::{self, LineWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, TryLockError};

/// The folder beside the configuration, and the two files in it.
const FOLDER: &str = "logs";
const CURRENT: &str = "session.log";
const PREVIOUS: &str = "previous-session.log";
/// Past this many bytes the session's file starts again, keeping the newest lines.
const FILE_MAX: u64 = 16 * 1024 * 1024;
/// What a request sends of each part at most, in bytes: the newest lines.
const CURRENT_SENT: u64 = 1536 * 1024;
const PREVIOUS_SENT: u64 = 512 * 1024;
const CRASH_SENT: u64 = 40 * 1024;
/// A last crash report older than this is not sent with the logs.
const CRASH_FRESH_SECS: u64 = 14 * 86_400;
/// Tries at the file's lock before a line is left out of the file (it stays in the
/// trail): another thread writes a line in microseconds, and a panic inside a write
/// must not hang the panic hook that logs.
const LOCK_TRIES: usize = 64;

struct Session {
    dir: PathBuf,
    file: Option<LineWriter<File>>,
    written: u64,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<Session>> {
    SESSION
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn try_lock() -> Option<MutexGuard<'static, Option<Session>>> {
    for _ in 0..LOCK_TRIES {
        match SESSION.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(poisoned)) => return Some(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => std::thread::yield_now(),
        }
    }
    None
}

/// `dd/mm/yyyy hh:mm UTC` of unix `seconds`.
fn stamp(seconds: u64) -> String {
    let seconds = i64::try_from(seconds).unwrap_or(0);
    let day = seconds.rem_euclid(86_400);
    format!(
        "{} {:02}:{:02} UTC",
        crate::medals::date_text(seconds),
        day / 3_600,
        day % 3_600 / 60
    )
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Start the session's file in `logs/` beside the configuration, keeping the one
/// there as the previous session's, and write the lines kept so far (`earlier`).
/// Once per process; nothing is written in tests. The error says why there is no file.
pub(crate) fn start(config_directory: &Path, earlier: &[String]) -> io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let mut session = lock();
    if session.is_some() {
        return Ok(());
    }
    let dir = config_directory.join(FOLDER);
    let (file, made) = match open(&dir) {
        Ok(file) => (Some(file), Ok(())),
        Err(error) => (None, Err(error)),
    };
    let mut started = Session {
        dir,
        file,
        written: 0,
    };
    started.line(&format!(
        "SJK {} session started {} {}",
        crate::build_info::VERSION,
        stamp(unix_now()),
        owner(std::process::id())
    ));
    for line in earlier {
        started.line(line);
    }
    *session = Some(started);
    made
}

/// How a session's file names its game, at the end of its first line: what
/// [`last_lines`] knows it by.
fn owner(pid: u32) -> String {
    format!("(pid {pid})")
}

/// Keep the last session's file as the previous one's and open a new one.
fn open(dir: &Path) -> io::Result<LineWriter<File>> {
    std::fs::create_dir_all(dir)?;
    let current = dir.join(CURRENT);
    if current.exists() {
        let _ = std::fs::rename(&current, dir.join(PREVIOUS));
    }
    File::create(current).map(LineWriter::new)
}

impl Session {
    /// Write `line`; past [`FILE_MAX`] the file starts again with a line saying so.
    fn line(&mut self, line: &str) {
        let Some(file) = self.file.as_mut() else {
            return;
        };
        if self.written > FILE_MAX {
            let restarted = file.get_mut().set_len(0).and_then(|()| {
                file.get_mut().seek(SeekFrom::Start(0))?;
                writeln!(
                    file,
                    "[earlier lines of this session left out: over 16 MB] {}",
                    owner(std::process::id())
                )
            });
            self.written = 0;
            if restarted.is_err() {
                self.file = None;
                return;
            }
        }
        if writeln!(file, "{line}").is_err() {
            self.file = None;
            return;
        }
        self.written += line.len() as u64 + 1;
    }
}

/// The `logs` folder the session's file is in, once it is started: other logs of the
/// session (`frame_timings.rs`) go beside it.
pub(crate) fn folder() -> Option<PathBuf> {
    try_lock()?.as_ref().map(|session| session.dir.clone())
}

/// Now as the session's first line stamps it: `dd/mm/yyyy hh:mm UTC`.
pub(crate) fn now_stamp() -> String {
    stamp(unix_now())
}

/// Write one trail line to the session's file, once it is started.
pub(crate) fn write(line: &str) {
    if let Some(mut session) = try_lock()
        && let Some(session) = session.as_mut()
    {
        session.line(line);
    }
}

/// The last `lines` lines of game `pid`'s session log in `config_directory` (the crash
/// guard reads the crashed game's from its own process): the current file, or the previous
/// one when another game started since. `None` when neither is that game's: a file that
/// could not be replaced holds an older session, which seven reports of one player carried
/// over four days (December 2026).
#[cfg(any(windows, test))] // only the crash guard (Windows) reads it
pub(crate) fn last_lines(config_directory: &Path, pid: u32, lines: usize) -> Option<String> {
    let logs = config_directory.join(FOLDER);
    let path = [CURRENT, PREVIOUS]
        .into_iter()
        .map(|name| logs.join(name))
        .find(|path| is_of(path, pid))?;
    let (text, _) = tail(&path, 64 * 1024)?;
    let kept: Vec<&str> = text.lines().collect();
    let kept = &kept[kept.len().saturating_sub(lines)..];
    (!kept.is_empty()).then(|| kept.join("\n"))
}

/// Whether the session's file at `path` is game `pid`'s, by its first line.
#[cfg(any(windows, test))]
fn is_of(path: &Path, pid: u32) -> bool {
    use std::io::BufRead;
    let mut first = Vec::new();
    File::open(path)
        .and_then(|file| {
            io::BufReader::new(file)
                .take(1024)
                .read_until(b'\n', &mut first)
        })
        .is_ok_and(|_| {
            String::from_utf8_lossy(&first)
                .trim_end()
                .ends_with(&owner(pid))
        })
}

/// The last `max` bytes of `path`, from the first whole line in them, and whether
/// earlier lines were left out. `None` when it cannot be read.
fn tail(path: &Path, max: u64) -> Option<(String, bool)> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let start = length.saturating_sub(max);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(max).read_to_end(&mut bytes).ok()?;
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if start > 0
        && let Some(end) = text.find('\n')
    {
        text.drain(..=end);
    }
    Some((text, start > 0))
}

/// What the session knows of the machine and where the player is, for the header.
pub(crate) struct Context {
    pub(crate) gpu: String,
    pub(crate) os: String,
    pub(crate) map: String,
    pub(crate) server: String,
}

/// The logs a request sends: a header, the newest lines of this session and of the
/// previous one, and the last crash report when it is recent; the player's own folder
/// shown as `%USERPROFILE%`.
pub(crate) fn gather(context: &Context, home: &str) -> sjk_identity::LogUpload {
    let dir = lock().as_ref().map(|session| session.dir.clone());
    let mut logs = format!(
        "SJK logs, sent {}\nBuild: {}\nSystem: {}\nGraphics: {}\n",
        stamp(unix_now()),
        crate::build_info::VERSION,
        context.os,
        if context.gpu.is_empty() {
            "not known yet"
        } else {
            &context.gpu
        },
    );
    if !context.map.is_empty() {
        logs.push_str(&format!("Map: {}\n", context.map));
    }
    if !context.server.is_empty() {
        logs.push_str(&format!("Server: {}\n", context.server));
    }
    match &dir {
        Some(dir) => {
            for (title, path, max) in [
                ("This session", dir.join(CURRENT), CURRENT_SENT),
                ("The session before", dir.join(PREVIOUS), PREVIOUS_SENT),
            ] {
                logs.push_str(&section(title, &path, max));
            }
            if let Some(crashes) = dir.parent().map(|parent| parent.join("crashes")) {
                let path = crashes.join("last-crash.txt");
                let fresh = std::fs::metadata(&path)
                    .and_then(|meta| meta.modified())
                    .ok()
                    .and_then(|modified| modified.elapsed().ok())
                    .is_some_and(|age| age.as_secs() < CRASH_FRESH_SECS);
                if fresh {
                    logs.push_str(&crash_section(&path, CRASH_SENT));
                }
            }
        }
        None => logs.push_str("\n(no session log: the game has not started one)\n"),
    }
    sjk_identity::LogUpload {
        logs: sjk_identity::crash::without_home(&logs, home),
        build: crate::build_info::VERSION.to_owned(),
        os: context.os.clone(),
        gpu: context.gpu.clone(),
    }
}

/// One part of the logs: a title line, then the file's newest lines.
fn section(title: &str, path: &Path, max: u64) -> String {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    match tail(path, max) {
        Some((text, cut)) => format!(
            "\n===== {title} ({name}{}) =====\n{text}{}",
            if cut { ", newest lines" } else { "" },
            if text.ends_with('\n') || text.is_empty() {
                ""
            } else {
                "\n"
            }
        ),
        None => format!("\n===== {title} ({name}): none =====\n"),
    }
}

/// The last crash report: its head (kind, build, card, message, backtrace) whole, then
/// as many of its last lines as fit. A tail alone kept only the console lines before the
/// crash and lost what crashed (Vin's, 21/10/2026).
fn crash_section(path: &Path, max: u64) -> String {
    const TITLE: &str = "The last crash report";
    const TRAIL: &str = "\nLast lines:\n";
    let Ok(text) = std::fs::read_to_string(path) else {
        return section(TITLE, path, max);
    };
    let max = usize::try_from(max).unwrap_or(usize::MAX);
    let (head, trail) = match text.find(TRAIL) {
        Some(at) => text.split_at(at + TRAIL.len()),
        None => (text.as_str(), ""),
    };
    if text.len() <= max || head.len() >= max {
        return section(TITLE, path, max as u64);
    }
    let mut start = trail.len().saturating_sub(max - head.len());
    while !trail.is_char_boundary(start) {
        start += 1;
    }
    let mut newest = &trail[start..];
    if start > 0
        && let Some(end) = newest.find('\n')
    {
        newest = &newest[end + 1..];
    }
    let end = if newest.ends_with('\n') { "" } else { "\n" };
    format!("\n===== {TITLE} (last-crash.txt, newest of its last lines) =====\n{head}{newest}{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sjk-session-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_start_keeps_the_last_session_as_the_previous_one() {
        let dir = temp_dir("rotate");
        std::fs::write(dir.join(CURRENT), "old session\n").unwrap();
        let mut session = Session {
            file: open(&dir).ok(),
            dir: dir.clone(),
            written: 0,
        };
        session.line("new line");
        assert_eq!(
            std::fs::read_to_string(dir.join(PREVIOUS)).unwrap(),
            "old session\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join(CURRENT)).unwrap(),
            "new line\n"
        );
        // Over the size, the file starts again with the newest lines.
        session.written = FILE_MAX + 1;
        session.line("after");
        assert_eq!(
            std::fs::read_to_string(dir.join(CURRENT)).unwrap(),
            format!(
                "[earlier lines of this session left out: over 16 MB] (pid {})\nafter\n",
                std::process::id()
            )
        );
        assert!(is_of(&dir.join(CURRENT), std::process::id()));
        drop(session);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_games_last_lines_come_from_its_own_log() {
        let config = temp_dir("owner");
        let logs = config.join(FOLDER);
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(
            logs.join(CURRENT),
            "SJK dev session started 22/12/2026 12:00 UTC (pid 42)\nnew game\n",
        )
        .unwrap();
        std::fs::write(
            logs.join(PREVIOUS),
            "SJK dev session started 22/12/2026 11:00 UTC (pid 41)\none\ntwo\n",
        )
        .unwrap();
        assert_eq!(last_lines(&config, 42, 1).as_deref(), Some("new game"));
        // Another game started before the guard read the crashed one's log.
        assert_eq!(last_lines(&config, 41, 1).as_deref(), Some("two"));
        // An older session's file is no one else's, and 1 is not 41.
        assert_eq!(last_lines(&config, 7, 1), None);
        assert_eq!(last_lines(&config, 1, 1), None);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn a_log_that_cannot_be_made_says_why() {
        let dir = temp_dir("refused");
        // A folder in the file's place, which neither a rename over a full folder nor a
        // create can replace.
        std::fs::create_dir_all(dir.join(CURRENT)).unwrap();
        std::fs::create_dir_all(dir.join(PREVIOUS).join("full")).unwrap();
        assert!(open(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tail_starts_at_a_whole_line() {
        let dir = temp_dir("tail");
        let path = dir.join("x.log");
        std::fs::write(&path, "first line\nsecond\nthird\n").unwrap();
        assert_eq!(
            tail(&path, 1_000),
            Some(("first line\nsecond\nthird\n".to_owned(), false))
        );
        assert_eq!(tail(&path, 10), Some(("third\n".to_owned(), true)));
        assert_eq!(tail(&dir.join("none.log"), 10), None);
        let part = section("This session", &path, 10);
        assert_eq!(
            part,
            "\n===== This session (x.log, newest lines) =====\nthird\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_crash_report_keeps_its_head_and_its_newest_lines() {
        let dir = temp_dir("crash");
        let path = dir.join("last-crash.txt");
        let head = "SJK crash report (panic)\nUptime: 18 s\n\nMessage:\nwgpu error: Out of Memory\n\nLast lines:\n";
        let trail: String = (0..100).map(|n| format!("line {n}\n")).collect();
        std::fs::write(&path, format!("{head}{trail}")).unwrap();
        let part = crash_section(&path, (head.len() + 30) as u64);
        assert!(
            part.contains("Message:\nwgpu error: Out of Memory\n"),
            "{part}"
        );
        assert!(part.ends_with("line 98\nline 99\n"), "{part}");
        assert!(!part.contains("line 0\n"), "{part}");
        // A small report goes whole.
        let whole = crash_section(&path, 1_000_000);
        assert!(whole.contains("line 0\n") && whole.contains("Out of Memory"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stamps_are_european_and_utc() {
        assert_eq!(stamp(1_791_720_000), "11/10/2026 12:00 UTC");
    }
}
