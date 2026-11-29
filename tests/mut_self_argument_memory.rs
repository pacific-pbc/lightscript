//! A `mut self` method that gets a field of its receiver as a
//! plain argument, as in `now s.shrink(s.items, 7)`, keeps that argument
//! owned for the call, and releases it after. Before, the argument was lent,
//! and the method's `now self.items = ...` freed the list that it then read.
//! tests/programs/mut-self-argument-alias.lsc checks the answers. This
//! program runs 200,000 such calls of each method in an 8 MiB heap, so an
//! argument that is retained and never released runs the heap out, and one
//! that is read after it is freed gives a wrong total or a `bad` line.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::fs::File;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

/// Each round adds 6 for `shrink` (`items[7]`) and checks the String that
/// `rename` returns, so the program prints six times the rounds.
const CALLS: &str = r#"struct S:
  mut items: List<int>

  fn shrink(mut self, items: List<int>, k: int) -> int:
    now self.items = [5, k]
    other = [101, 102, 103, 104, 105, 106, 107, 108]
    if other.length() != 8: return -2
    items.get(k) ?: -1

struct Named:
  mut name: str

  fn rename(mut self, old: str, i: int) -> str:
    now self.name = "name " + i.text()
    old

fn main[log]():
  mut s = S(items: [3, 1])
  mut n = Named(name: "start")
  let total = 0
  let i = 0
  while i < 200000:
    now s.items = [3, 1, 4, 1, 5, 9, 2, 6, i]
    now total = total.add(now s.shrink(s.items, 7), saturate)
    old = now n.rename(n.name, i)
    if i > 0 and old != "name " + (i - 1).text(): _ <= log.out("bad " + old)
    now i = i.add(1, saturate)
  _ <= log.out(total)
"#;

/// The right build runs in under a second on a build host.
const LIMIT: Duration = Duration::from_secs(60);

fn lsc() -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command.env("LSC_DIAGNOSTICS_LOG", "off").env("LSC_RUN_CACHE", "off").env_remove("LSC_RUN_CACHE_LOG");
    command
}

fn directory() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mut_self_argument_memory")
}

fn build() -> PathBuf {
    let directory = directory();
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("main.lsc");
    std::fs::write(&file, CALLS).unwrap();
    let executable = directory.join("main");
    let built =
        lsc().args(["build", "--memory", "8_mib"]).arg(&file).arg("-o").arg(&executable).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    executable
}

#[test]
fn a_mut_self_call_owns_and_releases_a_field_argument_in_8mb() {
    // Files, not pipes: a program that writes a line per round would fill a
    // pipe and block.
    let (out, err) = (directory().join("out.txt"), directory().join("err.txt"));
    let mut child = Command::new(build())
        .stdout(File::create(&out).unwrap())
        .stderr(File::create(&err).unwrap())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > LIMIT {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the calls ran past {LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let stderr = std::fs::read_to_string(&err).unwrap();
    assert!(status.success(), "{status:?}: {stderr}");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "1200000\n");
    assert_eq!(stderr, "");
}
