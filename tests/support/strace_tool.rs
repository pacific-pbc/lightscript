//! Shared `strace` probe for tests that trace their programs' system calls.
//! Where no usable `strace` is on `PATH`, each caller decides what remains:
//! some keep non-strace checks in the same test, while strace-only checks
//! print a skip notice on standard error and pass.
//!
//! `LSC_REQUIRE_STRACE=1` makes a missing or unusable `strace` fail every
//! caller instead.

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
