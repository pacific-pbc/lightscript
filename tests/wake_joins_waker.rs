//! Option 1 (runtime/tasks.lsc, `wakeJoinsWaker`): a
//! started task that a task on another worker wakes, while its own worker
//! sleeps, takes the waker's worker as its own, but only for a channel
//! receive's wake of the sender it served and a task's end waking its
//! joiner or watcher; a send's wake leaves its receiver where it is
//! (criterion 2's fallback, for alloc_handoff), the root task never moves,
//! a task whose last run was longer than R stays (option 1d, for
//! pipeline_cpu: its runs are timed from the first wake that would have
//! moved it, which keeps it in place), and `LSC_WAKE_JOINS_WAKER=0` turns
//! the move off. With
//! `LSC_SCHEDULER_LOG=1` a run that moved a task writes
//! `lsc: wake moves=<n>`, and a run that moved none writes no such line.
//!
//! Each program first lets its other tasks start on other workers and park
//! there, so their workers sleep: the main task spins 30 ms on the clock
//! before the wakes that matter. Each test fails with the rule it pins
//! taken out of `wakeJoinsWaker`, `giveBack` or `unlockServedReceive`
//! (the PR file names the variant builds), and (a) fails
//! on main, which has no move.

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

/// The count on the `lsc: wake moves=` line, or None without one.
fn moves(stderr: &str) -> Option<u64> {
    stderr.lines().find_map(|line| line.strip_prefix("lsc: wake moves=")).map(|n| n.parse().unwrap())
}

/// Builds `source` as `name` in a folder of its own, for dev.
fn build(name: &str, source: &str) -> (PathBuf, PathBuf) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("wake_joins_waker-{name}-{}", std::process::id()));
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

/// Runs `exe` on 4 workers with the scheduler log, and `switch` as
/// `LSC_WAKE_JOINS_WAKER` (unset for None); checks it printed `want` and
/// gives its wake moves.
fn moves_of(exe: &PathBuf, switch: Option<&str>, want: &str) -> (Option<u64>, String) {
    let mut cmd = Command::new(exe);
    cmd.env("LSC_CPU_WORKERS", "4").env("LSC_SCHEDULER_LOG", "1").env_remove("LSC_MIGRATE_CHAOS");
    match switch {
        Some(value) => cmd.env("LSC_WAKE_JOINS_WAKER", value),
        None => cmd.env_remove("LSC_WAKE_JOINS_WAKER"),
    };
    let out = run(cmd);
    let stderr = text(&out.stderr);
    assert!(out.status.success(), "{:?}: {stderr}", out.status);
    assert_eq!(text(&out.stdout), want, "{stderr}");
    (moves(&stderr), stderr)
}

const SPIN: &str = r#"fn spin[clock](ms: int):
  start = clock.monoNs()
  while clock.monoNs() - start < ms.mul(1000000, saturate):
    pass

fn pause[clock](us: int):
  start = clock.monoNs()
  while clock.monoNs() - start < us.mul(1000, saturate):
    pass
"#;

/// Four producers fill channels of 16 places and park, on workers of their
/// own, which then sleep while main spins. Main then takes each channel's
/// values in turn, pausing 20 µs after each: each value it takes from a
/// full ring serves a waiting producer, which refills that one place in a
/// short run and parks again, so its worker sleeps by main's next receive,
/// and that receive's wake moves it to main's worker (the first such wake
/// only starts timing its runs). Without the pause, a producer woken at
/// home refills while main drains, a long run, and rightly stays.
fn senders_source() -> String {
    format!(
        "{SPIN}{}",
        r#"
fn produce(ch: Channel<int>) -> int:
  let i = 0
  while i < 200:
    _ <= ch.send(i)
    now i = i + 1
  now ch.close()
  i

fn main[task, log, clock]():
  a = Channel<int>(capacity: 16)
  b = Channel<int>(capacity: 16)
  c = Channel<int>(capacity: 16)
  d = Channel<int>(capacity: 16)
  pa = task produce(a)
  pb = task produce(b)
  pc = task produce(c)
  pd = task produce(d)
  spin(30)
  let total = 0
  for ch in [a, b, c, d]:
    while v <:= ch.receive():
      now total = total.add(v, saturate)
      pause(20)
  for p in [pa, pb, pc, pd]:
    sent <= p
    now total = total.add(sent, saturate)
  print(total)
"#
    )
}

