//! N3 byte buffers: ten million `push` calls in a release build under a
//! 64 MiB memory budget. The time is reported, not asserted, as in L1. And
//! the sources that `append` and `setBytes` copy, released in that budget.
#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

const PUSHES: &str = r#"
fn main[clock, log]():
  started = clock.nowMs()
  mut b = Bytes.withCapacity(0)
  let i = 0
  while i < 10000000:
    now b.push(i.to(uint8, wrap))
    now i = i + 1
  push_ms = clock.nowMs().sub(started, checked) ?: -1
  print("length=" + b.length().text())
  print("last=" + (b.get(9999999) ?: 0).text())
  print("push_ms=" + push_ms.text())
"#;

#[test]
fn ten_million_pushes_under_a_64_mib_budget() {
    let directory =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("n3-bytes-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("pushes.lsc");
    let exe = directory.join("pushes");
    std::fs::write(&source, PUSHES).unwrap();
    let build = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--memory", "64_mib"])
        .arg(&source)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(&exe).output().unwrap();
    assert!(run.status.success(), "{:?}\n{}", run.status, String::from_utf8_lossy(&run.stderr));
    let output = String::from_utf8(run.stdout).unwrap();
    let metrics: Vec<_> = output.lines().collect();
    assert_eq!(metrics.len(), 3, "{output}");
    assert_eq!(metrics[0], "length=10000000");
    assert_eq!(metrics[1], "last=127");
    let push_ms: i64 = metrics[2].strip_prefix("push_ms=").unwrap().parse().unwrap();
    eprintln!("Bytes: 10000000 pushes in {push_ms} ms under a 64 MiB budget");
}

/// `append`'s and `setBytes`'s source is released when a
/// later argument returns or leaves a loop, and when it is a new value.
/// tests/compiler_lsc2_n9/frees-bytes-sources.lsc copies 100,000-byte
/// sources 2,000 times a loop, so a leak passes the 64 MiB budget.
#[test]
fn bytes_sources_are_released_under_a_64_mib_budget() {
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/compiler_lsc2_n9/frees-bytes-sources.lsc");
    let directory =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("n3-bytes-sources-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let exe = directory.join("sources");
    let build = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--memory", "64_mib"])
        .arg(&source)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(&exe).output().unwrap();
    assert!(run.status.success(), "{:?}\n{}", run.status, String::from_utf8_lossy(&run.stderr));
    let expected: String = std::fs::read_to_string(&source)
        .unwrap()
        .lines()
        .filter_map(|line| comments::directive(line, " expect: "))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(String::from_utf8_lossy(&run.stdout), expected);
}
