//! The pure LightScript JSONPath and jq package, exercised through the package-aware CLI.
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

/// A package hash covers nested test files, so the test package is copied out
/// of `lib/jsonpath` and locked there against the libraries (docs/l1-json.md,
/// "Language gaps" item 9).
fn workspace(name: &str, manifest: &str, source: &str, dependencies: &[(&str, &str)]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l3-jsonpath")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut manifest = manifest.to_string();
    for (relative, library) in dependencies {
        let absolute = root.join(library);
        manifest =
            manifest.replace(&format!("path: \"{relative}\""), &format!("path: \"{}\"", absolute.display()));
    }
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// Every case table in lib/jsonpath/tests/main.lsc: the RFC 9535 examples,
/// the jq subset, refusals with their offsets, the nesting limits, and a wide
/// document whose timings are printed, not asserted.
#[test]
fn rfc_examples_jq_subset_errors_and_limits() {
    let directory = workspace(
        "cases",
        include_str!("../lib/jsonpath/tests/package.lsc"),
        include_str!("../lib/jsonpath/tests/main.lsc"),
        &[("..", "lib/jsonpath"), ("../../json", "lib/json")],
    );
    let output = succeeded(invoke(&directory, &["run", "."]));
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(lines.len(), 3, "{output}");
    assert_eq!(lines[0], "jsonpath cases passed: 676", "{output}");
    assert_eq!(
        lines[1],
        "select=126 compare=39 refused=65 jq=89 jqRefused=44 jqFails=17 jqRuns=259 bounds=26 deep=11",
        "{output}"
    );
    assert!(lines[2].starts_with("wide: "), "{output}");
    eprintln!("{}", lines[2]);
}
