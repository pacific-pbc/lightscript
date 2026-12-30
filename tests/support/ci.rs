//! CI environment detection for Rust integration tests, matching
//! `lsc/testing`'s `onCi()` (`lib/testing/ci.lsc`).
//!
//! A test binary loads it once at its crate root with
//! `#[path = "support/ci.rs"] mod ci;`. Support modules (`support/chrome.rs`,
//! `support/tsc.rs`, `support/stopped_at_exec.rs`, `ot_lsc_common/mod.rs`,
//! `signal_thread/mod.rs`) reach it through `crate::ci`, so no test binary
//! loads this file twice (`clippy::duplicate_mod`). It has no `#[test]`
//! functions of its own (every test binary that loads it would run them); its
//! unit tests live in `tests/l9_testing.rs` and its repo-wide guard lives in
//! `tests/test_compiler_switch.rs`.
#![allow(dead_code)]

use std::ffi::{OsStr, OsString};
use std::process::{Command, Stdio};

/// Whether `raw` is a present, non-empty OS string value.
pub fn non_empty(raw: Option<&OsStr>) -> bool {
    raw.is_some_and(|v| !v.is_empty())
}

/// Pure predicate on the raw OS values of `CI` and `LSC_CI_HOME`: returns
/// `true` when either variable is present and non-empty, matching
/// `lib/testing/ci.lsc`'s `onCiFrom`.
pub fn on_ci_from(ci: Option<&OsStr>, ci_home: Option<&OsStr>) -> bool {
    non_empty(ci) || non_empty(ci_home)
}

/// `LSC_CI_HOME`, when set and non-empty.
pub fn ci_home() -> Option<OsString> {
    std::env::var_os("LSC_CI_HOME").filter(|v| !v.is_empty())
}

/// Whether this test is running on CI: `true` when either `CI` or
/// `LSC_CI_HOME` is set and non-empty, and `false` otherwise (matching
/// `testing.onCi()` in `lib/testing/ci.lsc`).
pub fn on_ci() -> bool {
    on_ci_from(std::env::var_os("CI").as_deref(), std::env::var_os("LSC_CI_HOME").as_deref())
}

/// Whether `node` runs here (`node --version` exits 0). On CI (`on_ci()`),
/// a missing or non-working `node` fails rather than skips.
pub fn node_available() -> bool {
    let found = Command::new("node")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    assert!(found || !on_ci(), "`node --version` did not run and exit 0, and `CI` or `LSC_CI_HOME` is set");
    found
}

/// Like [`node_available`], except only `ErrorKind::NotFound` or a non-zero
/// exit skips off CI: any other failure to start `node`, such as a permission
/// error, panics even off CI.
pub fn node_available_strict_spawn() -> bool {
    match Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status() {
        Ok(status) if status.success() => true,
        Ok(_) => {
            assert!(!on_ci(), "`node --version` did not run and exit 0, and `CI` or `LSC_CI_HOME` is set");
            false
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            assert!(!on_ci(), "`node` is not on PATH, and `CI` or `LSC_CI_HOME` is set");
            false
        }
        Err(error) => panic!("`node --version` did not start: {error}"),
    }
}
