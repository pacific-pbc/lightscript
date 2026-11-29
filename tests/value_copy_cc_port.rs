//! The LightScript port of `bench/efficiency/value-copy/cc.sh` (`cc/cc.lsc`)
//! rewrites each `.ll` argument as the bash script did, then runs the
//! compiler that `VALUE_COPY_CLANG` names with the same arguments and exits
//! with its status. The compiler here is a stand-in,
//! `tests/efficiency_ports/clang.lsc`, which prints its arguments and exits
//! 3; the IR is `tests/efficiency_ports/sample.ll`. The rewritten IR for each
//! mode, `cc/cc.<mode>.expected`, is what cc.sh wrote for the same file on
//! the Mac mini on Oct 7 2026. cc.sh ran two perl scripts for the rewrites;
//! the port does them itself (`cc/rewrite.lsc`), with the same output.
//!
//! `tests/efficiency_ports/no-check.ll` has no stack check. For it, cc.sh
//! stopped with status 255 and `no stack check found`, left the `.ll` file
//! unchanged and an empty `.ll.rewritten`, and, in `both` mode, the
//! `.ll.plain` in `cc/cc.no-check.plain.expected` (Mac mini, Oct 8 2026).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    scratch_with(name, "sample.ll")
}

// A fresh folder with the stand-in clang and `tests/efficiency_ports/<ir>`
// as `prog.ll`.
fn scratch_with(name: &str, ir: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .arg("build")
        .arg(root().join("tests/efficiency_ports/clang.lsc"))
        .arg("-o")
        .arg(dir.join("clang"))
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    std::fs::copy(root().join("tests/efficiency_ports").join(ir), dir.join("prog.ll")).unwrap();
    dir
}

// Runs the port from the repository root, as `lsc build` runs CC.
fn cc(dir: &Path, mode: Option<&str>) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .arg("run")
        .arg(root().join("bench/efficiency/value-copy/cc"))
        .arg("--")
        .arg("-O2")
        .arg(dir.join("prog.ll"))
        .arg("-o")
        .arg(dir.join("prog"))
        .current_dir(root())
        .env("PWD", root())
        .env("VALUE_COPY_CLANG", dir.join("clang"));
    match mode {
        Some(mode) => command.env("VALUE_COPY_REWRITE", mode),
        None => command.env_remove("VALUE_COPY_REWRITE"),
    };
    command.output().unwrap()
}

fn check(name: &str, mode: Option<&str>, expected: &str, perl_lines: &str) {
    let dir = scratch(name);
    let out = cc(&dir, mode);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    let args = format!(
        "arg -O2\narg {}\narg -o\narg {}\n",
        dir.join("prog.ll").display(),
        dir.join("prog").display()
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), args);
    assert_eq!(stderr, format!("{perl_lines}stand-in clang\n"));
    let want = std::fs::read_to_string(root().join("bench/efficiency/value-copy/cc").join(expected)).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("prog.ll")).unwrap(), want);
}

const PLAIN: &str = "replaced 1 adds and 1 subs\n";
const NOCHECK: &str = "check @stack_check: replaced 1 calls, removed noinline from 1 functions\n";

#[test]
fn plain_rewrites_the_counts() {
    check("value-copy-cc-plain", Some("plain"), "cc.plain.expected", PLAIN);
}

#[test]
fn plain_is_the_default() {
    check("value-copy-cc-default", None, "cc.plain.expected", PLAIN);
}

#[test]
fn nocheck_drops_the_stack_checks() {
    check("value-copy-cc-nocheck", Some("nocheck"), "cc.nocheck.expected", NOCHECK);
}

#[test]
fn both_runs_both_rewrites() {
    check("value-copy-cc-both", Some("both"), "cc.both.expected", &format!("{PLAIN}{NOCHECK}"));
}

#[test]
fn an_unknown_mode_fails_with_status_2() {
    let dir = scratch("value-copy-cc-unknown");
    let out = cc(&dir, Some("fast"));
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(out.stdout, b"");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "cc.sh: unknown VALUE_COPY_REWRITE=fast\n");
    let sample = std::fs::read_to_string(root().join("tests/efficiency_ports/sample.ll")).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("prog.ll")).unwrap(), sample);
}

// `mode` on IR with no stack check: what cc.sh did, as the file comment says.
fn check_no_stack_check(name: &str, mode: &str, perl_lines: &str) {
    let dir = scratch_with(name, "no-check.ll");
    let out = cc(&dir, Some(mode));
    assert_eq!(out.status.code(), Some(255));
    assert_eq!(out.stdout, b"");
    assert_eq!(String::from_utf8_lossy(&out.stderr), perl_lines);
    let ir = std::fs::read_to_string(root().join("tests/efficiency_ports/no-check.ll")).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("prog.ll")).unwrap(), ir);
    assert_eq!(std::fs::read_to_string(dir.join("prog.ll.rewritten")).unwrap(), "");
}

#[test]
fn nocheck_without_a_stack_check_fails_with_status_255() {
    check_no_stack_check("value-copy-cc-no-check", "nocheck", "no stack check found\n");
}

#[test]
fn both_without_a_stack_check_keeps_the_plain_rewrite() {
    let name = "value-copy-cc-no-check-both";
    check_no_stack_check(name, "both", "replaced 1 adds and 0 subs\nno stack check found\n");
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let want = root().join("bench/efficiency/value-copy/cc/cc.no-check.plain.expected");
    assert_eq!(
        std::fs::read_to_string(dir.join("prog.ll.plain")).unwrap(),
        std::fs::read_to_string(want).unwrap()
    );
}
