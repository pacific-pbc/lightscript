//! The LightScript port of `bench/efficiency/value-copy/pairs.sh`
//! (`pairs/pairs.lsc`) prints what the bash script printed for two stand-in
//! benchmarks, `tests/efficiency_ports/pairs_a.lsc` and `pairs_b.lsc`: A is
//! named by a relative path and B by a bare name on PATH, as the script ran
//! them. The `uptime` line varies, so the test compares everything after it
//! with `pairs/pairs.expected`, which is pairs.sh's output for the same
//! stand-ins, taken on the Mac mini on Oct 7 2026.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn build(source: &str, out: &Path) {
    let built = Command::new(lsc_test_compiler::path())
        .arg("build")
        .arg(root().join("tests/efficiency_ports").join(source))
        .arg("-o")
        .arg(out)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
}

// Runs the port in `dir`, with `dir` first on PATH. `PWD` is set as a shell
// sets it: the port joins a relative path to it.
fn pairs(dir: &Path, args: &[&str]) -> Output {
    let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap_or_default());
    Command::new(lsc_test_compiler::path())
        .arg("run")
        .arg(root().join("bench/efficiency/value-copy/pairs"))
        .arg("--")
        .args(args)
        .current_dir(dir)
        .env("PWD", dir)
        .env("PATH", path)
        .output()
        .unwrap()
}

#[test]
fn the_port_prints_what_pairs_sh_printed() {
    let dir = scratch("value-copy-pairs");
    build("pairs_a.lsc", &dir.join("a"));
    build("pairs_b.lsc", &dir.join("b"));
    let out = pairs(&dir, &["./a", "b", "3"]);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{stdout}{stderr}");
    let (uptime, rest) = stdout.split_once('\n').unwrap();
    assert!(uptime.contains("load average"), "{uptime}");
    let want =
        std::fs::read_to_string(root().join("bench/efficiency/value-copy/pairs/pairs.expected")).unwrap();
    assert_eq!(rest, want);
    assert_eq!(stderr, "stand-in A on standard error\n".repeat(3));
}

#[test]
fn a_missing_binary_argument_fails_as_set_u_did() {
    let dir = scratch("value-copy-pairs-usage");
    let out = pairs(&dir, &["./a"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, b"");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "pairs.sh: line 7: $2: unbound variable\n");
}
