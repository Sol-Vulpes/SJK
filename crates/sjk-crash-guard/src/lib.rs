//! Native crash capture for the client on Windows (`docs/client.md`, "Crash reports").
//!
//! A Rust panic leaves a report through the panic hook, but a native crash (an access
//! violation in a graphics driver, a stack overflow, an abort in C code) used to leave
//! only "SJK stopped without reporting an error". This crate gives such a crash its
//! exception code and the crashing thread's stack, as `module+0xoffset` frames:
//!
//! - the game calls [`attach`] with the name of a helper's socket: an exception no
//!   code handles then asks the helper to write a minidump of the game, and waits;
//! - the helper (the same program started again in a helper mode) runs [`watch`]: it
//!   writes the dump, reads it at once ([`read_dump`], with the modules' own unwind
//!   tables, read from the files on this PC), deletes it and hands the [`Crash`] to
//!   its [`Watcher`]; when the game ends, [`watch`] returns its exit code.
//!
//! The dump holds the game's memory (chat, the identity key): it never leaves the PC
//! and is deleted as soon as it was read. Only the text [`Crash::message`] and
//! [`Crash::backtrace`] write goes into a report: codes, module names, their versions
//! and offsets.
//!
//! The formatting and the exception names are plain code on every system; the capture
//! itself is Windows only. This crate is allowed `unsafe` for that capture: the crash
//! handler's callback (an `unsafe` trait by contract) and the kernel32 calls that wait
//! for the game and read its exit code.

#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod dump;

#[cfg(windows)]
pub use capture::{Guard, Watcher, attach, watch};
#[cfg(windows)]
pub use dump::read_dump;

/// Frames a backtrace lists at most.
pub const FRAMES_MAX: usize = 64;

/// What a native crash left: read from its minidump.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Crash {
    /// The exception code (`0xC0000005` for an access violation).
    pub code: u32,
    /// What the code says more: the memory an access violation touched.
    pub detail: Option<Detail>,
    /// The crashing thread's id.
    pub thread_id: u32,
    /// The crashing thread's name, when it had one.
    pub thread_name: Option<String>,
    /// The crashing thread's stack, the faulting instruction first.
    pub frames: Vec<Frame>,
    /// The modules the frames are in, in the order they first appear.
    pub modules: Vec<Module>,
}

/// What an exception's parameters add to its code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// An access violation (or an in-page error): what it tried at which address.
    Access { kind: Access, address: u64 },
    /// A fast fail (`0xC0000409`): its code (`FAST_FAIL_*`, 7 is a fatal app exit).
    FastFail(u32),
}

/// What a faulting instruction tried to do with memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    Execute,
}

impl Access {
    /// From the first parameter of an access violation: 0 read, 1 write, 8 execute.
    pub const fn from_parameter(parameter: u64) -> Option<Self> {
        match parameter {
            0 => Some(Self::Read),
            1 => Some(Self::Write),
            8 => Some(Self::Execute),
            _ => None,
        }
    }

    const fn verb(self) -> &'static str {
        match self {
            Self::Read => "reading",
            Self::Write => "writing",
            Self::Execute => "executing",
        }
    }
}

/// One frame of a stack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    /// The module's file name (no folder), or `None` outside every module (code the
    /// driver generated, or a wild jump).
    pub module: Option<String>,
    /// The offset in the module, or the address itself outside every module.
    pub offset: u64,
    /// Found by scanning the stack for something that looks like a return address,
    /// rather than unwound: it may be a leftover.
    pub scanned: bool,
}

impl std::fmt::Display for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.module {
            Some(module) => write!(f, "{module}+0x{:x}", self.offset)?,
            None => write!(f, "0x{:016x}", self.offset)?,
        }
        if self.scanned {
            f.write_str(" (found by scanning)")?;
        }
        Ok(())
    }
}

/// A module of the crashing stack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Module {
    /// Its file name, without the folder (which can hold the Windows account's name).
    pub name: String,
    /// Its file version, when it has one (a graphics driver's tells the driver).
    pub version: Option<String>,
}

