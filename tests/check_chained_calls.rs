// The checker's time doubled with each chained method
// call. Each call checked its receiver once on a clone to learn its type,
// then again for real, so a chain of n calls checked its first receiver
// 2^n times: 18 `replace` calls took 0.82 s, and 26 ran for more than 15
// minutes. These tests check long chains, each within a time limit that
// the doubling could never meet. The same growth showed up
// in generic calls, whose `infer` probed each argument once more.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Writes `source` to a fresh file and runs `lsc check` on it, killing it
/// after `limit`. Returns the output and the time it took.
fn check(name: &str, source: &str, limit: Duration) -> (Output, Duration) {
    let dir = std::env::temp_dir().join(format!("lsc-chained-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let start = Instant::now();
    let child = Command::new(lsc_test_compiler::path())
        .args(["check", "--dev"])
        .arg(&src)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    let out = match receive.recv_timeout(limit) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("{name}: `lsc check` took longer than {limit:?}");
        }
    };
    let took = start.elapsed();
    let _ = std::fs::remove_dir_all(&dir);
    (out, took)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `s.replace("A", "x").replace("B", "x")...` with `n` calls.
fn replace_chain(n: usize) -> String {
    let mut chain = String::from("s");
    for i in 0..n {
        let letter = char::from(b'A' + (i % 26) as u8);
        chain.push_str(&format!(".replace(\"{letter}\", \"x\")"));
    }
    chain
}

#[test]
fn a_chain_of_64_method_calls_checks_quickly() {
    let source = format!(
        "fn low(s: str) -> str:\n  {}\n\nfn main[log]():\n  x = low(\"ABC\")\n  print(x)\n",
        replace_chain(64)
    );
    let (out, took) = check("chain-64", &source, Duration::from_secs(20));
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    // The doubling took 0.82 s at 18 calls, so 64 would take years. The
    // limit is generous for a loaded build box.
    assert!(took < Duration::from_secs(5), "64 chained calls took {took:?}");
}

#[test]
fn a_long_chain_inside_a_loop_and_a_condition_still_checks() {
    // Each loop pass probes in its own epoch: a loop body is checked
    // again in a widened state, and a condition narrows a union before the chain reads it.
    let source = format!(
        "fn low[log](s: str | null):\n  for item in [\"a\", \"b\"]:\n    if s is str:\n      print(item + {})\n\nfn main[log]():\n  low(\"ABC\")\n",
        replace_chain(40)
    );
    let (out, took) = check("chain-loop", &source, Duration::from_secs(20));
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert!(took < Duration::from_secs(5), "the chain in a loop took {took:?}");
}

#[test]
fn a_chain_whose_first_receiver_is_an_if_block_checks_quickly() {
    // A review finding: a block inside the chain must not
    // throw away what the chain's probes learned.
    let source = format!(
        "fn low(c: bool, s: str, t: str) -> str:\n  {}\n\nfn main[log]():\n  print(low(true, \"ABC\", \"DEF\"))\n",
        replace_chain(32).replacen('s', "(if c: s else: t)", 1)
    );
    let (out, took) = check("chain-if", &source, Duration::from_secs(20));
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert!(took < Duration::from_secs(5), "the chain on an if block took {took:?}");
}

#[test]
fn a_chain_of_maps_with_if_closures_checks_quickly() {
    let mut chain = String::from("xs");
    for _ in 0..32 {
        chain.push_str(".map((x) => if x > 0: x else: 0)");
    }
    let source = format!(
        "fn clamp(xs: List<int>) -> List<int>:\n  {chain}\n\nfn main[log]():\n  print(clamp([1, -2, 3]).length().text())\n"
    );
    let (out, took) = check("chain-map", &source, Duration::from_secs(20));
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert!(took < Duration::from_secs(5), "the chain of maps took {took:?}");
}

/// A loop under `if s is String` whose body may run `now s = null` after
/// the chain on `s`.
fn loop_pass_program(assign: &str) -> String {
    format!(
        "fn f[log](start: str):\n  let s: str | null = start\n  if s is str:\n    for item in [\"a\", \"b\"]:\n      print(item + {})\n      {assign}\n\nfn main[log]():\n  f(\"ABC\")\n",
        replace_chain(30)
    )
}

#[test]
fn a_loop_pass_never_reuses_a_receiver_type_from_an_earlier_pass() {
    // The first pass sees `s` as String; after `now s = null` the second
    // pass sees `String | null`, so the chain must be refused there. The
    // control assigns no part of `s`, and must check.
    let (out, _) = check("chain-loop-pass-ok", &loop_pass_program("k = 1"), Duration::from_secs(20));
    assert!(out.status.success(), "the control must check: {}", text(&out.stderr));
    let (out, took) = check("chain-loop-pass", &loop_pass_program("now s = null"), Duration::from_secs(20));
    assert!(!out.status.success(), "a str | null receiver was accepted: {}", text(&out.stdout));
    let stderr = text(&out.stderr);
    assert!(stderr.contains("chain-loop-pass.lsc:5:"), "the error must be on the chain's line: {stderr}");
    assert!(took < Duration::from_secs(5), "the loop took {took:?}");
}

#[test]
fn an_error_at_the_end_of_a_long_chain_is_still_reported() {
    // The chain's type is String; `+ 1` on it must still be refused.
    let source = format!(
        "fn low(s: str) -> int:\n  {} + 1\n\nfn main[log]():\n  print(low(\"ABC\").text())\n",
        replace_chain(40)
    );
    let (out, took) = check("chain-error", &source, Duration::from_secs(20));
    assert!(!out.status.success(), "expected a type error, got success");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("chain-error.lsc:2:"), "the error must be on the chain's line: {stderr}");
    assert!(took < Duration::from_secs(5), "the failing chain took {took:?}");
}

