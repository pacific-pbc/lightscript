//! A comparison `i + k < n` or `k + i <= n` bounds `i` only where `k`'s least value is 0 or more
//! (compiler/lsc2/typer_statements.lsc, `narrowOffset`; a survey, Nov 23). The accepted shapes are
//! tests/programs/offset-guard-counters.lsc; each case here must still refuse, as before: the
//! counter's step `now i = i + 1`, or, in an `if`, a sum the narrowing must not prove.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

/// A fresh folder (its `.git` makes it a project root) holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("offset-guard")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), text).unwrap();
    directory
}

/// `lsc check`'s stderr for `text`.
fn checked(name: &str, text: &str) -> String {
    let directory = project(name, text);
    let output = Command::new(lsc_test_compiler::path())
        .args(["check", "main.lsc"])
        .current_dir(&directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stderr).to_string()
}

/// The step `now i = i + 1` at `step` (`main.lsc:L:C`) is still an
/// overflow error in each case, whatever else the check reports.
#[test]
fn an_offset_that_may_be_negative_or_change_or_an_unbounded_inclusive_limit_still_refuses_the_step() {
    let cases = [
        // `d` may be negative: with `n` bounded, the rule alone refuses it,
        // as a least below 0 bounds nothing.
        (
            "negative",
            "fn f(n: int in 0..100, d: int in -3..3) -> int:\n  let i = 0\n  while i + d < n:\n    now i = i + 1\n  i\n\nfn main[log]():\n  _ <= log.out(f'${f(3, 1)}')\n",
            "main.lsc:4:15:",
        ),
        // `w` falls in the body, so its least value is below 0.
        (
            "changed",
            "fn f(n: int) -> int:\n  let w = 3\n  let i = 0\n  while i + w < n:\n    now w = w.sub(1, saturate)\n    now i = i + 1\n  i\n\nfn main[log]():\n  _ <= log.out(f'${f(3)}')\n",
            "main.lsc:6:15:",
        ),
        // `<=` keeps today's inclusive rule: with `n` unbounded and an offset
        // of 0, i reaches n, and i + 1 may overflow, as under `while i <= n`.
        (
            "inclusive",
            "fn f(n: int) -> int:\n  let i = 0\n  while i + 0 <= n:\n    now i = i + 1\n  i\n\nfn main[log]():\n  _ <= log.out(f'${f(3)}')\n",
            "main.lsc:4:15:",
        ),
        // The counter is no offset of its own.
        (
            "itself",
            "fn f(n: int) -> int:\n  let i = 0\n  while i + i < n:\n    now i = i + 1\n  i\n\nfn main[log]():\n  _ <= log.out(f'${f(3)}')\n",
            "main.lsc:4:15:",
        ),
    ];
    let mut failures = Vec::new();
    for (name, text, step) in cases {
        let said = checked(name, text);
        let want = format!("{step} error: cannot prove that `+` does not overflow");
        if !said.contains(&want) {
            failures.push(format!("{name}: want `{want}` in:\n{said}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// Today's `while i <= n`, with `n` unbounded, refuses the step too: the
/// offset form's inclusive case above matches it.
#[test]
fn a_bare_inclusive_limit_refuses_the_step_as_the_offset_form_does() {
    let said = checked(
        "bare-inclusive",
        "fn f(n: int) -> int:\n  let i = 0\n  while i <= n:\n    now i = i + 1\n  i\n\nfn main[log]():\n  _ <= log.out(f'${f(3)}')\n",
    );
    assert!(said.contains("main.lsc:4:15: error: cannot prove that `+` does not overflow"), "{said}");
}

/// The narrowing applies only in the true branch of `<` and `<=`
/// (compiler/lsc2/typer_statements.lsc, `narrowOffset`): under `>=`, and in
/// the false branch of `<`, `i + 1` still does not fit `int in 0..10`.
/// tests/programs/offset-guard-counters.lsc's `next` is the true branch,
/// accepted.
#[test]
fn an_if_narrows_only_its_true_branch_of_lt_and_le() {
    let cases = [
        (
            "ge",
            "fn next(i: int in 0..100, n: int in 0..10) -> int in 0..10:\n  if i + 1 >= n:\n    j: int in 0..10 = i + 1\n    return j\n  0\n\nfn main[log]():\n  _ <= log.out(f'${next(8, 10)}')\n",
            "main.lsc:3:",
        ),
        (
            "else",
            "fn next(i: int in 0..100, n: int in 0..10) -> int in 0..10:\n  if i + 1 < n:\n    return 0\n  else:\n    j: int in 0..10 = i + 1\n    return j\n\nfn main[log]():\n  _ <= log.out(f'${next(8, 10)}')\n",
            "main.lsc:5:",
        ),
        // A call in the offset could change `i` after the comparison read it.
        (
            "call",
            "fn one() -> int in 1..1: 1\n\nfn next(i: int in 0..100, n: int in 0..10) -> int in 0..10:\n  if i + one() < n:\n    j: int in 0..10 = i + 1\n    return j\n  0\n\nfn main[log]():\n  _ <= log.out(f'${next(8, 10)}')\n",
            "main.lsc:5:",
        ),
    ];
    let mut failures = Vec::new();
    for (name, text, at) in cases {
        let said = checked(name, text);
        let found = said.lines().any(|l| l.starts_with(at) && l.contains(": error:"));
        if !found {
            failures.push(format!("{name}: want an error at `{at}` in:\n{said}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// Why `narrowOffset` and the name path need no check that the limit leaves the counter alone: a
/// condition holds no changing call, so nothing in it writes what the comparison narrows. Each
/// shape is refused before any narrowing counts: a `mut` int parameter at its declaration, and a
/// call with a `mut` argument (a generic `mut x: T` given an int, or a struct whose field the name
/// path would narrow) by the condition rule.
#[test]
fn a_limit_that_could_change_the_counter_is_refused_before_narrowing() {
    let cases = [
        (
            "int-mut-param",
            "fn bump(mut x: int) -> int in 0..10:\n  now x = 99\n  10\n\nfn next(start: int in 0..100) -> int in 0..10:\n  let i = start\n  if i + 1 < bump(mut i):\n    j: int in 0..10 = i + 1\n    return j\n  0\n\nfn main[log]():\n  _ <= log.out(f'${next(3)}')\n",
            "error: a `mut` parameter must be a struct, not `int`",
        ),
        (
            "generic-mut-param",
            "fn touch<T>(mut x: T) -> int in 0..10:\n  10\n\nfn next(start: int in 0..100) -> int in 0..10:\n  let i = start\n  if i + 1 < touch(mut i):\n    j: int in 0..10 = i + 1\n    return j\n  0\n\nfn main[log]():\n  _ <= log.out(f'${next(3)}')\n",
            "error: a changing call cannot appear inside a condition",
        ),
        (
            "changing-call-offset",
            "struct S:\n  i: int\n\nfn bump(mut s: S) -> int in 0..10:\n  now s.i = 99\n  10\n\nfn next(start: int in 0..100) -> int in 0..10:\n  mut s = S(i: start)\n  let i = start\n  if i + 1 < bump(mut s):\n    j: int in 0..10 = i + 1\n    return j\n  0\n\nfn main[log]():\n  _ <= log.out(f'${next(3)}')\n",
            "error: a changing call cannot appear inside a condition",
        ),
        (
            "changing-call-field",
            "struct S:\n  i: int\n\nfn bump(mut s: S) -> int in 0..10:\n  now s.i = 99\n  10\n\nfn next(start: int in 0..100) -> int in 0..10:\n  mut s = S(i: start)\n  if s.i < bump(mut s):\n    j: int in 0..10 = s.i\n    return j\n  0\n\nfn main[log]():\n  _ <= log.out(f'${next(3)}')\n",
            "error: a changing call cannot appear inside a condition",
        ),
    ];
    let mut failures = Vec::new();
    for (name, text, want) in cases {
        let said = checked(name, text);
        if !said.contains(want) {
            failures.push(format!("{name}: want `{want}` in:\n{said}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
