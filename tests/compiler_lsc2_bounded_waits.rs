//! S1-12's bounded waits, built by lsc2: tests/bounded_waits.rs's tests,
//! each program of tests/bounded_waits/ built by lsc2 rather than the Rust
//! lsc, with the same arguments, expected output and descriptor counts. So
//! lsc2's native target holds to the same waits: `ch.receive(timeout_ms:)`,
//! `p.tryWait()`, `l.accept(timeout_ms:)`, `net.connect(..., timeout_ms:)`,
//! `fs.lock(path, timeout_ms:)`, and `fs.watch`'s `w.next` and
//! `signals.next`, untimed and timed, through runtime/watch.lsc and the core
//! unit's runtime/signals.lsc. lsc2's programs run on x86_64 Linux, and only
//! there does this test run.
//!
//! Of its tests, 12 build a program. Two of those 12 run only on macOS
//! (`a_timed_connect_bounds_its_name_lookup` and
//! `macos_caps_its_lookup_threads`) and return at once here, so 10 run
//! lsc2's builds, the two that call `fs.watch` among them
//! (`LSC2_STANDS_ASIDE_AT_WATCH`). `lsc2_builds_the_macos_programs`
//! builds the macOS two's programs here, without running them. The others
//! build no program: they run the lsc under test's `check`, `fix` or node
//! build, and return at once here (`BUILDS_WITH_LSC2`), as
//! tests/bounded_waits.rs runs them.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/lsc2.rs"]
mod shared_lsc2;

#[path = "bounded_waits.rs"]
mod bounded_waits;

// The tests of `bounded_waits` load this file as their own `support`
// too, which this crate's root cannot reach.
#[allow(clippy::duplicate_mod)]
#[path = "bounded_waits/support.rs"]
mod support;

use std::path::Path;
use std::process::{Command, Output};

use shared_lsc2::cpu_limit::CheckedOutput;

/// tests/bounded_waits.rs's tests that build no program return at once
/// here: they ran in its own test binary.
const BUILDS_WITH_LSC2: bool = true;

/// lsc2 builds a Watch's `next`, which gives stdlib S2-02's `WatchEvent`
/// (compiler/lsc2/lower_io.lsc, `watchEvent`), so the two tests whose
/// programs call it, `watch_next_takes_a_deadline` and
/// `timed_out_watch_signal_and_lock_waits_hold_no_descriptor`, run here
/// too.
const LSC2_STANDS_ASIDE_AT_WATCH: bool = false;

/// How `bounded_waits`' `support::build` builds a program natively here:
/// `lsc2 --dev source -o exe`, a dev build as `bounded_waits`' `build --dev`
/// is: lsc2's own form without `--dev` is a prod build, which refuses
/// `print`.
fn native_build(source: &Path, exe: &Path) -> Output {
    Command::new(shared_lsc2::lsc2()).arg("--dev").arg(source).arg("-o").arg(exe).checked_output()
}

/// lsc2 builds the programs of the two tests that run only on macOS, for
/// x86_64 Linux, with no warning: lookup.lsc, and lookup_cap.lsc, which
/// waits on `stdio.input.read(max:)`.
#[test]
fn lsc2_builds_the_macos_programs() {
    for name in ["lookup", "lookup_cap"] {
        let (exe, _) = support::build(name);
        assert!(exe.is_file(), "{name}");
    }
}
