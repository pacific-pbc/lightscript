//! Spread and rest: the copies they make are reclaimed.
//! The programs' output is in tests/programs/list-spread.lsc,
//! rest-params.lsc, struct-spread.lsc, struct-spread-order.lsc and
//! list-rest-pattern.lsc.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

#[test]
fn spreads_and_rest_bindings_are_reclaimed_under_a_small_budget() {
    // 2,000 rounds under a 2 KiB heap budget: a leaked copy would exhaust it.
    let source = r#"
fn tail(xs: List<str>) -> List<str>:
  if [head, ...rest] := xs: return rest
  return []

fn count(...xs: List<str>) -> int: xs.length()

struct Tagged:
  mut n: int
  mut tags: List<str>

fn renew(mut t: Tagged) -> int:
  now t.tags = ["fresh"]
  return 1

fn main[log]():
  names = ["alpha", "beta", "gamma", "delta"]
  rows = [["x", "y"], ["z"]]
  let i = 0
  let total = 0
  while i < 2000:
    now i = i + 1
    if [a, ...rest] := names: now total = total.add(rest.length(), wrap)
    if [r, ...more] := rows: now total = total.add(more.length(), wrap)
    if [n1, n2, n3, n4, n5, ...none] := names: now total = total.add(100, wrap)
    xs = [...names, ...tail(names)]
    now total = total.add(xs.length(), wrap)
    now total = total.add(count("a", ...names), wrap)
    // The spread reads `t.tags` before `renew` replaces it.
    let mut t = Tagged(n: 0, tags: ["a", "b"])
    u = Tagged(...t, n: renew(mut t))
    now total = total.add(u.tags.length(), wrap)
  print(total)
"#;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("spread-rest-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("reclaimed.lsc");
    std::fs::write(&program, source).unwrap();
    let executable = dir.join("reclaimed");
    let build = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(&program)
        .arg("-o")
        .arg(&executable)
        .args(["--memory", "2_kib"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(&executable).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    // Each round: 3 + 1 + 0 + 7 + 5 + 2.
    assert_eq!(String::from_utf8_lossy(&run.stdout), "36000\n");
}
