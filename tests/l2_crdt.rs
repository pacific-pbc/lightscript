//! The pure LightScript CRDT package, checked against the shared vectors.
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

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Copy a test application outside `lib/crdt` and point its relative
/// dependency paths at the library directories (L1 gap 9).
fn workspace(name: &str, manifest: &str, source: &str, dependencies: &[(&str, &str)]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l2-crdt")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let mut manifest = manifest.to_string();
    for (relative, library) in dependencies {
        let absolute = root().join(library);
        manifest =
            manifest.replace(&format!("path: \"{relative}\""), &format!("path: \"{}\"", absolute.display()));
    }
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

fn vector_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root().join("lib/crdt/tests/vectors"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .map(|file| file.strip_suffix(".json").unwrap().to_string())
        .collect();
    names.sort();
    names
}

/// Each vector runs every device order, every rotation of the log, the
/// reversed log, a merge of per-replica logs in both orders, every op
/// twice, and a binary round trip. All must reach the expected state.
/// Then `orderCases` checks that rejected ops give one state in every
/// order, `errorCases` checks each refusal, and `escapeHashCases` pins
/// the `opHash` of ops whose names hold every code point U+0000 to
/// U+00FF. The reject vectors run
/// the same way; `forkCases`, `forkVectorCases` and `forkOrderCases`
/// cover forks and proofs (docs/crdt.md, "Tests" items 8 and 9).
#[test]
fn every_vector_converges_in_every_delivery_order() {
    let directory = workspace(
        "vectors",
        include_str!("../lib/crdt/tests/package.lsc"),
        include_str!("../lib/crdt/tests/main.lsc"),
        &[("..", "lib/crdt"), ("../../json", "lib/json")],
    );
    let vectors = root().join("lib/crdt/tests/vectors");
    let output = succeeded(invoke(&directory, &["run", ".", "--", vectors.to_str().unwrap()]));
    let mut expected: Vec<String> = vector_names().iter().map(|name| format!("pass {name}")).collect();
    assert_eq!(expected.len(), 15, "vector files: {:?}", vector_names());
    expected.push("pass orders".to_string());
    expected.push("pass errors".to_string());
    expected.push("pass escape-hash".to_string());
    expected.push("pass hash-tie-break".to_string());
    expected.push("pass signed-ops".to_string());
    let mut reject_names: Vec<String> = std::fs::read_dir(root().join("lib/crdt/tests/reject-vectors"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .map(|file| file.strip_suffix(".json").unwrap().to_string())
        .collect();
    reject_names.sort();
    assert_eq!(reject_names.len(), 7, "reject vector files: {reject_names:?}");
    expected.extend(reject_names.iter().map(|name| format!("pass reject/{name}")));
    expected.push("pass forks".to_string());
    expected.push("pass fork-vectors".to_string());
    expected.push("pass fork-orders".to_string());
    expected.push(format!("passed={} failed=0", expected.len()));
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines, expected, "{output}");
}

/// Reported, not asserted: timings vary by machine.
#[test]
fn typing_and_merging_one_hundred_thousand_ops() {
    let directory = workspace(
        "benchmark",
        include_str!("../lib/crdt/tests/benchmark/package.lsc"),
        include_str!("../lib/crdt/tests/benchmark/main.lsc"),
        &[("../..", "lib/crdt")],
    );
    succeeded(invoke(&directory, &["build", ".", "-o", "benchmark", "--memory", "256_mib"]));
    let output =
        succeeded(Command::new(directory.join("benchmark")).current_dir(&directory).output().unwrap());
    let keys = [
        "forward_insert_ms",
        "forward_read_ms",
        "backward_insert_ms",
        "backward_read_ms",
        "merge_two_50k_ms",
        "encode_ms",
        "decode_ms",
        "encoded_bytes",
        "reverse_delivery_ms",
    ];
    let metrics: Vec<(&str, u64)> = output
        .lines()
        .map(|line| {
            let (key, value) = line.split_once('=').unwrap();
            (key, value.parse().unwrap())
        })
        .collect();
    assert_eq!(metrics.iter().map(|(key, _)| *key).collect::<Vec<_>>(), keys, "{output}");
    let report: Vec<String> = metrics.iter().map(|(key, value)| format!("{key} {value}")).collect();
    eprintln!("CRDT, 100,000 ops: {}", report.join("; "));
}
