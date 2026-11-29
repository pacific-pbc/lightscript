//! A test keeps to the cores the host scheduler reserved for its run.
//!
//! The host scheduler exports `PICK_JOBS`, the jobs it reserved on the host, to
//! the commands it runs, but no route holds a run to them with a CPU quota
//! since Nov 13 2026 (before then its ssh wrapper did): a run may use the host's idle CPUs.
//! There a test's threads multiply. Each worker of a test's pool starts an
//! lsc2 compile, and each compile runs more threads of its own: lsc2's scheduler starts one CPU worker per CPU, at
//! most PICK_JOBS and 64 (runtime/tasks.lsc, `workerCount`; 48 on a 48-core host
//! before an earlier change), and its lowering splits
//! into 16 tasks (compiler/lsc2/lower_jobs.lsc) and its check, cold, into
//! one job per CPU less one, up to 16 (compiler/lsc2/check_cache.lsc,
//! `checkJobs`). On a build host on Nov 8 a suite against a 16-job reservation ran
//! 16 lsc2 at once at 140% to 280% CPU each. So, where `PICK_JOBS` holds a
//! count of 1 or more:
//!
//! 1. A test's pool runs at most `PICK_JOBS` workers at once
//!    (`reserved_jobs`; tests/support/workers.rs, the pools of the lsc2
//!    tests, and those of tests/golden.rs, m21_fix_programs.rs, fmt.rs,
//!    fmt_repo.rs, help_lines.rs and sepcomp.rs: on Nov 9, four tests of
//!    m21_fix_programs.rs at once, 16 workers each, ran some 50 lsc builds
//!    at once in a CI lane's 16-CPU slice on a build host).
//! 2. Before `main`, the test process sets its share of the reservation in
//!    its own environment (`share_the_reservation`): `LSC_CPU_WORKERS` at
//!    `cpu_workers`, and `LSC_CHECK_JOBS=1`. The share is `inner_share`:
//!    with `PICK_JOBS` cores shared by the run's test threads
//!    (`NEXTEST_TEST_THREADS`, which nextest passes on from its
//!    `--test-threads`, else `RUST_TEST_THREADS`, else as many as the
//!    cores, as our CI runs them), 1 where the
//!    threads are at least half the cores, else the cores over the
//!    threads, so threads × share is about the cores. The cargo runner in .cargo/config.toml sets
//!    the same for every test binary on Linux, this file or not
//!    (tests/cargo_runner.rs). Every lsc2 it starts inherits them, and
//!    every process those start. `LSC_CHECK_JOBS` stays 1 whatever the
//!    share: .cargo/config.toml sets it for every cargo run. On
//!    a 48-core host one cold lsc2 build of
//!    tests/programs/crypto-engines.lsc took 9.6 s of CPU in 3.1 s with 48
//!    workers and 3.3 s of CPU in 3.4 s with one; a cold `lsc2 check` of
//!    the PR tool 17.9 s of CPU with the default jobs and workers, 12.3 s
//!    with one check job, and 8.8 s with that and two workers, in 8 to 9 s
//!    each. Two workers, not one, as the scheduler gives a process in the
//!    smallest CPU quota (`workerCount`'s floor), so the programs the tests
//!    build and run, which inherit them too, still run tasks on two
//!    threads. A test that sets or removes either on its own command keeps
//!    what it set (the check-jobs tests,
//!    compiler_lsc2_check_cache.rs, compiler_lsc2_n9.rs), as does a run
//!    whose environment already sets it. Every test binary that loads this
//!    file does this, whichever items it uses: tests/golden.rs and
//!    m21_fix_programs.rs too, so under a reservation the programs they
//!    build and run get two workers, and their output is the same on any
//!    number.
//! 3. All the pools of a run, together, run at most `PICK_JOBS` cases at
//!    once (`run_slot`). Item 1 alone holds each test to
//!    `PICK_JOBS`, but nextest runs up to 6 lsc2 tests at once (the `lsc2`
//!    group in .config/nextest.toml), each with its own pool, so a run
//!    could start 6 × `PICK_JOBS` compiles at once: uncapped, one test of
//!    compiler_lsc2_compare at `PICK_JOBS=8` still used 9 to 11 CPUs.
//!    So each pool worker holds one of the run's `PICK_JOBS` slots while
//!    it runs a case, and waits while every slot is held. A slot is a
//!    lock on a file (`flock`) in a folder of the run's own
//!    (`run_slots_dir`), which every test process of the nextest run
//!    shares, so the kernel gives a slot back when its process ends,
//!    however it ends.
//! 4. The running tests count against those slots too. With slots alone a run took its test threads
//!    plus `PICK_JOBS` pool cases: on a build host on Nov 9, 16 test threads of
//!    golden, help_lines, tools_programs, link_parts and cli on a 16-job
//!    pick kept 24 to 38 lsc and clang processes runnable. The cargo
//!    runner in .cargo/config.toml registers each test process of a
//!    nextest run by its pid in the run's folder (`tests/<pid>`; exec
//!    keeps the pid, so no descriptor is left open in the test or its
//!    children), and a registered process's first case at a time runs on
//!    its own share, with no slot (`OWN`). Each more case at once takes a
//!    slot of the `PICK_JOBS` less the tests running (`live_tests`), and
//!    waits while there is none. So the tests and their pools together
//!    run about `PICK_JOBS` cases at once; at the end of a run, as tests
//!    end, the pools left get their slots. A process the runner didn't
//!    register (cargo test, macOS, a run whose runner is replaced, as
//!    our CI's CPU record does) takes a slot for every case, of all
//!    `PICK_JOBS`, as before.
//!
//! The environment, not each command, because the lsc2 tests build some
//! 340 commands of their own from `lsc2()` in 49 files, and copy lsc2 to
//! run it elsewhere. Without `PICK_JOBS` none of this applies, so a plain
//! `cargo nextest run` runs as it did; our CI exports it to its steps on
//! the hosts its lanes reserve, as the cores a lane reserves there
//! (CI's `hostEnv`), but not on its own host. The deleted merge queue exported
//! it too (its suite.lsc, `pickJobs`). A
//! check gives the same result in any number of jobs (the corpus of
//! the check-jobs test holds it to that), and a program the same output on any number
//! of workers.

