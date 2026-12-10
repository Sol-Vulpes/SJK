//! Low-volume VFS ownership diagnostics at session lifecycle boundaries, with the
//! process's host memory beside them (hub report #348: RAM growing in play).

use sjk_vfs::VirtualFileSystem;
use std::sync::Arc;

/// One line with the process's private bytes and working set (Windows only) and the
/// decoded images the image cache keeps, at `event`, then the machine's free memory and
/// commit room and the card's memory in use against its budget, with what spilled into
/// shared system memory: whether the process grew, the machine ran out or the card was
/// full. `extra` is appended.
pub(crate) fn log_host_memory(event: &str, extra: std::fmt::Arguments<'_>) {
    let Some(memory) = sjk_gpu_memory::process() else {
        return;
    };
    let mib = |bytes: u64| bytes >> 20;
    let system = sjk_gpu_memory::system()
        .map(|system| {
            format!(
                ", system free {} of {} MiB, commit room {} of {} MiB",
                mib(system.available_physical),
                mib(system.total_physical),
                mib(system.commit_available),
                mib(system.commit_limit),
            )
        })
        .unwrap_or_default();
    let video = sjk_gpu_memory::high_performance()
        .and_then(|card| {
            let (usage, budget) = (card.usage?, card.budget?);
            Some(format!(
                ", video memory {} of budget {} MiB, shared {} MiB",
                mib(usage),
                mib(budget),
                mib(card.shared_usage.unwrap_or(0)),
            ))
        })
        .unwrap_or_default();
    crate::log::progress(format_args!(
        "host memory at {event}: private {} MiB, working set {} MiB, decoded images {} MiB{system}{video}{extra}",
        mib(memory.private),
        mib(memory.working_set),
        crate::decoded_image_cache::held_bytes() >> 20,
    ));
}

pub(crate) fn log(event: &str, attached: Option<&Arc<VirtualFileSystem>>) {
    log_host_memory(event, format_args!(""));
    let stats = sjk_vfs::lifetime_stats();
    match attached {
        Some(vfs) => crate::log::progress(format_args!(
            "VFS lifetime at {event}: attached generation {}, live generations {}, live PK3 archives {}",
            vfs.generation_id(),
            stats.live_generations,
            stats.live_pk3_archives,
        )),
        None => crate::log::progress(format_args!(
            "VFS lifetime at {event}: no attached generation, live generations {}, live PK3 archives {}",
            stats.live_generations, stats.live_pk3_archives,
        )),
    }
}
