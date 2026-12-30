//! bench/json-skip/skip.lsc is a manual benchmark that, before this test,
//! no CI step built or ran, so a change to lib/json or to the derive could
//! leave it broken unseen (a review's follow-up, which this test closes).
//! This test builds it and runs it with a handful of rounds: the program
//! exits 1 before timing when its hand, plain and derived reads differ, so
//! the run is also a check that json.decode<T> and the hand read agree on
//! its synthetic answer. It asserts nothing about the times.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/scratch_dirs.rs"]
mod scratch_dirs;

use std::path::PathBuf;
use std::process::Command;

#[test]
fn json_skip_benchmark_builds_and_its_reads_agree() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let scratch_root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("json-skip-bench");
    scratch_dirs::sweep_once(&scratch_root);
    let scratch = scratch_dirs::fresh(&scratch_root, "build");
    let _cleanup = scratch_dirs::RemovedOnDrop(scratch.clone());
    let binary = scratch.join("json-skip");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "bench/json-skip/skip.lsc", "-o"])
        .arg(&binary)
        .current_dir(&root)
        .output()
        .expect("start the compiler for the json-skip benchmark");
    assert!(
        built.status.success(),
        "json-skip benchmark build: {}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    // Three rounds over a four-status answer: enough to run every reader.
    let ran = Command::new(&binary).args(["3", "4"]).output().expect("run the json-skip benchmark");
    let out = String::from_utf8_lossy(&ran.stdout);
    assert!(ran.status.success(), "json-skip benchmark run: {}{}", out, String::from_utf8_lossy(&ran.stderr));
    for reader in ["parse", "strict", "hand", "plain", "derived"] {
        assert!(
            out.lines().any(|line| line.starts_with(&format!("{reader}: median "))),
            "json-skip benchmark printed no {reader} line: {out}"
        );
    }
}
