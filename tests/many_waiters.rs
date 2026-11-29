//! Many started tasks that wait and wake in bursts do not spin the pool
//! (runtime/tasks.lsc, `shareWaiting`, `preemptTick`). Our CI on a build host runs
//! about 12,354 tasks that each sleep 250 ms and then call a shared service
//! (CI's tsc checks), on 64 workers. The service's replies wake
//! its callers onto its worker, which stays busy, and at each 10 ms tick the
//! hand-off moved that worker's whole queue to the shared queue
//! with a `wakeShared` each. On that host it kept 20 to 36 cores busy for 30 to
//! 60 s at each generation's start, `clock.sleepMs` returned up to 15 s late,
//! and the first useful work came at 51 to 100 s (6.6 to 8.6 s with
//! `LSC_SHARE_STARTED=0`; Nov 24). Now the hand-off moves at
//! most as many tasks as idle workers can take.
//!
//! The case runs that shape: 12,000 waiters that each sleep 250 ms and then
//! call one service, whose call does about 5,000 steps of CPU work, 20
//! rounds, on `LSC_CPU_WORKERS=64` pinned to 4 CPUs (`taskset`), beside a
//! probe task that sleeps 5 s. The service's work is what keeps its worker
//! busy a whole tick, as our CI's services are; with none, main ran this
//! shape as fast as the cap (a PR build host, Nov 25). The pin makes the
//! convoy show on a loaded host: on that PR build host main spun on 4 CPUs in
//! every run and on 7 or 8 CPUs in none of 4, but on an exclusive bench host
//! in only 1 run of 5, so on a quiet host this case
//! can pass main. It compares the run's CPU time (utime + stime from
//! /proc/self/stat, read by the program as it ends) with the same run's with
//! the hand-off off, on the same host just before, not with a fixed bound:
//! CI's loaded hosts make every form of this shape slow, so where that
//! baseline is slow the case passes as inconclusive (see `BASELINE_MS_MOST`).
//! It prints how late the probe's sleep came back.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

const SOURCE: &str = r#"service Board:
  let count: int = 0

  fn poll(n: int, work: int in 0..1_000_000) -> int:
    now count = count.add(n.add(churn(n, work), saturate), saturate)
    count

// CPU work that the compiler cannot drop: `rounds` steps of a generator.
fn churn(seed: int, rounds: int in 0..1_000_000) -> int:
  let x = seed
  let i = 0
  while i < rounds:
    now x = x.mul(6364136223846793005, wrap).add(1442695040888963407, wrap)
    now i = i + 1
  x.bitAnd(0)

fn waiter[clock](
  board: Board
  rounds: int
  sleep_ms: int in 0..10000
  work: int in 0..1_000_000
  service_work: int in 0..1_000_000
) -> int:
  let i = 0
  let polls = 0
  while i < rounds:
    await clock.sleepMs(sleep_ms)
    _ <= board.poll(1, service_work)
    now polls = polls.add(1, saturate).add(churn(i, work), saturate)
    now i = i + 1
  polls

// How late its own sleep of `ms` returned, in ms.
fn probe[clock](ms: int in 0..100000) -> int:
  start = clock.monoMs()
  await clock.sleepMs(ms)
  clock.monoMs() - start - ms

// This process's user and system CPU time, in clock ticks, from
// /proc/self/stat (fields 14 and 15), or -1.
fn cpuTicks[fs]() -> int:
  text <= fs.readTextStrict("/proc/self/stat")
  if text is IoError: return -1
  parts = text.split(")")
  rest = parts.get(parts.length() - 1) ?: ""
  fields = rest.trim().split(" ")
  utime = int.parse(fields.get(11) ?: "x") catch -1
  stime = int.parse(fields.get(12) ?: "x") catch -1
  if utime < 0 or stime < 0: return -1
  utime.add(stime, saturate)

