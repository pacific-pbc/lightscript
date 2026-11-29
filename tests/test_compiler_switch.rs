//! A scan of the test binaries' sources, which our CI runs for any change
//! under tests/ (the deleted merge queue ran them for every landing)
//! (our CI's picking rules, rule 14): every test that runs the `lsc`
//! binary runs the one tests/support/lsc_test_compiler.rs names, so
//! `LSC_TEST_COMPILER` can point the suites at lsc2. cargo's path
//! of the Rust `lsc` (`RUST_LSC_VARIABLE`) is unset since the Rust `lsc` was deleted, so a test
//! that reads it with `env!` does not compile and one that reads it with `option_env!` tests
//! nothing; this test finds either.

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
fn every_binary_running_test_runs_the_lsc_under_test() {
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
