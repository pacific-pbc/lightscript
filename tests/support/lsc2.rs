//! lsc2, built once per test run and shared, for the tests
//! that run lsc2. tests/support/lsc2_build.rs builds it, keyed and cached,
//! with the compiler it finds at run time (`LSC_TEST_SEED`, else the
//! checkout's `.lsc-seed/lsc` when it is the pinned release, else the `lsc` on
//! `PATH`); this module adds the host scheduler reservation's share of CPU
//! workers (`pick_jobs`), which a suite that only loads lsc2_build.rs
//! through tests/support/lsc_test_compiler.rs doesn't get.

#[path = "lsc2_build.rs"]
mod build;

/// tests/cpu_limit/, for the binaries that limit their own children, such
/// as compiler_lsc2_n6 and n9; the others leave it unused.
#[allow(unused_imports)]
pub use build::cpu_limit;
/// lsc2's stage 1 bound to its home (`lsc2`) and as the seed builds it,
/// reading its home from the disk (`lsc2_unbound`), a scratch directory of
/// the home it reads, lsc2's `--target` word for this host
/// (`HOST_TARGET`), and `place` and `place_by_copy`, which put a build in a
/// home without ever writing into a file that is there (the second always
/// as a copy of its own: tests/support/patched_runtime.rs).
#[allow(unused_imports)]
pub use build::{HOST_TARGET, homed_scratch, lsc2, lsc2_unbound, place, place_by_copy};

/// Under a host scheduler reservation (`PICK_JOBS`), each LightScript process a
/// test starts, lsc2 included, takes the test's share of the pick as CPU
/// workers (2 where the run's test threads are at least half its cores)
/// and each lsc2 compile one check job: this module sets
/// `LSC_CPU_WORKERS` and `LSC_CHECK_JOBS=1` in the test process's
/// environment before `main`, where the cargo runner hasn't.
/// `reserved_jobs` holds a test's own pool of workers to the reservation,
/// and `run_slot`, which each of the pool's workers holds while it runs a
/// case, all the pools of the run together; the binaries without a pool
/// leave them unused.
#[path = "pick_jobs.rs"]
mod pick_jobs;
#[allow(unused_imports)]
pub use pick_jobs::{registered, reserved_jobs, run_slot, run_slots_dir};

use std::path::Path;

/// lsc2 as lsc2 builds itself, for this host: the compiler that ships
/// as `lsc` (lsc2_build.rs, `lsc2_stage_2`). The one build of stage 2 that
/// every test of it waits for gets the whole reservation's CPU workers
/// back, not the two each test's own compiles take
/// (tests/support/pick_jobs.rs).
#[allow(dead_code)]
pub fn lsc2_stage_2() -> &'static Path {
    // The scheduler takes 1 to 8,192 (runtime/tasks.lsc).
    build::lsc2_stage_2(pick_jobs::set_cpu_workers().then(|| reserved_jobs().min(8192)))
}