fn main[task, clock, fs, log, args]():
  a = args.list()
  count = (int.parse(a.get(0) ?: "") catch 0).clamp(0, 100000)
  rounds = int.parse(a.get(1) ?: "") catch 0
  sleep_ms = (int.parse(a.get(2) ?: "") catch 0).clamp(0, 10000)
  probe_ms = (int.parse(a.get(3) ?: "") catch 0).clamp(0, 100000)
  work = (int.parse(a.get(4) ?: "") catch 0).clamp(0, 1_000_000)
  service_work = (int.parse(a.get(5) ?: "") catch 0).clamp(0, 1_000_000)
  start = clock.monoMs()
  board = Board()
  p = task probe(probe_ms)
  mut handles: List<Task<int>> = []
  let i = 0
  while i < count:
    now handles.push(task waiter(board, rounds, sleep_ms, work, service_work))
    now i = i + 1
  late <= p
  let most = 0
  for h in handles:
    v <= h
    now most = most.add(v, saturate)
  ticks <= cpuTicks()
  _ <= log.out(
    f'late_ms=${late} cpu_ticks=${ticks} polls=${most} wall_ms=${clock.monoMs() - start}'
  )
"#;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Runs `cmd`, killing it after `secs` seconds (None).
fn run(mut cmd: Command, secs: u64) -> Option<Output> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(secs)) {
        Ok(out) => Some(out),
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            None
        }
    }
}

fn field(line: &str, name: &str) -> i64 {
    line.split_whitespace()
        .find_map(|part| part.strip_prefix(name).and_then(|v| v.strip_prefix('=')))
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no `{name}=` in {line:?}"))
}

/// The CPU ticks a second (`getconf CLK_TCK`), 100 where it cannot say.
fn ticks_per_second() -> i64 {
    Command::new("getconf")
        .arg("CLK_TCK")
        .output()
        .ok()
        .and_then(|out| text(&out.stdout).trim().parse().ok())
        .unwrap_or(100)
}

/// The first `n` CPUs this process may use, from /proc/self/status's
/// `Cpus_allowed_list`, as a list for `taskset -c`; fewer where it has fewer,
/// and None where it cannot read them.
fn first_cpus(n: usize) -> Option<String> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let list = status.lines().find_map(|line| line.strip_prefix("Cpus_allowed_list:"))?.trim().to_string();
    let mut cpus = Vec::new();
    for part in list.split(',') {
        let (lo, hi) = match part.split_once('-') {
            Some((lo, hi)) => (lo.parse::<usize>().ok()?, hi.parse::<usize>().ok()?),
            None => (part.parse::<usize>().ok()?, part.parse::<usize>().ok()?),
        };
        for cpu in lo..=hi {
            if cpus.len() < n {
                cpus.push(cpu.to_string());
            }
        }
    }
    if cpus.is_empty() { None } else { Some(cpus.join(",")) }
}

/// 12,000 waiters on 64 workers pinned to 4 CPUs, run twice: first with the
/// hand-off off (`LSC_SHARE_STARTED=0`), the baseline, then with it on.
///
/// The baseline says whether the host is quiet enough to judge. On a loaded
/// host this shape churns with the hand-off off too, and main before the cap
/// is no worse than the cap there: on a PR build host with 4 CPU burners on the
/// same 4 CPUs (Nov 25 incident), each of the cap, main before it and
/// the hand-off off ran past 250 s, using 163 to 352, 235 to 320 and 156 to
/// 191 CPU-s. CI's full suite loads its hosts like that (that run was killed
/// at 200 s in 3 of 3 main runs). So a baseline over `BASELINE_MS_MOST` of
/// CPU, or killed at `BASELINE_SECS`, makes the case say so and pass.
///
/// On a quiet host the convoy stands out: there, in 3 interleaved rounds,
/// the hand-off off took 16 to 47 CPU-s, the cap 32 to 55, and main before
/// the cap 386 to 633 (one killed at 250 s). The cap must finish within
/// `RUN_SECS` and use at most `TIMES` times the baseline and `SLACK_MS`
/// more. Under MANY_WAITERS_STRICT=1 (the nightly bench, on its quiet host)
/// that is 3 times and 60 CPU-s. Elsewhere, as in CI, it is 6 times and
/// 120 CPU-s: on a PR build host at a host load of 7 to 21, 8 runs of the cap
/// used 12 to 221 CPU-s against baselines of 11 to 48 (one over the strict
/// bound, 221 against 30), while 3 runs of main before the cap used 423
/// CPU-s against 23 or were killed at 200 s.
const PINNED_CPUS: usize = 4;
const BASELINE_SECS: u64 = 120;
const BASELINE_MS_MOST: i64 = 80000;
const RUN_SECS: u64 = 200;
const STRICT_TIMES: i64 = 3;
const STRICT_SLACK_MS: i64 = 60000;
const TIMES: i64 = 6;
const SLACK_MS: i64 = 120000;

