//! Low-volume VFS ownership diagnostics at session lifecycle boundaries, with the
//! process's host memory beside them (hub report #348: RAM growing in play).

use sjk_vfs::VirtualFileSystem;
use std::sync::Arc;

/// One line with the process's private bytes and working set (Windows only) and the
/// decoded images the image cache keeps, at `event`; `extra` is appended.
pub(crate) fn log_host_memory(event: &str, extra: std::fmt::Arguments<'_>) {
    if let Some(memory) = sjk_gpu_memory::process() {
        crate::log::progress(format_args!(
            "host memory at {event}: private {} MiB, working set {} MiB, decoded images {} MiB{extra}",
            memory.private >> 20,
            memory.working_set >> 20,
            crate::decoded_image_cache::held_bytes() >> 20,
        ));
    }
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
