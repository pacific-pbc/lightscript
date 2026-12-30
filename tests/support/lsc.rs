//! lsc, built once per test run and shared, for the tests
//! that run lsc. tests/support/lsc_build.rs builds it, keyed and cached,
//! with the compiler it finds at run time (`LSC_TEST_SEED`, else the
//! checkout's `.lsc-seed/lsc` when it is the pinned release, else the `lsc` on
//! `PATH`); this module adds the host scheduler reservation's share of CPU
//! workers (`pick_jobs`), which a suite that only loads lsc_build.rs
//! through tests/support/lsc_test_compiler.rs doesn't get.
//!
//! A test that runs lsc through this module always tests the lsc built
//! from the checkout it runs in, even where `LSC_TEST_COMPILER` names
//! another binary. To test another compiler with such a test, run it
//! inside that compiler's checkout. When the variable is set and not
//! empty, the module says so on stderr on Linux and macOS, once per test
//! process (`test_compiler_notice`), so a run that names another compiler
//! doesn't pass or fail silently on the checkout's lsc.

#[path = "lsc_build.rs"]
mod build;

/// tests/cpu_limit/, for the binaries that limit their own children, such
/// as compiler_lsc_n6 and n9; the others leave it unused.
#[allow(unused_imports)]
pub use build::cpu_limit;
/// lsc's stage 1 bound to its home (`lsc`) and as the seed builds it,
/// reading its home from the disk (`lsc_unbound`), a scratch directory of
/// the home it reads, lsc's `--target` word for this host
/// (`HOST_TARGET`), and `place` and `place_by_copy`, which put a build in a
/// home without ever writing into a file that is there (the second always
/// as a copy of its own: tests/support/patched_runtime.rs).
#[allow(unused_imports)]
pub use build::{HOST_TARGET, homed_scratch, lsc, lsc_unbound, place, place_by_copy};

/// Under a host scheduler reservation (`PICK_JOBS`), each LightScript process a
/// test starts, lsc included, takes the test's share of the pick as CPU
/// workers (2 where the run's test threads are at least half its cores)
/// and each lsc compile one check job: this module sets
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

/// The line this module says on stderr, once per test process, when
/// `LSC_TEST_COMPILER` is set and not empty: what the run named is not
/// the lsc the tests run (the head of this file).
pub const TEST_COMPILER_NOTICE: &str = "lsc.rs: LSC_TEST_COMPILER is set but this test runs the lsc built from this checkout; to test another compiler, run inside its checkout";

/// The notice for what this run's environment names, or None where
/// `LSC_TEST_COMPILER` is unset or empty.
pub fn test_compiler_notice() -> Option<&'static str> {
    let named = std::env::var_os("LSC_TEST_COMPILER").is_some_and(|value| !value.is_empty());
    named.then_some(TEST_COMPILER_NOTICE)
}

/// Says the notice before the test harness starts a test, by the
/// executable's initializers, as pick_jobs.rs shares the reservation.
#[used]
#[cfg_attr(target_os = "linux", unsafe(link_section = ".init_array"))]
#[cfg_attr(target_os = "macos", unsafe(link_section = "__DATA,__mod_init_func"))]
static SAY_TEST_COMPILER: extern "C" fn() = say_test_compiler;

extern "C" fn say_test_compiler() {
    if let Some(line) = test_compiler_notice() {
        eprintln!("{line}");
    }
}

/// lsc as lsc builds itself, for this host: the compiler that ships
/// as `lsc` (lsc_build.rs, `lsc_stage_2`). The one build of stage 2 that
/// every test of it waits for gets the whole reservation's CPU workers
/// back, not the two each test's own compiles take
/// (tests/support/pick_jobs.rs).
#[allow(dead_code)]
pub fn lsc_stage_2() -> &'static Path {
    // The scheduler takes 1 to 8,192 (runtime/tasks.lsc).
    build::lsc_stage_2(pick_jobs::set_cpu_workers().then(|| reserved_jobs().min(8192)))
}
