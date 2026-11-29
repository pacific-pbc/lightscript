//! A type test that can never be true is a compile error, on both targets
//! (the release after 2026-11; docs/reference.md, "Optional values, unions
//! and errors", item 6): "this test is never true: `T` is not a member of
//! `U`; delete the test", and "always true" for `is not`. `U` is the type
//! the value was declared with, so a test that a narrowing makes look dead
//! is not refused; nor is one that only a loop's first pass sees as dead,
//! nor a test of a generic value, whose type is known only once the
//! function is called.
//! tests/errors/is-never-true*.lsc and is-not-always-true.lsc hold the
//! messages for lsc2 too (tests/compiler_lsc2_compare.rs).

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
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dead-type-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}.lsc"));
    std::fs::write(&file, source).unwrap();
    file
}

fn check(file: &Path, target: &[&str]) -> Output {
    lsc().arg("check").args(target).arg(file).output().unwrap()
}

/// Each refused test, with the error and help `lsc check` prints for it.
const REFUSED: &[(&str, &str, &str, &str)] = &[
    (
        "never-true",
        "fn main[log]():\n  n: int | null = 3\n  if n is str: _ <= log.out(\"text\")\n  _ <= log.out(n ?: 0)\n",
        "error: this test is never true: `str` is not a member of `int | null`; delete the test",
        "help: `n` is never a `str`, so what the test guards never runs: delete it too, or test for a member of `int | null`",
    ),
    (
        "always-true",
        "fn main[log]():\n  n: int | null = 3\n  if n is not str: _ <= log.out(n ?: 0)\n",
        "error: this test is always true: `str` is not a member of `int | null`; delete the test",
        "help: `n` is never a `str`, so what the test guards always runs: keep it, without the test",
    ),
    (
        "error-member",
        "fn read() -> int | IoError: 3\n\nfn main[log]():\n  r = read()\n  if r is ParseError: _ <= log.out(r.at)\n",
        "error: this test is never true: `ParseError` is not a member of `IoError | int`; delete the test",
        "help: `r` is never a `ParseError`",
    ),
    (
        "call-subject",
        "fn read() -> int | null: 3\n\nfn main[log]():\n  _ <= log.out(read() is bool)\n",
        "error: this test is never true: `bool` is not a member of `int | null`; delete the test",
        "help: the value is never a `bool`",
    ),
    (
        "interface-target",
        "fn main[log]():\n  _ <= log.out(1.0 is Key)\n",
        "error: this test is never true: `Key` is not a member of `float64`; delete the test",
        "help: the value is never a `Key`",
    ),
];

#[test]
fn a_type_test_that_is_never_true_is_an_error_on_both_targets() {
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
            assert!(stderr.contains("`lsc doc optional`"), "{name} {target:?}: {stderr}");
        }
    }
}

/// Tests that the rule leaves alone run as before, natively and on node:
/// a test that a narrowing above it, or a loop's earlier pass, would make
/// dead, which the declared type still holds; one of a local that a loop's
/// first pass declares narrowed and its later passes do not (the binding
/// and test `lsc migrate --wait-on-error` writes); a test of a generic value;
/// and tests of members.
#[test]
fn a_test_of_a_member_or_of_a_generic_value_compiles_and_runs_on_both_targets() {
    let source = "struct A:
  n: int

struct B:
  m: int

fn pick(i: int in 0..10) -> A | B:
  if i > 2: B(m: i) else: A(n: i)

fn isInt<T>(x: T) -> bool:
  x is int

fn main[log]():
  let x = pick(0)
  if x is B: return
  let i = 0
  while i < 5:
    if x is B: _ <= log.out(\"b\")
    y = x
    if y is B: _ <= log.out(\"y\")
    now x = pick(i)
    now i = i + 1
  _ <= log.out(isInt(3))
  _ <= log.out(isInt(\"three\"))
  n: int | null = 3
  if n is int: _ <= log.out(n)
  if n is null: _ <= log.out(\"none\")
  _ <= log.out(42 is Text)
";
    let file = write("members", source);
    let expected = "b\ny\ntrue\nfalse\n3\ntrue\n";
    let native = lsc().arg("run").arg("--dev").arg(&file).output().unwrap();
    assert!(native.status.success(), "{}", text(&native.stderr));
    assert_eq!(text(&native.stdout), expected);
    if node_available() {
        let node = lsc().args(["run", "--dev", "--target", "node"]).arg(&file).output().unwrap();
        assert!(node.status.success(), "{}", text(&node.stderr));
        assert_eq!(text(&node.stdout), expected);
    }
}

/// An error that ends a loop's check, on a pass that saw a test as never
/// true, is reported alone: a later pass could find the test true, as here,
/// where the second pass sees `y` widened to `String | int` (the binding and
/// test `lsc migrate --wait-on-error` writes). A dead test outside the loop is
/// reported with the error, and one in a loop that finished too; once the
/// error is fixed, a test that every pass finds never true is refused.
#[test]
fn an_error_inside_a_loop_reports_no_test_the_loop_had_not_finished_judging() {
    let live = "fn pick(i: int in 0..10) -> int | str:
  if i % 2 == 0: i else: \"s\"

fn main[log]():
  let x = pick(0)
  if x is str: return
  let i = 0
  while i < 3:
    y = x
    if y is str: _ <= log.out(\"str\")
    now x = pick(i + 1)
    z: bool = \"not a bool\"
    now i = i + 1
";
    let out = check(&write("loop-error-after", live), &[]);
    let stderr = text(&out.stderr);
    assert!(stderr.contains("12:15: error: expected `bool`, found `str`"), "{stderr}");
    assert!(!stderr.contains("never true"), "{stderr}");

    let dead = "fn pick(i: int in 0..10) -> int | str:
  if i % 2 == 0: i else: \"s\"

fn main[log]():
  let x = pick(0)
  if x is bool: return
  let i = 0
  while i < 3:
    for k in [1, 2]:
      if x is bool: _ <= log.out(\"never\")
    now x = pick(i + 1)
    z: bool = \"not a bool\"
    now i = i + 1
";
    let out = check(&write("loop-error-dead", dead), &[]);
    let stderr = text(&out.stderr);
    assert!(stderr.contains("6:8: error: this test is never true"), "{stderr}");
    assert!(!stderr.contains("10:12: error"), "{stderr}");
    assert!(stderr.contains("12:15: error: expected `bool`, found `str`"), "{stderr}");
    let fixed = dead.replace("    z: bool = \"not a bool\"\n", "");
    let out = check(&write("loop-error-fixed", &fixed), &[]);
    let stderr = text(&out.stderr);
    assert!(stderr.contains("6:8: error: this test is never true"), "{stderr}");
    assert!(stderr.contains("10:12: error: this test is never true"), "{stderr}");
}
