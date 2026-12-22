//! The two ends of the capture: [`attach`] in the game, [`watch`] in the helper.

use crate::{Crash, Freeze, read_dump, read_freeze};
use minidumper::{LoopAction, MinidumpBinary, ServerHandler, SocketName};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, SetProcessShutdownParameters, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};

/// The message kind that says the next dump is of a frozen game, not of a crash:
/// the main thread's id, the watchdog's id (both `u32`) and the milliseconds since the
/// main thread's last frame (`u64`), little-endian. [`Guard::message`] refuses it.
const FREEZE: u32 = 0x4652_5A00;

/// The game's end of the capture: while it lives, an exception no code handles asks
/// the helper for a minidump and the game waits for it before it ends. Keep it for
/// the whole session; dropping it removes the handler.
pub struct Guard {
    client: Arc<minidumper::Client>,
    /// The helper's socket, for a connection of its own to each freeze's dump.
    socket: PathBuf,
    _handler: crash_handler::CrashHandler,
}

impl Guard {
    /// Send the helper a message of `kind` (its [`Watcher::message`]): settings it
    /// should follow, such as whether reports are kept to be sent.
    pub fn message(&self, kind: u32, bytes: &[u8]) -> io::Result<()> {
        if kind == FREEZE {
            return Err(io::Error::other(
                "that message kind is the crash guard's own",
            ));
        }
        self.client
            .send_message(kind, bytes)
            .map_err(io::Error::other)
    }

    /// Ask the helper for every thread's stack of this game, which runs on: the main
    /// thread (`main_thread`, its [`current_thread_id`]) showed no frame for `frozen`.
    /// Call it from another thread (a watchdog), which waits until the helper's
    /// [`Watcher::froze`] returned. The game is paused while the dump is written.
    ///
    /// A dump request ends the connection it came on in `minidumper`, so this one
    /// opens its own: the crash handler's stays for a crash.
    pub fn record_freeze(&self, main_thread: u32, frozen: Duration) -> io::Result<()> {
        let client = minidumper::Client::with_name(SocketName::Path(&self.socket))
            .map_err(io::Error::other)?;
        let watchdog = current_thread_id();
        let frozen_ms = u64::try_from(frozen.as_millis()).unwrap_or(u64::MAX);
        client
            .send_message(FREEZE, freeze_message(main_thread, watchdog, frozen_ms))
            .map_err(io::Error::other)?;
        // No exception: the dump holds every thread as it is, the watchdog's waiting.
        let context = crash_handler::CrashContext {
            exception_pointers: std::ptr::null(),
            exception_code: 0,
            process_id: std::process::id(),
            thread_id: watchdog,
        };
        client.request_dump(&context).map_err(io::Error::other)
    }
}

/// The calling thread's id, as a dump names threads.
pub fn current_thread_id() -> u32 {
    // SAFETY: GetCurrentThreadId takes nothing and cannot fail.
    unsafe { windows::Win32::System::Threading::GetCurrentThreadId() }
}

fn freeze_message(main_thread: u32, watchdog: u32, frozen_ms: u64) -> [u8; 16] {
    let mut bytes = [0; 16];
    bytes[..4].copy_from_slice(&main_thread.to_le_bytes());
    bytes[4..8].copy_from_slice(&watchdog.to_le_bytes());
    bytes[8..].copy_from_slice(&frozen_ms.to_le_bytes());
    bytes
}

/// What a [`FREEZE`] message says: main thread, watchdog, milliseconds frozen.
fn read_freeze_message(bytes: &[u8]) -> Option<(u32, u32, u64)> {
    let main = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?);
    let watchdog = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?);
    let frozen = u64::from_le_bytes(bytes.get(8..16)?.try_into().ok()?);
    Some((main, watchdog, frozen))
}

/// Connect to the helper listening at `socket` and attach the crash handler. Fails
/// while the helper does not listen yet: call it again a moment later.
pub fn attach(socket: &Path) -> io::Result<Guard> {
    let client = Arc::new(
        minidumper::Client::with_name(SocketName::Path(socket)).map_err(io::Error::other)?,
    );
    let asking = Arc::clone(&client);
    // SAFETY: the closure runs inside the exception filter of a crashed process, which
    // is why `make_crash_event` is unsafe. It does as little as can be: it sends the
    // crash context (a few integers, no allocation) over the socket connected above,
    // which nothing else closes while the guard lives, and waits for the helper's
    // answer. Everything else happens in the helper.
    let event = unsafe {
        crash_handler::make_crash_event(move |context| {
            crash_handler::CrashEventResult::Handled(asking.request_dump(context).is_ok())
        })
    };
    let handler = crash_handler::CrashHandler::attach(event).map_err(io::Error::other)?;
    Ok(Guard {
        client,
        socket: socket.to_owned(),
        _handler: handler,
    })
}

