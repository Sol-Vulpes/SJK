//! Reading a minidump into a [`Crash`]: the exception, the crashing thread's stack
//! walked with the modules' unwind tables (read from the module files on this PC,
//! where the helper runs right after the crash) and the modules it passes through.
//! Or, for a dump of a frozen game, into a [`Freeze`]: every thread's stack.

use crate::{Access, Crash, Detail, Frame, Freeze, Module, Stack, file_name};
use minidump::system_info::Cpu;
use minidump::{
    Minidump, MinidumpException, MinidumpMiscInfo, MinidumpModuleList, MinidumpSystemInfo,
    MinidumpThreadList, MinidumpThreadNames, Module as _,
};
use minidump_unwind::symbols::debuginfo::DebugInfoSymbolProvider as Provider;
use minidump_unwind::{CallStack, FrameTrust, SystemInfo, walk_stack};
use std::path::Path;

/// The crash a minidump at `path` holds. The file stays where it is (the caller
/// deletes it); nothing of it is kept but the [`Crash`].
pub fn read_dump(path: &Path) -> Result<Crash, String> {
    let dump = Minidump::read_path(path).map_err(|error| format!("unreadable dump: {error}"))?;
    let exception: MinidumpException = dump
        .get_stream()
        .map_err(|error| format!("no exception in the dump: {error}"))?;
    let dump_system: MinidumpSystemInfo = dump
        .get_stream()
        .map_err(|error| format!("no system information in the dump: {error}"))?;
    let modules: MinidumpModuleList = dump.get_stream().unwrap_or_default();
    let threads: MinidumpThreadList<'_> = dump
        .get_stream()
        .map_err(|error| format!("no threads in the dump: {error}"))?;
    let memory = dump.get_memory().unwrap_or_default();
    let misc = dump.get_stream::<MinidumpMiscInfo>().ok();
    let names = dump.get_stream::<MinidumpThreadNames>().ok();

    let record = &exception.raw.exception_record;
    let code = record.exception_code;
    let parameters = &record.exception_information;
    let detail = match code {
        0xC000_0005 | 0xC000_0006 if record.number_parameters >= 2 => {
            Access::from_parameter(parameters[0]).map(|kind| Detail::Access {
                kind,
                address: parameters[1],
            })
        }
        0xC000_0409 if record.number_parameters >= 1 => {
            Some(Detail::FastFail((parameters[0] & 0xffff_ffff) as u32))
        }
        _ => None,
    };
    let thread_id = exception.get_crashing_thread_id();
    let thread_name = names
        .as_ref()
        .and_then(|names| names.get_name(thread_id))
        .map(|name| name.into_owned())
        .filter(|name| !name.is_empty());
    let mut crash = Crash {
        code,
        detail,
        thread_id,
        thread_name,
        ..Crash::default()
    };

    let Some(context) = exception.context(&dump_system, misc.as_ref()) else {
        return Ok(crash);
    };
    let mut stack = CallStack::with_context(context.into_owned());
    // The exception's context can point at another region than the thread's stack
    // (a stack overflow's guard page): take the region it points at.
    let mut stack_memory = threads
        .get_thread(thread_id)
        .and_then(|thread| thread.stack_memory(&memory));
    let pointer = stack
        .frames
        .first()
        .map(|frame| frame.context.get_stack_pointer());
    if let Some(pointer) = pointer {
        let holds = stack_memory
            .as_ref()
            .and_then(|memory| memory.get_memory_at_address::<u64>(pointer))
            .is_some();
        if !holds {
            stack_memory = memory.memory_at_address(pointer).or(stack_memory);
        }
    }
    let provider = provider(&dump_system, &modules);
    walk(&mut stack, stack_memory, &dump_system, &modules, &provider);
    crash.frames = frames(&stack, &modules, crate::FRAMES_MAX, &mut crash.modules);
    Ok(crash)
}

/// The modules' unwind tables, read from their files on this PC.
fn provider(dump_system: &MinidumpSystemInfo, modules: &MinidumpModuleList) -> Provider {
    // Nothing here waits on anything outside: the future is ready at once.
    pollster::block_on(Provider::new(dump_system, modules))
}

