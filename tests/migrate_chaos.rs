//! `LSC_MIGRATE_CHAOS=1`, the runtime's test-only switch (runtime/tasks.lsc, `migrateChaos`): every
//! ready task goes to the shared queue, started or not, so started tasks change workers as often as
//! the scheduler can make them. The runtime's own test runs use it to reach migrations a quiet run
//! rarely makes. This checks that it still bites, and that it changes no result: with
//! `LSC_SCHEDULER_LOG=1`, a run under it writes `lsc: task migrations=<n>` and `lsc: chaos
//! shares=<s> locals=<l>`, and a run without it writes neither line.
//!
//! The checks count what the switch sends to the shared queue (`shares`, `locals`), not the migrations: a
//! migration needs another worker to run the task, and on a host with one free CPU the worker that sent it
//! takes it back first. Pinned to one CPU, both tests made 0 migrations in every run, and our CI's loaded
//! runs of the local-wake test made 0 to 10 against its floor of 20 (Nov 24 to 26); the sends
//! changed little pinned or not. The migrations are still printed.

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

/// The count on the `lsc: task migrations=` line, or None without one.
fn migrations(stderr: &str) -> Option<u64> {
    stderr.lines().find_map(|line| line.strip_prefix("lsc: task migrations=")).map(|n| n.parse().unwrap())
}

/// The two counts on the `lsc: chaos shares=<s> locals=<l>` line: the
/// started tasks the switch sent to the shared queue, and the local wakes
/// among them (runtime/tasks.lsc, `chaosShares`, `chaosLocals`). Or None
/// without the line.
fn chaos_counts(stderr: &str) -> Option<(u64, u64)> {
    stderr.lines().find_map(|line| line.strip_prefix("lsc: chaos shares=")).map(|rest| {
        let (shares, locals) = rest.split_once(" locals=").unwrap();
        (shares.parse().unwrap(), locals.parse().unwrap())
    })
}