/// What an exception or exit code means, in plain words, when it is a known one.
pub const fn describe(code: u32) -> Option<&'static str> {
    Some(match code {
        0xC000_0005 => "a memory error (access violation)",
        0xC000_0006 => "a memory error: a page of a file could not be read (in-page error)",
        0xC000_001D => "an instruction this processor lacks",
        0xC000_0096 => "an instruction only the system may run (privileged instruction)",
        0xC000_00FD => "a stack overflow",
        0xC000_0094 => "an integer division by zero",
        0xC000_0095 => "an integer overflow",
        0xC000_008C..=0xC000_0093 | 0xC000_02B4 | 0xC000_02B5 => "a floating-point error",
        0xC000_0135 => "a DLL it needs is missing",
        0xC000_0139 | 0xC000_007B => "a DLL it needs does not fit (wrong version or 32/64-bit)",
        0xC000_0142 => "a DLL failed to start",
        0xC000_0409 | 0xC000_0602 => "it stopped itself on an error it could not recover from",
        0xC000_0374 => "its memory got corrupted (heap corruption)",
        0xC000_0017 | 0xC000_012D => "the computer ran out of memory",
        0x4001_0004 | 0xC000_013A => "closed from outside (Task Manager, Ctrl+C or logging off)",
        0xE06D_7363 => "an error in C++ code",
        0x8000_0003 => "a breakpoint",
        0x4000_0015 => "an abort",
        0xC000_000D => "a bad parameter to a C runtime function",
        0xC000_0025 => "an exception that cannot be continued (a pure virtual call)",
        _ => return None,
    })
}

/// An exit code with what it says, where it says something (Windows' crash codes);
/// the same words as the launcher's.
pub fn exit_text(code: u32) -> String {
    match describe(code) {
        Some(what) => format!("exit code 0x{code:08X}: {what}"),
        None if code > 0xFFFF => format!("exit code 0x{code:08X}"),
        None => format!("exit code {code}"),
    }
}

impl Crash {
    /// The faulting frame: the instruction that raised the exception.
    pub fn faulting(&self) -> Option<&Frame> {
        self.frames.first()
    }

    /// The report's message. Its first line names the code and the faulting module
    /// without the offset, so the hub groups crashes in one module together (it reads
    /// the first line with digits as `#`); the second line has the exact place.
    pub fn message(&self) -> String {
        let what = describe(self.code).unwrap_or("an exception");
        let module = match self.faulting() {
            Some(Frame {
                module: Some(module),
                ..
            }) => module.as_str(),
            Some(_) => "code outside every module",
            None => "an unknown place",
        };
        let mut out = format!("Exception 0x{:08X} in {module}: {what}\n", self.code);
        match self.faulting() {
            Some(frame) => {
                out.push_str(&format!("At {frame}"));
                let version = frame.module.as_ref().and_then(|name| {
                    self.modules
                        .iter()
                        .find(|module| &module.name == name)
                        .and_then(|module| module.version.as_deref())
                });
                if let Some(version) = version {
                    out.push_str(&format!(" (version {version})"));
                }
            }
            None => out.push_str("At an unknown place"),
        }
        match self.detail {
            Some(Detail::Access { kind, address }) => {
                out.push_str(&format!(", {} address 0x{address:x}", kind.verb()));
            }
            Some(Detail::FastFail(code)) => out.push_str(&format!(", fast-fail code {code}")),
            None => {}
        }
        out.push_str(&format!(", on {}.\n", self.thread()));
        out.push_str(
            "Caught by SJK's crash guard; the memory dump was read on this PC, then deleted.",
        );
        out
    }

    /// The crashing thread, as a report names it: `thread 1234 "main"`.
    fn thread(&self) -> String {
        match &self.thread_name {
            Some(name) => format!("thread {} \"{name}\"", self.thread_id),
            None => format!("thread {}", self.thread_id),
        }
    }

    /// The report's backtrace: the crashing thread's frames as `module+0xoffset`, at
    /// most [`FRAMES_MAX`], then the modules they are in with their versions.
    pub fn backtrace(&self) -> String {
        let mut out = format!("Crashing {}:\n", self.thread());
        for (index, frame) in self.frames.iter().take(FRAMES_MAX).enumerate() {
            out.push_str(&format!("{index:3}: {frame}\n"));
        }
        if self.frames.len() > FRAMES_MAX {
            out.push_str(&format!(
                "     ... {} frames more\n",
                self.frames.len() - FRAMES_MAX
            ));
        }
        if !self.modules.is_empty() {
            out.push_str("Modules in the stack:\n");
            for module in &self.modules {
                match &module.version {
                    Some(version) => out.push_str(&format!("  {} {version}\n", module.name)),
                    None => out.push_str(&format!("  {}\n", module.name)),
                }
            }
        }
        out
    }
}