/// A tuple left operand whose `if` block assigns `s`, compared with a
/// right operand that calls `s.trim()`. `operands` probes the right
/// operand before the left one runs, so that probe must not lend its
/// `String` to the real check (a review finding).
fn tuple_operand_program(assign: &str) -> String {
    format!(
        "fn f(c: bool, start: str) -> bool:\n  let s: str | null = start\n  let same = false\n  if s is str:\n    now same = (if c:\n      {assign}\n      1\n    else: 2, 3) == (s.trim().length(), 3)\n  same\n\nfn main[log]():\n  print(f(true, \"A\").text())\n"
    )
}

#[test]
fn a_probe_ahead_of_the_left_operand_never_lends_its_receiver_type() {
    let (out, _) = check("tuple-operand-ok", &tuple_operand_program("k = 1"), Duration::from_secs(20));
    assert!(out.status.success(), "the control must check: {}", text(&out.stderr));
    let (out, _) = check("tuple-operand", &tuple_operand_program("now s = null"), Duration::from_secs(20));
    assert!(!out.status.success(), "`s.trim()` on str | null was accepted");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("tuple-operand.lsc:8:"), "the error must be on the `s.trim()` line: {stderr}");
}

/// On a dead path, an `if` whose then branch cannot infer `T` probes its
/// else branch before the real then check. That probe must not lend the
/// then branch's narrowing of `s` to the real else check
/// (a review finding).
fn dead_else_program(otherwise: &str) -> String {
    format!(
        "fn empty<T>() -> T | null:\n  null\n\nfn f(start: str | null) -> str | null:\n  let s: str | null = start\n  if false:\n    t = if s is str: empty() else: {otherwise}\n    return t\n  null\n\nfn main[log]():\n  if f(\"A\") is null:\n    print(\"none\")\n"
    )
}

#[test]
fn an_else_probe_never_lends_the_then_branch_narrowing() {
    let (out, _) = check("dead-else-ok", &dead_else_program("\"x\".trim()"), Duration::from_secs(20));
    assert!(out.status.success(), "the control must check: {}", text(&out.stderr));
    let (out, _) = check("dead-else", &dead_else_program("s.trim()"), Duration::from_secs(20));
    assert!(!out.status.success(), "`s.trim()` on null was accepted");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("dead-else.lsc:7:"), "the error must be on the `s.trim()` line: {stderr}");
}

