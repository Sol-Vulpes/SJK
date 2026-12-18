//! The two ends of the capture: [`attach`] in the game, [`watch`] in the helper.

use crate::{Crash, read_dump};
use minidumper::{LoopAction, MinidumpBinary, ServerHandler, SocketName};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

/// The game's end of the capture: while it lives, an exception no code handles asks
/// the helper for a minidump and the game waits for it before it ends. Keep it for
/// the whole session; dropping it removes the handler.
pub struct Guard {
    client: Arc<minidumper::Client>,
    _handler: crash_handler::CrashHandler,
}

impl Guard {
    /// Send the helper a message of `kind` (its [`Watcher::message`]): settings it
    /// should follow, such as whether reports are kept to be sent.
    pub fn message(&self, kind: u32, bytes: &[u8]) -> io::Result<()> {
        self.client
            .send_message(kind, bytes)
            .map_err(io::Error::other)
    }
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

struct Handler {
    watcher: Arc<dyn Watcher>,
    /// The dump being written, to delete even when writing it failed.
    dump: Mutex<Option<PathBuf>>,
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
        let crash = match result {
            Ok(binary) => {
                drop(binary.file);
                std::panic::catch_unwind(|| read_dump(&binary.path))
                    .unwrap_or_else(|_| Err("reading the dump failed".to_owned()))
            }
            Err(error) => Err(format!("the dump could not be written: {error}")),
        };
        if let Some(path) = self.dump.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = std::fs::remove_file(path);
        }
        self.watcher.crashed(crash);
        LoopAction::Continue
    }

    fn on_message(&self, kind: u32, buffer: Vec<u8>) {
        self.watcher.message(kind, &buffer);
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
        messages: Mutex<Vec<(u32, Vec<u8>)>>,
    }

    impl Watcher for Seen {
        fn dump_path(&self) -> PathBuf {
            self.dump.clone()
        }
        fn crashed(&self, crash: Result<Crash, String>) {
            self.crashes.lock().unwrap().push(crash);
        }
        fn message(&self, kind: u32, bytes: &[u8]) {
            self.messages.lock().unwrap().push((kind, bytes.to_vec()));
        }
    }

    /// The child: attach to the test's helper, say hello, then write to an address
    /// nothing maps.
    fn crash_as_the_child(socket: &Path) -> ! {
        let guard = (0..400)
            .find_map(|_| {
                attach(socket).ok().or_else(|| {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                    None
                })
            })
            .expect("the test's helper listens");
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
        let seen = Arc::new(Seen {
            dump: dir.join("guard.dmp"),
            crashes: Mutex::new(Vec::new()),
            messages: Mutex::new(Vec::new()),
        });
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
}