// Each test binary that loads this file uses only some of it.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

/// The variables a test process sets under a reservation, each where its
/// run left it unset or empty (item 2 above): the CPU workers of each
/// LightScript process it starts, lsc2 included (`cpu_workers`), and the
/// check jobs of each lsc2 compile (1).
pub const SHARED: [&str; 2] = ["LSC_CPU_WORKERS", "LSC_CHECK_JOBS"];

/// What the cargo runner in .cargo/config.toml exports where it set
/// `LSC_CPU_WORKERS` for a reservation: the value it set, so this file
/// can tell it from a value the run gave (`set_cpu_workers`).
pub const RUNNER_SET: &str = "PICK_SHARED_WORKERS";

/// The jobs the host scheduler reserved for this run (`PICK_JOBS`), or
/// `usize::MAX` outside a reservation, so `.min(reserved_jobs())` holds a
/// pool to the reservation and leaves it as it was without one.
pub fn reserved_jobs() -> usize {
    count(std::env::var_os("PICK_JOBS").as_deref()).unwrap_or(usize::MAX)
}

/// `value` as a count of 1 or more, or None where it is unset, empty, 0 or
/// not a number.
pub fn count(value: Option<&OsStr>) -> Option<usize> {
    value?.to_str()?.trim().parse::<usize>().ok().filter(|&jobs| jobs >= 1)
}

/// Each test's share of a pick of `cores` that `threads` tests run on at
/// once (item 2 above): 1 where the threads are at least half the cores,
/// else the cores over the threads, so threads × share is about the
/// cores, and never more.
pub fn inner_share(cores: usize, threads: usize) -> usize {
    let threads = threads.max(1);
    if threads.saturating_mul(2) >= cores { 1 } else { cores / threads }
}

/// The CPU workers of each LightScript process under a share of `share`:
/// the share, but at least 2, the fewest the scheduler gives a process in
/// the smallest CPU quota (runtime/tasks.lsc, `workerCount`), so the
/// programs the tests build and run still run tasks on two threads.
pub fn cpu_workers(share: usize) -> usize {
    share.clamp(2, 8192)
}

/// The share of a test of this process's run (`inner_share`): of
/// `pick_jobs` cores, on `nextest_threads`, else `rust_threads`, else as
/// many threads as the cores. None outside a reservation.
pub fn share_of(
    pick_jobs: Option<&OsStr>,
    nextest_threads: Option<&OsStr>,
    rust_threads: Option<&OsStr>,
) -> Option<usize> {
    let cores = count(pick_jobs)?;
    let threads = count(nextest_threads).or(count(rust_threads)).unwrap_or(cores);
    Some(inner_share(cores, threads))
}

