//! bench/js-string-scan, the node micro-bench of the string search and
//! slicing, and bench/js-json-quote, the `json.quote` bench: nothing else
//! builds them, so this builds each for node with `--main`, as their
//! READMEs run them, so a change that breaks either build for node fails
//! here. It does not run them: CI hosts need
//! not have node, and their times are not checked.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn builds_for_node(name: &str) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("bench_js_string_scan")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out_file = dir.join("m.mjs");
    let bench = root().join("bench").join(name).join("main.lsc");
    let out = Command::new(lsc_test_compiler::path())
        .arg("build")
        .arg("--target")
        .arg("node")
        .arg("--main")
        .arg(&bench)
        .arg("-o")
        .arg(&out_file)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lsc build --target node --main bench/{name}/main.lsc: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let built = std::fs::metadata(&out_file).map(|m| m.len()).unwrap_or(0);
    assert!(built > 0, "bench/{name}: no {}", out_file.display());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_js_string_scan_bench_builds_for_node() {
    builds_for_node("js-string-scan");
}

#[test]
fn the_js_json_quote_bench_builds_for_node() {
    builds_for_node("js-json-quote");
}
