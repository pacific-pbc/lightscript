//! A scan of the test binaries' sources, which our CI runs for any change
//! under tests/ (the deleted merge queue ran them for every landing)
//! (our CI's picking rules, rule 14). It checks two things:
//! 1. No test reads cargo's path of the Rust `lsc`. That path (`RUST_LSC_VARIABLE`)
//!    is unset since the Rust `lsc` was deleted, so a test that reads it with
//!    `env!` does not compile and one that reads it with `option_env!` tests
//!    nothing; this test finds either.
//! 2. No test outside `tests/support/ci.rs` reads `CI` or `LSC_CI_HOME`
//!    directly with `var_os` or `var`: every Rust CI check routes through
//!    `tests/support/ci.rs` so empty values (`CI=""`, `LSC_CI_HOME=""`) are
//!    never treated as set and `LSC_CI_HOME` is never missed.
//!
//! It does not check which lsc a test runs. Only a test that runs lsc
//! through tests/support/lsc_test_compiler.rs runs the binary
//! `LSC_TEST_COMPILER` names;
//! one that runs it through tests/support/lsc.rs passes this scan and runs
//! the lsc built from its own checkout, whatever that variable names.

use std::path::{Path, PathBuf};

/// cargo's variable for the path of the Rust `lsc` it built, which a test
/// read with `env!` or `option_env!`. It is spelt in two parts here so
/// this file does not name it itself.
const RUST_LSC_VARIABLE: &str = concat!("CARGO_BIN_EXE", "_lsc");

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_test_reads_the_rust_lsc_path() {
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files = Vec::new();
    rust_files(&tests, &mut files);
    files.sort();
    let named: Vec<String> = files
        .iter()
        .filter(|path| std::fs::read_to_string(path).unwrap().contains(RUST_LSC_VARIABLE))
        .map(|path| path.strip_prefix(&tests).unwrap().to_str().unwrap().to_string())
        .collect();
    assert!(
        named.is_empty(),
        "these tests read `{RUST_LSC_VARIABLE}`, the Rust `lsc`, which is gone: {}\n  \
         help: write `lsc_test_compiler::path()` for the lsc under test, with `#[path = \
         \"support/lsc_test_compiler.rs\"] mod lsc_test_compiler;` at the top of the file (a module two test \
         files share calls `super::lsc_test_compiler::path()`)",
        named.join(", ")
    );
}

/// Guard against new copies of raw `CI` / `LSC_CI_HOME` checks in Rust tests:
/// every check in `tests/**/*.rs` must go through `tests/support/ci.rs` so
/// empty values are never treated as set and `LSC_CI_HOME` is never missed.
#[test]
fn no_raw_ci_env_checks_outside_support_ci() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let tests = root.join("tests");
    let mut files = Vec::new();
    rust_files(&tests, &mut files);
    files.sort();
    let needles: Vec<String> = ["var_os", "var"]
        .into_iter()
        .flat_map(|func| ["CI", "LSC_CI_HOME"].into_iter().map(move |var| format!("{func}(\"{var}\")")))
        .collect();
    let mut hits = Vec::new();
    for path in &files {
        let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if rel == "tests/support/ci.rs" {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap();
        for (index, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if needles.iter().any(|needle| code.contains(needle.as_str())) {
                hits.push(format!("{rel}:{}: {}", index + 1, line.trim()));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "use tests/support/ci.rs (`ci::on_ci()`, `ci::ci_home()`, `ci::node_available()`) instead of raw CI/LSC_CI_HOME env checks:\n{}",
        hits.join("\n")
    );
}
