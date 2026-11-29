//! lsc/push item 5, part 1 (Nov 25 2026): `lsc test --target
//! node` of a package folder whose sources hold a `pub fn` beside its
//! `*.test.lsc` files failed to build ("`--main` builds a program, which
//! has no exports, and `pub fn ...` is one"), while the native run passed.
//! A test build is a program of the package and its tests, and the
//! package's `pub fn`s are what the tests call (js.lsc, jsCheckProgram).
//! A plain `--main` build still refuses them.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node-test-pub-fn").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env_remove("LSC_NODE_GAPS")
        .args(args)
        .output()
        .unwrap()
}

fn shown(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

const HOSTS: &str = "pub fn hostCount() -> int:\n  2\n\npub fn hostNames() -> List<str>:\n  [\"a\", \"b\"]\n";
const HOSTS_TEST: &str = "import lsc/testing.{expectEqual}\n\ndescribe \"hosts\":\n  it \"counts its names\":\n    expectEqual(hostCount(), hostNames().length())!\n";

#[test]
fn a_package_with_a_pub_fn_tests_on_node_as_natively() {
    let dir = workspace("pub-fn", &[("hosts/hosts.lsc", HOSTS), ("hosts/hosts.test.lsc", HOSTS_TEST)]);
    let native = lsc(&dir, &["test", "hosts"]);
    assert!(native.status.success(), "{}", shown(&native));
    assert!(shown(&native).contains("PASS hosts ("), "{}", shown(&native));
    if !node_available() {
        return;
    }
    let node = lsc(&dir, &["test", "--target", "node", "hosts"]);
    assert!(node.status.success(), "{}", shown(&node));
    assert!(shown(&node).contains("PASS hosts ("), "{}", shown(&node));
    assert!(shown(&node).contains("1 passed, 0 failed"), "{}", shown(&node));
    // `lsc check --target node --tests` of the same folder agrees with the
    // node test run (node_build.lsc, `nodeChecked` with `tests`).
    let check = lsc(&dir, &["check", "--target", "node", "--tests", "hosts"]);
    assert!(check.status.success(), "{}", shown(&check));
}

const TALLY: &str = "pub service Tally:\n  let total = 0\n\n  fn add(n: int in 0..100) -> int:\n    now total = total.add(n, saturate)\n    total\n";
const TALLY_TEST: &str = "import lsc/testing.{expectEqual}\n\ndescribe \"tally\":\n  it \"adds\" [task]:\n    t = Tally()\n    first <= t.add(2)\n    second <= t.add(3)\n    expectEqual(second, 5)!\n    expectEqual(first, 2)!\n";

/// A `pub service` beside a test file builds and runs on node too, as
/// natively: jsCheckProgram lets a test build's services through as it
/// does its `pub fn`s.
#[test]
fn a_package_with_a_pub_service_tests_on_node_as_natively() {
    let dir = workspace("pub-service", &[("tally/tally.lsc", TALLY), ("tally/tally.test.lsc", TALLY_TEST)]);
    let native = lsc(&dir, &["test", "tally"]);
    assert!(native.status.success(), "{}", shown(&native));
    assert!(shown(&native).contains("PASS tally ("), "{}", shown(&native));
    if !node_available() {
        return;
    }
    let node = lsc(&dir, &["test", "--target", "node", "tally"]);
    assert!(node.status.success(), "{}", shown(&node));
    assert!(shown(&node).contains("1 passed, 0 failed"), "{}", shown(&node));
}

/// A program with a `pub fn`, run on node, is still refused: only a test
/// build is let through.
#[test]
fn a_node_run_of_a_program_with_a_pub_fn_is_still_refused() {
    let dir = workspace(
        "main-pub-fn",
        &[("app.lsc", "pub fn helper() -> int:\n  1\n\nfn main[log]():\n  _ <= log.out(\"x\")\n")],
    );
    let run = lsc(&dir, &["run", "--target", "node", "app.lsc"]);
    assert!(!run.status.success(), "{}", shown(&run));
    assert!(shown(&run).contains("and `pub fn helper` is one"), "{}", shown(&run));
}
