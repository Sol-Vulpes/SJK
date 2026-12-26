//! The graphics card's video memory, for SJK's small-card settings
//! (`docs/rendering.md`, "GPU memory"), behind a safe API.
//!
//! wgpu names the adapter but not its memory. On Windows, DXGI says both: the
//! card's own memory (`DedicatedVideoMemory`, 3 GB on a 3 GB card) and the budget
//! Windows gives this process now (`QueryVideoMemoryInfo`, less while other programs
//! hold some). [`high_performance`] reads the adapter DXGI ranks first for high
//! performance, the one wgpu's `PowerPreference::HighPerformance` picks, skipping
//! software adapters. Elsewhere it reads nothing.
//!
//! [`process`] reads this process's own host memory (private bytes and working set),
//! for the session log's memory lines, and [`system`] the whole machine's (free RAM and
//! commit), to tell a process that grew from a machine that ran out.
//!
//! This crate is allowed `unsafe` (as sjk-mediafoundation is): the calls below are
//! DXGI COM calls.

/// One adapter's video memory, in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoMemory {
    /// The adapter's name, to check it is the one wgpu chose.
    pub name: String,
    /// The card's own memory; an integrated GPU's is small, as it borrows the system's.
    pub dedicated: u64,
    /// What Windows lets this process use of it now, when DXGI 1.4 says.
    pub budget: Option<u64>,
    /// What this process uses of it now, when DXGI 1.4 says (the VRAM measurements).
    pub usage: Option<u64>,
    /// What this process uses of the system memory the card borrows (DXGI's non-local
    /// segment) now, when DXGI 1.4 says: what spilled out of a full card.
    pub shared_usage: Option<u64>,
}

/// The high-performance adapter's memory, `None` without DXGI or an adapter.
#[cfg(windows)]
pub fn high_performance() -> Option<VideoMemory> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
        DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
        DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIFactory6,
    };

    // SAFETY: CreateDXGIFactory1 has no preconditions; the factory is a COM pointer
    // released when it drops.
    let factory: IDXGIFactory6 = unsafe { CreateDXGIFactory1() }.ok()?;
    for index in 0.. {
        // SAFETY: any index is valid; past the last adapter the call fails, ending the loop.
        let adapter: IDXGIAdapter3 = unsafe {
            factory.EnumAdapterByGpuPreference(index, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)
        }
        .ok()?;
        // SAFETY: the adapter is a live COM pointer; GetDesc1 only fills the returned value.
        let desc = unsafe { adapter.GetDesc1() }.ok()?;
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: node 0 exists on every adapter; `info` is a valid place to write to.
        let queried =
            unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }
                .ok();
        let budget = queried.map(|()| info.Budget);
        let usage = queried.map(|()| info.CurrentUsage);
        let mut shared = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: as above, for the non-local segment group.
        let shared_usage = unsafe {
            adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, &mut shared)
        }
        .ok()
        .map(|()| shared.CurrentUsage);
        let end = desc.Description.iter().position(|&c| c == 0);
        return Some(VideoMemory {
            name: String::from_utf16_lossy(
                &desc.Description[..end.unwrap_or(desc.Description.len())],
            ),
            dedicated: desc.DedicatedVideoMemory as u64,
            budget,
            usage,
            shared_usage,
        });
    }
    None
}

/// The high-performance adapter's memory: never known off Windows.
#[cfg(not(windows))]
pub fn high_performance() -> Option<VideoMemory> {
    None
}

/// This process's host memory, in bytes (Task Manager's "Memory" column is close to
/// [`ProcessMemory::private`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessMemory {
    /// Memory committed for this process alone (`PrivateUsage`).
    pub private: u64,
    /// The pages of it in physical memory now (`WorkingSetSize`).
    pub working_set: u64,
    /// The most the working set has been (`PeakWorkingSetSize`).
    pub peak_working_set: u64,
}

/// This process's host memory, `None` off Windows or when the call fails.
#[cfg(windows)]
pub fn process() -> Option<ProcessMemory> {
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing; the
    // counters are a valid PROCESS_MEMORY_COUNTERS_EX whose size `cb` states, which
    // GetProcessMemoryInfo accepts through the base struct's pointer.
    unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            counters.cb,
        )
    }
    .ok()?;
    Some(ProcessMemory {
        private: counters.PrivateUsage as u64,
        working_set: counters.WorkingSetSize as u64,
        peak_working_set: counters.PeakWorkingSetSize as u64,
    })
}

