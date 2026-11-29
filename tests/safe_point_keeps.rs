//! lsc2's loop safe point keeps every register a value may be in
//! (the in-place and registers design, step 1): its call goes through a stub of the function's own that saves
//! the registers a call may change (codegen's `Call.keeps`), so the
//! allocator gives a loop's values those registers too. Here four tasks
//! each run loops of ten live values on one CPU worker, so the scheduler
//! preempts each at its safe points every 10 ms tick while the others
//! wait, and each task's answer must equal the one `main` computes alone.
//! A stub that restored two registers swapped gave a wrong answer here
//! (Nov 13, prototype), so this test sees a lost register.
//!
//! The program builds three ways: with the allocator, whose values are in
//! registers a call changes; with `--regalloc off`, whose values are in
//! slots, some of them below the stack pointer past `Enter.kept`, where
//! the stub's pushes go; and as a dev build of both.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Runs `cmd` and fails after 300 seconds.
fn run(mut cmd: Command) -> Output {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(300)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 300 seconds");
        }
    }
}

const SOURCE: &str = r#"fn mix(seed: int, n: int in 0..100000000) -> int:
  let a = seed
  let b = 2
  let c = 3
  let d = 4
  let e = 5
  let f = 6
  let g = 7
  let h = 8
  let i = 0
  while i < n:
    now a = a.bitXor(i)
    now b = b.bitXor(a).add(1, wrap)
    now c = c.bitXor(b).add(3, wrap)
    now d = d.bitXor(c).add(5, wrap)
    now e = e.bitXor(d).add(7, wrap)
    now f = f.bitXor(e).add(11, wrap)
    now g = g.bitXor(f).add(13, wrap)
    now h = h.bitXor(g).add(17, wrap)
    now i = i + 1
  a.bitXor(b).bitXor(c).bitXor(d).bitXor(e).bitXor(f).bitXor(g).bitXor(h)

fn main[task, log]():
  let expected = 0
  let k = 0
  while k < 4:
    now expected = expected.bitXor(mix(k, 30000000))
    now k = k + 1
  let got = 0
  tasks.all:
    h0 = task mix(0, 30000000)
    h1 = task mix(1, 30000000)
    h2 = task mix(2, 30000000)
    h3 = task mix(3, 30000000)
    v0 <= h0
    v1 <= h1
    v2 <= h2
    v3 <= h3
    now got = v0.bitXor(v1).bitXor(v2).bitXor(v3)
  _ <= log.out(f'same=${expected == got}')
"#;

fn build_and_run(dir: &std::path::Path, name: &str, flags: &[&str]) {
    let src = dir.join("keeps.lsc");
    std::fs::write(&src, SOURCE).unwrap();
    let exe = dir.join(name);
    let mut args: Vec<&str> = vec!["build"];
    args.extend_from_slice(flags);
    args.extend_from_slice(&[src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    let built = Command::new(lsc_test_compiler::path()).args(&args).output().unwrap();
    assert!(built.status.success(), "{name}: build: {}", text(&built.stderr));
    let mut cmd = Command::new(&exe);
    cmd.env("LSC_CPU_WORKERS", "1");
    let out = run(cmd);
    assert!(out.status.success(), "{name}: {:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), "same=true\n", "{name}");
}

/// Two tasks on one CPU worker each spin a loop that makes no call, and
/// say when they started and when they finished. Where the loop's safe
/// point preempts them (since its call runs out of line, from a stub
/// after the function), the worker switches between them every tick, so
/// both start before either finishes, whichever the scheduler runs first.
/// Without preemption, one runs to its end before the other starts. The
/// same loops in `cpu.noYield:`, which has no safe points, show the check
/// sees the difference.
const PREEMPT_SOURCE: &str = r#"struct Span:
  start: int
  end: int
  sum: int

fn spin[clock](n: int, seed: int) -> Span:
  start = clock.monoMs()
  let a = seed
  let i = 0
  while i < n:
    now a = a.bitXor(i).add(1, wrap)
    now i = i + 1
  Span(start: start, end: clock.monoMs(), sum: a)

fn spinHeld[clock, cpu.noYield](n: int, seed: int) -> Span:
  start = clock.monoMs()
  let a = seed
  cpu.noYield:
    let i = 0
    while i < n:
      now a = a.bitXor(i).add(1, wrap)
      now i = i + 1
  Span(start: start, end: clock.monoMs(), sum: a)

fn overlap(x: Span, y: Span) -> bool:
  later_start = if x.start > y.start: x.start else: y.start
  earlier_end = if x.end < y.end: x.end else: y.end
  later_start < earlier_end

fn main[task, clock, cpu, log]():
  let free = false
  tasks.all:
    h0 = task spin(400000000, 1)
    h1 = task spin(400000000, 2)
    s0 <= h0
    s1 <= h1
    now free = overlap(s0, s1)
  let held = false
  tasks.all:
    g0 = task spinHeld(400000000, 1)
    g1 = task spinHeld(400000000, 2)
    t0 <= g0
    t1 <= g1
    now held = overlap(t0, t1)
  _ <= log.out(f'preempted=${free} held=${held}')
"#;

/// The check of `PREEMPT_SOURCE`: built `flags` way, run on one CPU
/// worker.
fn build_and_check_preemption(dir: &std::path::Path, name: &str, flags: &[&str]) {
    let src = dir.join("preempt.lsc");
    std::fs::write(&src, PREEMPT_SOURCE).unwrap();
    let exe = dir.join(name);
    let mut args: Vec<&str> = vec!["build"];
    args.extend_from_slice(flags);
    args.extend_from_slice(&[src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    let built = Command::new(lsc_test_compiler::path()).args(&args).output().unwrap();
    assert!(built.status.success(), "{name}: build: {}", text(&built.stderr));
    let mut cmd = Command::new(&exe);
    cmd.env("LSC_CPU_WORKERS", "1");
    let out = run(cmd);
    assert!(out.status.success(), "{name}: {:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), "preempted=true held=false\n", "{name}");
}

#[test]
fn call_free_loops_are_preempted() {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("safe_point_preempt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    build_and_check_preemption(&dir, "on", &[]);
    build_and_check_preemption(&dir, "off", &["--regalloc", "off"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn preempted_loops_keep_their_values() {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("safe_point_keeps-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    build_and_run(&dir, "on", &[]);
    build_and_run(&dir, "off", &["--regalloc", "off"]);
    build_and_run(&dir, "dev", &["--dev"]);
    std::fs::remove_dir_all(&dir).unwrap();
}
