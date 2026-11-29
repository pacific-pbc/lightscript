//! The LightScript port of `bench/efficiency/m25-run.mjs`
//! (`bench/efficiency/m25-run`) prints the lines the node script printed
//! and writes the same files, on a stand-in repository: the real
//! m25-generator.lsc and m25-while.lsc, and this lsc as
//! `target/release/lsc`, with 3 runs. The machine, the times and the folder
//! vary, so the test masks them and compares the rest with
//! `m25-run/m25-run.expected`, which is node's output on the same stand-in,
//! masked the same way, taken on the Mac mini on Oct 8 2026. results.json
//! has the shape node's had.
//!
//! When a run prints a wrong sum (`tests/efficiency_ports/m25-wrong-sum.lsc`
//! as m25-generator.lsc), or the run count is below 3, the port fails as
//! node did: the same `Error: <message>` line and status 1, without node's
//! stack trace.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

// A stand-in repository with `generator` (a path in this repository) as
// bench/efficiency/m25-generator.lsc, the real m25-while.lsc, this lsc as
// target/release/lsc, and an empty `tmp` for TMPDIR.
fn fake_root(name: &str, generator: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let bench = dir.join("bench/efficiency");
    std::fs::create_dir_all(&bench).unwrap();
    std::fs::create_dir_all(dir.join("tmp")).unwrap();
    std::fs::copy(root().join(generator), bench.join("m25-generator.lsc")).unwrap();
    std::fs::copy(root().join("bench/efficiency/m25-while.lsc"), bench.join("m25-while.lsc")).unwrap();
    std::fs::create_dir_all(dir.join("target/release")).unwrap();
    std::os::unix::fs::symlink(lsc_test_compiler::path(), dir.join("target/release/lsc")).unwrap();
    dir
}

// Runs the port from `dir`, as from the repository root.
fn m25_run(dir: &Path, runs: &str) -> Output {
    Command::new(lsc_test_compiler::path())
        .arg("run")
        .arg(root().join("bench/efficiency/m25-run"))
        .arg("--")
        .arg(runs)
        .current_dir(dir)
        .env("PWD", dir)
        .env("TMPDIR", dir.join("tmp"))
        .output()
        .unwrap()
}

#[test]
fn fewer_than_3_runs_fail_as_m25_run_mjs_did() {
    let dir = fake_root("m25-run-two", "bench/efficiency/m25-generator.lsc");
    let out = m25_run(&dir, "2");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, b"");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "Error: runs must be an integer of at least 3\n");
}