/// This process's host memory: not read off Windows.
#[cfg(not(windows))]
pub fn process() -> Option<ProcessMemory> {
    None
}

/// The whole machine's memory, in bytes: whether the system, not only this process,
/// was running out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemMemory {
    /// Physical memory installed (`ullTotalPhys`).
    pub total_physical: u64,
    /// Physical memory free for use now (`ullAvailPhys`).
    pub available_physical: u64,
    /// The most memory the system can commit, RAM plus page file (`ullTotalPageFile`).
    pub commit_limit: u64,
    /// What this process could still commit before the limit (`ullAvailPageFile`):
    /// near zero, allocations fail.
    pub commit_available: u64,
}

/// The machine's memory, `None` off Windows or when the call fails.
#[cfg(windows)]
pub fn system() -> Option<SystemMemory> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is a valid MEMORYSTATUSEX whose size `dwLength` states, as the
    // call requires; it only fills it.
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some(SystemMemory {
        total_physical: status.ullTotalPhys,
        available_physical: status.ullAvailPhys,
        commit_limit: status.ullTotalPageFile,
        commit_available: status.ullAvailPageFile,
    })
}

/// The machine's memory: not read off Windows.
#[cfg(not(windows))]
pub fn system() -> Option<SystemMemory> {
    None
}

/// This process's CPU time so far (user and kernel, every thread), in seconds: over a
/// stretch of wall time, how many cores the process kept busy. `None` off Windows or
/// when the call fails.
#[cfg(windows)]
pub fn process_cpu_seconds() -> Option<f64> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    let (mut creation, mut exit, mut kernel, mut user) = Default::default();
    // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing; the four
    // out pointers are valid FILETIMEs.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    }
    .ok()?;
    let ticks =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    Some((ticks(kernel) + ticks(user)) as f64 / 1e7)
}

/// This process's CPU time: not read off Windows.
#[cfg(not(windows))]
pub fn process_cpu_seconds() -> Option<f64> {
    None
}

/// A global allocator that passes every call to the system's and counts the bytes in
/// use, for memory measurements (`#[global_allocator]` in a test build).
pub struct CountingAllocator;

static HEAP_IN_USE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static HEAP_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl CountingAllocator {
    /// Bytes allocated through it and not yet freed.
    pub fn in_use() -> usize {
        HEAP_IN_USE.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Allocations and reallocations made through it since the process started.
    pub fn calls() -> usize {
        HEAP_CALLS.load(std::sync::atomic::Ordering::Relaxed)
    }
}

// SAFETY: every call goes on to the system allocator with its arguments unchanged; the
// counters only add and subtract.
unsafe impl std::alloc::GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        HEAP_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        HEAP_IN_USE.fetch_add(layout.size(), std::sync::atomic::Ordering::Relaxed);
        // SAFETY: the caller's contract for `alloc` is the system allocator's.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        HEAP_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        HEAP_IN_USE.fetch_add(layout.size(), std::sync::atomic::Ordering::Relaxed);
        // SAFETY: as for `alloc`.
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        HEAP_IN_USE.fetch_sub(layout.size(), std::sync::atomic::Ordering::Relaxed);
        // SAFETY: `ptr` came from this allocator, so from the system's, with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        HEAP_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        HEAP_IN_USE.fetch_add(new_size, std::sync::atomic::Ordering::Relaxed);
        HEAP_IN_USE.fetch_sub(layout.size(), std::sync::atomic::Ordering::Relaxed);
        // SAFETY: as for `dealloc`, with the caller's new size.
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn this_process_has_memory() {
        let memory = super::process().expect("GetProcessMemoryInfo");
        assert!(memory.private > 0 && memory.working_set > 0);
        assert!(memory.peak_working_set >= memory.working_set);
    }

    #[test]
    fn this_machine_has_memory() {
        let memory = super::system().expect("GlobalMemoryStatusEx");
        assert!(memory.available_physical > 0);
        assert!(memory.available_physical <= memory.total_physical);
        assert!(memory.commit_available <= memory.commit_limit);
    }

    #[test]
    fn a_windows_machine_names_its_card_and_memory() {
        // A machine without a GPU (a CI runner) may have only the software adapter.
        if let Some(memory) = super::high_performance() {
            assert!(!memory.name.is_empty());
            eprintln!("{memory:?}");
        }
    }
}
