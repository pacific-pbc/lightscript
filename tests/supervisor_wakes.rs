//! The scheduler's supervisor thread wakes only when it has something to
//! decide (runtime/tasks.lsc, `schedulerRun`): a task with no owner ends,
//! the last task ends, a task waits for a deadline, the tick arms, or an
//! unstarted task needs a hand-off deadline while none is set. Before, each
//! task's end and each first unstarted spawn broadcast its condition, so a
//! spawn and its wait paid about 9 futex calls (Nov 12).
//! `LSC_SCHEDULER_LOG=1` makes the scheduler write
//! `lsc: supervisor wakes=<n>` on stderr as it stops.
//! It also holds the idle poll's rearm test (`forwardEvent`, runtime/streams.lsc),
//! which needs a `--test-clock-hook` build that `lsc test` cannot make.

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

/// 20,000 task starts and waits and 20,000 tasks each with a waited
/// `.then`, 60,000 tasks in all, on 4 CPU workers: the supervisor wakes
/// at most 500 times plus 20 for each millisecond the run takes. Its timed
/// waits (the 1 ms hand-off deadline and the 10 ms tick) still wake it a
/// few times a millisecond while tasks start, so the bound grows with the
/// run's time and a slow, loaded host does not fail it.
///
/// On a build host on Nov 12, with main 85eb0265's runtime and the counter added,
/// the supervisor woke 9,699 times in a 128 ms run, 76 a millisecond (it
/// misses broadcasts that come while it is busy); with the wakes cut, 183
/// times in 50 ms, under 4 a millisecond.
#[test]
fn the_supervisor_sleeps_through_spawns_and_thens() {
    let source = r#"fn one(n: int) -> int:
  n

fn main[task, log]():
  let i = 0
  let total = 0
  while i < 20000:
    tasks.all:
      h = task one(i)
      v <= h
      now total = total.add(v, saturate)
    tasks.all:
      g = task one(i)
      next = g.then.map(v => v.add(1, saturate))
      w <= next
      now total = total.add(w, saturate)
    now i = i + 1
  print(total)
"#;
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("supervisor_wakes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("wakes.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("wakes");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let mut cmd = Command::new(&exe);
    cmd.env("LSC_CPU_WORKERS", "4").env("LSC_SCHEDULER_LOG", "1");
    let started = std::time::Instant::now();
    let out = run(cmd);
    let took = started.elapsed();
    let stderr = text(&out.stderr);
    assert!(out.status.success(), "{:?}: {stderr}", out.status);
    // 0..19999 summed twice (199,990,000 each), plus 20,000 for the
    // `.then`s' 1s.
    assert_eq!(text(&out.stdout), "400000000\n");
    let wakes: u64 = stderr
        .lines()
        .find_map(|line| line.strip_prefix("lsc: supervisor wakes="))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no `lsc: supervisor wakes=` line: {stderr}"));
    eprintln!("60,000 tasks woke the supervisor {wakes} times in {took:?}");
    let bound = 500 + 20 * took.as_millis() as u64;
    assert!(wakes <= bound, "60,000 tasks woke the supervisor {wakes} times, over {bound}, in {took:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The hand-off still runs once the supervisor stops waking at each spawn:
/// right after 1,000 spawns, which leave a hand-off deadline set for runs
/// of unstarted tasks that have all started, `main` starts a child and
/// runs on without waiting. The supervisor, at that deadline, gives the
/// child a deadline of its own and then shares it with an idle worker, so
/// the child prints before `main`'s loop ends (about 1 s on a build host, in a
/// dev build). It guards against a hand-off that never comes; it cannot
/// tell a child shared at once from one given its own deadline.
#[test]
fn an_unstarted_child_still_moves_to_an_idle_worker() {
    let source = r#"fn one(n: int) -> int:
  n

fn child() -> int:
  print("child")
  1

fn spin(rounds: int) -> int:
  let x = 88172645463325252
  let i = 0
  while i < rounds:
    now x = x.bitXor(x.shiftLeft(13, wrap))
    now x = x.bitXor(x.shiftRight(7))
    now x = x.bitXor(x.shiftLeft(17, wrap))
    now i = i + 1
  x

fn main[task, log]():
  let i = 0
  while i < 1000:
    tasks.all:
      h = task one(i)
      v <= h
    now i = i + 1
  tasks.all:
    c = task child()
    x = spin(300000000)
    print("main")
    y <= c
    print(x != 0 and y == 1)
"#;
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("supervisor_handoff-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("handoff.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("handoff");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let mut cmd = Command::new(&exe);
    cmd.env("LSC_CPU_WORKERS", "4");
    let out = run(cmd);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), "child\nmain\ntrue\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

// When the list of events a polling worker
// forwards to the readiness thread is full, `forwardEvent`
// (runtime/streams.lsc) sets the descriptor's one-shot interest again
// instead, so the event fires again later. The list holds 128, which no
// test can fill, so a build with the test-only `--test-clock-hook` run
// with LSC_TEST_FORWARD_CAP=1 holds one (`forwardCap`). Here one CPU
// worker polls while a read stays parked, and children exit in groups at
// once: their exit events are forwarded, those after the first in a pass
// are set again (`lsc: poll ... rearms=` counts them), and every child's
// exit must still reach the program.
#[cfg(target_os = "linux")]
mod rearm {
    use super::*;

    const REARM_SOURCE: &str = r#"fn readOne(stream: Stream) -> int:
  let s = stream
  got <= s.read(max: 1, timeout_ms: 120000)
  if got is not Bytes or got.length() != 1: return -1
  int(got.get(0) ?: 0)

fn child[proc]() -> int:
  got <= proc.output("/bin/true", args: [], timeout_ms: 60000)
  if got is IoError: return 0
  if got.status == 0: 1 else: 0

fn main[fs, net, listen, task, proc, log]() -> null | IoError:
  dir <= fs.makeTempDir("lsc-rearm-")
  made <= listen.unix(dir! + "/s.sock")
  listener = made!
  dialed <= net.unix(dir! + "/s.sock")
  client = dialed!
  accepted <= listener.accept(timeout_ms: 10000)
  reader = task readOne(accepted!)
  let ran = 0
  let round = 0
  while round < 10:
    mut group: List<Task<int>> = []
    let i = 0
    while i < 16:
      now group.push(task child())
      now i = i.add(1, saturate)
    for t in group:
      one <= t
      now ran = ran.add(one, saturate)
    now round = round.add(1, saturate)
  wrote <= client.write("x".bytes())
  byte <= reader
  _ <= fs.removeTree(dir!)
  _ <= log.out(f'ran ${ran} wrote ${wrote is null} byte ${byte}')
  null
"#;

    fn rearm_build() -> PathBuf {
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("idle-poll-rearm");
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join(format!("rearm-{}.lsc", std::process::id()));
        std::fs::write(&file, REARM_SOURCE).unwrap();
        let executable = directory.join(format!("rearm-{}", std::process::id()));
        let built = Command::new(lsc_test_compiler::path())
            .args(["build", "--dev", "--test-clock-hook"])
            .args([file.to_str().unwrap(), "-o", executable.to_str().unwrap()])
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .output()
            .unwrap();
        assert!(built.status.success(), "lsc build: {}", text(&built.stderr));
        std::fs::remove_file(file).unwrap();
        executable
    }

    /// The number after `key` in the `lsc: poll forwarded=` line, 0 without it.
    fn poll_count(log: &str, key: &str) -> u64 {
        log.lines()
            .find(|line| line.starts_with("lsc: poll forwarded="))
            .and_then(|line| line.split(' ').find_map(|word| word.strip_prefix(key)))
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    }

    /// Runs the program on one CPU worker with the scheduler's log on and
    /// LSC_TEST_FORWARD_CAP set to `cap` (unset for `None`): its log.
    fn rearm_run(executable: &PathBuf, cap: Option<&str>) -> String {
        let mut cmd = Command::new(executable);
        cmd.env("LSC_CPU_WORKERS", "1").env("LSC_SCHEDULER_LOG", "1").env_remove("LSC_IDLE_POLL");
        match cap {
            Some(value) => cmd.env("LSC_TEST_FORWARD_CAP", value),
            None => cmd.env_remove("LSC_TEST_FORWARD_CAP"),
        };
        let out = run(cmd);
        let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
        assert!(out.status.success(), "cap {cap:?}: {}\n{stdout}{stderr}", out.status);
        assert_eq!(stdout.trim(), "ran 160 wrote true byte 120", "cap {cap:?}: {stderr}");
        stderr
    }

    #[test]
    fn with_a_full_forwarded_list_each_exit_is_set_again_and_still_arrives() {
        let executable = rearm_build();
        // With the cap of 1 a hook build also keeps the first forwarded event
        // on the list until a second forward has been set again, or 50 ms
        // have passed (`takeForwarded`, `forwardHoldMs`), and sends what the
        // readiness thread drains itself through the forward path too, so
        // every exit is forwarded (`readinessMain`). Before that, only an
        // exit that landed while the worker held the poller token was
        // forwarded, 1 to 5 in a run, and under load they came further apart
        // than the hold: 3 failures in 24 h on our CI (quarantined Nov 28
        // 2026), 2 to 5 in 800 runs 16 at once on a build host. Before, a rearm
        // needed two exits forwarded inside one readiness pass's window, which
        // about one run in four missed on any runtime (30 runs each before and
        // after the fix: 7 and 9 without a rearm), so the test could fail with
        // nothing wrong. One run now must set an event again.
        let capped = rearm_run(&executable, Some("1"));
        assert!(poll_count(&capped, "forwarded=") > 0, "no event forwarded with a cap of 1:\n{capped}");
        assert!(poll_count(&capped, "rearms=") > 0, "no event set again with a cap of 1:\n{capped}");
        // Without the variable the list holds 128, which these 16 at once
        // never fill.
        let plain = rearm_run(&executable, None);
        assert_eq!(poll_count(&plain, "rearms="), 0, "an event set again with the list's 128:\n{plain}");
        std::fs::remove_file(executable).unwrap();
    }
}