/// 32 tasks that each take 200 values from a channel of their own, which
/// main fills in turn, so each parks and wakes about 200 times, on 4
/// workers: under the switch they change workers, and the sum is the same
/// either way.
#[test]
fn the_switch_moves_started_tasks_and_changes_no_result() {
    let source = r#"fn takes(ch: Channel<int>) -> int:
  let i = 0
  let total = 0
  while i < 200:
    got <= ch.receive()
    if got is int: now total = total.add(got, saturate)
    now i = i + 1
  total

fn main[task, log]():
  mut chs: List<Channel<int>> = []
  mut hs: List<Task<int>> = []
  let i = 0
  while i < 32:
    ch = Channel<int>(capacity: 1)
    now chs.push(ch)
    now hs.push(task takes(ch))
    now i = i + 1
  let round = 0
  while round < 200:
    let n = 0
    while n < chs.length():
      _ <= chs[n].send(n)
      now n = n + 1
    now round = round + 1
  let total = 0
  for h in hs:
    v <= h
    now total = total.add(v, saturate)
  print(total)
"#;
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("migrate_chaos-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("turns.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("turns");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    // 0..31 summed, 496, times 200 rounds.
    let want = "99200\n";

    let mut quiet = Command::new(&exe);
    quiet.env("LSC_CPU_WORKERS", "4").env("LSC_SCHEDULER_LOG", "1").env_remove("LSC_MIGRATE_CHAOS");
    let out = run(quiet);
    let stderr = text(&out.stderr);
    assert!(out.status.success(), "{:?}: {stderr}", out.status);
    assert_eq!(text(&out.stdout), want);
    assert_eq!(migrations(&stderr), None, "a migrations line with the switch off: {stderr}");
    assert_eq!(chaos_counts(&stderr), None, "a chaos line with the switch off: {stderr}");

    let mut chaos = Command::new(&exe);
    chaos.env("LSC_CPU_WORKERS", "4").env("LSC_SCHEDULER_LOG", "1").env("LSC_MIGRATE_CHAOS", "1");
    let out = run(chaos);
    let stderr = text(&out.stderr);
    assert!(out.status.success(), "{:?}: {stderr}", out.status);
    assert_eq!(text(&out.stdout), want);
    let moved = migrations(&stderr).unwrap_or_else(|| panic!("no `lsc: task migrations=` line: {stderr}"));
    let (shares, locals) =
        chaos_counts(&stderr).unwrap_or_else(|| panic!("no `lsc: chaos shares=` line: {stderr}"));
    eprintln!(
        "32 tasks waking 6,400 times on 4 workers: {shares} sent to the shared queue ({locals} local), {moved} migrations"
    );
    assert!(
        shares >= STARTED_FLOOR,
        "32 tasks waking 6,400 times on 4 workers: the switch sent only {shares} to the shared queue, under {STARTED_FLOOR}: {stderr}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Two tasks that hand a value back and forth 2,000 times through
/// channels of one place each. Each wake is local: the woken task last ran
/// on the waker's worker, so without the switch it goes into that worker's
/// next slot (runtime/tasks.lsc, `makeNext`) and stays. Under the switch a
/// local wake goes to the shared queue too, so the pair changes workers
/// often, not only at a preemption or the 1 ms hand-off.
#[test]
fn the_switch_moves_tasks_woken_on_their_own_worker() {
    let source = r#"fn ping(out: Channel<int>, back: Channel<int>) -> int:
  let i = 0
  let total = 0
  while i < 2000:
    _ <= out.send(i)
    got <= back.receive()
    if got is int: now total = total.add(got, saturate)
    now i = i + 1
  total

fn pong(inbox: Channel<int>, reply: Channel<int>) -> int:
  let i = 0
  while i < 2000:
    got <= inbox.receive()
    if got is int: _ <= reply.send(got)
    now i = i + 1
  i

fn main[task, log]():
  a = Channel<int>(capacity: 1)
  b = Channel<int>(capacity: 1)
  p = task ping(a, b)
  q = task pong(a, b)
  x <= p
  y <= q
  print(x.add(y, saturate))
"#;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("migrate_chaos_local-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("pair.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("pair");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    // 0..1999 summed, 1,999,000, plus pong's 2,000.
    let want = "2001000\n";
    let mut chaos = Command::new(&exe);
    chaos.env("LSC_CPU_WORKERS", "2").env("LSC_SCHEDULER_LOG", "1").env("LSC_MIGRATE_CHAOS", "1");
    let out = run(chaos);
    let stderr = text(&out.stderr);
    assert!(out.status.success(), "{:?}: {stderr}", out.status);
    assert_eq!(text(&out.stdout), want);
    let moved = migrations(&stderr).unwrap_or_else(|| panic!("no `lsc: task migrations=` line: {stderr}"));
    let (shares, locals) =
        chaos_counts(&stderr).unwrap_or_else(|| panic!("no `lsc: chaos shares=` line: {stderr}"));
    eprintln!(
        "4,000 local wakes on 2 workers: {locals} local wakes sent to the shared queue ({shares} in all), {moved} migrations"
    );
    assert!(
        locals >= LOCAL_FLOOR,
        "4,000 local wakes on 2 workers: the switch sent only {locals} of them to the shared queue, under {LOCAL_FLOOR}: {stderr}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The fewest local wakes the switch must send to the shared queue (`makeNext`'s check). On a PR
/// build host the pair's runs sent 3,743 to 3,905 with free CPUs and 3,877 pinned to one CPU, and 0
/// in every run without the check, so 1,000 tells them apart with room on both sides.
const LOCAL_FLOOR: u64 = 1000;

/// The fewest started tasks the switch must send to the shared queue in
/// the 32 tasks' run (`makeRunnable`'s check): 6,601 to 7,152 there, free or
/// pinned, and 0 with the switch skipping started tasks.
const STARTED_FLOOR: u64 = 1000;
