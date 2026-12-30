//! A close on the task's worker never spins on the lock table's guard.
//!
//! runtime/files.lsc runs a reading handle's close, and an open's close of
//! a descriptor it does not keep, on the task's worker. Each goes through
//! runtime/io.lsc's lock table, whose guard is a spin lock another thread
//! holds across close(2): on a slow or stalled file system, for as long as
//! that close takes. So on the worker a close only tries the guard
//! (`lsc.io.try_close`, `lsc.io.try_close_result`), and hands itself to an
//! I/O thread where the guard is taken (`closeQuickly`, `closeWaited`,
//! `closeKept` and `closeLeft`).
//!
//! The test builds its program with an lsc home whose runtime/io.lsc, in
//! each close it makes through `lsc.io.close_result` (`closeResult`), takes
//! the guard, writes one byte to the file it closes, and holds the guard for
//! 400 ms, as a slow close(2) would: a writing handle's close, on an I/O
//! thread. On one CPU worker, each kind of worker close runs on its own,
//! each while a fresh holder holds the guard, once the program sees the
//! holder's byte:
//!
//! 1. a reading handle's plain close (`release`);
//! 2. a reading handle's waited close (`closeWaited`), whose result must be
//!    null;
//! 3. `fs.open` of a folder, whose descriptor `openWork` does not keep;
//! 4. `d.open` of a folder in a held folder, whose descriptor `atWork` does
//!    not keep.
//!
//! In each, a ticking task on the same worker must keep ticking: a worker
//! that spun on the guard in that close would run nothing else until the
//! guard was let go. Each descriptor must be closed once: the process's
//! descriptors after are the ones before, and a sentinel handle opened
//! first still reads its file, so no close fell on a descriptor number
//! reused by another file.
#![cfg(target_os = "linux")]

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use shared_lsc::cpu_limit;

const PROGRAM: &str = r#"// The guard holder: a writing handle's close, on an I/O thread, which the
// test's `closeResult` makes hold the guard 400 ms, first writing one byte
// to the file it closes, so the size says the guard is held.
fn holder[fs](path: str) -> int:
  file <= fs.open(path, write: true, create: true)
  if file is FileHandle:
    f = file
    now f.close()
    return 1
  0

fn ticker[clock](until_ms: int) -> int:
  let ticks = 0
  while clock.monoMs() < until_ms:
    await clock.sleepMs(5)
    now ticks = ticks.add(1, saturate)
  ticks

fn descriptors[fs.read]() -> str:
  names <= fs.list("/proc/self/fd")
  if names is IoError: return "unlisted"
  mut out: List<str> = []
  for name in names:
    led <= fs.readLink("/proc/self/fd/" + name)
    // The listing's own descriptor is another number each time.
    if led is str and not led.endsWith("/fd"): now out.push(name + "=" + led)
  out.join(" ")

// One worker close, `kind`, made while a fresh holder holds the guard:
// 0 a plain close, 1 a waited close, 2 `fs.open` of a folder, 3 `d.open`
// of a folder in a held folder. Its line: the kind, what the close gave,
// whether the holder closed, and the ticks of a ticker on the same worker
// from the guard's taking until 250 ms after.
fn guarded[fs, clock, task](dir: str, kind: int) -> str:
  mark = dir + "/w" + kind.text()
  hold = task holder(mark)
  let waits = 0
  while waits < 2000:
    info <= fs.info(mark)
    if info is FileInfo:
      if info.size == 1: break
    await clock.sleepMs(1)
    now waits = waits + 1
  if waits >= 2000:
    _ <= hold
    return f'${kind} the guard was never taken'
  tick = task ticker(clock.monoMs() + 250)
  let gave = "none"
  if kind == 0:
    plain <= fs.open(dir + "/a", noFollow: false)
    if plain is FileHandle:
      p = plain
      now p.close()
      now gave = "closed"
  elif kind == 1:
    waited <= fs.open(dir + "/b", noFollow: false)
    if waited is FileHandle:
      w = waited
      closed <= now w.close()
      now gave = if closed is null: "null" else: "error"
  elif kind == 2:
    folder <= fs.open(dir + "/sub", noFollow: false)
    now gave = if folder is IoError: "refused" else: "opened"
  else:
    held <= fs.openDir(dir, write: false)
    if held is DirHandle:
      d = held
      inner <= d.open("sub")
      now gave = if inner is IoError: "refused" else: "opened"
      now d.close()
  ticks <= tick
  held_closes <= hold
  f'${kind} ${gave} holder ${held_closes} ticks ${ticks}'