/// What a test process sets `name`, one of `SHARED`, to, from its run's
/// `share` (`share_of`) and the variable's `current` value: under a
/// reservation where `current` is unset or empty, `cpu_workers` of the
/// share for `LSC_CPU_WORKERS` and 1 for `LSC_CHECK_JOBS`; None, which
/// leaves it as it is, otherwise.
pub fn shared(share: Option<usize>, current: Option<&OsStr>, name: &str) -> Option<String> {
    let share = share?;
    if !current.is_none_or(OsStr::is_empty) {
        return None;
    }
    match name {
        "LSC_CPU_WORKERS" => Some(cpu_workers(share).to_string()),
        "LSC_CHECK_JOBS" => Some("1".to_string()),
        _ => None,
    }
}

/// Whether `share_the_reservation` set `LSC_CPU_WORKERS`, so a build that
/// runs alone may give it back (tests/support/lsc2.rs, `lsc2_stage_2`).
static SET_CPU_WORKERS: AtomicBool = AtomicBool::new(false);

/// Whether `LSC_CPU_WORKERS` is this run's share, set by this process or
/// by the cargo runner (`RUNNER_SET`), and not a value the run gave.
pub fn set_cpu_workers() -> bool {
    if SET_CPU_WORKERS.load(Ordering::Relaxed) {
        return true;
    }
    let runner = std::env::var_os(RUNNER_SET).filter(|value| !value.is_empty());
    runner.is_some() && runner == std::env::var_os("LSC_CPU_WORKERS")
}

/// `share_the_reservation`, run by the executable's initializers: before
/// `main`, so before the test harness or any test starts a thread.
#[used]
#[cfg_attr(target_os = "linux", unsafe(link_section = ".init_array"))]
#[cfg_attr(target_os = "macos", unsafe(link_section = "__DATA,__mod_init_func"))]
static SHARE_THE_RESERVATION: extern "C" fn() = share_the_reservation;

/// Sets each of `SHARED` that `shared` gives (item 2 above).
extern "C" fn share_the_reservation() {
    let share = share_of(
        std::env::var_os("PICK_JOBS").as_deref(),
        std::env::var_os("NEXTEST_TEST_THREADS").as_deref(),
        std::env::var_os("RUST_TEST_THREADS").as_deref(),
    );
    for name in SHARED {
        let Some(value) = shared(share, std::env::var_os(name).as_deref(), name) else {
            continue;
        };
        // SAFETY: this runs before `main`, from the initializers, while
        // the process has one thread, so nothing reads the environment
        // as it changes.
        unsafe { std::env::set_var(name, value) };
        if name == "LSC_CPU_WORKERS" {
            SET_CPU_WORKERS.store(true, Ordering::Relaxed);
        }
    }
}

/// One of the run's `PICK_JOBS` slots (item 3 above), or the process's
/// own share (item 4), held while a pool worker runs one case and given
/// back when dropped, or nothing outside a reservation.
#[must_use = "the slot is held only while this lives: bind it with `let _slot = ...`"]
pub struct RunSlot {
    held: Option<File>,
    /// The process's own share (`OWN`, or a test's own flag), which drop
    /// gives back.
    own: Option<&'static AtomicBool>,
}

impl RunSlot {
    fn none() -> RunSlot {
        RunSlot { held: None, own: None }
    }

    /// Whether this holds one of the run's slots or its process's own
    /// share.
    pub fn held(&self) -> bool {
        self.held.is_some() || self.own.is_some()
    }

    /// Whether this is its process's own share rather than a slot.
    pub fn own(&self) -> bool {
        self.own.is_some()
    }
}

impl Drop for RunSlot {
    fn drop(&mut self) {
        if let Some(own) = self.own {
            own.store(false, Ordering::Release);
        }
    }
}

/// Whether a case of this process runs on its own share now (item 4).
static OWN: AtomicBool = AtomicBool::new(false);

/// The most slots a run's folder holds, whatever `PICK_JOBS` says.
const MAX_SLOTS: usize = 1024;

/// The longest pause between looks while every slot is held. Cases take
/// seconds, so a fifth of one is little to wait.
const MAX_PAUSE: Duration = Duration::from_millis(200);

/// A slot of this run's reservation (items 3 and 4 above), once one is
/// free: in a process the cargo runner registered (`registered`),
/// `take_share` in `run_slots_dir`, its own share or a slot of
/// `PICK_JOBS` less the tests running; else `take_slot` there with
/// `PICK_JOBS` slots. Without `PICK_JOBS` it holds nothing and returns at
/// once, so a run with no reservation runs as it did.
pub fn run_slot() -> RunSlot {
    let jobs = reserved_jobs();
    if jobs == usize::MAX {
        return RunSlot::none();
    }
    let dir = run_slots_dir();
    if registered(&dir, std::process::id()) {
        return take_share(&dir, jobs, &OWN);
    }
    take_slot(&dir, jobs)
}