/// Walk `stack` from its first frame's context. framehop unwinds x86-64 and ARM64
/// only; an x86 game would not get here (SJK ships 64-bit), but keeps its first frame.
fn walk(
    stack: &mut CallStack,
    stack_memory: Option<minidump::UnifiedMemory<'_, '_>>,
    dump_system: &MinidumpSystemInfo,
    modules: &MinidumpModuleList,
    provider: &Provider,
) {
    if !matches!(dump_system.cpu, Cpu::X86_64 | Cpu::Arm64) {
        return;
    }
    let system = SystemInfo {
        os: dump_system.os,
        os_version: None,
        os_build: None,
        cpu: dump_system.cpu,
        cpu_info: None,
        cpu_microcode_version: None,
        cpu_count: dump_system.raw.number_of_processors as usize,
    };
    // Nothing here waits on anything outside: the future is ready at once.
    pollster::block_on(walk_stack(
        0,
        (),
        stack,
        stack_memory,
        modules,
        &system,
        provider,
    ));
}

/// The walked `stack` as frames, adding the modules of the first `listed` of them to
/// `known` when they are new.
fn frames(
    stack: &CallStack,
    modules: &MinidumpModuleList,
    listed: usize,
    known: &mut Vec<Module>,
) -> Vec<Frame> {
    let mut out = Vec::with_capacity(stack.frames.len());
    for frame in &stack.frames {
        let module = modules.module_at_address(frame.instruction);
        let name = module.map(|module| file_name(&module.code_file()).to_owned());
        out.push(Frame {
            offset: module.map_or(frame.instruction, |module| {
                frame.instruction - module.base_address()
            }),
            module: name.clone(),
            scanned: matches!(frame.trust, FrameTrust::Scan | FrameTrust::CfiScan),
        });
        if let (Some(module), Some(name)) = (module, name)
            && out.len() <= listed
            && !known.iter().any(|known| known.name == name)
        {
            known.push(Module {
                name,
                version: module.version().map(|version| version.into_owned()),
            });
        }
    }
    out
}

/// The freeze a dump of a live game at `path` holds: every thread's stack, thread
/// `main_thread`'s first, without thread `watchdog` (the one that asked for the dump,
/// waiting for it), `frozen_ms` after the main thread's last frame. The file stays
/// where it is (the caller deletes it).
pub fn read_freeze(
    path: &Path,
    main_thread: u32,
    watchdog: u32,
    frozen_ms: u64,
) -> Result<Freeze, String> {
    let dump = Minidump::read_path(path).map_err(|error| format!("unreadable dump: {error}"))?;
    let dump_system: MinidumpSystemInfo = dump
        .get_stream()
        .map_err(|error| format!("no system information in the dump: {error}"))?;
    let modules: MinidumpModuleList = dump.get_stream().unwrap_or_default();
    let threads: MinidumpThreadList<'_> = dump
        .get_stream()
        .map_err(|error| format!("no threads in the dump: {error}"))?;
    let memory = dump.get_memory().unwrap_or_default();
    let misc = dump.get_stream::<MinidumpMiscInfo>().ok();
    let names = dump.get_stream::<MinidumpThreadNames>().ok();
    let provider = provider(&dump_system, &modules);

    let mut freeze = Freeze {
        frozen_ms,
        ..Freeze::default()
    };
    // The main thread first, so its modules come first too.
    let mut order: Vec<_> = threads
        .threads
        .iter()
        .filter(|thread| thread.raw.thread_id != watchdog)
        .collect();
    order.sort_by_key(|thread| thread.raw.thread_id != main_thread);
    for thread in order {
        let id = thread.raw.thread_id;
        let main = id == main_thread;
        let mut stack = Stack {
            thread_id: id,
            thread_name: names
                .as_ref()
                .and_then(|names| names.get_name(id))
                .map(|name| name.into_owned())
                .filter(|name| !name.is_empty()),
            frames: Vec::new(),
        };
        if let Some(context) = thread.context(&dump_system, misc.as_ref()) {
            let mut walked = CallStack::with_context(context.into_owned());
            walk(
                &mut walked,
                thread.stack_memory(&memory),
                &dump_system,
                &modules,
                &provider,
            );
            let listed = if main {
                crate::FRAMES_MAX
            } else {
                crate::OTHER_FRAMES_MAX
            };
            stack.frames = frames(&walked, &modules, listed, &mut freeze.modules);
        }
        if main {
            freeze.main = Some(stack);
        } else {
            freeze.others.push(stack);
        }
    }
    Ok(freeze)
}
