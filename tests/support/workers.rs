//! A test's cases run side by side on a bounded number of threads.
//!
//! A test that starts a thread for each case runs every case's processes
//! at once, and each holds pipes and files open: the 338 cases of
//! tests/compiler_lsc2_fix.rs ran past the soft limit of 1,024 open files
//! on a 96-core CI host, and the test failed with EMFILE ("Too many
//! open files", os error 24) where it wrote a file or started a process.
//! `each_bounded` first raises the process's soft limit to its hard one, as
//! the host scheduler's ssh wrapper does in its shell, and then runs the cases on one thread
//! per CPU at most, and on fewer where that limit would not hold them all,
//! or where the host scheduler reserved fewer jobs for the run (`PICK_JOBS`,
//! tests/support/pick_jobs.rs).

use std::any::Any;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// The most files one worker holds open at once, with room to spare:
/// `Command::output` holds /dev/null, two pipes and spawn's own pipe while
/// it starts a child, a write holds one file, and a walk of a project's
/// folders one for each level it is in.
const FILES_PER_WORKER: u64 = 16;

/// The files the test process holds open besides its workers': the
/// harness's standard streams, executables and logs.
const FILES_HELD: u64 = 64;

/// The failures of `check` over `items`, run by `each_bounded`, in the
/// items' order: each `<name>: <failure>` that `check` gave, and each
/// `<name>: panicked: <message>` where it panicked. Every item runs,
/// whatever panics, so the test lists every case that failed.
pub fn failures<T: Sync>(
    items: &[T],
    name: impl Fn(&T) -> &str,
    check: impl Fn(&T) -> Option<String> + Sync,
) -> Vec<String> {
    each_bounded(items, check)
        .into_iter()
        .zip(items)
        .filter_map(|(result, item)| match result {
            Ok(failure) => failure.map(|why| format!("{}: {why}", name(item))),
            Err(panic) => Some(format!("{}: panicked: {panic}", name(item))),
        })
        .collect()
}

/// `run` of each of `items`, on at most `workers()` threads at once,
/// returned in the items' order, with the panic's message in place of a
/// result where `run` panicked. A panic doesn't stop its thread, so every
/// item runs.
pub fn each_bounded<T: Sync, R: Send>(items: &[T], run: impl Fn(&T) -> R + Sync) -> Vec<Result<R, String>> {
    let workers = workers().min(items.len()).max(1);
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<Result<R, String>>>> = Mutex::new(items.iter().map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(at) else { break };
                    let result = std::panic::catch_unwind(AssertUnwindSafe(|| run(item)))
                        .map_err(|payload| panic_message(&*payload));
                    results.lock().unwrap_or_else(|e| e.into_inner())[at] = Some(result);
                }
            });
        }
    });
    let results = results.into_inner().unwrap_or_else(|e| e.into_inner());
    results.into_iter().map(|result| result.expect("every item ran")).collect()
}

/// A panic's message: the `&str` or `String` that `panic!` carries.
fn panic_message(payload: &(dyn Any + Send)) -> String {
    match (payload.downcast_ref::<&str>(), payload.downcast_ref::<String>()) {
        (Some(text), _) => text.to_string(),
        (None, Some(text)) => text.clone(),
        (None, None) => "a panic that carries no message".to_string(),
    }
}

/// How many threads `each_bounded` runs (`bound`).
fn workers() -> usize {
    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get());
    bound(cpus, open_file_limit(), reserved_jobs())
}

/// The jobs the host scheduler reserved for this run (`PICK_JOBS`, a count of 1 or
/// more), or `usize::MAX` outside a reservation, as tests/support/
/// pick_jobs.rs's `reserved_jobs` reads it. Not that file loaded here:
/// compiler_lsc2_fix.rs and compiler_lsc2_migrate.rs load it through
/// tests/support/lsc2.rs, and clippy refuses a file loaded twice
/// (`duplicate_mod`).
fn reserved_jobs() -> usize {
    let jobs = std::env::var("PICK_JOBS").ok().and_then(|jobs| jobs.trim().parse::<usize>().ok());
    jobs.filter(|&jobs| jobs >= 1).unwrap_or(usize::MAX)
}