fn main[fs, clock, log, task]() -> null | IoError:
  dir <= fs.makeTempDir("lsc-close-guard-")
  if dir is IoError: return dir
  await fs.writeText(dir + "/a", "a")!
  await fs.writeText(dir + "/b", "b")!
  await fs.writeText(dir + "/s", "sentinel")!
  _ <= fs.makeDir(dir + "/sub", mode: 0o700)
  sentinel <= fs.open(dir + "/s", noFollow: false)
  if sentinel is IoError: return sentinel
  // A first sleep makes the scheduler's epoll descriptor, which stays.
  await clock.sleepMs(1)
  before <= descriptors()
  let kind = 0
  while kind < 4:
    line <= guarded(dir, kind)
    log(line)
    now kind = kind + 1
  await clock.sleepMs(20)
  after <= descriptors()
  s = sentinel
  read <= s.readAt(0, 8)
  text = if read is Bytes: read.textLossy() else: "unreadable"
  now s.close()
  _ <= fs.removeTree(dir)
  log(f'same ${before == after} sentinel ${text}')
  log(f'before ${before}')
  log(f'after ${after}')
  null
"#;

/// `closeResult` in the test's copy of runtime/io.lsc, which a writing
/// handle's close on an I/O thread makes (runtime/files.lsc, `closeWork`):
/// the guard taken, one byte written to the file being closed (the
/// program's sign that the guard is held), then the guard held 400 ms by
/// CLOCK_MONOTONIC before the close. A waited close handed to an I/O
/// thread (case 1) goes through it too: its byte goes nowhere, since that
/// descriptor only reads, and it holds the guard after the case's ticker.
const SLOW_CLOSE: &str = "fn closeResult(fd: int32, device: uint64, inode: uint64) -> int:
  lock(lockGuard())
  mark = rt.scratch(uint8, 1)
  mark.store(uint8, 33)
  _ = systemWrite(fd, mark, 1)
  time = rt.scratch(uint64, 2)
  systemClock(1, time)
  first = time.load(int).mul(1000000000, wrap).add(time.offset(8).load(int), wrap)
  while true:
    systemClock(1, time)
    at_ns = time.load(int).mul(1000000000, wrap).add(time.offset(8).load(int), wrap)
    if at_ns.sub(first, wrap) >= 400000000: break
";

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("runtime-worker-close-guard")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// lsc at `bin/lsc` in a home under `directory` (`runtime_home`,
/// tests/support/patched_runtime.rs) whose runtime/ is a copy of this
/// checkout's, with `closeResult` holding the guard (`SLOW_CLOSE`).
fn compiler(directory: &Path) -> PathBuf {
    patched_runtime::runtime_home(&directory.join("home"), |runtime| {
        let io = runtime.join("io.lsc");
        let text = std::fs::read_to_string(&io).unwrap();
        let from = "fn closeResult(fd: int32, device: uint64, inode: uint64) -> int:\n  lock(lockGuard())\n";
        assert_eq!(text.matches(from).count(), 1, "io.lsc has no single closeResult");
        std::fs::write(&io, text.replacen(from, SLOW_CLOSE, 1)).unwrap();
    })
}

#[test]
fn a_close_on_the_worker_waits_for_the_guard_on_an_io_thread() {
    let directory = scratch("guard");
    let compiler = compiler(&directory);
    let source = directory.join("main.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let program = directory.join("main");
    let mut build = Command::new(&compiler);
    build
        .current_dir(&directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .args(["build"])
        .arg(&source)
        .arg("-o")
        .arg(&program);
    let built = cpu_limit::run(&mut build, Duration::from_secs(600)).unwrap();
    assert!(built.status.success(), "build: {}", String::from_utf8_lossy(&built.stderr));
    let mut run = Command::new(&program);
    run.current_dir(&directory).env("LSC_CPU_WORKERS", "1").env("TMPDIR", "/tmp").stdin(Stdio::null());
    let ran = cpu_limit::run(&mut run, Duration::from_secs(60)).unwrap();
    let out = String::from_utf8_lossy(&ran.stdout).into_owned();
    assert!(ran.status.success(), "{out}{}", String::from_utf8_lossy(&ran.stderr));
    let lines: Vec<&str> = out.lines().collect();
    // Each case runs while a fresh holder holds the guard, from the
    // program's sight of it (the byte its `closeResult` writes) until about
    // 400 ms later; the ticker runs 250 ms of that, every 5 ms. A worker
    // that spun on the guard in that case's close would run no tick until
    // the guard was let go, after the ticker's end: one tick at most.
    let expected = ["0 closed", "1 null", "2 refused", "3 refused"];
    for (at, start) in expected.iter().enumerate() {
        let line = lines.get(at).copied().unwrap_or("");
        let rest = line.strip_prefix(start).unwrap_or_else(|| panic!("case {at}: {line}\n{out}"));
        let ticks: u64 = rest
            .strip_prefix(" holder 1 ticks ")
            .unwrap_or_else(|| panic!("case {at}: {line}\n{out}"))
            .parse()
            .unwrap();
        assert!(ticks >= 10, "case {at}: {line}: the worker spun on the lock table's guard?\n{out}");
    }
    assert_eq!(lines.get(4).copied(), Some("same true sentinel sentinel"), "{out}");
}
