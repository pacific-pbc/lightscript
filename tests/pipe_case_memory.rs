//! A pipe-case `| ==` or `| !=` on a structured, tuple or
//! Bytes subject compares as the binary `==` does, and owns its operands as
//! the binary `==` does: the subject is never released, and a right side
//! that the case evaluated is released after the compare. A leak or a double
//! release prints the same answers as the right code, so
//! tests/programs/pipe-case-structural-compare.lsc misses both. This program
//! runs 1,200,000 compares in an 8 MiB heap: a leaked right side runs the
//! heap out, and a released subject crashes the program or makes it spin,
//! so the run has a time limit.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::fs::File;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

/// Each round runs every compare once, and each compare matches, so the
/// program prints six times the rounds. The right sides carry padding, so
/// a leak of any one of them outgrows 8 MiB.
const COMPARES: &str = r#"struct Named:
  name: str
  tags: List<str>

struct Circle:
  r: int

struct Square:
  side: int

fn named(n: Named, i: int) -> int:
  if n:
    | != Named(name: "n" + i.text(), tags: ["a", "padding for the tag " + i.text()]): 2
    | == Named(name: "n" + i.text(), tags: ["a", "padding for the tag " + i.text()]): 1
    | else: 0

fn list(xs: List<str>, i: int) -> int:
  if xs:
    | == ["a", "padding for the tag " + i.text()]: 1
    | else: 0

fn map(m: Map<str, List<int>>, other: Map<str, List<int>>) -> int:
  if m:
    | == other: 1
    | else: 0

fn shape(s: Circle | Square, i: int) -> int:
  if s:
    | == Circle(r: i): 1
    | else: 0

fn pair(p: (str, int), i: int) -> int:
  if p:
    | == ("padding for the pair " + i.text(), i): 1
    | else: 0

fn bytes(b: Bytes, i: int) -> int:
  if b:
    | == ("padding for the bytes " + i.text()).bytes(): 1
    | else: 0

fn main[log]():
  let total = 0
  let i = 0
  while i < 200000:
    n = Named(name: "n" + i.text(), tags: ["a", "padding for the tag " + i.text()])
    now total = total.add(named(n, i), saturate)
    now total = total.add(list(n.tags, i), saturate)
    mut m = Map<str, List<int>>()
    now m["k" + i.text()] = [i, i]
    mut o = Map<str, List<int>>()
    now o["k" + i.text()] = [i, i]
    now total = total.add(map(m, o), saturate)
    now total = total.add(shape(Circle(r: i), i), saturate)
    now total = total.add(pair(("padding for the pair " + i.text(), i), i), saturate)
    now total = total.add(bytes(("padding for the bytes " + i.text()).bytes(), i), saturate)
    if n.name != "n" + i.text() or n.tags.length() != 2: _ <= log.out("subject changed at " + i.text())
    now i = i.add(1, saturate)
  _ <= log.out(total)
"#;

/// The right build runs in under a second on a build host; a spin runs until killed.
const LIMIT: Duration = Duration::from_secs(60);

fn lsc() -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command.env("LSC_DIAGNOSTICS_LOG", "off").env("LSC_RUN_CACHE", "off").env_remove("LSC_RUN_CACHE_LOG");
    command
}

fn directory() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pipe_case_memory")
}

fn build() -> PathBuf {
    let directory = directory();
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("main.lsc");
    std::fs::write(&file, COMPARES).unwrap();
    let executable = directory.join("main");
    let built =
        lsc().args(["build", "--memory", "8_mib"]).arg(&file).arg("-o").arg(&executable).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    executable
}

#[test]
fn pipe_case_compares_neither_leak_nor_release_the_subject_in_8mb() {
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
            panic!("the compares ran past {LIMIT:?}: a released subject can make the program spin");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let stderr = std::fs::read_to_string(&err).unwrap();
    assert!(status.success(), "{status:?}: {stderr}");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "1200000\n");
    assert_eq!(stderr, "");
}