/// macOS's OPEN_MAX: the most its setrlimit accepts for RLIMIT_NOFILE where
/// the hard limit is unlimited, which it refuses with EINVAL.
const OPEN_MAX: u64 = 10240;

/// The soft limit to try after setrlimit refused `max`, the hard limit: the
/// lower of `max` and OPEN_MAX, or None where `current` already reaches it.
/// Built on every OS, so Linux's tests run it.
pub fn lower_target(current: u64, max: u64) -> Option<u64> {
    let target = max.min(OPEN_MAX);
    (current < target).then_some(target)
}

/// How many threads `each_bounded` runs with `cpus` CPUs, a raised soft
/// open-file limit of `files` (None where it can't be read) and `reserved`
/// jobs (`reserved_jobs`): one per CPU, no more than the limit
/// holds, and no more than the jobs the host scheduler reserved for the run.
pub fn bound(cpus: usize, files: Option<u64>, reserved: usize) -> usize {
    let fit = match files {
        Some(limit) => {
            let fit = (limit.saturating_sub(FILES_HELD) / FILES_PER_WORKER).max(1);
            usize::try_from(fit).unwrap_or(usize::MAX)
        }
        // Where the limit can't be read, no more than a soft limit of
        // 1,024 holds.
        None => 16,
    };
    cpus.min(fit).min(reserved).max(1)
}

/// The soft open-file limit, raised to the hard one where it was lower (on
/// macOS, to the lower of the hard one and OPEN_MAX where setrlimit refuses
/// the hard one), once for the process; None where it can't be read.
fn open_file_limit() -> Option<u64> {
    static LIMIT: OnceLock<Option<u64>> = OnceLock::new();
    *LIMIT.get_or_init(limits::raise)
}

#[cfg(all(any(target_os = "linux", target_os = "macos"), target_pointer_width = "64"))]
mod limits {
    /// `struct rlimit`, whose `rlim_t` is 64 bits on 64-bit Linux and on
    /// macOS (the module's cfg names 64-bit targets alone).
    #[repr(C)]
    struct Rlimit {
        current: u64,
        max: u64,
    }

    #[cfg(target_os = "linux")]
    const RLIMIT_NOFILE: i32 = 7;
    #[cfg(target_os = "macos")]
    const RLIMIT_NOFILE: i32 = 8;

    unsafe extern "C" {
        fn getrlimit(resource: i32, limit: *mut Rlimit) -> i32;
        fn setrlimit(resource: i32, limit: *const Rlimit) -> i32;
    }

    fn read() -> Option<Rlimit> {
        let mut limit = Rlimit { current: 0, max: 0 };
        // SAFETY: `limit` is a writable `struct rlimit`.
        (unsafe { getrlimit(RLIMIT_NOFILE, &mut limit) } == 0).then_some(limit)
    }

    fn set(current: u64, max: u64) -> bool {
        let raised = Rlimit { current, max };
        // SAFETY: `raised` is a readable `struct rlimit`.
        unsafe { setrlimit(RLIMIT_NOFILE, &raised) == 0 }
    }

    /// The soft limit after setting it to the hard one. Where that fails,
    /// as macOS refuses more than OPEN_MAX under an unlimited hard limit,
    /// it is set to `super::lower_target`'s; where that fails too, the soft
    /// limit stays as it was.
    pub fn raise() -> Option<u64> {
        let limit = read()?;
        let refused = limit.current < limit.max && !set(limit.max, limit.max);
        let lower = if refused { super::lower_target(limit.current, limit.max) } else { None };
        if let Some(lower) = lower {
            set(lower, limit.max);
        }
        read().map(|limit| limit.current)
    }
}

#[cfg(not(all(any(target_os = "linux", target_os = "macos"), target_pointer_width = "64")))]
mod limits {
    pub fn raise() -> Option<u64> {
        None
    }
}