/// Runs the program pinned to `pinned` with the hand-off on or off; its
/// output line and CPU ms, or None where it was killed after `secs`.
fn waiters(exe: &Path, pinned: &str, sharing: bool, secs: u64) -> Option<(String, i64)> {
    let mut cmd = Command::new("taskset");
    cmd.args(["-c", pinned, exe.to_str().unwrap(), "12000", "20", "250", "5000", "0", "5000"])
        .env("LSC_CPU_WORKERS", "64");
    if !sharing {
        cmd.env("LSC_SHARE_STARTED", "0");
    }
    let out = run(cmd, secs)?;
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {}{}", out.status, stdout, text(&out.stderr));
    let line = stdout.trim().to_string();
    assert_eq!(field(&line, "polls"), 240000, "{line}");
    let cpu_ms = field(&line, "cpu_ticks") * 1000 / ticks_per_second();
    eprintln!("sharing={sharing} {line} cpu_ms={cpu_ms} on CPUs {pinned}");
    Some((line, cpu_ms))
}

#[test]
fn many_waiters_that_wake_in_bursts_do_not_spin_the_pool() {
    if !cfg!(target_os = "linux") {
        eprintln!("skipped: reads /proc/self/stat");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("many_waiters-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("waiters.lsc");
    std::fs::write(&src, SOURCE).unwrap();
    let exe = dir.join("waiters");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let Some(pinned) = first_cpus(PINNED_CPUS) else {
        eprintln!("skipped: cannot read Cpus_allowed_list");
        return;
    };
    if Command::new("taskset").arg("-V").output().is_err() {
        eprintln!("skipped: no taskset");
        return;
    }
    // MANY_WAITERS_STRICT=1, on a host that should be quiet (the nightly bench
    // on its dedicated host), makes a loaded baseline a failure, not a pass.
    let strict = std::env::var("MANY_WAITERS_STRICT").is_ok_and(|v| v == "1");
    let base = waiters(&exe, &pinned, false, BASELINE_SECS);
    let loaded = match &base {
        Some((_, ms)) if *ms <= BASELINE_MS_MOST => None,
        Some((line, ms)) => Some(format!("baseline {ms} CPU ms: {line}")),
        None => Some(format!("baseline killed at {BASELINE_SECS} s")),
    };
    if let Some(why) = loaded {
        assert!(!strict, "MANY_WAITERS_STRICT=1 and the host is too loaded to judge ({why})");
        eprintln!("inconclusive: host too loaded, not judged ({why})");
        std::fs::remove_dir_all(&dir).unwrap();
        return;
    }
    let base_ms = base.unwrap().1;
    let (times, slack) = if strict { (STRICT_TIMES, STRICT_SLACK_MS) } else { (TIMES, SLACK_MS) };
    let most = base_ms * times + slack;
    let Some((line, cpu_ms)) = waiters(&exe, &pinned, true, RUN_SECS) else {
        panic!("took longer than {RUN_SECS} s, where the baseline used {base_ms} CPU ms: the pool spun");
    };
    assert!(
        cpu_ms <= most,
        "the run used {cpu_ms} ms of CPU, over {most} ({times} x {base_ms} + {slack}): {line}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