/// 0..199 summed, 19,900, from each of 4 producers, plus the 200 each
/// sent.
const SENDERS_WANT: &str = "80400\n";

/// (a) A receive's wake of a started sender whose worker sleeps moves it.
#[test]
fn a_receive_moves_a_sender_whose_worker_sleeps() {
    let (dir, exe) = build("senders", &senders_source());
    let (moved, stderr) = moves_of(&exe, None, SENDERS_WANT);
    let moved = moved.unwrap_or_else(|| panic!("no `lsc: wake moves=` line: {stderr}"));
    eprintln!("4 producers on 4 workers: {moved} wake moves");
    assert!(moved > 0, "4 producers parked on sleeping workers, and main's receives moved none: {stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// (d) With `LSC_WAKE_JOINS_WAKER=0` the same receives move nothing.
#[test]
fn the_switch_off_moves_nothing() {
    let (dir, exe) = build("senders_off", &senders_source());
    let (moved, stderr) = moves_of(&exe, Some("0"), SENDERS_WANT);
    assert_eq!(moved, None, "a task moved with LSC_WAKE_JOINS_WAKER=0: {stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// (b) Four takers park on empty channels, on workers of their own, which
/// then sleep while main spins. Main's sends wake them, pausing 20 µs after
/// each, so each taker takes the value in a short run and parks again, and
/// its worker sleeps by the next send: the shape a receive's wake would
/// move (a). A send's wake leaves each on its own worker. Main never waits on a full channel
/// long enough to matter: if it does, a taker's receive wakes main, the
/// root, which never moves either.
#[test]
fn a_send_does_not_move_a_receiver() {
    let source = format!(
        "{SPIN}{}",
        r#"
fn take(ch: Channel<int>) -> int:
  let total = 0
  while v <:= ch.receive():
    now total = total.add(v, saturate)
  total

fn main[task, log, clock]():
  a = Channel<int>(capacity: 1)
  b = Channel<int>(capacity: 1)
  c = Channel<int>(capacity: 1)
  d = Channel<int>(capacity: 1)
  ta = task take(a)
  tb = task take(b)
  tc = task take(c)
  td = task take(d)
  spin(30)
  for ch in [a, b, c, d]:
    let i = 0
    while i < 100:
      _ <= ch.send(i)
      pause(20)
      now i = i + 1
    now ch.close()
  let total = 0
  for t in [ta, tb, tc, td]:
    v <= t
    now total = total.add(v, saturate)
  print(total)
"#
    );
    let (dir, exe) = build("takers", &source);
    let (moved, stderr) = moves_of(&exe, None, "19800\n");
    assert_eq!(moved, None, "a send's wake moved a receiver: {stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// (c) Main spawns three children that run 10, 20 and 30 ms, and a
/// fourth that ends at once, spins 5 ms so other workers take the long
/// ones, then joins them in turn. Each long child's end wakes main from
/// another worker while main's own worker sleeps, and main runs only a
/// moment between joins: a task, it would move at the second such wake (the
/// first only starts timing its runs). The root keeps its thread all the
/// same.
#[test]
fn the_root_keeps_its_thread_across_a_join() {
    let source = format!(
        "{SPIN}{}",
        r#"
fn work[clock](ms: int) -> int:
  spin(ms)
  1

fn main[task, log, clock]():
  a = task work(10)
  b = task work(20)
  c = task work(30)
  short = task work(0)
  spin(5)
  let total = 0
  for t in [a, b, c, short]:
    v <= t
    now total = total.add(v, saturate)
  print(total)
"#
    );
    let (dir, exe) = build("root", &source);
    let (moved, stderr) = moves_of(&exe, None, "4\n");
    assert_eq!(moved, None, "the root task moved at a join: {stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// (e) A producer that works about 20 µs a value and a consumer that works
/// about 40 µs, through a channel of 8 places, the shape of
/// bench/efficiency/pipeline_cpu with more work a value: the producer warms
/// up 3 ms first and main spins, so the two start on two workers. The
/// consumer is the slower, so the ring stays full: the producer parks after
/// each value and its worker sleeps. Each receive that serves the
/// parked producer leaves it room for about one value, so its last run is
/// one value's work, about 20 µs, far over R, and it stays on its own
/// worker.
#[test]
fn a_cpu_heavy_pair_is_not_moved() {
    let source = format!(
        "{SPIN}{}",
        r#"
fn churn(seed: int, rounds: int) -> int:
  let x = seed
  let i = 0
  while i < rounds:
    now x = x.mul(6364136223846793005, wrap).add(1442695040888963407, wrap)
    now i = i + 1
  x

fn produce(ch: Channel<int>) -> int:
  warm = churn(-1, 3000000)
  let i = 0
  while i < 1000:
    _ <= ch.send(churn(i, 20000))
    now i = i + 1
  now ch.close()
  if warm == 42: i.add(1, saturate) else: i

fn consume(ch: Channel<int>) -> int:
  let n = 0
  while v <:= ch.receive():
    if churn(v, 40000) != 7: now n = n.add(1, saturate)
  n

fn main[task, log, clock]():
  ch = Channel<int>(capacity: 8)
  p = task produce(ch)
  c = task consume(ch)
  spin(2)
  sent <= p
  got <= c
  print(sent.add(got, saturate))
"#
    );
    let (dir, exe) = build("pair", &source);
    // 1,000 sent and 1,000 taken.
    let (moved, stderr) = moves_of(&exe, None, "2000\n");
    assert_eq!(moved, None, "a woken producer whose runs are one 20 µs value moved: {stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The count on the `lsc: give-backs=` line, or None without one.
fn give_backs(stderr: &str) -> Option<u64> {
    stderr.lines().find_map(|line| line.strip_prefix("lsc: give-backs=")).map(|n| n.parse().unwrap())
}

/// The count on the `lsc: re-moves=` line, 0 without one: moves of a task
/// within 8 runs of its give-back.
fn re_moves(stderr: &str) -> u64 {
    stderr.lines().find_map(|line| line.strip_prefix("lsc: re-moves=")).map_or(0, |n| n.parse().unwrap())
}

/// Runs `exe` as `moves_of` does, wanting `want`, up to `TRIES` times
/// until a run gives a producer back, calling `each` on every run's
/// stderr; fails, listing each run's moves and give-backs, if none does.
///
/// Whether a producer moves, and so can go back, rests on the OS running
/// each worker thread when the program expects: a producer moves only once
/// its own worker has gone to sleep within main's 20 µs pause, and its runs
/// are timed on the wall clock against R (2 µs). On a loaded host a worker
/// thread that waits for a CPU, or is preempted inside a short run, keeps
/// the producer home, as the rules say it should, and a run can end with
/// no move and so no give-back. So the program runs again until one gives
/// a producer back; with the give-back broken, none ever does.
fn until_given_back(what: &str, dir: PathBuf, exe: &PathBuf, want: &str, each: impl Fn(&str)) {
    const TRIES: usize = 20;
    let mut tries = Vec::new();
    for _ in 0..TRIES {
        let (moved, stderr) = moves_of(exe, None, want);
        let moved = moved.unwrap_or(0);
        let back = give_backs(&stderr).unwrap_or(0);
        each(&stderr);
        tries.push(format!("{moved} wake moves, {back} give-backs"));
        if back > 0 {
            eprintln!("{what} given back, at run {}: {}", tries.len(), tries.join("; "));
            std::fs::remove_dir_all(&dir).unwrap();
            return;
        }
    }
    panic!("no producer went back in {TRIES} runs: {}", tries.join("; "));
}

/// (f) Four producers each send 40 cheap values, as in (a): 16 fill the
/// ring, and main's receives move each producer to its worker at the third
/// wake (the first asks for its run record, the run after it counts as
/// long), so a moved producer then makes more than 8 short runs there.
/// Then 30 values that each take about 20 µs of work: its run on main's
/// worker takes far longer than R while its own worker sleeps, so at that
/// switch-out it goes back there (the give-back). A moved task keeps its
/// mark however many short runs it makes first. A run under load may move
/// no producer, so the program reruns until one goes back
/// (`until_given_back`).
#[test]
fn a_moved_task_that_turns_cpu_heavy_is_given_back() {
    let source = format!(
        "{SPIN}{}",
        r#"
fn churn(seed: int, rounds: int) -> int:
  let x = seed
  let i = 0
  while i < rounds:
    now x = x.mul(6364136223846793005, wrap).add(1442695040888963407, wrap)
    now i = i + 1
  x

fn produce(ch: Channel<int>) -> int:
  let i = 0
  while i < 70:
    if i < 40:
      _ <= ch.send(1)
    else:
      _ <= ch.send(if churn(i, 20000) == 7: 2 else: 1)
    now i = i + 1
  now ch.close()
  i

fn main[task, log, clock]():
  a = Channel<int>(capacity: 16)
  b = Channel<int>(capacity: 16)
  c = Channel<int>(capacity: 16)
  d = Channel<int>(capacity: 16)
  pa = task produce(a)
  pb = task produce(b)
  pc = task produce(c)
  pd = task produce(d)
  spin(30)
  let total = 0
  for ch in [a, b, c, d]:
    while v <:= ch.receive():
      now total = total.add(v, saturate)
      pause(20)
  for p in [pa, pb, pc, pd]:
    sent <= p
    now total = total.add(sent, saturate)
  print(total)
"#
    );
    let (dir, exe) = build("heavy", &source);
    // 70 ones and 70 sent, from each of 4 producers.
    until_given_back("4 producers turning CPU-heavy", dir, &exe, "560\n", |_| {});
}

/// (g) Four producers each send 22 cheap values (main's receives move
/// them to its worker, as in (f)), then one value that takes about 200 µs
/// of work, a run far longer than R on main's worker, which gives each
/// back to its own sleeping worker, then 20 cheap values. The heavy run
/// goes on to fill the ring and parks, and main pauses 1 ms after the heavy
/// value; then each value main takes wakes the producer, back home, which
/// refills one place in a short run: without the no-move mark it would
/// move straight back at the second such wake. With it, the producer stays
/// until 8 runs in a row back home take R or less, and the 20 values leave
/// it about 4 such runs (16 of them fill the ring in the heavy run): so a
/// producer given back does not move again. With 22, a producer sometimes
/// reached 8 and, its mark cleared, moved again.
///
/// A run under load may give no producer back, which never tries the mark,
/// so the program reruns until one does (`until_given_back`): every run
/// must show no re-move, and one must give back.
#[test]
fn a_given_back_task_is_not_moved_straight_back() {
    let source = format!(
        "{SPIN}{}",
        r#"
fn churn(seed: int, rounds: int) -> int:
  let x = seed
  let i = 0
  while i < rounds:
    now x = x.mul(6364136223846793005, wrap).add(1442695040888963407, wrap)
    now i = i + 1
  x

fn produce(ch: Channel<int>) -> int:
  let i = 0
  while i < 43:
    if i == 22:
      _ <= ch.send(if churn(i, 200000) == 7: 6 else: 5)
    else:
      _ <= ch.send(1)
    now i = i + 1
  now ch.close()
  i

fn main[task, log, clock]():
  a = Channel<int>(capacity: 16)
  b = Channel<int>(capacity: 16)
  c = Channel<int>(capacity: 16)
  d = Channel<int>(capacity: 16)
  pa = task produce(a)
  pb = task produce(b)
  pc = task produce(c)
  pd = task produce(d)
  spin(30)
  let total = 0
  for ch in [a, b, c, d]:
    while v <:= ch.receive():
      now total = total.add(v, saturate)
      if v >= 5: spin(1) else: pause(20)
  for p in [pa, pb, pc, pd]:
    sent <= p
    now total = total.add(sent, saturate)
  print(total)
"#
    );
    let (dir, exe) = build("back", &source);
    // 42 ones and a 5, and 43 sent, from each of 4 producers.
    until_given_back("4 producers", dir, &exe, "360\n", |stderr| {
        // A move of a producer within 8 runs of its give-back is a move
        // straight back: the runtime counts those on the `lsc: re-moves=`
        // line, from a count of runs the no-move rule doesn't read, so a
        // mark never set, cleared early or not tested shows there.
        // (Inferring it from the ratio of moves to give-backs failed under
        // CI's load: a stray move elsewhere, with one or two give-backs,
        // read as one.)
        assert_eq!(re_moves(stderr), 0, "a producer moved within 8 runs of its give-back: {stderr}");
    });
}

/// (e) The joint fix: no move onto a waker whose worker already
/// has ready tasks queued. The producers park and their workers sleep, as
/// in (a). Main first starts two echo tasks on its own worker, one at a
/// time (each spawn takes main's next slot, and main's 1 ms sleep gives the
/// worker to it, so each starts there and keeps it as its own), and they
/// park on empty channels. Before each receive, main sends one value to
/// each: the first send's wake puts echo 1 in main's next slot, and the
/// second's displaces it into main's worker's ready queue (worker word 16).
/// So a receive's wake of a producer finds main's worker with a ready task
/// queued and keeps the producer home, counted on the `lsc: busy keeps=`
/// line. (A channel turn's yield can fall between the two sends and leave
/// the queue empty for that receive, so a few moves are allowed.) With the
/// check removed (runtime/tasks.lsc, `wakeJoinsWaker`), nothing is kept.
#[test]
fn a_waker_with_ready_tasks_queued_takes_no_moved_task() {
    let source = format!(
        "{SPIN}{}",
        r#"
fn produce(ch: Channel<int>) -> int:
  let i = 0
  while i < 200:
    _ <= ch.send(i)
    now i = i + 1
  now ch.close()
  i

fn echo(ch: Channel<int>) -> int:
  let total = 0
  while v <:= ch.receive():
    now total = total.add(v, saturate)
  total

fn main[task, log, clock]():
  a = Channel<int>(capacity: 16)
  b = Channel<int>(capacity: 16)
  c = Channel<int>(capacity: 16)
  d = Channel<int>(capacity: 16)
  pa = task produce(a)
  pb = task produce(b)
  pc = task produce(c)
  pd = task produce(d)
  spin(30)
  e1 = Channel<int>(capacity: 1000)
  e2 = Channel<int>(capacity: 1000)
  h1 = task echo(e1)
  await clock.sleepMs(1)
  h2 = task echo(e2)
  await clock.sleepMs(1)
  let total = 0
  for ch in [a, b, c, d]:
    let more = true
    while more:
      _ <= e1.send(1)
      _ <= e2.send(1)
      v <= ch.receive()
      if v is int:
        now total = total.add(v, saturate)
        pause(20)
      else:
        now more = false
  now e1.close()
  now e2.close()
  echoed <= h1
  echoed2 <= h2
  for p in [pa, pb, pc, pd]:
    sent <= p
    now total = total.add(sent, saturate)
  if echoed.add(echoed2, saturate) > 0: print(total)
"#
    );
    let (dir, exe) = build("busy_waker", &source);
    let (moved, stderr) = moves_of(&exe, None, SENDERS_WANT);
    let kept = stderr
        .lines()
        .find_map(|line| line.strip_prefix("lsc: busy keeps="))
        .map(|n| n.parse::<u64>().unwrap())
        .unwrap_or(0);
    eprintln!("busy waker: {kept} kept, {} moved", moved.unwrap_or(0));
    assert!(kept > 0, "no wake was kept off main's worker while it had ready tasks queued: {stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}
