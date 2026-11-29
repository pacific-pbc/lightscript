//! `lsc check --lib <source>...` (stdlib S2-19) type-checks a library: a
//! package with no `fn main()`, as lib/json, which plain `lsc check`
//! refuses with a help line that names `--lib`. `main` is optional, not
//! refused: a library with one is checked with it. tests/node_check_lib.rs
//! is the same for `--target node`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).env("LSC_DIAGNOSTICS_LOG", "off").output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A directory of its own under the system's temporary one.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsc-check-lib-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

const NO_MAIN_HELP: &str =
    "  help: a program starts at `fn main()`; a library has none: check it with `lsc check --lib <source>`";

#[test]
fn a_library_checks_with_lib_and_plain_check_names_it() {
    for package in ["json", "path", "flags"] {
        let dir = root().join("lib").join(package);
        let out = lsc(&["check", "--lib", path(&dir)]);
        assert!(out.status.success(), "lsc check --lib lib/{package}: {}", text(&out.stderr));
        let plain = lsc(&["check", path(&dir)]);
        let stderr = text(&plain.stderr);
        assert!(!plain.status.success(), "lsc check lib/{package}");
        assert!(stderr.contains("error: no `fn main()` found\n"), "{stderr}");
        assert!(stderr.lines().any(|l| l == NO_MAIN_HELP), "{stderr}");
    }
    // A flag may also come after the source, and with `--dev`.
    let dir = root().join("lib/path");
    assert!(lsc(&["check", path(&dir), "--lib"]).status.success());
    assert!(lsc(&["check", "--dev", "--lib", path(&dir)]).status.success());
}

#[test]
fn a_library_s_errors_are_still_errors() {
    let dir = scratch("errors");
    let lib = dir.join("lib.lsc");
    std::fs::write(&lib, "pub fn count(xs: List<int>) -> int:\n  xs.lenght()\n").unwrap();
    let out = lsc(&["check", "--lib", path(&lib)]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success());
    assert!(stderr.contains("error: unknown method `lenght` for `List<int>`"), "{stderr}");
    assert!(stderr.lines().any(|l| l == "  help: did you mean `length`?"), "{stderr}");
    // A `main` that is there is checked, as any function is.
    std::fs::write(&lib, "pub fn one() -> int: 1\n\nfn main[log]():\n  print(one().lenght())\n").unwrap();
    let out = lsc(&["check", "--dev", "--lib", path(&lib)]);
    assert!(text(&out.stderr).contains("error: unknown method `lenght` for `int`"), "{}", text(&out.stderr));
    std::fs::write(&lib, "pub fn one() -> int: 1\n\nfn main[log]():\n  print(one())\n").unwrap();
    let out = lsc(&["check", "--dev", "--lib", path(&lib)]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn usage_names_lib() {
    let out = lsc(&["--help"]);
    assert!(text(&out.stdout).contains("lsc check [--lib] <source>..."), "{}", text(&out.stdout));
}

/// Libraries that declare optional capabilities check with them withheld
/// too (docs/m5-capabilities.md, item 10): lib/jobs, whose worker's kinds
/// once required `fs` and `proc` outright, and lib/svc, whose `start`
/// lib/jobs calls; and lib/push and lib/store, which with lib/jobs
/// hold no dead check on a sure encode.
#[test]
fn libraries_with_optional_capabilities_check_with_them_withheld() {
    for package in ["jobs", "svc", "push", "store"] {
        let dir = root().join("lib").join(package);
        let out = lsc(&["check", "--lib", path(&dir)]);
        assert!(out.status.success(), "lsc check --lib lib/{package}: {}", text(&out.stderr));
        // Quiet, too: no error and no warning, such as lib/jobs' `exchange`
        // holding a `net` it never used.
        // No encode bridge warning either: lib/jobs, lib/push and lib/store
        // hold no dead check on a sure encode.
        let stderr = text(&out.stderr);
        assert!(
            !stderr.contains("error") && !stderr.contains("warning"),
            "lsc check --lib lib/{package}: {stderr}"
        );
    }
}
