//! The `lsc` under test (the binary-running suites
//! against lsc2's `lsc`). Every test that runs the `lsc` binary runs
//! `path()`: the file `LSC_TEST_COMPILER` names when it is set and not
//! empty, else lsc2's stage 2 built from this checkout (`built_lsc2`). So
//! `LSC_TEST_COMPILER=/x/lsc cargo nextest run` runs the suites against
//! another compiler with no rebuild of the tests, and a plain `cargo
//! nextest run`, with no variable set, runs lsc2 as it builds itself from
//! this checkout: tests/support/lsc2_build.rs builds stage 1 with
//! `LSC_TEST_SEED`, else the checkout's `.lsc-seed/lsc` when it is the pinned
//! release, else the `lsc` on `PATH`, then stage 2 with stage 1,
//! once for the run, as tests/support/lsc2.rs does for the lsc2 suites.
//!
//! The Rust `lsc`, which this module chose while cargo built one, is gone,
//! and with it the list of tests that kept it under the variable
//! (tests/lsc_test_compiler/rust-lsc-only, empty since lsc2 ran every
//! package registry command) and the Rust side of the compare tests. No
//! test reads cargo's variable for it: tests/test_compiler_switch.rs fails
//! on any that does.
//!
//! A test file reaches this module as its own `lsc_test_compiler`; a module
//! that two such files share calls `super::lsc_test_compiler::path()`
//! instead of loading the file twice.
// Some files call `path()` only in tests for one platform.
#![allow(dead_code)]

/// The build of lsc2's stages that `built_lsc2` runs. It sets nothing in
/// the test process's environment, so loading it changes no suite. A
/// suite may load it again through tests/support/lsc2.rs, and
/// tests/cpu_limit/mod.rs, which it loads, itself: each copy is its own
/// module, so clippy's `duplicate_mod` is allowed for this one.
#[path = "lsc2_build.rs"]
#[allow(unused_imports, clippy::duplicate_mod)]
mod lsc2_build;

/// lsc2's `--target` word for this host, for a suite that loads only this
/// module, such as tests/wait_clock.rs through
/// tests/bounded_waits/support.rs (tests/support/lsc2_build.rs).
#[allow(unused_imports)]
pub use lsc2_build::HOST_TARGET;

use std::sync::OnceLock;

/// The file `LSC_TEST_COMPILER` names, as an absolute path, or null where
/// it is unset or empty. A name that is no file stops the test loudly.
fn named_compiler() -> Option<&'static str> {
    static NAMED: OnceLock<Option<String>> = OnceLock::new();
    NAMED
        .get_or_init(|| match std::env::var_os("LSC_TEST_COMPILER") {
            Some(named) if !named.is_empty() => {
                let absolute = std::path::absolute(&named).unwrap();
                assert!(absolute.is_file(), "LSC_TEST_COMPILER={} names no file", absolute.display());
                Some(absolute.into_os_string().into_string().expect("LSC_TEST_COMPILER is not UTF-8"))
            }
            _ => None,
        })
        .as_deref()
}

/// The `lsc` binary the tests run, as an absolute path, since many tests
/// run it from another directory. Script-mode tests put its directory on
/// `PATH` for `#!/usr/bin/env -S lsc run`, so the file should be named
/// `lsc`. A `LSC_TEST_COMPILER` that names no file stops the test loudly.
/// Where the variable is unset, it is lsc2's stage 2 built from this
/// checkout (`built_lsc2`).
pub fn path() -> &'static str {
    named_compiler().unwrap_or_else(built_lsc2)
}

/// lsc2's stage 2, built from this checkout by tests/support/lsc2_build.rs
/// once for the run (stage 1 with `LSC_TEST_SEED`, else the checkout's
/// `.lsc-seed/lsc` when it is the pinned release, else the `lsc` on `PATH`),
/// as a file named `lsc`: the `lsc` under test where
/// `LSC_TEST_COMPILER` names none. It says so once per process on standard
/// error.
fn built_lsc2() -> &'static str {
    static BUILT: OnceLock<String> = OnceLock::new();
    BUILT.get_or_init(|| {
        let lsc = lsc2_build::as_lsc(lsc2_build::lsc2_stage_2(reservation_workers()));
        let lsc = lsc.into_os_string().into_string().expect("lsc2's path is not UTF-8");
        eprintln!(
            "lsc_test_compiler: LSC_TEST_COMPILER is unset, so the tests run lsc2's stage 2 built from this \
             checkout: {lsc}"
        );
        lsc
    })
}

/// The CPU workers for the one build of stage 2 that every test waits for:
/// the whole job reservation (`PICK_JOBS`, at most the scheduler's
/// 8,192) where the cargo runner set `LSC_CPU_WORKERS` to the test's share
/// of it (tests/support/pick_jobs.rs, `RUNNER_SET`), as lsc2.rs's
/// `lsc2_stage_2` gives it; else null, and the build takes the test
/// process's environment. This module loads no pick_jobs.rs, whose
/// initializer would change every suite's environment.
fn reservation_workers() -> Option<usize> {
    let runner = std::env::var_os("PICK_SHARED_WORKERS").filter(|value| !value.is_empty());
    if runner.is_none() || runner != std::env::var_os("LSC_CPU_WORKERS") {
        return None;
    }
    let jobs: usize = std::env::var("PICK_JOBS").ok()?.parse().ok()?;
    (jobs > 0).then_some(jobs.min(8192))
}