/// The folder in a run's slot folder `dir` where the cargo runner
/// registers each test process of the run, one empty file named by its
/// pid (.cargo/config.toml).
pub fn tests_dir(dir: &Path) -> PathBuf {
    dir.join("tests")
}

/// Whether the cargo runner registered process `pid` in the run's slot
/// folder `dir` (item 4 above).
pub fn registered(dir: &Path, pid: u32) -> bool {
    tests_dir(dir).join(pid.to_string()).is_file()
}

/// The test processes registered in the run's slot folder `dir` that
/// still run: each whose pid names a process (`/proc/<pid>`). The others'
/// files go, as their processes have ended. A pid used again by another
/// process counts until that one ends too, which only holds a pool back.
pub fn live_tests(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(tests_dir(dir)) else {
        return 0;
    };
    let mut live = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|name| name.parse::<u32>().ok()) else {
            continue;
        };
        if Path::new("/proc").join(pid.to_string()).exists() {
            live += 1;
        } else {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    live
}

/// A case's share of `jobs` in the run's slot folder `dir`, for a
/// registered process whose own share is `own` (item 4 above): the own
/// share while no other case of the process holds it, else a slot of the
/// `jobs` less the `live_tests`, looking again after a pause, from 10 ms
/// doubling to `MAX_PAUSE`, while there is neither. A process's own share
/// always comes back when its case ends, so a pool never waits on the
/// others for good. Where the folder or a slot file can't be made, or a
/// lock fails for another reason than another holder, it holds nothing
/// and returns, so the case runs rather than waits forever.
pub fn take_share(dir: &Path, jobs: usize, own: &'static AtomicBool) -> RunSlot {
    if std::fs::create_dir_all(dir).is_err() {
        return RunSlot::none();
    }
    let mut pause = Duration::from_millis(10);
    loop {
        if own.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            return RunSlot { held: None, own: Some(own) };
        }
        let free = jobs.min(MAX_SLOTS).saturating_sub(live_tests(dir));
        match try_slots(dir, free) {
            Ok(Some(slot)) => return slot,
            Ok(None) => {}
            Err(()) => return RunSlot::none(),
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(MAX_PAUSE);
    }
}

/// The folder of this run's slots. One for each nextest run
/// (`NEXTEST_RUN_ID`, a new UUID for each run, which nextest gives every
/// test process of the run), in the temp folder, so they go with the
/// run's temp folder (as the deleted merge queue's went with its pass's). Outside nextest, one for each process, as
/// `cargo test` runs one test binary at a time, in the target directory's
/// temp folder: its name is easy to guess, and /tmp is every user's.
pub fn run_slots_dir() -> PathBuf {
    let id = std::env::var("NEXTEST_RUN_ID").unwrap_or_default();
    let named = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if named {
        return std::env::temp_dir().join(format!("lsc-pick-jobs-{id}"));
    }
    target_tmpdir().join(format!("lsc-pick-jobs-pid-{}", std::process::id()))
}

/// One of `jobs` slots in `dir` (at most `MAX_SLOTS`), each a file
/// `slot-<n>` held with an exclusive `flock`: the first free one, looking
/// again after a pause, from 10 ms doubling to `MAX_PAUSE`, while every one
/// is held. A lock belongs to its open file, so two threads of one process
/// hold two slots, and the kernel frees a slot when its holder's process
/// ends. Where the folder or a slot file can't be made, or the lock fails
/// for another reason than another holder, it holds nothing and returns,
/// so the case runs rather than waits forever.
pub fn take_slot(dir: &Path, jobs: usize) -> RunSlot {
    if std::fs::create_dir_all(dir).is_err() {
        return RunSlot::none();
    }
    let mut pause = Duration::from_millis(10);
    loop {
        match try_slots(dir, jobs.clamp(1, MAX_SLOTS)) {
            Ok(Some(slot)) => return slot,
            Ok(None) => {}
            Err(()) => return RunSlot::none(),
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(MAX_PAUSE);
    }
}

/// The first free one of slots `slot-0` to `slot-<slots - 1>` in `dir`,
/// locked, or None while every one is held; Err where a slot file can't be
/// made or its lock fails for another reason than another holder.
fn try_slots(dir: &Path, slots: usize) -> Result<Option<RunSlot>, ()> {
    for slot in 0..slots {
        let path = dir.join(format!("slot-{slot}"));
        let Ok(file) = OpenOptions::new().create(true).truncate(false).write(true).open(&path) else {
            return Err(());
        };
        match file.try_lock() {
            Ok(()) => return Ok(Some(RunSlot { held: Some(file), own: None })),
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(_)) => return Err(()),
        }
    }
    Ok(None)
}
