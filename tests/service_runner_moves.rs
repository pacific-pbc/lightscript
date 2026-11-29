//! The wake-joins-waker design's amendment for services (runtime/services.lsc,
//! `run` and `serviceCall`; runtime/tasks.lsc, `taskFollow`): a service's
//! runner follows a steady caller to its worker once five requests in a row
//! come from that one task, where the caller's worker has no ready tasks
//! queued. This rule never moves a caller to the runner, and callers in
//! turn leave the runner where it is. With `LSC_SCHEDULER_LOG=1` a run that moved a task writes
//! `lsc: wake moves=<n>`; a run that moved none writes no such line.
//! `LSC_RUNNER_MOVES=0` keeps every runner where it is.
//!
//! Each program first starts its service from a task while main spins, so
//! the runner starts on another worker and parks there (the shape of
//! a SQLite registry service, which made each call two cross-worker
//! wakes, about 20 µs).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Runs `cmd` and fails after 120 seconds.
fn run(mut cmd: Command) -> Output {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(120)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 120 seconds");
        }
    }
}

/// The count on the `lsc: wake moves=` line, or 0 without one.
fn moves(stderr: &str) -> u64 {
    stderr
        .lines()
        .find_map(|line| line.strip_prefix("lsc: wake moves="))
        .map(|n| n.parse().unwrap())
        .unwrap_or(0)
}

/// Builds `source` as `name` in a folder of its own, for dev.
fn build(name: &str, source: &str) -> (PathBuf, PathBuf) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("service_runner_moves-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let exe = dir.join(name);
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    (dir, exe)
}

/// Runs `exe` on 4 workers with the scheduler log and `env`; checks it
/// printed `want`, and gives its wake moves and standard error.
fn moves_of(exe: &PathBuf, env: &[(&str, &str)], want: &str) -> (u64, String) {
    let mut cmd = Command::new(exe);
    cmd.env("LSC_CPU_WORKERS", "4")
        .env("LSC_SCHEDULER_LOG", "1")
        .env_remove("LSC_MIGRATE_CHAOS")
        .env_remove("LSC_WAKE_JOINS_WAKER");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = run(cmd);
    let stderr = text(&out.stderr);
    assert!(out.status.success(), "{:?}: {stderr}", out.status);
    assert_eq!(text(&out.stdout), want, "{stderr}");
    (moves(&stderr), stderr)
}

const COMMON: &str = r#"service Sum:
  let total: int = 0

  fn add(n: int) -> int:
    now total = total.add(n, saturate)
    total

fn spin[clock](ms: int):
  start = clock.monoNs()
  while clock.monoNs() - start < ms.mul(1000000, saturate):
    pass

fn made() -> Sum:
  Sum()
"#;

/// One steady caller, main: 20,000 calls on a runner that started on
/// another worker. The runner joins main's worker within its first calls.
fn steady_source() -> String {
    format!(
        "{COMMON}{}",
        r#"
fn main[task, clock]():
  maker = task made()
  spin(30)
  s <= maker
  let i = 0
  let last = 0
  while i < 20000:
    now last <= s.add(1)
    now i = i + 1
  print(last)
"#
    )
}