/// The file name at the end of a module's path, either slash.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn driver_crash() -> Crash {
        Crash {
            code: 0xC000_0005,
            detail: Some(Detail::Access {
                kind: Access::Read,
                address: 0x10,
            }),
            thread_id: 4321,
            thread_name: Some("main".to_owned()),
            frames: vec![
                Frame {
                    module: Some("nvoglv64.dll".to_owned()),
                    offset: 0x12_3456,
                    scanned: false,
                },
                Frame {
                    module: Some("sjk.exe".to_owned()),
                    offset: 0x1f2_a3b4,
                    scanned: false,
                },
                Frame {
                    module: None,
                    offset: 0xdead_beef,
                    scanned: false,
                },
                Frame {
                    module: Some("kernel32.dll".to_owned()),
                    offset: 0x1_7614,
                    scanned: true,
                },
            ],
            modules: vec![
                Module {
                    name: "nvoglv64.dll".to_owned(),
                    version: Some("32.0.15.6110".to_owned()),
                },
                Module {
                    name: "sjk.exe".to_owned(),
                    version: None,
                },
                Module {
                    name: "kernel32.dll".to_owned(),
                    version: Some("10.0.26100.1".to_owned()),
                },
            ],
        }
    }

    #[test]
    fn a_crash_message_names_the_code_and_the_module_first() {
        assert_eq!(
            driver_crash().message(),
            "Exception 0xC0000005 in nvoglv64.dll: a memory error (access violation)\n\
             At nvoglv64.dll+0x123456 (version 32.0.15.6110), reading address 0x10, on \
             thread 4321 \"main\".\n\
             Caught by SJK's crash guard; the memory dump was read on this PC, then deleted."
        );
    }

    #[test]
    fn crashes_at_two_offsets_of_one_module_share_the_first_line() {
        let first = driver_crash();
        let mut second = driver_crash();
        second.frames[0].offset = 0xab_cdef;
        let line = |crash: &Crash| crash.message().lines().next().unwrap().to_owned();
        assert_eq!(line(&first), line(&second));
        assert_ne!(first.message(), second.message());
    }

    #[test]
    fn a_crash_outside_every_module_and_a_fast_fail_say_so() {
        let crash = Crash {
            code: 0xC000_0409,
            detail: Some(Detail::FastFail(7)),
            thread_id: 9,
            frames: vec![Frame {
                module: None,
                offset: 0x1234,
                scanned: false,
            }],
            ..Crash::default()
        };
        let message = crash.message();
        assert!(
            message.starts_with(
                "Exception 0xC0000409 in code outside every module: it stopped itself"
            ),
            "{message}"
        );
        assert!(
            message.contains("At 0x0000000000001234, fast-fail code 7, on thread 9.\n"),
            "{message}"
        );
    }

    #[test]
    fn a_backtrace_lists_frames_then_their_modules() {
        assert_eq!(
            driver_crash().backtrace(),
            "Crashing thread 4321 \"main\":\n  \
               0: nvoglv64.dll+0x123456\n  \
               1: sjk.exe+0x1f2a3b4\n  \
               2: 0x00000000deadbeef\n  \
               3: kernel32.dll+0x17614 (found by scanning)\n\
             Modules in the stack:\n  \
               nvoglv64.dll 32.0.15.6110\n  \
               sjk.exe\n  \
               kernel32.dll 10.0.26100.1\n"
        );
    }

    #[test]
    fn a_long_backtrace_is_cut() {
        let mut crash = driver_crash();
        crash.frames = vec![Frame::default(); FRAMES_MAX + 5];
        let backtrace = crash.backtrace();
        assert!(backtrace.contains("... 5 frames more"), "{backtrace}");
        assert_eq!(backtrace.matches("0x0000000000000000").count(), FRAMES_MAX);
    }

    #[test]
    fn exit_codes_are_named_as_the_launcher_names_them() {
        assert_eq!(
            exit_text(0xC000_0005),
            "exit code 0xC0000005: a memory error (access violation)"
        );
        assert_eq!(
            exit_text(0xC000_0409),
            "exit code 0xC0000409: it stopped itself on an error it could not recover from"
        );
        assert_eq!(
            exit_text(0xC000_00FD),
            "exit code 0xC00000FD: a stack overflow"
        );
        assert_eq!(exit_text(1), "exit code 1");
        assert_eq!(exit_text(0xC0DE_0001), "exit code 0xC0DE0001");
        assert_eq!(describe(0xC000_0090), Some("a floating-point error"));
    }

    #[test]
    fn access_kinds_come_from_the_first_parameter() {
        assert_eq!(Access::from_parameter(0), Some(Access::Read));
        assert_eq!(Access::from_parameter(1), Some(Access::Write));
        assert_eq!(Access::from_parameter(8), Some(Access::Execute));
        assert_eq!(Access::from_parameter(3), None);
    }

    #[test]
    fn module_paths_lose_their_folder() {
        assert_eq!(
            file_name(r"C:\Windows\System32\DriverStore\nvoglv64.dll"),
            "nvoglv64.dll"
        );
        assert_eq!(file_name("/usr/lib/libc.so.6"), "libc.so.6");
        assert_eq!(file_name("sjk.exe"), "sjk.exe");
    }
}
