//! A `while` loop that can never end once it starts is a compile error, on
//! both targets (the release after 2026-11; docs/reference.md, "Control
//! flow", item 6).
//! tests/errors/loop-no-exit*.lsc hold the messages for lsc2 too
//! (tests/compiler_lsc2_compare.rs), tests/programs/loop-exits.lsc runs the
//! loops the rule leaves alone, and
//! tests/compiler_lsc2_n7/probes/loop-exits-check-only.lsc checks the ones
//! that would never end.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `source` written as `<name>.lsc` in a fresh folder of its own.
fn write(name: &str, source: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("loops-with-no-exit").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}.lsc"));
    std::fs::write(&file, source).unwrap();
    file
}

fn check(file: &Path, target: &[&str]) -> Output {
    lsc().arg("check").arg("--dev").args(target).arg(file).output().unwrap()
}

/// Each refused loop, with the error line and help `lsc check` prints.
const REFUSED: &[(&str, &str, &str, &str)] = &[
    (
        "local",
        "fn main[log]():\n  i = 0\n  while i < 3:\n    _ <= log.out(i)\n",
        "3:3: error: this loop never ends once it starts: nothing in it changes `i`, and nothing leaves it",
        "help: change `i` in the loop, or leave it with `break` or `return`; for a loop meant to run until the program stops, write `while true:` inside an `if` with this condition",
    ),
    (
        "three-names",
        "fn main[log]():\n  a = 1\n  b = 2\n  xs: List<int> = [1]\n  while a < b and xs[0] == a:\n    _ <= log.out(a)\n",
        "5:3: error: this loop never ends once it starts: nothing in it changes `a`, `b` or `xs`, and nothing leaves it",
        "help: change `a`, `b` or `xs` in the loop, or leave it",
    ),
    (
        "continue",
        "fn main[log]():\n  on = true\n  while on:\n    if on: continue\n    _ <= log.out(1)\n",
        "3:3: error: this loop never ends once it starts: nothing in it changes `on`",
        "help: change `on` in the loop",
    ),
    (
        "constant",
        "fn main[log]():\n  while false:\n    _ <= log.out(1)\n",
        "2:3: error: this loop never ends once it starts: its condition reads no binding, and nothing leaves it",
        "help: leave it with `break` or `return`; for a loop meant to run until the program stops, write `while true:`",
    ),
    (
        "comprehension-break",
        "fn main[log]():\n  n = 2\n  while n > 0:\n    xs: List<int> = [1, 2]\n    ys = [for x in xs: xs.get(x) ?: break]\n    _ <= log.out(ys.length())\n",
        "3:3: error: this loop never ends once it starts: nothing in it changes `n`",
        "help: change `n` in the loop",
    ),
];

#[test]
fn a_loop_that_never_ends_is_an_error_on_both_targets() {
    let node = node_available();
    for &(name, source, error, help) in REFUSED {
        let file = write(name, source);
        let mut targets: Vec<&[&str]> = vec![&[]];
        if node {
            targets.push(&["--target", "node"]);
        }
        for target in targets {
            let out = check(&file, target);
            let stderr = text(&out.stderr);
            assert!(!out.status.success(), "{name} {target:?} was accepted");
            assert!(stderr.contains(error), "{name} {target:?}: {stderr}");
            assert!(stderr.contains(help), "{name} {target:?}: {stderr}");
            assert!(stderr.contains("`lsc doc control`"), "{name} {target:?}: {stderr}");
        }
    }
}

/// Loops the rule leaves alone, which `lsc check` passes on both targets:
/// a change through a field path, an index write, a `return` inside a
/// nested loop, `while true:`, and a wait in the condition.
const ACCEPTED: &[(&str, &str)] = &[
    (
        "field-path",
        "struct P:\n  mut n: int in 0..10\n\nfn main[log]():\n  p = P(n: 0)\n  while p.n < 3:\n    k = p.n\n    if k < 9: now p.n = k + 1\n  _ <= log.out(p.n)\n",
    ),
    (
        "index-write",
        "fn main[log]():\n  mut xs: List<int in 0..10> = [0]\n  while xs[0] == 0:\n    now xs[0] = 1\n  _ <= log.out(xs[0])\n",
    ),
    (
        "nested-return",
        "fn find(xs: List<int>) -> int:\n  on = true\n  while on:\n    for x in xs:\n      if x > 1: return x\n  0\n\nfn main[log]():\n  _ <= log.out(find([1, 2]))\n",
    ),
    (
        "while-true",
        "fn main[log]():\n  let n = 0\n  while true:\n    if n >= 3: break\n    now n = n + 1\n  _ <= log.out(n)\n",
    ),
    (
        "wait-in-condition",
        "fn main[log]():\n  ch = Channel<int in 0..9>(capacity: 1)\n  now ch.close()\n  while v <:= ch.receive():\n    _ <= log.out(v)\n",
    ),
];

#[test]
fn a_loop_with_a_change_or_a_way_out_compiles_on_both_targets() {
    let node = node_available();
    for &(name, source) in ACCEPTED {
        let file = write(name, source);
        let mut targets: Vec<&[&str]> = vec![&[]];
        if node {
            targets.push(&["--target", "node"]);
        }
        for target in targets {
            let out = check(&file, target);
            assert!(out.status.success(), "{name} {target:?}: {}", text(&out.stderr));
        }
    }
}
