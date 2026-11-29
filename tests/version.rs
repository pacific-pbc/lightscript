//! `lsc --version` prints the release version. lsc2 prints the commit its
//! home names (`--write-home --commit`), or Cargo.toml's version when it has
//! none (compiler/lsc2/driver.lsc, `versionLine`), so the test checks that
//! shape, since cargo's environment knows neither. (The Rust lsc printed
//! `LSC_RELEASE_VERSION` as its build set it; it went with its sources.)

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::process::Command;

#[test]
fn version_prints_the_release_version() {
    let output = Command::new(lsc_test_compiler::path()).arg("--version").output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let printed = String::from_utf8_lossy(&output.stdout);
    let version = printed.strip_prefix("lsc ").and_then(|v| v.strip_suffix('\n')).unwrap_or("");
    let commit = version.len() == 40 && version.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    assert!(
        commit || version == env!("CARGO_PKG_VERSION"),
        "lsc2 printed {printed:?}, not `lsc <commit>` or `lsc {}`",
        env!("CARGO_PKG_VERSION")
    );
    assert!(output.stderr.is_empty());
}