/// What the helper does with what it hears.
pub trait Watcher: Send + Sync + 'static {
    /// Where a dump is written: a new file, deleted as soon as it was read.
    fn dump_path(&self) -> PathBuf;
    /// The crash a dump told, or why there is none. The game waits until this
    /// returns, so what is written here is on disk before the game ends.
    fn crashed(&self, crash: Result<Crash, String>);
    /// What a dump [`Guard::record_freeze`] asked for told, or why there is none.
    /// The game runs on once this returns.
    fn froze(&self, freeze: Result<Freeze, String>);
    /// A message the game sent with [`Guard::message`].
    fn message(&self, kind: u32, bytes: &[u8]);
}

/// Listen at `socket` for the game (process `game`) until it ends, writing, reading
/// and deleting the dump of a crash on the way, and return its exit code.
pub fn watch(socket: &Path, game: u32, watcher: Arc<dyn Watcher>) -> io::Result<u32> {
    // Opened first, while the game still runs, so its id cannot name another
    // process by the time it ends.
    let process = Process::open(game)?;
    let mut server =
        minidumper::Server::with_name(SocketName::Path(socket)).map_err(io::Error::other)?;
    let stop = Arc::new(AtomicBool::new(false));
    let serving = {
        let stop = Arc::clone(&stop);
        let handler = Box::new(Handler {
            watcher,
            dump: Mutex::new(None),
            freeze: Mutex::new(None),
        });
        std::thread::Builder::new()
            .name("crash guard".to_owned())
            .spawn(move || server.run(handler, &stop, None))?
    };
    let exit = process.wait();
    stop.store(true, Ordering::Relaxed);
    let _ = serving.join();
    let _ = std::fs::remove_file(socket);
    exit
}

/// Have Windows end this process after the ordinary ones when the PC shuts down or the
/// player logs off: the helper then sees the game go first, and why ([`session_ending`]).
pub fn end_after_the_game() {
    /// Below 0x280, every program's level unless it asks: higher levels end first, and
    /// 0x100 to 0x1FF is the range an application may take to end late.
    const LEVEL: u32 = 0x100;
    // SAFETY: SetProcessShutdownParameters takes plain values and sets this process's own
    // shutdown order; a refusal leaves the default order.
    let _ = unsafe { SetProcessShutdownParameters(LEVEL, 0) };
}

/// Whether Windows is ending this session: shutting down, restarting or logging off.
pub fn session_ending() -> bool {
    // SAFETY: GetSystemMetrics takes a plain index and reads a number.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

struct Handler {
    watcher: Arc<dyn Watcher>,
    /// The dump being written, to delete even when writing it failed.
    dump: Mutex<Option<PathBuf>>,
    /// The freeze the next dump is of, from its [`FREEZE`] message.
    freeze: Mutex<Option<(u32, u32, u64)>>,
}

impl Handler {
    fn delete_dump(&self) {
        if let Some(path) = self.dump.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// `what` the dump written at `path` says, a panic in reading it caught.
fn read<T>(
    path: &Result<PathBuf, String>,
    what: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let path = path.as_deref().map_err(Clone::clone)?;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| what(path)))
        .unwrap_or_else(|_| Err("reading the dump failed".to_owned()))
}

impl ServerHandler for Handler {
    fn create_minidump_file(&self) -> io::Result<(File, PathBuf)> {
        let path = self.watcher.dump_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = File::create(&path)?;
        *self.dump.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.clone());
        Ok((file, path))
    }

    fn on_minidump_created(&self, result: Result<MinidumpBinary, minidumper::Error>) -> LoopAction {
        let freeze = self.freeze.lock().unwrap_or_else(|e| e.into_inner()).take();
        let path = match result {
            Ok(binary) => {
                drop(binary.file);
                Ok(binary.path)
            }
            Err(error) => Err(format!("the dump could not be written: {error}")),
        };
        match freeze {
            Some((main, watchdog, frozen_ms)) => {
                let freeze = read(&path, |path| read_freeze(path, main, watchdog, frozen_ms));
                self.delete_dump();
                self.watcher.froze(freeze);
            }
            None => {
                let crash = read(&path, read_dump);
                self.delete_dump();
                self.watcher.crashed(crash);
            }
        }
        LoopAction::Continue
    }

    fn on_message(&self, kind: u32, buffer: Vec<u8>) {
        if kind == FREEZE {
            *self.freeze.lock().unwrap_or_else(|e| e.into_inner()) = read_freeze_message(&buffer);
        } else {
            self.watcher.message(kind, &buffer);
        }
    }
}

/// Another process, open to wait for its end and read its exit code.
struct Process(HANDLE);