#[test]
fn a_steady_callers_runner_joins_its_worker() {
    let (dir, exe) = build("steady", &steady_source());
    let (moved, stderr) = moves_of(&exe, &[], "20000\n");
    eprintln!("one steady caller: {moved} wake moves");
    assert!((1..=4).contains(&moved), "the runner moved {moved} times for one steady caller: {stderr}");
    // The switch off: no move.
    let (moved, stderr) = moves_of(&exe, &[("LSC_WAKE_JOINS_WAKER", "0")], "20000\n");
    assert_eq!(moved, 0, "a task moved with LSC_WAKE_JOINS_WAKER=0: {stderr}");
    // LSC_RUNNER_MOVES=0: the runner stays, other moves aside.
    let (moved, stderr) = moves_of(&exe, &[("LSC_RUNNER_MOVES", "0")], "20000\n");
    assert_eq!(moved, 0, "the runner moved with LSC_RUNNER_MOVES=0: {stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A follow takes effect at once. Sixteen copies of the steady
/// program at a time on four CPUs, where waking main's worker takes the
/// runner's CPU: main used to send its next request before the runner
/// reached its receive, so the runner never parked, served on from the
/// worker it was leaving and followed again at each request, up to 1,335
/// `wake moves` in a copy (`taskFollow` now gives way at once). A real
/// move needs main to change workers, which takes a tick's hand-off: at
/// most 3 in 288 copies on 4 CPUs. Without the fix, 7 batches in 10 had a
/// copy above 4 on a PR build host (with 16 copies, 2 CPUs caught it in 1 batch
/// of 10 and 1 CPU in none), so 8 batches miss it about once in 15,000
/// runs. Linux only, where `taskset` pins the copies; on a host without a
/// working `taskset` the test says it skipped and returns. Each batch has
/// 120 seconds, as `run` gives one program.
#[cfg(target_os = "linux")]
#[test]
fn a_follow_moves_the_runner_at_once_on_a_crowded_host() {
    let cpus: Vec<String> = {
        let out = Command::new("taskset").args(["-cp", &std::process::id().to_string()]).output();
        let out = match out {
            Ok(out) if out.status.success() => out,
            Ok(out) => {
                eprintln!("skipped: taskset -cp failed: {:?}: {}", out.status, text(&out.stderr));
                return;
            }
            Err(err) => {
                eprintln!("skipped: no taskset ({err})");
                return;
            }
        };
        // "pid N's current affinity list: 0-3,8"
        let list = text(&out.stdout);
        let list = list.trim().rsplit(": ").next().unwrap_or("").to_string();
        let mut cpus = Vec::new();
        for part in list.split(',').filter(|part| !part.is_empty()) {
            match part.split_once('-') {
                Some((a, b)) => {
                    if let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>()) {
                        cpus.extend((a..=b).map(|c| c.to_string()));
                    }
                }
                None if part.parse::<u32>().is_ok() => cpus.push(part.to_string()),
                None => {}
            }
        }
        cpus.into_iter().take(4).collect()
    };
    if cpus.is_empty() {
        eprintln!("skipped: taskset -cp gave no CPU list");
        return;
    }
    let pinned = cpus.join(",");
    let (dir, exe) = build("crowded", &steady_source());
    for batch in 0..8 {
        let (send, receive) = std::sync::mpsc::channel();
        let mut pids = Vec::new();
        for _ in 0..16 {
            let child = Command::new("taskset")
                .args(["-c", &pinned])
                .arg(&exe)
                .env("LSC_CPU_WORKERS", "4")
                .env("LSC_SCHEDULER_LOG", "1")
                .env_remove("LSC_MIGRATE_CHAOS")
                .env_remove("LSC_WAKE_JOINS_WAKER")
                .env_remove("LSC_RUNNER_MOVES")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            pids.push(child.id());
            let send = send.clone();
            std::thread::spawn(move || {
                let _ = send.send(child.wait_with_output().unwrap());
            });
        }
        drop(send);
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        let mut outs = Vec::new();
        while outs.len() < 16 {
            match receive.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
                Ok(out) => outs.push(out),
                Err(_) => {
                    for pid in &pids {
                        let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
                    }
                    let seen: Vec<String> = outs.iter().map(|out| text(&out.stderr)).collect();
                    panic!(
                        "batch {batch}: {} of 16 copies still ran after 120 seconds; the others' stderr:\n{}",
                        16 - outs.len(),
                        seen.join("\n")
                    );
                }
            }
        }
        for out in outs {
            let stderr = text(&out.stderr);
            assert!(out.status.success(), "{:?}: {stderr}", out.status);
            assert_eq!(text(&out.stdout), "20000\n", "{stderr}");
            let moved = moves(&stderr);
            assert!(
                moved <= 4,
                "batch {batch}: the runner moved {moved} times for one steady caller on a crowded host: {stderr}"
            );
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The follow's give-way is a stack reserve check site, `yield`'s
/// (runtime/tasks.lsc, `taskFollow`; tests/stack_reserve.rs has the
/// check). The steady program's main never yields with a task waiting for
/// its worker, so its `yield` checks are the follow's: at least one, and
/// no stop.
#[test]
fn a_follows_give_way_is_checked_at_the_yield_site() {
    let (dir, exe) = build("reserve", &steady_source());
    let (moved, stderr) = moves_of(&exe, &[("LSC_STACK_RESERVE_CHECK", "1")], "20000\n");
    assert!(moved >= 1, "the runner never followed: {stderr}");
    assert!(
        !stderr.lines().any(|line| line.starts_with("lsc: stack call reserve overrun")),
        "a reserve stop: {stderr}"
    );
    let checks = stderr
        .lines()
        .find_map(|line| line.strip_prefix("lsc: stack reserve yield checks="))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0);
    assert!(checks >= 1, "no check at the yield site after {moved} follows: {stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Two callers in strict turns, passing a token: no two requests in a row
/// come from the same task, so the runner's streak never reaches five and
/// it never moves, and neither caller moves to it.
fn alternating_source() -> String {
    format!(
        "{COMMON}{}",
        r#"
fn turns(s: Sum, mine: Channel<int>, theirs: Channel<int>, n: int) -> int:
  let i = 0
  let last = 0
  while i < n:
    if token <:= mine.receive():
      now last <= s.add(1)
      _ <= theirs.send(token)
      now i = i + 1
    else:
      return last
  last

fn main[task, clock]():
  maker = task made()
  spin(30)
  s <= maker
  a = Channel<int>(capacity: 1)
  b = Channel<int>(capacity: 1)
  pa = task turns(s, a, b, 2000)
  pb = task turns(s, b, a, 2000)
  spin(30)
  _ <= a.send(0)
  ra <= pa
  rb <= pb
  print(ra.max(rb))
"#
    )
}

#[test]
fn callers_in_turns_on_two_workers_leave_the_runner_where_it_is() {
    let (dir, exe) = build("alternating", &alternating_source());
    let (moved, stderr) = moves_of(&exe, &[], "4000\n");
    eprintln!("two callers in turns: {moved} wake moves");
    // A receive serving a parked sender may move that sender, but
    // here every token send finds its receiver parked, a send's wake, which
    // moves nothing; and no two requests in a row come from the same task.
    assert_eq!(moved, 0, "two callers in turns moved a task: {stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 200 short-lived services: each made on another worker, called six times
/// by main (the fifth in a row moves its runner), then dropped, which
/// closes its queue and stops its runner just after the move.
fn churn_source() -> String {
    format!(
        "{COMMON}{}",
        r#"
fn main[task, clock]():
  let k = 0
  let total = 0
  while k < 200:
    maker = task made()
    spin(3)
    s <= maker
    let j = 0
    while j < 5:
      _ <= s.add(1)
      now j = j + 1
    got <= s.add(1)
    now total = total.add(got, saturate)
    now k = k + 1
  print(total)
"#
    )
}

#[test]
fn runners_moved_then_stopped_end_cleanly() {
    let (dir, exe) = build("churn", &churn_source());
    let (moved, stderr) = moves_of(&exe, &[], "1200\n");
    eprintln!("200 services moved then dropped: {moved} wake moves");
    // main's 3 ms spin outlasts the 1 ms hand-off, so each runner starts on
    // another worker and follows main on its fifth request: all 200 moved in each of 40 runs
    // on a PR build host (with a 1 ms spin, 0 or 1). Fewer than half
    // would test few drops after a move.
    assert!(moved >= 100, "only {moved} of 200 runners moved before their drop: {stderr}");
    // And under LSC_MIGRATE_CHAOS=1, the test-only switch that shares every
    // ready task, so tasks change workers as often as the scheduler can make
    // them.
    let (_, stderr2) = moves_of(&exe, &[("LSC_MIGRATE_CHAOS", "1")], "1200\n");
    assert!(!stderr.contains("panic") && !stderr2.contains("panic"), "{stderr}{stderr2}");
    std::fs::remove_dir_all(&dir).unwrap();
}