/// A closure body checked again with a wider input range. The first check
/// probes `[0].map(v => x)` as `List<int in 0..5>`; the second, with `x`
/// in `0..100`, must not reuse that range for its overflow proof
/// (a review finding).
fn wider_closure_program(factor: &str) -> String {
    format!(
        "fn main[log]():\n  f = x => [0].map(v => x).map(w => w * {factor})\n  xs: List<int in 0..5> = [1]\n  a = xs.map(f)\n  ys: List<int in 0..100> = [100]\n  b = ys.map(f)\n  print(b.length().text())\n"
    )
}

#[test]
fn a_wider_closure_check_never_reuses_a_narrower_range() {
    // 100 * 10^16 fits in 64 bits; 100 * 10^17 does not.
    let (out, _) =
        check("wider-closure-ok", &wider_closure_program("10000000000000000"), Duration::from_secs(20));
    assert!(out.status.success(), "the control must check: {}", text(&out.stderr));
    let (out, _) =
        check("wider-closure", &wider_closure_program("100000000000000000"), Duration::from_secs(20));
    assert!(!out.status.success(), "an overflowing `*` was proven safe");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("wider-closure.lsc:2:"), "the error must be on the closure's line: {stderr}");
    assert!(stderr.contains("overflow"), "the error must be the overflow proof: {stderr}");
}

/// An `if` whose then probe and real then check differ in block context:
/// the then probe (no context) cannot infer `empty()`'s `T`, the else
/// branch gives `String`, and the real then check runs with that context.
/// The then branch's 40-call chain is probed once in the same state as its
/// real check, so it reuses those types; the else probe still sees `s`
/// narrowed to `null` (an audit finding).
fn context_then_program(otherwise: &str) -> String {
    format!(
        "fn empty<T>() -> T | null:\n  null\n\nfn f[log](start: str | null) -> str | null:\n  let s: str | null = start\n  t = if s is str:\n    print({})\n    empty()\n  else: {otherwise}\n  t\n\nfn main[log]():\n  if f(\"A\") is null:\n    print(\"none\")\n",
        replace_chain(40)
    )
}

#[test]
fn a_then_branch_checked_in_a_new_context_reuses_its_probe_and_still_refuses() {
    let (out, _) = check("context-then-ok", &context_then_program("\"x\".trim()"), Duration::from_secs(20));
    assert!(out.status.success(), "the control must check: {}", text(&out.stderr));
    let (out, _) = check("context-then", &context_then_program("s.trim()"), Duration::from_secs(20));
    assert!(!out.status.success(), "`s.trim()` on null was accepted");
    let stderr = text(&out.stderr);
    // The else probe fails on `s.trim()`, so no context reaches the real
    // then check, and `empty()` is the first error.
    assert!(stderr.contains("context-then.lsc:8:"), "the error must be on the `empty()` line: {stderr}");
    assert!(stderr.contains("cannot infer `T`"), "the error must be the inference failure: {stderr}");
    // An else probe that borrowed the then branch's narrowing of `s` would
    // let `empty()` check, and the error would move to `s.trim()`, line 9.
    assert!(!stderr.contains("context-then.lsc:9:"), "no error may name the `s.trim()` line: {stderr}");
}

/// A program that builds `x` into `n` nested `Box`es with `build`, then
/// reads the `int` back out.
fn box_program(n: usize, build: &str) -> String {
    format!(
        "struct Box<T>:\n  value: T\n\nfn wrap<T>(x: T) -> Box<T>:\n  Box(value: x)\n\nfn main[log]():\n  let x = 1\n  let b = {build}\n  print(b{})\n",
        ".value".repeat(n)
    )
}

