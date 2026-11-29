//! Tasks of one process that race to create one new file each succeed:
//! `fs.writeText`, `fs.appendText` and `fs.open(path, create: true)` never
//! give `not found` because another task made the name a moment before.
//! macOS's openat with O_CREAT and no O_EXCL gave ENOENT to one of two
//! creates of one new name that raced, where Linux's kernel looks the name
//! up again itself; runtime/darwin.lsc's `lsc_sys_openat` now tries such a
//! create again (docs/file-handle.md, "Creates that race"). An earlier fix covered
//! `fs.lock` alone (tests/file_lock.rs,
//! `tasks_racing_for_a_new_lock_file_exclude_each_other`).
//!
//! Our CI runs Linux only, where these passed before the fix too. On a
//! Mac each failed before it, when run by hand.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

use std::path::{Path, PathBuf};
use std::process::Command;

fn fresh() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "lsc-create-race-{}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    std::fs::create_dir(&path).unwrap();
    path
}

fn build(dir: &Path) -> PathBuf {
    let src = dir.join("race.lsc");
    let exe = dir.join("race");
    std::fs::write(&src, RACE_PROBE).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    exe
}

/// Runs the probe's `op` in a fresh folder: "okay", or the first round
/// that failed.
fn race(op: &str) -> String {
    let dir = fresh();
    let exe = build(&dir);
    let work = dir.join("work");
    std::fs::create_dir(&work).unwrap();
    let out = Command::new(exe).arg(op).arg(&work).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    std::fs::remove_dir_all(dir).unwrap();
    String::from_utf8(out.stdout).unwrap()
}

/// runtime/io.lsc's `writeTextOpen`: O_CREAT|O_TRUNC.
#[test]
fn tasks_racing_to_write_a_new_file_each_write_it() {
    assert_eq!(race("write"), "okay\n");
}

/// runtime/io.lsc's `openForWrite`: O_CREAT|O_APPEND. Every task's byte
/// lands.
#[test]
fn tasks_racing_to_append_to_a_new_file_each_append() {
    assert_eq!(race("append"), "okay\n");
}

/// runtime/files.lsc's `openWork`: O_RDWR|O_CREAT, under `fs.under`.
#[test]
fn tasks_racing_to_open_a_new_file_with_create_each_open_it() {
    assert_eq!(race("open"), "okay\n");
}

/// `race <op> <folder>`: in each of 20 rounds, 4 tasks, started as explicit
/// task statements (a `.map(p => task f(p))` never raced the opens),
/// create one new file in the folder with `op`; prints "okay", or the first
/// round where a task failed or the file holds the wrong bytes.
const RACE_PROBE: &str = concat!(
    r#"fn create[fs](op: str, dir: str, path: str) -> null | IoError:
  if op == "write": return fs.writeText(path, "x").await
  if op == "append": return fs.appendText(path, "x").await
  return openNew[fs.under(dir)](path).await

// Under a narrowing, as a narrowed program opens: its walk to the folder
// first gives the tasks time to meet at the create. Without one, the open
// ends before the next task starts, and it never raced (0 of 10 runs
// failed on the Mac before the fix, where under one 10 of 10 did).
fn openNew[fs](path: str) -> null | IoError:
  got <= fs.open(path, write: true, create: true)
  f = got!
  now f.close()
  null

fn main[args, fs, task]():
  a = args.list()
  if a.length() < 2: return
  op = a[0]
  dir = a[1]
  let want = ""
  if op == "write": now want = "x"
  if op == "append": now want = "xxxx"
  let round = 0
  while round < 20:
    path = dir + f'/race-${round}'
    t1 = task create(op, dir, path)
    t2 = task create(op, dir, path)
    t3 = task create(op, dir, path)
    t4 = task create(op, dir, path)
    r1 <= t1
    r2 <= t2
    r3 <= t3
    r4 <= t4
    for r in [r1, r2, r3, r4]:
      if r is IoError: return print(f'round ${round}: ${kindOf(r)}: ${r.message}')
    text <= fs.readTextStrict(path)
    if text is IoError: return print(f'round ${round}: read: ${text.message}')
    if text != want: return print(f'round ${round}: the file holds "${text}"')
    now round = round + 1
  print("okay")
"#,
    kind_of!()
);