impl Process {
    fn open(pid: u32) -> io::Result<Self> {
        // SAFETY: OpenProcess takes plain values; the handle it returns is owned by
        // the `Process` and closed once, when it drops.
        let handle = unsafe {
            OpenProcess(
                PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                pid,
            )
        }
        .map_err(io::Error::other)?;
        Ok(Self(handle))
    }

    /// Wait for the process to end and return its exit code.
    fn wait(&self) -> io::Result<u32> {
        // SAFETY: the handle is open while `self` lives and was opened with
        // PROCESS_SYNCHRONIZE.
        if unsafe { WaitForSingleObject(self.0, INFINITE) } != WAIT_OBJECT_0 {
            return Err(io::Error::last_os_error());
        }
        let mut code = 0;
        // SAFETY: the handle is open and was opened with
        // PROCESS_QUERY_LIMITED_INFORMATION; `code` is a valid place for the result.
        unsafe { GetExitCodeProcess(self.0, &mut code) }.map_err(io::Error::other)?;
        Ok(code)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenProcess, is owned by `self` and is closed
        // only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Access, Detail, file_name};

    /// The variable that makes this test's own program the crashing child.
    const CHILD: &str = "SJK_CRASH_GUARD_TEST_CHILD";
    const TEST: &str = "capture::tests::a_crashing_child_leaves_a_crash_and_its_exit_code";

    struct Seen {
        dump: PathBuf,
        crashes: Mutex<Vec<Result<Crash, String>>>,
        freezes: Mutex<Vec<Result<Freeze, String>>>,
        messages: Mutex<Vec<(u32, Vec<u8>)>>,
    }

    impl Watcher for Seen {
        fn dump_path(&self) -> PathBuf {
            self.dump.clone()
        }
        fn crashed(&self, crash: Result<Crash, String>) {
            self.crashes.lock().unwrap().push(crash);
        }
        fn froze(&self, freeze: Result<Freeze, String>) {
            self.freezes.lock().unwrap().push(freeze);
        }
        fn message(&self, kind: u32, bytes: &[u8]) {
            self.messages.lock().unwrap().push((kind, bytes.to_vec()));
        }
    }

    impl Seen {
        fn new(dump: PathBuf) -> Arc<Self> {
            Arc::new(Self {
                dump,
                crashes: Mutex::new(Vec::new()),
                freezes: Mutex::new(Vec::new()),
                messages: Mutex::new(Vec::new()),
            })
        }
    }

    /// Attach to the test's helper at `socket`, which is starting.
    fn attach_as_the_child(socket: &Path) -> Guard {
        (0..400)
            .find_map(|_| {
                attach(socket).ok().or_else(|| {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                    None
                })
            })
            .expect("the test's helper listens")
    }

    /// The child: attach to the test's helper, say hello, then write to an address
    /// nothing maps.
    fn crash_as_the_child(socket: &Path) -> ! {
        let guard = attach_as_the_child(socket);
        guard.message(3, b"hello").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let wild = std::ptr::without_provenance_mut::<u32>(0x10);
        // SAFETY: not sound, on purpose: the access violation is what this child
        // process is for, and the crash guard catches it.
        unsafe { wild.write_volatile(7) };
        unreachable!("the write above crashes");
    }

    #[test]
    fn a_crashing_child_leaves_a_crash_and_its_exit_code() {
        if let Some(socket) = std::env::var_os(CHILD) {
            crash_as_the_child(Path::new(&socket));
        }
        let dir = std::env::temp_dir().join(format!("sjk-crash-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("guard.sock");
        let exe = std::env::current_exe().unwrap();
        let mut child = std::process::Command::new(&exe)
            .args([TEST, "--exact", "--test-threads=1"])
            .env(CHILD, &socket)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let seen = Seen::new(dir.join("guard.dmp"));
        let code = watch(&socket, child.id(), seen.clone()).unwrap();
        let _ = child.wait();
        assert_eq!(code, 0xC000_0005);
        assert_eq!(*seen.messages.lock().unwrap(), [(3, b"hello".to_vec())]);
        let crashes = seen.crashes.lock().unwrap();
        assert_eq!(crashes.len(), 1);
        let crash = crashes[0].as_ref().unwrap();
        // What a report would carry, for `--nocapture`.
        eprintln!("{}\n{}", crash.message(), crash.backtrace());
        assert_eq!(crash.code, 0xC000_0005);
        assert_eq!(
            crash.detail,
            Some(Detail::Access {
                kind: Access::Write,
                address: 0x10
            })
        );
        let program = file_name(exe.to_str().unwrap());
        assert_eq!(
            crash.frames[0].module.as_deref(),
            Some(program),
            "{crash:?}"
        );
        assert!(crash.frames.len() > 1, "{crash:?}");
        assert!(crash.modules.iter().any(|module| module.name == program));
        assert!(crash.message().starts_with(&format!(
            "Exception 0xC0000005 in {program}: a memory error"
        )));
        assert!(!seen.dump.exists(), "the dump is deleted once read");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The variable that makes the freeze test's own program the frozen child.
    const FROZEN_CHILD: &str = "SJK_CRASH_GUARD_TEST_FROZEN_CHILD";
    const FREEZE_TEST: &str =
        "capture::tests::a_frozen_child_leaves_every_threads_stack_and_runs_on";

    /// The child: attach, then stand still on this ("main") thread while another
    /// thread, a named one, waits too and a third asks for the freeze's stacks;
    /// afterwards, still able to report a crash, end with exit code 0.
    fn freeze_as_the_child(socket: &Path) {
        let guard = attach_as_the_child(socket);
        let main = current_thread_id();
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let worker = std::thread::Builder::new()
            .name("test worker".to_owned())
            .spawn(move || {
                let _ = stopped.recv();
            })
            .unwrap();
        std::thread::scope(|scope| {
            let asking = scope.spawn(|| {
                guard.record_freeze(main, Duration::from_millis(8_500))?;
                // A second freeze on a connection of its own, as the first ended its.
                guard.record_freeze(main, Duration::from_millis(9_000))?;
                guard.message(4, b"after")
            });
            asking.join().unwrap().unwrap();
        });
        let _ = stop.send(());
        worker.join().unwrap();
        assert!(guard.message(FREEZE, b"x").is_err());
        std::thread::sleep(Duration::from_millis(200));
    }

    #[test]
    fn a_frozen_child_leaves_every_threads_stack_and_runs_on() {
        if let Some(socket) = std::env::var_os(FROZEN_CHILD) {
            freeze_as_the_child(Path::new(&socket));
            return;
        }
        let dir =
            std::env::temp_dir().join(format!("sjk-crash-guard-freeze-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("guard.sock");
        let exe = std::env::current_exe().unwrap();
        let mut child = std::process::Command::new(&exe)
            .args([FREEZE_TEST, "--exact", "--test-threads=1"])
            .env(FROZEN_CHILD, &socket)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let seen = Seen::new(dir.join("guard.dmp"));
        let code = watch(&socket, child.id(), seen.clone()).unwrap();
        let _ = child.wait();
        assert_eq!(code, 0, "the child ran on and passed");
        assert!(seen.crashes.lock().unwrap().is_empty());
        assert_eq!(*seen.messages.lock().unwrap(), [(4, b"after".to_vec())]);
        let freezes = seen.freezes.lock().unwrap();
        assert_eq!(freezes.len(), 2, "{freezes:?}");
        let freeze = freezes[0].as_ref().unwrap();
        // What a report would carry, for `--nocapture`.
        eprintln!("{}", freeze.backtrace());
        assert_eq!(freeze.frozen_ms, 8_500);
        assert_eq!(freezes[1].as_ref().unwrap().frozen_ms, 9_000);
        let main = freeze
            .main
            .as_ref()
            .expect("the main thread is in the dump");
        assert!(main.frames.len() > 1, "{main:?}");
        let program = file_name(exe.to_str().unwrap());
        assert!(
            main.frames
                .iter()
                .any(|frame| frame.module.as_deref() == Some(program)),
            "{main:?}"
        );
        assert!(
            freeze
                .others
                .iter()
                .any(|stack| stack.thread_name.as_deref() == Some("test worker")),
            "{freeze:?}"
        );
        let text = freeze.backtrace();
        assert!(
            text.starts_with(&format!("Main thread {} ", main.thread_id)),
            "{text}"
        );
        assert!(text.contains(", no frame for 8 s:\n"), "{text}");
        assert!(text.contains("\"test worker\""), "{text}");
        assert!(!seen.dump.exists(), "the dump is deleted once read");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_session_is_not_ending_while_tests_run() {
        // The real answer needs a shutdown; this pins the metric's index and its zero.
        assert!(!session_ending());
        end_after_the_game();
        let (mut level, mut flags) = (0, 0);
        // SAFETY: both are valid places for the two results.
        unsafe {
            windows::Win32::System::Threading::GetProcessShutdownParameters(&mut level, &mut flags)
        }
        .unwrap();
        assert_eq!(level, 0x100);
    }

    #[test]
    fn a_freeze_message_reads_back() {
        let bytes = freeze_message(7, 9, 8_123);
        assert_eq!(read_freeze_message(&bytes), Some((7, 9, 8_123)));
        assert_eq!(read_freeze_message(&bytes[..15]), None);
    }
}