#[test]
fn a_chain_of_32_generic_free_function_calls_checks_quickly() {
    // `x.wrap()` checked its receiver three times: once
    // to find the method, once in `infer` to learn `T`, and once for real.
    // Only the first was memoized, so the chain cost 3^n: 12 calls took
    // 5 s, and 14 ran for more than a minute.
    let source = box_program(32, &format!("x{}", ".wrap()".repeat(32)));
    let (out, took) = check("generic-chain", &source, Duration::from_secs(20));
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert!(took < Duration::from_secs(5), "32 chained generic calls took {took:?}");
    // The same with a second argument, which `infer` probes after the
    // receiver it reuses.
    let source = format!(
        "fn pick<T>(a: T, b: T) -> T:\n  b\n\nfn main[log]():\n  let x = 1\n  print(x{})\n",
        ".pick(2)".repeat(32)
    );
    let (out, took) = check("generic-chain-pick", &source, Duration::from_secs(20));
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert!(took < Duration::from_secs(5), "32 chained `pick` calls took {took:?}");
}

#[test]
fn nested_generic_calls_and_struct_literals_check_quickly() {
    // `wrap(wrap(x))` and `Box(value: Box(value: x))` were probed in `infer`
    // and then checked for real at each level, so 32 levels of either ran
    // for more than 2 minutes.
    for (name, build) in [
        ("nested-calls", format!("{}x{}", "wrap(".repeat(32), ")".repeat(32))),
        ("nested-literals", format!("{}x{}", "Box(value: ".repeat(32), ")".repeat(32))),
    ] {
        let (out, took) = check(name, &box_program(32, &build), Duration::from_secs(20));
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
        assert!(took < Duration::from_secs(5), "{name} took {took:?}");
    }
}

/// `pick`'s first argument cannot infer `T` in `infer`'s first round, and
/// its then branch runs `assign`. That round goes on to `s.trim()` without
/// the assignment, so it must leave source order there: a probe of `s` in
/// the real check's epoch would lend it `String`.
fn skipped_argument_program(assign: &str) -> String {
    format!(
        "fn empty<T>() -> T | null:\n  null\n\nfn pick<T>(a: T | null, b: T) -> T:\n  b\n\nfn f(c: bool, start: str | null) -> int:\n  let s: str | null = start\n  if s is str:\n    t = pick(if c:\n      {assign}\n      empty()\n    else: empty(), s.trim())\n    return t.length()\n  0\n\nfn main[log]():\n  print(f(true, \"A\").text())\n"
    )
}

#[test]
fn an_argument_infer_skips_never_lends_a_receiver_type() {
    let (out, _) = check("skipped-ok", &skipped_argument_program("k = 1"), Duration::from_secs(20));
    assert!(out.status.success(), "the control must check: {}", text(&out.stderr));
    let (out, _) = check("skipped", &skipped_argument_program("now s = null"), Duration::from_secs(20));
    assert!(!out.status.success(), "`s.trim()` on str | null was accepted");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("skipped.lsc:13:"), "the error must be on the `s.trim()` line: {stderr}");
}

/// A method call whose receiver runs `assign` on its then branch. `infer`
/// reuses the receiver's probe, which leaves the assignment out, so it
/// must leave source order before it probes `s.trim()`.
fn reused_receiver_program(assign: &str) -> String {
    format!(
        "fn pick<T>(a: T, b: T) -> T:\n  b\n\nfn f(c: bool, n: int, start: str | null) -> int:\n  let s: str | null = start\n  if s is str:\n    t = (if c:\n      {assign}\n      n\n    else: n).pick(s.trim().length())\n    return t\n  0\n\nfn main[log]():\n  print(f(true, 1, \"A\").text())\n"
    )
}

#[test]
fn a_reused_receiver_probe_never_lends_a_later_argument_its_state() {
    let (out, _) = check("reused-ok", &reused_receiver_program("k = 1"), Duration::from_secs(20));
    assert!(out.status.success(), "the control must check: {}", text(&out.stderr));
    let (out, _) = check("reused", &reused_receiver_program("now s = null"), Duration::from_secs(20));
    assert!(!out.status.success(), "`s.trim()` on str | null was accepted");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("reused.lsc:10:"), "the error must be on the `s.trim()` line: {stderr}");
}
