//! strace for a test that traces its programs' system calls: the probe
//! that tests/print_atomic.rs, tests/proc_send_signal.rs,
//! tests/fs_make_atomic.rs, tests/fs_write_ops.rs and tests/node_fs.rs
//! each kept a copy of. Where there is none, each caller decides
//! what is left, and for some it is nothing:
//!
//! 1. print_atomic.rs's two reset tests check the output only;
//! 2. fs_make_atomic.rs and fs_write_ops.rs drop only their strace run of
//!    each program and check the other runs;
//! 3. fs_write_ops.rs's `eopnotsupp_from_fchmodat2_never_sets_a_mode_by_name`,
//!    proc_send_signal.rs's `no_signal_reaches_a_pid_after_its_reap`,
//!    node_fs.rs's three strace tests, stack_cache.rs's seven, and the six
//!    overflow-read strace tests, three in each of proc_inspect.rs and
//!    proc_read.rs, check nothing: they say so on standard error
//!    and pass.
//!
//! `LSC_REQUIRE_STRACE=1` makes a missing strace fail every one of them
//! instead.

use std::path::PathBuf;
use std::process::Command;

/// strace, on Linux, where one on `PATH` runs `/bin/true` with `probe`
/// before it and exits 0; else None. With `LSC_REQUIRE_STRACE=1` a missing
/// one fails the test with "no `strace` on PATH <what>, ...".
pub fn usable(probe: &[&str], what: &str) -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found =
        std::env::split_paths(&path).map(|d| d.join("strace")).find(|p| p.is_file()).filter(|strace| {
            Command::new(strace).args(probe).arg("/bin/true").output().is_ok_and(|o| o.status.success())
        });
    assert!(found.is_some() || !required(), "no `strace` on PATH {what}, and `LSC_REQUIRE_STRACE=1` is set");
    found
}

/// Whether a missing strace fails a test instead of skipping it.
fn required() -> bool {
    std::env::var_os("LSC_REQUIRE_STRACE").is_some_and(|v| v == "1")
}
