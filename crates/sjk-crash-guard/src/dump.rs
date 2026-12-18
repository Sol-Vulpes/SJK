//! Reading a minidump into a [`Crash`]: the exception, the crashing thread's stack
//! walked with the modules' unwind tables (read from the module files on this PC,
//! where the helper runs right after the crash) and the modules it passes through.

use crate::{Access, Crash, Detail, Frame, Module, file_name};
use minidump::system_info::Cpu;
use minidump::{
    Minidump, MinidumpException, MinidumpMiscInfo, MinidumpModuleList, MinidumpSystemInfo,
    MinidumpThreadList, MinidumpThreadNames, Module as _,
};
use minidump_unwind::symbols::debuginfo::DebugInfoSymbolProvider;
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
    // framehop unwinds x86-64 and ARM64 only; an x86 game would not get here (SJK
    // ships 64-bit), but keep its faulting frame rather than fail.
    if matches!(dump_system.cpu, Cpu::X86_64 | Cpu::Arm64) {
        let system = SystemInfo {
            os: dump_system.os,
            os_version: None,
            os_build: None,
            cpu: dump_system.cpu,
            cpu_info: None,
            cpu_microcode_version: None,
            cpu_count: dump_system.raw.number_of_processors as usize,
        };
        let mut stack_memory = threads
            .get_thread(thread_id)
            .and_then(|thread| thread.stack_memory(&memory));
        // The exception's context can point at another region than the thread's
        // stack (a stack overflow's guard page): take the region it points at.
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
        // Nothing here waits on anything outside: the futures are ready at once.
        let provider = pollster::block_on(DebugInfoSymbolProvider::new(&dump_system, &modules));
        pollster::block_on(walk_stack(
            0,
            (),
            &mut stack,
            stack_memory,
            &modules,
            &system,
            &provider,
        ));
    }

    for frame in &stack.frames {
        let module = modules.module_at_address(frame.instruction);
        let name = module.map(|module| file_name(&module.code_file()).to_owned());
        crash.frames.push(Frame {
            offset: module.map_or(frame.instruction, |module| {
                frame.instruction - module.base_address()
            }),
            module: name.clone(),
            scanned: matches!(frame.trust, FrameTrust::Scan | FrameTrust::CfiScan),
        });
        if let (Some(module), Some(name)) = (module, name)
            && crash.frames.len() <= crate::FRAMES_MAX
            && !crash.modules.iter().any(|known| known.name == name)
        {
            crash.modules.push(Module {
                name,
                version: module.version().map(|version| version.into_owned()),
            });
        }
    }
    Ok(crash)
}
