//! The pure LightScript SHA-256 package, exercised through the package-aware CLI.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// Copy the test application outside `lib/sha256` and point its relative
/// dependency path at the library directory, as tests/l1_json.rs does.
fn workspace(name: &str, manifest: &str, source: &str, relative_dependency: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l1-sha256")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let dependency = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/sha256");
    let manifest = manifest
        .replace(&format!("path: \"{relative_dependency}\""), &format!("path: \"{}\"", dependency.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// FIPS 180-4's known-answer tests, the empty message, and the padding
/// boundary at 55, 56 and 64 bytes.
#[test]
fn known_answers_and_padding_boundary() {
    let directory = workspace(
        "cases",
        include_str!("../lib/sha256/tests/package.lsc"),
        include_str!("../lib/sha256/tests/main.lsc"),
        "..",
    );
    assert_eq!(succeeded(invoke(&directory, &["run", "."])), "sha256 cases passed\n");
}
