//! `proc.start(..., stop_grace_ms: n)` and `proc.output(..., stop_grace_ms: n)`
//! (asked for by a release tool, whose
//! registry keeps its own TERM-then-KILL until this lands). When the
//! task that started a child stops while the child runs, the child (or the
//! group it leads) gets SIGTERM, then SIGKILL once `n` milliseconds have
//! passed, only while the runtime has not reaped it. `proc.output`'s own
//! limit kill (a timeout, too much output) works the same way. A zero or
//! omitted grace preserves immediate SIGKILL behavior.
//!
//! Real processes throughout, never a fake:
//! 1. A child that traps TERM and exits cleanly within the grace gets no
//!    SIGKILL: its status is the trap's exit code, well inside the grace.
//! 2. A child that ignores TERM gets SIGKILL after the grace: status 137,
//!    no sooner than the grace and within a bound after it.
//! 3. A grace of 0, written or left out, sends SIGKILL at once: status 137
//!    although the child traps TERM.
//! 4. A child reaped during the grace is never signalled again (pid reuse
//!    safety): under strace, one kill(pid, SIGTERM) and no SIGKILL to it.
//! 5. Group vs single: with `group: true` the TERM and the KILL reach the
//!    group, a grandchild that ignores TERM included, even after its leader
//!    exited cleanly, and also when its Process was let go during the
//!    grace (the leader stays a zombie until the KILL); without, the
//!    grandchild gets nothing.
//!    A stop after `p.killGroup()`, or after `p.kill()` on an ungrouped
//!    child, keeps that TERM's deadline and sends no second TERM, also
//!    when that TERM's clock read failed; after `p.kill()` on a group's
//!    leader alone, the stop still sends the group its TERM. The grace
//!    counts from the stop's TERM, not from the clock read its pass began
//!    with (a test hook stalls the pass before the TERM). A `--dev` or
//!    prod build without that hook ignores its variable.
//! 6. `proc.output`: a timeout's and too much output's kill give the
//!    TERM-trapping child its grace (its trap runs), and a stop of the
//!    call's task does too; with 0 the trap never runs. A timeout keeps
//!    both pipes read through the grace, an input write that meets its
//!    deadline stops the child, a feeder that starts after its deadline
//!    does too (the carried module's own functions), a drain whose stop
//!    comes late reads on through the grace counted from that stop's
//!    TERM (the carried functions again), a stop during the
//!    call's grace keeps its deadline with no second TERM, and with
//!    `group:` the TERM reaches the group and the SIGKILL comes after the
//!    whole grace. A grandchild that holds the other output pipe, or the
//!    child's standard input, holds the call no longer than the grace, and
//!    a TERM that races the child's own exit (or a 1 ms deadline) returns
//!    with the child, not after the grace. Each part keeps its failure's
//!    cause before it asks for the stop, and a stop whose SIGKILL comes
//!    late waits only the rest of the grace (the carried functions); a
//!    deadline met during the grace does not hide the stop's cause.
//! 7. The checker: literals outside 0..600000 are compile errors on both
//!    calls, a non-int is a type error with the label's help, a misnamed
//!    label says to write `stop_grace_ms:`, node refuses a grace other than
//!    the literal 0 and takes `stop_grace_ms: 0`.
//! 8. At run time a grace outside the range, or a positive grace beside
//!    `detach: true` or `contain: true`, starts nothing and says why.
//! 9. The program's end: when `main` returns during a grace, the
//!    end waits it out and then sends the SIGKILL, to the child or to
//!    what is left of its group, and ends sooner once the child, or its
//!    whole group, has ended; a group its count sees empty still gets the
//!    SIGKILL (a scan hook hides a member). A stop no pass made is made
//!    by the end (a hook keeps the passes' `killStopping` and `letGo`
//!    from it). The leader stays unreaped through the wait. A SIGTERM during the
//!    wait cuts it short unless `main` holds `signals`.
//! 10. A stale readiness event for a reused exit-watch number never marks
//!     a running child's watch as fired (a hook adds one for each watch to
//!     every pass), so its release keeps the watch until its reap, and a
//!     waited child is still reaped at its exit.
//! 11. Task cancellation with `stop_grace_ms:` keeps dropped child-to-parent
//!     pipes (`stdout`, `stderr`, `pty`, and child-to-parent `pipes:` entries)
//!     open and drained until EOF, exit, or grace end — including on early
//!     handoff before `killStopping` runs and through `settleGraces` at program
//!     end — so a `group: true` shell or any child that writes during its
//!     SIGTERM handler finishes cleanly instead of dying by SIGPIPE or staying
//!     blocked on a full pipe, and closes all adopted descriptors once the
//!     child or its grace ends.
//!
//! Signals in these tests go only to processes the test's own programs
//! started, by a pid they printed or wrote to a file; never by a pattern.
//! Item 9 signals no fixture: it reads each by its pid and a mark in its
//! command line, and each fixture's loop ends by itself. Its only signals
//! go to the test's own child, unreaped until it is waited for: the
//! program, or in an `Ending::subreaper` run the perl reaper
//! (`SUBREAPER`). These are a SIGTERM (`signal_after`, never in a
//! subreaper run) and, on a 20 s timeout, a SIGKILL. The reaper polls the
//! program with WNOHANG waits and, if one still finds it unreaped at 18 s,
//! SIGKILLs it (so the pid is still the program's) and reaps it, so a
//! timeout never leaves the program running; it then writes `timeout` to
//! its file, which the test counts as its own timeout.
#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

#[path = "support/key_value.rs"]
mod key_value;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_stop_grace")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built with `lsc build --dev` into `dir`.
fn built(dir: &Path, source: &str) -> PathBuf {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "build failed:\n{}", text(&out.stderr));
    exe
}

/// `source` built and run in a fresh directory, with `args`.
fn ran(name: &str, source: &str, args: &[&str]) -> (PathBuf, Output) {
    let dir = fresh(name);
    let exe = built(&dir, source);
    let out = Command::new(&exe).args(args).current_dir(&dir).output().unwrap();
    (dir, out)
}

/// `lsc check` of `source`, with `extra` flags.
fn checked(name: &str, source: &str, extra: &[&str]) -> Output {
    let dir = fresh(name);
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let mut args = vec!["check"];
    args.extend_from_slice(extra);
    args.push(src.to_str().unwrap());
    lsc(&args)
}

/// The value after `key=` in `out`'s lines.
fn field(out: &str, key: &str) -> String {
    key_value::key_value(out.lines(), key)
        .unwrap_or_else(|| panic!("no {key}= in:\n{out}"))
        .trim()
        .to_string()
}

fn millis(out: &str) -> u64 {
    field(out, "elapsed_ms").parse().unwrap()
}

/// A program whose task starts `script` under `/bin/sh -c` with the given
/// extra labels, hands the Process to `main` once the child printed
/// `ready`, and is cancelled; `main` then waits for the child and prints
/// its status and how long after the cancel it ended.
fn stopped_program(script: &str, labels: &str) -> String {
    format!(
        r#"
fn runChild[proc](ch: Channel<Process>) -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}]{labels})
  p = started!
  _ <= p.stdout.read(max: 6)
  _ <= ch.send(p)
  _ <= p.wait()
  null

fn main[proc, clock, task, log]() -> null | IoError:
  ch = Channel<Process>(capacity: 1)
  h = task runChild(ch)
  got <= ch.receive()
  if got is null:
    _ <= h.cancel()
    return null
  p = got
  log(f'pid=${{p.pid}}')
  begun = clock.monoNs()
  _ <= h.cancel()
  status <= p.wait()
  ended = clock.monoNs()
  log(f'status=${{status!}}')
  log(f'elapsed_ms=${{ended.sub(begun, saturate) / 1000000}}')
  null
"#
    )
}

const TRAPS_TERM: &str = "trap 'exit 3' TERM; echo ready; while :; do sleep 0.05; done";
const IGNORES_TERM: &str = "trap '' TERM; echo ready; while :; do sleep 0.05; done";

/// 1. A child that traps TERM and exits within the grace gets no SIGKILL.
#[test]
fn a_child_that_traps_term_ends_cleanly_within_the_grace() {
    let (_, out) = ran("traps", &stopped_program(TRAPS_TERM, ", stop_grace_ms: 5000"), &[]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "status"), "3", "the trap's exit, not SIGKILL's 137:\n{stdout}");
    assert!(millis(&stdout) < 4000, "it ended well inside the 5000 ms grace:\n{stdout}");
}

/// 2. A child that ignores TERM gets SIGKILL once the grace has passed,
///    and not much later. The readiness thread polls with a 10 ms timeout;
///    scheduling, lock contention, and pass work can delay escalation.
#[test]
fn a_child_that_ignores_term_gets_sigkill_after_the_grace() {
    let (_, out) = ran("ignores", &stopped_program(IGNORES_TERM, ", stop_grace_ms: 800"), &[]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "status"), "137", "SIGKILL:\n{stdout}");
    let ms = millis(&stdout);
    assert!(ms >= 750, "no SIGKILL before the grace ({ms} ms):\n{stdout}");
    assert!(ms < 3800, "the SIGKILL came within a bound of the grace ({ms} ms):\n{stdout}");
}

/// 3. A grace of 0, written or left out, is today's SIGKILL at once, so a
///    child that traps TERM never runs its trap.
#[test]
fn a_grace_of_zero_sends_sigkill_at_once() {
    for labels in [", stop_grace_ms: 0", ""] {
        let (_, out) = ran("zero", &stopped_program(TRAPS_TERM, labels), &[]);
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{labels}: {stdout}{}", text(&out.stderr));
        assert_eq!(field(&stdout, "status"), "137", "{labels:?}: SIGKILL, not the trap:\n{stdout}");
        assert!(millis(&stdout) < 2000, "{labels:?}: at once:\n{stdout}");
    }
}

/// Whether strace can trace a program here (it may be missing, or ptrace
/// may be refused).
#[cfg(target_os = "linux")]
fn strace_works() -> bool {
    Command::new("strace")
        .args(["-f", "-e", "trace=none", "-o", "/dev/null", "/bin/true"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// The `kill(...)` calls in an strace log, as (target, signal name).
#[cfg(target_os = "linux")]
fn kills(log: &str) -> Vec<(String, String)> {
    log.lines()
        .filter_map(|l| {
            let at = l.find("kill(")?;
            let rest = &l[at + 5..];
            let close = rest.find(')')?;
            let mut parts = rest[..close].split(", ");
            Some((parts.next()?.to_string(), parts.next()?.to_string()))
        })
        .collect()
}

/// 4. A child reaped during the grace is never signalled again: its pid
///    could belong to another process by then. The program stays up past
///    the grace's end, so a SIGKILL that the reap did not cancel would show
///    in the trace.
#[test]
#[cfg(target_os = "linux")]
fn a_child_reaped_during_the_grace_is_never_signalled_again() {
    if !strace_works() {
        eprintln!("SKIP: strace is missing or cannot trace here");
        return;
    }
    let source = stopped_program(TRAPS_TERM, ", stop_grace_ms: 1500")
        .replace("  log(f'elapsed_ms=", "  await clock.sleepMs(2500)\n  log(f'elapsed_ms=");
    let dir = fresh("reaped");
    let exe = built(&dir, &source);
    let log = dir.join("strace.log");
    let out = Command::new("strace")
        .args(["-f", "-e", "trace=kill", "-o", log.to_str().unwrap(), exe.to_str().unwrap()])
        .output()
        .unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "status"), "3", "{stdout}");
    let pid = field(&stdout, "pid");
    let traced = std::fs::read_to_string(&log).unwrap();
    let to_child: Vec<_> = kills(&traced).into_iter().filter(|(target, _)| *target == pid).collect();
    assert_eq!(to_child, vec![(pid.clone(), "SIGTERM".to_string())], "one TERM, no KILL:\n{traced}");
}

/// A program whose task starts a `/bin/sh` that leaves a grandchild ignoring
/// TERM in the background and prints both pids, with `labels`; the task is
/// cancelled while `main` holds the Process (so a `group:` leader stays a
/// zombie). `main` then reports whether the grandchild still runs at
/// `check_ms` after the cancel, and kills it by its pid if it does.
fn family_program(labels: &str, check_ms: u64) -> String {
    let script = "trap 'exit 3' TERM; (trap '' TERM; while :; do sleep 0.05; done) & echo $$ $!; wait";
    format!(
        r#"
fn runChild[proc](ch: Channel<Process>) -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}]{labels})
  p = started!
  _ <= ch.send(p)
  _ <= p.wait()
  null

fn alive[proc](pid: str) -> bool:
  r <= proc.output("/bin/sh", args: ["-c", "kill -0 " + pid + " 2>/dev/null"], timeout_ms: 5000)
  if r is IoError: return false
  r.status == 0

fn main[proc, clock, task, log]() -> null | IoError:
  ch = Channel<Process>(capacity: 1)
  h = task runChild(ch)
  got <= ch.receive()
  if got is null:
    _ <= h.cancel()
    return null
  p = got
  line <= p.stdout.read(max: 100)
  let t = ""
  if line is Bytes:
    decoded = line.text()
    if decoded is str: now t = decoded
  pids = t.trim().split(" ")
  grandchild = pids.get(1) ?: ""
  log(f'grandchild=${{grandchild}}')
  _ <= h.cancel()
  status <= p.wait()
  log(f'status=${{status!}}')
  await clock.sleepMs({check_ms})
  runs <= alive(grandchild)
  log(f'grandchild_runs=${{runs}}')
  if runs: _ <= proc.output("/bin/sh", args: ["-c", "kill -9 " + grandchild], timeout_ms: 5000)
  null
"#
    )
}

/// 5. With `group: true`, the TERM reaches the whole group, and the KILL
///    after the grace reaches what is left of it although the leader exited
///    cleanly (it stays a zombie while its Process is held).
#[test]
fn with_group_the_grace_and_the_kill_reach_the_group() {
    let (_, out) = ran("group", &family_program(", group: true, stop_grace_ms: 600", 2500), &[]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "status"), "3", "the leader's trap ran:\n{stdout}");
    assert_eq!(field(&stdout, "grandchild_runs"), "false", "the group's KILL ended it:\n{stdout}");
}

/// 5. With `group: true`, a leader whose Process is let go while its grace
///    runs still stays a zombie until the group's KILL: the task keeps the
///    Process to itself and is cancelled, so the Process is released as the
///    task ends; the leader's trap exits at once, and the grandchild, which
///    ignores TERM, must still end after the grace. Were the leader reaped
///    at its exit, its group's id could be another's and the KILL would not
///    be sent (`reapLeader`).
#[test]
fn a_released_group_leader_keeps_its_group_for_the_kill() {
    let script = "trap 'exit 3' TERM; (trap '' TERM; while :; do sleep 0.05; done) & echo $$ $!; wait";
    let source = format!(
        r#"
fn runChild[proc](ch: Channel<str>) -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}], group: true, stop_grace_ms: 600)
  p = started!
  line <= p.stdout.read(max: 100)
  let t = ""
  if line is Bytes:
    decoded = line.text()
    if decoded is str: now t = decoded
  _ <= ch.send(t)
  _ <= p.wait()
  null

fn alive[proc](pid: str) -> bool:
  r <= proc.output("/bin/sh", args: ["-c", "kill -0 " + pid + " 2>/dev/null"], timeout_ms: 5000)
  if r is IoError: return false
  r.status == 0

fn main[proc, clock, task, log]() -> null | IoError:
  ch = Channel<str>(capacity: 1)
  h = task runChild(ch)
  got <= ch.receive()
  if got is null:
    _ <= h.cancel()
    return null
  pids = got.trim().split(" ")
  grandchild = pids.get(1) ?: ""
  log(f'grandchild=${{grandchild}}')
  _ <= h.cancel()
  await clock.sleepMs(2500)
  runs <= alive(grandchild)
  log(f'grandchild_runs=${{runs}}')
  if runs: _ <= proc.output("/bin/sh", args: ["-c", "kill -9 " + grandchild], timeout_ms: 5000)
  null
"#
    );
    let (_, out) = ran("released", &source, &[]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert!(!field(&stdout, "grandchild").is_empty(), "{stdout}");
    assert_eq!(field(&stdout, "grandchild_runs"), "false", "the group's KILL ended it:\n{stdout}");
}

/// 5. Without `group:`, only the child is signalled: the grandchild runs on.
#[test]
fn without_group_only_the_child_is_signalled() {
    let (_, out) = ran("single", &family_program(", stop_grace_ms: 600", 1500), &[]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "status"), "3", "{stdout}");
    assert_eq!(field(&stdout, "grandchild_runs"), "true", "nothing reached the grandchild:\n{stdout}");
}

/// A `proc.output` program: `script` under `/bin/sh -c`, with `labels`;
/// it prints the call's error kind and how long the call took.
fn output_program(script: &str, labels: &str) -> String {
    format!(
        r#"
fn main[proc, clock, log]() -> null | IoError:
  begun = clock.monoNs()
  r <= proc.output("/bin/sh", args: ["-c", {script:?}]{labels})
  ended = clock.monoNs()
  let kind = "ok"
  if r is IoError: now kind = "other"
  if r is TooLargeError: now kind = "too_large"
  if r is TimedOutError: now kind = "timed_out"
  log(f'kind=${{kind}}')
  log(f'elapsed_ms=${{ended.sub(begun, saturate) / 1000000}}')
  null
"#
    )
}

const MARKS_TERM: &str = "trap 'echo bye > mark; exit 3' TERM; while :; do sleep 0.05; done";

/// 6. `proc.output`'s timeout kill gives a TERM-trapping child its grace.
#[test]
fn an_output_timeout_gives_the_grace() {
    let (dir, out) =
        ran("out-timeout", &output_program(MARKS_TERM, ", timeout_ms: 300, stop_grace_ms: 4000"), &[]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "kind"), "timed_out", "{stdout}");
    assert!(dir.join("mark").exists(), "the trap ran:\n{stdout}");
    assert!(millis(&stdout) < 3500, "the call ended with the child, not the grace:\n{stdout}");
}

/// 6. A graced call whose child ends on its own returns as without a
///    grace: its status and both streams, at once, with no stop asked
///    (`collectGraced`'s success road: both drains keep their output, the
///    wait returns a status, and `graceStop` returns on the closed channel
///    with no ask). With `group:`, a wrongly asked stop would show as a
///    return after the group's whole grace.
#[test]
fn a_graced_output_call_that_succeeds_returns_its_output() {
    for (name, labels) in [
        ("plain", ", timeout_ms: 5000, stop_grace_ms: 3000"),
        ("group", ", timeout_ms: 5000, stop_grace_ms: 3000, group: true"),
    ] {
        let source = format!(
            r#"
fn main[proc, clock, log]() -> null | IoError:
  begun = clock.monoNs()
  r <= proc.output("/bin/sh", args: ["-c", "echo out; echo err >&2; exit 4"]{labels})
  ended = clock.monoNs()
  if r is IoError:
    log("kind=error")
    return null
  log(f'status=${{r.status}}')
  log(f'out=${{r.stdout.textLossy().trim()}}|${{r.stdout.length()}}')
  log(f'err=${{r.stderr.textLossy().trim()}}|${{r.stderr.length()}}')
  log(f'elapsed_ms=${{ended.sub(begun, saturate) / 1000000}}')
  null
"#
        );
        let (_, out) = ran(&format!("out-success-{name}"), &source, &[]);
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{name}: {stdout}{}", text(&out.stderr));
        assert_eq!(field(&stdout, "status"), "4", "{name}: {stdout}");
        assert_eq!(field(&stdout, "out"), "out|4", "{name}: stdout is `out\\n`:\n{stdout}");
        assert_eq!(field(&stdout, "err"), "err|4", "{name}: stderr is `err\\n`:\n{stdout}");
        let ms = millis(&stdout);
        assert!(ms < 2000, "{name}: returned with the child, not after a grace ({ms} ms):\n{stdout}");
    }
}

/// 6. With a grace of 0, the timeout's SIGKILL leaves the trap unrun.
#[test]
fn an_output_timeout_without_grace_kills_at_once() {
    let (dir, out) = ran("out-zero", &output_program(MARKS_TERM, ", timeout_ms: 300"), &[]);
    let stdout = text(&out.stdout);
    assert_eq!(field(&stdout, "kind"), "timed_out", "{stdout}");
    assert!(!dir.join("mark").exists(), "SIGKILL, no trap:\n{stdout}");
}

/// 6. A child that ignores TERM ends the call after the timeout and the
///    grace, by SIGKILL.
#[test]
fn an_output_timeout_kills_after_the_grace() {
    let script = "trap '' TERM; while :; do sleep 0.05; done";
    let (_, out) = ran("out-ignores", &output_program(script, ", timeout_ms: 300, stop_grace_ms: 700"), &[]);
    let stdout = text(&out.stdout);
    assert_eq!(field(&stdout, "kind"), "timed_out", "{stdout}");
    let ms = millis(&stdout);
    assert!(ms >= 950, "timeout plus grace ({ms} ms):\n{stdout}");
    assert!(ms < 4500, "bounded ({ms} ms):\n{stdout}");
}

/// 6. Too much output gives the grace too.
#[test]
fn too_much_output_gives_the_grace() {
    let script =
        "trap 'echo bye > mark; exit 3' TERM; head -c 100000 /dev/zero; while :; do sleep 0.05; done";
    let (dir, out) = ran(
        "out-large",
        &output_program(script, ", timeout_ms: 20000, max_bytes: 1000, stop_grace_ms: 4000"),
        &[],
    );
    let stdout = text(&out.stdout);
    assert_eq!(field(&stdout, "kind"), "too_large", "{stdout}");
    assert!(dir.join("mark").exists(), "the trap ran:\n{stdout}");
}

/// 6. A stop of the task that runs `proc.output` gives the grace as well.
#[test]
fn a_stopped_output_call_gives_the_grace() {
    let source = format!(
        r#"
fn call[proc]() -> null | IoError:
  _ <= proc.output("/bin/sh", args: ["-c", {MARKS_TERM:?}], timeout_ms: 60000, stop_grace_ms: 4000)
  null

fn main[proc, clock, task, log]():
  h = task call()
  await clock.sleepMs(500)
  r <= h.cancel()
  log(f'cancelled=${{r is CancelledError}}')
  await clock.sleepMs(1500)
"#
    );
    let (dir, out) = ran("out-stopped", &source, &[]);
    let stdout = text(&out.stdout);
    assert_eq!(field(&stdout, "cancelled"), "true", "{stdout}{}", text(&out.stderr));
    assert!(dir.join("mark").exists(), "the trap ran:\n{stdout}");
}

/// 6. A timeout keeps both pipes drained through the grace: a TERM handler
///    that writes more than a pipe holds to its standard output, then to
///    its standard error, finishes its cleanup. Were the drains to stop at
///    the timeout, its writes would meet a closed pipe and `head` would
///    fail, so no mark.
#[test]
fn a_timeout_drains_through_the_grace() {
    let script = "trap 'head -c 300000 /dev/zero || exit 9; head -c 300000 /dev/zero >&2 || exit 9; echo bye > mark; exit 3' TERM; while :; do sleep 0.05; done";
    let (dir, out) = ran(
        "out-drains",
        &output_program(script, ", timeout_ms: 300, max_bytes: 1000000, stop_grace_ms: 4000"),
        &[],
    );
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "kind"), "timed_out", "{stdout}");
    assert!(dir.join("mark").exists(), "the handler's writes were read:\n{stdout}");
}

/// 6. Input still being written at the deadline: the child closed its
///    output at once and reads no input, so only the write of `input`
///    meets the deadline, with both output pipes at their end; the call
///    still stops the child (its trap runs) and returns. This integration test covers a timed-out write; it
///    does not cover a feeder that starts after its deadline, which
///    `an_expired_feeder_stops_its_child` drives through the carried
///    module's own `feed` and `feedGraced`.
#[test]
fn a_timed_out_input_write_stops_the_child() {
    let script = "exec >/dev/null 2>&1; trap 'echo bye > mark; exit 3' TERM; while :; do sleep 0.05; done";
    let source = format!(
        r#"
fn main[proc, clock, log]() -> null | IoError:
  mut big = Bytes.withCapacity(1048576)
  while big.length() < 1048576:
    now big.push(120)
  begun = clock.monoNs()
  r <= proc.output("/bin/sh", args: ["-c", {script:?}], input: big, timeout_ms: 300, stop_grace_ms: 4000)
  ended = clock.monoNs()
  log(f'timed_out=${{r is TimedOutError}}')
  log(f'elapsed_ms=${{ended.sub(begun, saturate) / 1000000}}')
  null
"#
    );
    let (dir, out) = ran("out-feed", &source, &[]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "timed_out"), "true", "{stdout}");
    assert!(dir.join("mark").exists(), "the child got its TERM:\n{stdout}");
    assert!(millis(&stdout) < 3500, "the call ended with the child:\n{stdout}");
}

/// 6. A stop of the call's task after the timeout's SIGTERM keeps that
///    grace: no second SIGTERM, and the SIGKILL at the first one's
///    deadline. The child counts each TERM it gets and runs on; the task
///    is cancelled 1.2 s into a 3 s grace. It must still run at 2.8 s from
///    the start, before the first deadline (3.3 s), so a stop that dropped
///    the recorded deadline and killed at once fails; and it must be gone
///    at 4 s, so a restarted grace (deadline 4.5 s) fails too.
#[test]
fn a_stop_during_an_output_grace_keeps_its_deadline() {
    let script = "echo $$ > pid; trap 'echo t >> terms' TERM; while :; do sleep 0.05; done";
    let source = format!(
        r#"
fn call[proc]() -> null | IoError:
  _ <= proc.output("/bin/sh", args: ["-c", {script:?}], timeout_ms: 300, stop_grace_ms: 3000)
  null

fn main[proc, clock, task, log]():
  h = task call()
  await clock.sleepMs(1500)
  r <= h.cancel()
  log(f'cancelled=${{r is CancelledError}}')
  await clock.sleepMs(1300)
  early <= proc.output("/bin/sh", args: ["-c", "kill -0 $(cat pid) 2>/dev/null"], timeout_ms: 5000)
  log(f'early_runs=${{early is ProcessOutput and early.status == 0}}')
  await clock.sleepMs(1200)
  alive <= proc.output("/bin/sh", args: ["-c", "kill -0 $(cat pid) 2>/dev/null"], timeout_ms: 5000)
  runs = alive is ProcessOutput and alive.status == 0
  log(f'runs=${{runs}}')
  if runs: _ <= proc.output("/bin/sh", args: ["-c", "kill -9 $(cat pid)"], timeout_ms: 5000)
"#
    );
    let (dir, out) = ran("out-cancel-grace", &source, &[]);
    let stdout = text(&out.stdout);
    assert_eq!(field(&stdout, "cancelled"), "true", "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "early_runs"), "true", "no KILL before the first deadline:\n{stdout}");
    assert_eq!(field(&stdout, "runs"), "false", "the KILL came at the first deadline:\n{stdout}");
    let terms = std::fs::read_to_string(dir.join("terms")).unwrap_or_default();
    assert_eq!(terms.lines().count(), 1, "one SIGTERM:\n{terms}");
}

/// 6. `proc.output` with `group: true`: the group's SIGKILL waits out the
///    whole grace although the leader ended at once, so a member that
///    ignores TERM runs through the grace, then dies. Both a leader that
///    exits on the TERM and one that had exited before the deadline (its
///    member holds the pipes). The member
///    is orphaned once its leader is gone, so after its KILL it can stay a
///    zombie until init reaps it: the check counts it as running only if
///    `kill -0` still reaches it for 2 s.
#[test]
fn an_output_group_gets_its_kill_after_the_whole_grace() {
    for (name, script) in [
        ("term", "trap 'exit 3' TERM; (trap '' TERM; while :; do sleep 0.05; done) & echo $! > gc; wait"),
        ("gone", "(trap '' TERM; while :; do sleep 0.05; done) & echo $! > gc; exit 0"),
        // The member marks the TERM it gets and ends: the TERM went to the
        // group, not to the leader alone.
        (
            "marks",
            "trap 'exit 3' TERM; (trap 'echo m > mmark; exit 0' TERM; while :; do sleep 0.05; done) & echo $! > gc; wait",
        ),
    ] {
        let source = format!(
            r#"
fn main[proc, clock, log]() -> null | IoError:
  begun = clock.monoNs()
  r <= proc.output("/bin/sh", args: ["-c", {script:?}], group: true, timeout_ms: 300, stop_grace_ms: 1500)
  ended = clock.monoNs()
  log(f'timed_out=${{r is TimedOutError}}')
  log(f'elapsed_ms=${{ended.sub(begun, saturate) / 1000000}}')
  alive <= proc.output("/bin/sh", args: ["-c", "i=0; while kill -0 $(cat gc) 2>/dev/null; do i=$((i+1)); [ $i -ge 40 ] && exit 0; sleep 0.05; done; exit 1"], timeout_ms: 5000)
  runs = alive is ProcessOutput and alive.status == 0
  log(f'runs=${{runs}}')
  if runs: _ <= proc.output("/bin/sh", args: ["-c", "kill -9 $(cat gc)"], timeout_ms: 5000)
  null
"#
        );
        let (dir, out) = ran(&format!("out-group-{name}"), &source, &[]);
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{name}: {stdout}{}", text(&out.stderr));
        assert_eq!(field(&stdout, "timed_out"), "true", "{name}: {stdout}");
        let ms = millis(&stdout);
        assert!(ms >= 1750, "{name}: the call waited out the grace ({ms} ms):\n{stdout}");
        assert!(ms < 6000, "{name}: bounded ({ms} ms):\n{stdout}");
        assert_eq!(field(&stdout, "runs"), "false", "{name}: the group's KILL ended it:\n{stdout}");
        if name == "marks" {
            assert!(dir.join("mmark").exists(), "{name}: the member got the group's TERM:\n{stdout}");
        }
    }
}

/// 5. `p.kill()` on a group's leader reaches the leader alone, so a stop
///    of the task afterwards still sends the whole group its SIGTERM: a
///    member that traps TERM marks it.
#[test]
fn a_stop_after_kill_on_a_group_leader_still_terms_the_group() {
    let script = "echo $$ > pid; trap 'echo t >> terms' TERM; (trap 'echo m > mmark; exit 0' TERM; while :; do sleep 0.05; done) & echo ready; while :; do sleep 0.05; done";
    let source = format!(
        r#"
fn runChild[proc](ch: Channel<Process>) -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}], group: true, stop_grace_ms: 1500)
  p = started!
  _ <= p.stdout.read(max: 6)
  _ <= ch.send(p)
  _ <= p.wait()
  null

fn main[proc, clock, task, log]():
  ch = Channel<Process>(capacity: 1)
  h = task runChild(ch)
  got <= ch.receive()
  if got is null:
    _ <= h.cancel()
    return
  p = got
  await clock.sleepMs(300)
  now p.kill(force: false)
  await clock.sleepMs(500)
  r <= h.cancel()
  log(f'cancelled=${{r is CancelledError}}')
  status <= p.wait()
  if status is int:
    log(f'status=${{status}}')
  else:
    log("status=error")
  await clock.sleepMs(300)
"#
    );
    let dir = fresh("kill-leader-cancel");
    let exe = built(&dir, &source);
    let (out, timed_out) = run_within(&dir, &exe, &[], 30);
    let stdout = text(&out.stdout);
    assert!(!timed_out, "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "cancelled"), "true", "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "status"), "137", "the leader got the KILL after the grace:\n{stdout}");
    assert!(dir.join("mmark").exists(), "the member got the stop's group TERM:\n{stdout}");
}

/// 7. The checker.
#[test]
fn the_checker_holds_the_label_to_its_range_and_type() {
    let start = |grace: &str| {
        format!("fn main[proc]():\n  _ <= proc.start(\"/bin/true\", args: [], stop_grace_ms: {grace})\n")
    };
    let output = |grace: &str| {
        format!(
            "fn main[proc]():\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 1000, stop_grace_ms: {grace})\n"
        )
    };
    for grace in ["600001", "-1", "99999999999999999999"] {
        for source in [start(grace), output(grace)] {
            let out = checked("range", &source, &[]);
            let err = text(&out.stderr);
            assert!(!out.status.success(), "{grace}: refused:\n{source}");
            assert!(err.contains("`stop_grace_ms:` must be in 0..600000"), "{grace}:\n{err}");
        }
    }
    for grace in ["0", "600000", "5000", "-0"] {
        for source in [start(grace), output(grace)] {
            let out = checked("in-range", &source, &[]);
            assert!(out.status.success(), "{grace}:\n{}", text(&out.stderr));
        }
    }
    for source in [start("\"5s\""), output("\"5s\"")] {
        let err = text(&checked("type", &source, &[]).stderr);
        assert!(err.contains("`stop_grace_ms:` takes an int from 0 to 600000"), "{err}");
    }
    let misnamed = "fn main[proc]():\n  _ <= proc.start(\"/bin/true\", args: [], grace_ms: 5000)\n";
    let err = text(&checked("misnamed", misnamed, &[]).stderr);
    assert!(err.contains("write `stop_grace_ms: 5000`"), "{err}");
    let misnamed =
        "fn main[proc]():\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 1000, kill_after: 5)\n";
    let err = text(&checked("misnamed-output", misnamed, &[]).stderr);
    assert!(err.contains("write `stop_grace_ms: 5000`"), "{err}");
    for source in [start("5000"), output("5000")] {
        let out = checked("node", &source, &["--target", "node"]);
        let err = text(&out.stderr);
        assert!(!out.status.success(), "node refuses:\n{source}");
        assert!(err.contains("`stop_grace_ms:` is native only"), "{err}");
    }
    for source in [start("0"), output("0")] {
        let out = checked("node-zero", &source, &["--target", "node"]);
        assert!(out.status.success(), "node takes 0:\n{}", text(&out.stderr));
    }
}

/// 8. At run time: a grace outside the range, or a positive grace beside
///    `detach:` or `contain:`, starts nothing and says why, on
///    `proc.start` and on `proc.output` alike. 4294968296 is
///    2^32 + 1000: without the int32 guard in `processStartSettings` it
///    would wrap to a valid 1000 ms. These refusals come first in
///    `startCall`, before any containment setup, so they hold on Linux and
///    macOS alike.
#[test]
fn a_grace_the_start_cannot_hold_starts_nothing() {
    let source = r#"
fn tryStart[proc, log](grace: int, detach: bool, contain: bool):
  p <= proc.start("/bin/sh", args: ["-c", "echo started > started"], detach: detach, contain: contain, stop_grace_ms: grace)
  if p is InvalidError:
    log("invalid " + p.message)
  elif p is UnsupportedError:
    log("unsupported " + p.message)
  elif p is IoError:
    log("other " + p.message)
  else:
    log("started")

fn tryOutput[proc, log](grace: int, contain: bool):
  o <= proc.output("/bin/sh", args: ["-c", "echo started > started"], timeout_ms: 5000, contain: contain, stop_grace_ms: grace)
  if o is InvalidError:
    log("output invalid " + o.message)
  elif o is UnsupportedError:
    log("output unsupported " + o.message)
  elif o is IoError:
    log("output other " + o.message)
  else:
    log("output ran")

fn main[proc, log]():
  await tryStart(600001, false, false)
  await tryStart(-5, false, false)
  await tryStart(1000, true, false)
  await tryStart(1000, false, true)
  await tryStart(4294968296, false, false)
  await tryOutput(1000, true)
  await tryOutput(600001, false)
"#;
    let (dir, out) = ran("runtime-range", source, &[]);
    let stdout = text(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 7, "{stdout}{}", text(&out.stderr));
    // proc.output goes through the same `startCall` (reference.md 3.7).
    assert!(lines[5].starts_with("output unsupported ") && lines[5].contains("contain: true"), "{stdout}");
    assert!(lines[6].starts_with("output invalid ") && lines[6].contains("must be in 0..600000"), "{stdout}");
    assert!(
        lines[4].starts_with("invalid ") && lines[4].contains("must be in 0..600000"),
        "2^32 + 1000 must not wrap: {stdout}"
    );
    assert!(lines[0].starts_with("invalid ") && lines[0].contains("must be in 0..600000"), "{stdout}");
    assert!(lines[1].starts_with("invalid ") && lines[1].contains("must be in 0..600000"), "{stdout}");
    assert!(lines[2].starts_with("invalid ") && lines[2].contains("detached child"), "{stdout}");
    assert!(lines[3].starts_with("unsupported ") && lines[3].contains("contain: true"), "{stdout}");
    assert!(!dir.join("started").exists(), "nothing started");
}

/// `exe` run in `dir` with `env`, its output in files there, for at most
/// `secs` seconds. A program still running then is killed, and so is the
/// child whose pid it wrote to `dir/pid`, if any (a process this test's
/// own program started); the result then says so as a failed status.
fn run_within(dir: &Path, exe: &Path, env: &[(&str, &str)], secs: u64) -> (Output, bool) {
    let stdout = std::fs::File::create(dir.join("out.txt")).unwrap();
    let stderr = std::fs::File::create(dir.join("err.txt")).unwrap();
    let mut cmd = Command::new(exe);
    cmd.current_dir(dir).stdout(stdout).stderr(stderr);
    for (key, value) in env {
        cmd.env(key, value);
    }
    let mut child = cmd.spawn().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if std::time::Instant::now() >= deadline {
            timed_out = true;
            let _ = child.kill();
            break child.wait().unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    if timed_out && let Ok(pid) = std::fs::read_to_string(dir.join("pid")) {
        let _ = Command::new("kill").args(["-9", pid.trim()]).status();
    }
    let out = Output {
        status,
        stdout: std::fs::read(dir.join("out.txt")).unwrap_or_default(),
        stderr: std::fs::read(dir.join("err.txt")).unwrap_or_default(),
    };
    (out, timed_out)
}

/// The named top-level functions of compiler/lsc/carried/proc_output.lsc,
/// the module lsc links into every program that calls `proc.output`, as
/// that file writes them: each from its `fn` line to the next line that
/// starts in column 0 with neither `)` nor nothing. The carried module
/// calls its own waiting helper `graceEscalate` with no `await`, which a
/// user program must write (the two checkers disagree), so that
/// one call takes its `await` here.
fn carried(names: &[&str]) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("compiler/lsc/carried/proc_output.lsc");
    let source = std::fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = source.lines().collect();
    let mut out = String::new();
    for name in names {
        let start = lines
            .iter()
            .position(|l| l.starts_with(&format!("fn {name}[")) || l.starts_with(&format!("fn {name}(")))
            .unwrap_or_else(|| panic!("no fn {name} in proc_output.lsc"));
        let mut end = start + 1;
        while end < lines.len()
            && (lines[end].is_empty() || lines[end].starts_with(' ') || lines[end].starts_with(')'))
        {
            end += 1;
        }
        let body = lines[start..end].join("\n");
        out.push_str(&body.replace("  graceEscalate(child,", "  await graceEscalate(child,"));
        out.push_str("\n\n");
    }
    out
}

/// 6. A nonempty input whose feeder first runs after the call's deadline
///    stops the child, for a call without a grace (`feed`: SIGKILL, so the
///    TERM trap never runs) and with one (`feedGraced` asks `graceStop`,
///    so the trap runs). The road no integration test can place: the
///    carried module's own functions, taken from its file, are called
///    with a start a second in the past and a 300 ms timeout, on a real
///    child that has closed its output and runs on. Before this the
///    grace-0 `feed` returned without the stop, and the call's unbounded
///    wait for such a child never ended.
#[test]
fn an_expired_feeder_stops_its_child() {
    let functions = carried(&[
        "feed",
        "feedGraced",
        "graceStop",
        "graceEscalate",
        "stop",
        "containsTree",
        "treeKill",
        "remaining",
        "clockError",
        "clockMessage",
        "isClockError",
    ]);
    let script = "echo $$ > pid; trap 'echo bye > mark; exit 3' TERM; echo ready; exec >/dev/null; while :; do sleep 0.05; done";
    for (name, graced) in [("grace0", false), ("graced", true)] {
        let (call, join) = if graced {
            (
                "  stops = Channel<int>(capacity: 1)\n  begins = Channel<int>(capacity: 2)\n  stopper = task graceStop(p, stops, begins, false, 3000)\n  faults = Channel<IoError>(capacity: 8)\n  fed <= feedGraced(p, input, start, 300, stops, faults)\n",
                "  await stopper\n",
            )
        } else {
            ("  fed <= feed(p, input, start, 300, false, false)\n", "")
        };
        let source = format!(
            r#"{functions}
fn main[proc, clock, task, log]() -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}])
  p = started!
  _ <= p.stdout.read(max: 6)
  mut input = Bytes.withCapacity(16)
  now input.push(120)
  start = clock.monoNs().sub(1000000000, saturate)
{call}  log(f'timed_out=${{fed is TimedOutError}}')
  status <= p.wait(timeout_ms: 10000)
  if status is int:
    log(f'status=${{status}}')
  else:
    log("status=running")
    now p.kill(force: true)
{join}  null
"#
        );
        let dir = fresh(&format!("expired-feeder-{name}"));
        let exe = built(&dir, &source);
        let (out, timed_out) = run_within(&dir, &exe, &[], 30);
        let stdout = text(&out.stdout);
        assert!(!timed_out && out.status.success(), "{name}: {stdout}{}", text(&out.stderr));
        assert_eq!(field(&stdout, "timed_out"), "true", "{name}: {stdout}");
        if graced {
            assert_eq!(field(&stdout, "status"), "3", "{name}: the TERM trap ran:\n{stdout}");
            assert!(dir.join("mark").exists(), "{name}: the child got its TERM:\n{stdout}");
        } else {
            assert_eq!(field(&stdout, "status"), "137", "{name}: the child was killed:\n{stdout}");
        }
    }
}

/// 5. A stop of the task after `p.killGroup()` has sent the group its
///    SIGTERM keeps that grace (`noteTerm` from `killGroupCall`): the grace
///    counts from the first TERM, so a second `p.killGroup()` at 1.5 s
///    moves nothing (`noteTerm`'s first-TERM guard).
///    Two TERMs (both killGroups, none from the stop at 2 s), the child
///    still running before the first deadline (4 s), and gone at 5 s,
///    before a grace counted from the second TERM (5.5 s) or restarted at
///    the cancel (6 s) would end.
#[test]
fn a_stop_after_kill_group_keeps_its_deadline() {
    let script = "echo $$ > pid; trap 'echo t >> terms' TERM; echo ready; while :; do sleep 0.05; done";
    let source = format!(
        r#"
fn runChild[proc](ch: Channel<Process>) -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}], group: true, stop_grace_ms: 4000)
  p = started!
  _ <= p.stdout.read(max: 6)
  _ <= ch.send(p)
  _ <= p.wait()
  null

fn main[proc, clock, task, log]():
  ch = Channel<Process>(capacity: 1)
  h = task runChild(ch)
  got <= ch.receive()
  if got is null:
    _ <= h.cancel()
    return
  p = got
  now p.killGroup(force: false)
  await clock.sleepMs(1500)
  now p.killGroup(force: false)
  await clock.sleepMs(500)
  r <= h.cancel()
  log(f'cancelled=${{r is CancelledError}}')
  await clock.sleepMs(1300)
  early <= p.wait(timeout_ms: 50)
  log(f'early_runs=${{early is TimedOutError}}')
  await clock.sleepMs(1700)
  late <= p.wait(timeout_ms: 50)
  runs = late is TimedOutError
  log(f'runs=${{runs}}')
  if runs: now p.killGroup(force: true)
"#
    );
    let dir = fresh("kill-group-cancel");
    let exe = built(&dir, &source);
    let (out, timed_out) = run_within(&dir, &exe, &[], 30);
    let stdout = text(&out.stdout);
    assert!(!timed_out, "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "cancelled"), "true", "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "early_runs"), "true", "no KILL before the first deadline:\n{stdout}");
    assert_eq!(field(&stdout, "runs"), "false", "the KILL came at the first deadline:\n{stdout}");
    let terms = std::fs::read_to_string(dir.join("terms")).unwrap_or_default();
    assert_eq!(terms.lines().count(), 2, "the two killGroup TERMs and none from the stop:\n{terms}");
}

/// 5. A SIGTERM from `p.kill()` whose clock read failed is still this
///    program's TERM: a stop of the task sends no second one and, with no
///    time to count a grace from, sends the SIGKILL at its next
///    `stopKill`, in the same pass or the next,
///    although the grace is 60 s. The
///    runtime's test hook (`--test-clock-hook`, LSC_TEST_CLOCK_FAIL;
///    tests/wait_clock.rs) fails the clock from 1.5 s to 3 s after its
///    first read. Waits inside that window are children's untimed waits
///    (`pause`), which need no clock. The child traps TERM in a busy loop,
///    so each TERM is counted at once.
///    1. unknown_then_clock: the TERM at about 1.8 s (no time), the stop
///       at about 3.7 s, with the clock back.
///    2. unknown_in_window: the same TERM, the stop at about 2.1 s, its
///       pass without a clock.
///    3. known_in_window: the TERM at about 1 s (timed), the stop at about
///       1.9 s, its pass without a clock.
#[test]
fn a_term_whose_clock_failed_is_not_sent_again() {
    let script = "echo $$ > pid; trap 'echo t >> terms' TERM; echo ready; while :; do :; done";
    for (mode, before, between, after) in [
        ("unknown_then_clock", "0.8", "0.3", "1.6"),
        ("unknown_in_window", "0.8", "0.3", "0"),
        ("known_in_window", "0", "0.3", "0.6"),
    ] {
        let source = format!(
            r#"
fn runChild[proc](ch: Channel<Process>) -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}], stop_grace_ms: 60000)
  p = started!
  _ <= p.stdout.read(max: 6)
  _ <= ch.send(p)
  _ <= p.wait()
  null

fn pause[proc, log](seconds: str):
  if seconds == "0": return
  s <= proc.start("/bin/sleep", args: [seconds])
  if s is IoError:
    log("pause_failed=" + s.message)
    return
  _ <= s.wait()

fn main[proc, clock, task, log]():
  ch = Channel<Process>(capacity: 1)
  h = task runChild(ch)
  got <= ch.receive()
  if got is null:
    _ <= h.cancel()
    return
  p = got
  await clock.sleepMs(1000)
  await pause({before:?})
  now p.kill(force: false)
  await pause({between:?})
  await pause({after:?})
  r <= h.cancel()
  log(f'cancelled=${{r is CancelledError}}')
  status <= p.wait()
  if status is int:
    log(f'status=${{status}}')
  else:
    log("status=error")
"#
        );
        let dir = fresh(&format!("clock-term-{mode}"));
        let src = dir.join("main.lsc");
        std::fs::write(&src, &source).unwrap();
        let exe = dir.join("main");
        let built =
            lsc(&["build", "--dev", "--test-clock-hook", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
        assert!(built.status.success(), "build failed:\n{}", text(&built.stderr));
        let (out, timed_out) = run_within(&dir, &exe, &[("LSC_TEST_CLOCK_FAIL", "1500-3000")], 20);
        let stdout = text(&out.stdout);
        assert!(!timed_out, "{mode}: the stop waited out a grace:\n{stdout}{}", text(&out.stderr));
        assert!(!stdout.contains("pause_failed"), "{mode}: {stdout}");
        assert_eq!(field(&stdout, "cancelled"), "true", "{mode}: {stdout}{}", text(&out.stderr));
        assert_eq!(field(&stdout, "status"), "137", "{mode}: the stop's KILL ended it:\n{stdout}");
        let terms = std::fs::read_to_string(dir.join("terms")).unwrap_or_default();
        assert_eq!(terms.lines().count(), 1, "{mode}: one SIGTERM:\n{terms}");
    }
}

/// 5. The grace counts from the stop's SIGTERM, by a clock read made after
///    it, not from the read its pass began with. The runtime's test hook (`--test-clock-hook`,
///    LSC_TEST_TERM_STALL_MS; runtime/processes.lsc, `termStall`) spends
///    600 ms of the pass before that SIGTERM, as a slow pass would. A child
///    that ignores TERM then gets its SIGKILL the whole 1 s grace after the
///    SIGTERM, so at least the stall and the grace after the cancel; timed
///    from the pass's own read it came about 600 ms sooner.
#[cfg(target_os = "linux")]
#[test]
fn the_grace_counts_from_the_term_not_the_pass() {
    let dir = fresh("term-stall");
    let src = dir.join("main.lsc");
    std::fs::write(&src, stopped_program(IGNORES_TERM, ", stop_grace_ms: 1000")).unwrap();
    let exe = dir.join("main");
    let built =
        lsc(&["build", "--dev", "--test-clock-hook", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(built.status.success(), "build failed:\n{}", text(&built.stderr));
    let (out, timed_out) = run_within(&dir, &exe, &[("LSC_TEST_TERM_STALL_MS", "600")], 30);
    let stdout = text(&out.stdout);
    assert!(!timed_out && out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "status"), "137", "the grace's SIGKILL:\n{stdout}");
    let elapsed = millis(&stdout);
    assert!(elapsed >= 1550, "the grace began at the SIGTERM, after the stall: {elapsed} ms\n{stdout}");
    assert!(elapsed < 6000, "the SIGKILL came after the grace: {elapsed} ms\n{stdout}");
}

/// 5. Builds without `--test-clock-hook`, a plain `--dev` build and a prod
///    build, never read LSC_TEST_TERM_STALL_MS (as tests/wait_clock.rs does for the older hooks): with it set, a
///    child that ignores TERM still gets its SIGKILL the 800 ms grace after
///    the cancel, within test 2's bound. 600 is the hooked test's value;
///    600000 would stall a hooked build's stop for ten minutes, far past
///    this run's 30 s limit, so no slow host hides a stall. The child
///    writes its pid to `pid`, so a run that times out kills it too.
#[cfg(target_os = "linux")]
#[test]
fn builds_without_the_hook_ignore_the_term_stall() {
    let script = "echo $$ > pid; trap '' TERM; echo ready; while :; do sleep 0.05; done";
    for flags in [&["--dev"][..], &[][..]] {
        let dir = fresh("term-stall-unhooked");
        let src = dir.join("main.lsc");
        std::fs::write(&src, stopped_program(script, ", stop_grace_ms: 800")).unwrap();
        let exe = dir.join("main");
        let mut words = vec!["build"];
        words.extend_from_slice(flags);
        words.extend_from_slice(&[src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
        let built = lsc(&words);
        assert!(built.status.success(), "{flags:?} build failed:\n{}", text(&built.stderr));
        for stall in ["600", "600000"] {
            let (out, timed_out) = run_within(&dir, &exe, &[("LSC_TEST_TERM_STALL_MS", stall)], 30);
            let stdout = text(&out.stdout);
            assert!(!timed_out, "{flags:?} {stall}: the stop stalled:\n{stdout}{}", text(&out.stderr));
            assert!(out.status.success(), "{flags:?} {stall}: {stdout}{}", text(&out.stderr));
            assert_eq!(field(&stdout, "status"), "137", "{flags:?} {stall}: the grace's SIGKILL:\n{stdout}");
            let ms = millis(&stdout);
            assert!(ms >= 750, "{flags:?} {stall}: no SIGKILL before the grace ({ms} ms):\n{stdout}");
            assert!(ms < 3800, "{flags:?} {stall}: the grace counted as usual ({ms} ms):\n{stdout}");
        }
    }
}

/// 6. A drain whose call's own deadline has long passed when it asks for
///    the stop reads on through the grace counted from that stop's
///    SIGTERM (`graceStop` sends its time over `begins`). The carried module's own functions, taken from
///    its file, run with a start 5 s in the past, a 300 ms timeout and a
///    3 s grace, on a real child whose TERM trap writes 200000 bytes to
///    standard output, more than a pipe holds, and then a mark. Bounded
///    by start, timeout and grace instead, the drain returned at once and
///    the pipe was closed under the trap's write, so no mark.
#[test]
fn a_late_stop_keeps_its_drain_through_the_grace() {
    let functions = carried(&[
        "drainGraced",
        "graceStop",
        "graceEscalate",
        "remaining",
        "clockError",
        "clockMessage",
        "isClockError",
    ]);
    let script = "echo $$ > pid; trap 'sleep 0.2; head -c 200000 /dev/zero && echo wrote > mark; exit 3' TERM; echo ready; while :; do sleep 0.05; done";
    let source = format!(
        r#"{functions}
fn main[proc, clock, task, log]() -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}])
  p = started!
  _ <= p.stdout.read(max: 6)
  stops = Channel<int>(capacity: 4)
  begins = Channel<int>(capacity: 3)
  faults = Channel<IoError>(capacity: 4)
  stopper = task graceStop(p, stops, begins, false, 3000)
  start = clock.monoNs().sub(5000000000, saturate)
  got <= drainGraced(p.stdout, start, 300, 1000000, 3000, stops, begins, faults)
  log(f'timed_out=${{got is TimedOutError}}')
  now p.stdout.close()
  now stops.close()
  await stopper
  status <= p.wait(timeout_ms: 10000)
  if status is int:
    log(f'status=${{status}}')
  else:
    log("status=running")
    now p.kill(force: true)
  null
"#
    );
    let dir = fresh("late-stop-drain");
    let exe = built(&dir, &source);
    let (out, timed_out) = run_within(&dir, &exe, &[], 30);
    let stdout = text(&out.stdout);
    assert!(!timed_out && out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "timed_out"), "true", "{stdout}");
    assert_eq!(field(&stdout, "status"), "3", "the TERM trap ran:\n{stdout}");
    assert!(dir.join("mark").exists(), "the drain read the trap's output to its end:\n{stdout}");
}

/// 6. A grandchild that holds a pipe the failure did not touch, or the
///    child's standard input, holds a graced call no longer than the
///    grace. The child writes too much to one stream and ends on its TERM
///    trap at once; a background `sleep 30` it left keeps the other output
///    pipe, or its standard input with a 1 MB `input` unread behind it,
///    open. The collector of that pipe never failed, so before the cut it
///    ran to the call's 20 s deadline; the collect stops it once
///    `graceCut` says the 1 s grace after the SIGTERM has run out. The grandchild is killed by the pid it
///    wrote to `gpid`.
#[test]
fn a_held_pipe_holds_the_call_no_longer_than_the_grace() {
    for (name, script, input) in [
        (
            "stderr",
            "sleep 30 >/dev/null </dev/null & echo $! > gpid; trap 'exit 3' TERM; head -c 100000 /dev/zero; while :; do sleep 0.05; done",
            false,
        ),
        (
            "stdout",
            "sleep 30 2>/dev/null </dev/null & echo $! > gpid; trap 'exit 3' TERM; head -c 100000 /dev/zero >&2; while :; do sleep 0.05; done",
            false,
        ),
        (
            "stdin",
            "sleep 30 >/dev/null 2>&1 0<&0 & echo $! > gpid; trap 'exit 3' TERM; head -c 100000 /dev/zero; while :; do sleep 0.05; done",
            true,
        ),
    ] {
        let (fill, label) = if input {
            (
                "  mut big = Bytes.withCapacity(1048576)\n  while big.length() < 1048576:\n    now big.push(120)\n",
                ", input: big",
            )
        } else {
            ("", "")
        };
        let source = format!(
            r#"
fn main[proc, clock, log]() -> null | IoError:
{fill}  begun = clock.monoNs()
  r <= proc.output("/bin/sh", args: ["-c", {script:?}]{label}, timeout_ms: 20000, max_bytes: 1000, stop_grace_ms: 1000)
  ended = clock.monoNs()
  log(f'too_large=${{r is TooLargeError}}')
  log(f'elapsed_ms=${{ended.sub(begun, saturate) / 1000000}}')
  null
"#
        );
        let dir = fresh(&format!("held-{name}"));
        let exe = built(&dir, &source);
        let (out, timed_out) = run_within(&dir, &exe, &[], 40);
        if let Ok(pid) = std::fs::read_to_string(dir.join("gpid")) {
            let _ = Command::new("kill").args(["-9", pid.trim()]).status();
        }
        let stdout = text(&out.stdout);
        assert!(!timed_out && out.status.success(), "{name}: {stdout}{}", text(&out.stderr));
        assert_eq!(field(&stdout, "too_large"), "true", "{name}: {stdout}");
        let ms = millis(&stdout);
        assert!(ms < 8000, "{name}: the grace, not the 20 s deadline, bounds the call ({ms} ms):\n{stdout}");
    }
}

/// 6. A child that ends as its deadline fires, or a deadline of 1 ms that
///    fires before the child has started its script: the TERM may race the
///    child's own exit, and the call still returns as soon as the child
///    and both pipes have ended, with a status or `TimedOutError`, never
///    after the 3 s grace (a TERM to a child that has exited but is not
///    yet reaped is harmless, and the cut never waits for an ended part).
///    Twelve calls in one program, alternating 300 ms and 1 ms deadlines
///    on a child that sleeps 300 ms.
#[test]
fn a_term_that_races_the_exit_returns_with_the_child() {
    let source = r#"
fn main[proc, clock, log]() -> null | IoError:
  let worst = 0
  let kinds = ""
  for deadline in [300, 1, 300, 1, 300, 1, 300, 1, 300, 1, 300, 1]:
    begun = clock.monoNs()
    r <= proc.output("/bin/sh", args: ["-c", "sleep 0.3"], timeout_ms: deadline, stop_grace_ms: 3000)
    ended = clock.monoNs()
    took = ended.sub(begun, saturate) / 1000000
    if took > worst: now worst = took
    let kind = "other"
    if r is ProcessOutput: now kind = "ok"
    if r is TimedOutError: now kind = "timed_out"
    now kinds = f'${kinds}${kind},'
  log(f'kinds=${kinds}')
  log(f'elapsed_ms=${worst}')
  null
"#;
    let dir = fresh("term-races-exit");
    let exe = built(&dir, source);
    let (out, timed_out) = run_within(&dir, &exe, &[], 60);
    let stdout = text(&out.stdout);
    assert!(!timed_out && out.status.success(), "{stdout}{}", text(&out.stderr));
    let kinds = field(&stdout, "kinds");
    assert!(!kinds.contains("other"), "a status or a timeout each time:\n{stdout}");
    let ms = millis(&stdout);
    assert!(ms < 2500, "no call waited out the grace ({ms} ms):\n{stdout}");
}

/// 5 and 6. A stop of the task that overtakes proc.output's own graced
///    stop: the cancellation's SIGTERM goes first (`stopKill`), then the
///    collector's `p.kill()` or `p.killGroup()` (`graceStop`, between its
///    ask and its kill). That `kill` sends nothing: the stop owns the
///    child's end once it has begun its grace (`stopOwnsTerm`, under the
///    lock `stopKill` holds), so the child's TERM trap runs once, and the
///    SIGKILL still comes at the stop's deadline. The ordering is made
///    certain here, with the same calls `graceStop` makes, by `main`
///    making them after the cancel; before the stop, repeated calls each
///    send (a_stop_after_kill_group_keeps_its_deadline). Grouped and not;
///    and "taken", where the stop sends
///    no SIGTERM of its own but takes over a `p.killGroup()` sent before
///    the cancel: the calls after it send nothing either, so that earlier
///    TERM is the only one.
#[test]
fn a_kill_after_the_stops_term_sends_no_second_term() {
    for (name, labels, kill, before) in [
        ("single", "", "now p.kill(force: false)", ""),
        ("group", ", group: true", "now p.killGroup(force: false)", ""),
        (
            "taken",
            ", group: true",
            "now p.killGroup(force: false)",
            "now p.killGroup(force: false)\n  await clock.sleepMs(200)\n  ",
        ),
    ] {
        let script = "echo $$ > pid; trap 'echo t >> terms' TERM; echo ready; while :; do sleep 0.05; done";
        let source = format!(
            r#"
fn runChild[proc](ch: Channel<Process>) -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}]{labels}, stop_grace_ms: 2000)
  p = started!
  _ <= p.stdout.read(max: 6)
  _ <= ch.send(p)
  _ <= p.wait()
  null

fn main[proc, clock, task, log]():
  ch = Channel<Process>(capacity: 1)
  h = task runChild(ch)
  got <= ch.receive()
  if got is null:
    _ <= h.cancel()
    return
  p = got
  {before}r <= h.cancel()
  log(f'cancelled=${{r is CancelledError}}')
  await clock.sleepMs(300)
  {kill}
  await clock.sleepMs(600)
  {kill}
  early <= p.wait(timeout_ms: 50)
  log(f'early_runs=${{early is TimedOutError}}')
  status <= p.wait(timeout_ms: 5000)
  if status is int:
    log(f'status=${{status}}')
  else:
    log("status=running")
    now p.killGroup(force: true)
    now p.kill(force: true)
"#
        );
        let dir = fresh(&format!("kill-after-stop-{name}"));
        let exe = built(&dir, &source);
        let (out, timed_out) = run_within(&dir, &exe, &[], 30);
        let stdout = text(&out.stdout);
        assert!(!timed_out, "{name}: {stdout}{}", text(&out.stderr));
        assert_eq!(field(&stdout, "cancelled"), "true", "{name}: {stdout}{}", text(&out.stderr));
        assert_eq!(field(&stdout, "early_runs"), "true", "{name}: the child runs on in its grace:\n{stdout}");
        assert_eq!(field(&stdout, "status"), "137", "{name}: the stop's SIGKILL at its deadline:\n{stdout}");
        let terms = std::fs::read_to_string(dir.join("terms")).unwrap_or_default();
        assert_eq!(terms.lines().count(), 1, "{name}: the stop's TERM and no other:\n{terms}");
    }
}

/// 6. Each part of a graced call keeps its failure's cause on `faults`
///    before it asks for the stop on `stops`: the cut at the grace's end
///    can stop a part between the two, so the stop's ask must find its
///    cause already kept. The carried
///    module's own functions, taken from its file, run as a task beside a
///    watcher that stands in for `graceStop`: at the ask, it looks for the
///    cause at once; nothing forces it to run before the part's next
///    statement, so this catches a cause sent after its ask only some of
///    the time (the order itself is checked in the carried text:
///    every_ask_for_the_stop_follows_its_cause). Too much output, a
///    drain's timeout, and a feeder that starts after its deadline.
#[test]
fn a_stop_asks_after_its_cause_is_kept() {
    let functions =
        carried(&["drainGraced", "feedGraced", "remaining", "clockError", "clockMessage", "isClockError"]);
    for (name, script, part, want) in [
        (
            "too_large",
            "echo $$ > pid; head -c 100000 /dev/zero; exec sleep 30",
            "task drainGraced(p.stdout, start, 20000, 1000, 1000, stops, begins, faults)",
            "too_large",
        ),
        (
            "drain_timeout",
            "echo $$ > pid; exec sleep 30",
            "task drainGraced(p.stdout, start, 300, 1000000, 1000, stops, begins, faults)",
            "timed_out",
        ),
        (
            "feeder",
            "echo $$ > pid; exec sleep 30",
            "task feedGraced(p, input, start.sub(1000000000, saturate), 300, stops, faults)",
            "timed_out",
        ),
    ] {
        let source = format!(
            r#"{functions}
fn watch[log](stops: Channel<int>, faults: Channel<IoError>):
  asked <= stops.receive()
  let seen = "none"
  if asked is int:
    first <= faults.tryReceive()
    now seen = "lost"
    if first is IoError: now seen = "other"
    if first is TimedOutError: now seen = "timed_out"
    if first is TooLargeError: now seen = "too_large"
  log("seen=" + seen)

fn main[proc, clock, task, log]() -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}])
  p = started!
  mut input = Bytes.withCapacity(16)
  now input.push(120)
  stops = Channel<int>(capacity: 4)
  begins = Channel<int>(capacity: 3)
  faults = Channel<IoError>(capacity: 8)
  watcher = task watch(stops, faults)
  start = clock.monoNs()
  worker = {part}
  await watcher
  now p.kill(force: true)
  now begins.close()
  _ <= worker
  _ <= p.wait(timeout_ms: 10000)
  null
"#
        );
        let dir = fresh(&format!("cause-kept-{name}"));
        let exe = built(&dir, &source);
        let (out, timed_out) = run_within(&dir, &exe, &[], 30);
        let stdout = text(&out.stdout);
        assert!(!timed_out && out.status.success(), "{name}: {stdout}{}", text(&out.stderr));
        assert_eq!(field(&stdout, "seen"), want, "{name}: the cause was kept before the ask:\n{stdout}");
    }
}

/// 6. A graced stop's SIGKILL waits only what is left of the grace counted
///    from its SIGTERM, however late the escalation starts: `graceStop`'s
///    sends to `begins` may yield, and a fresh full grace from there
///    stretched the stop. The carried
///    `graceEscalate`, taken from its file, on a real child that ignores
///    TERM, with its SIGTERM's time 800 ms in the past and a 1 s grace:
///    the SIGKILL in about 200 ms, not 1 s; with 1500 ms in the past, at
///    once. Single and grouped.
#[test]
fn a_late_escalation_waits_only_the_rest_of_the_grace() {
    let functions = carried(&["graceEscalate"]);
    let script = "echo $$ > pid; trap '' TERM; echo ready; while :; do sleep 0.05; done";
    for (name, labels, group, past, bound) in [
        ("single", "", "false", 800000000u64, 700u64),
        ("group", ", group: true", "true", 800000000, 700),
        ("single_spent", "", "false", 1500000000, 300),
        ("group_spent", ", group: true", "true", 1500000000, 300),
    ] {
        let source = format!(
            r#"{functions}
fn main[proc, clock, log]() -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}]{labels})
  p = started!
  _ <= p.stdout.read(max: 6)
  base_ns = clock.monoNs()
  begun = base_ns.sub({past}, saturate)
  await graceEscalate(p, {group}, 1000, begun)
  ended = clock.monoNs()
  status <= p.wait(timeout_ms: 5000)
  log(f'elapsed_ms=${{ended.sub(base_ns, saturate) / 1000000}}')
  if status is int:
    log(f'status=${{status}}')
  else:
    log("status=running")
    now p.kill(force: true)
  null
"#
        );
        let dir = fresh(&format!("late-escalation-{name}"));
        let exe = built(&dir, &source);
        let (out, timed_out) = run_within(&dir, &exe, &[], 30);
        let stdout = text(&out.stdout);
        assert!(!timed_out && out.status.success(), "{name}: {stdout}{}", text(&out.stderr));
        assert_eq!(field(&stdout, "status"), "137", "{name}: the SIGKILL ended it:\n{stdout}");
        let ms = millis(&stdout);
        assert!(ms < bound, "{name}: only the rest of the grace ({ms} ms, bound {bound}):\n{stdout}");
    }
}

/// 6. A graced call gives the failure that made its stop, not a deadline
///    another part met later, during the grace. The child writes too much to standard output at once,
///    and its TERM trap cleans up for 1 s: the call's 300 ms deadline
///    passes inside the 3 s grace, so the standard-error drain records a
///    timeout of its own and reads on to the child's end. Both parts end
///    before the grace runs out, and the call is still `TooLargeError`,
///    as it is without a grace. Grouped and not.
#[test]
fn a_deadline_in_the_grace_does_not_hide_the_cause() {
    let script = "trap 'sleep 1; exit 3' TERM; head -c 100000 /dev/zero; while :; do sleep 0.05; done";
    for (name, labels) in [("single", ""), ("group", ", group: true")] {
        let source = format!(
            r#"
fn main[proc, clock, log]() -> null | IoError:
  begun = clock.monoNs()
  r <= proc.output("/bin/sh", args: ["-c", {script:?}], timeout_ms: 300, max_bytes: 1000, stop_grace_ms: 3000{labels})
  ended = clock.monoNs()
  let kind = "other"
  if r is ProcessOutput: now kind = "ok"
  if r is TimedOutError: now kind = "timed_out"
  if r is TooLargeError: now kind = "too_large"
  log(f'kind=${{kind}}')
  log(f'elapsed_ms=${{ended.sub(begun, saturate) / 1000000}}')
  null
"#
        );
        let dir = fresh(&format!("cause-in-grace-{name}"));
        let exe = built(&dir, &source);
        let (out, timed_out) = run_within(&dir, &exe, &[], 30);
        let stdout = text(&out.stdout);
        assert!(!timed_out && out.status.success(), "{name}: {stdout}{}", text(&out.stderr));
        assert_eq!(
            field(&stdout, "kind"),
            "too_large",
            "{name}: the stop's cause, not the later deadline:\n{stdout}"
        );
        let ms = millis(&stdout);
        assert!(ms >= 900, "{name}: the deadline passed inside the grace ({ms} ms):\n{stdout}");
    }
}

/// 6. The order a_stop_asks_after_its_cause_is_kept can only sample, held
///    in the carried text itself: in `drainGraced` and `feedGraced`, each
///    ask on `stops` comes on the line after its cause's send to
///    `faults`, and with nothing between them. `collectGraced` gives the first cause on `faults` as
///    the call's error, so a cause sent after its ask could be missed
///    when the cut stops the part between the two.
#[test]
fn every_ask_for_the_stop_follows_its_cause() {
    for (name, asks) in [("drainGraced", 4), ("feedGraced", 3)] {
        let text = carried(&[name]);
        let lines: Vec<&str> = text.lines().collect();
        let mut seen = 0;
        for (i, line) in lines.iter().enumerate() {
            if !line.contains("stops.trySend(") {
                continue;
            }
            seen += 1;
            let before = if i > 0 { lines[i - 1] } else { "" };
            assert!(
                before.contains("faults.trySend("),
                "{name}: the ask at line {} of its text has no cause sent just before it:\n{before}\n{line}",
                i + 1
            );
        }
        assert_eq!(seen, asks, "{name}: every road that asks for the stop:\n{text}");
    }
}

/// A program whose task starts `script` under `/bin/sh -c` with the given
/// extra labels and is cancelled once the child printed `ready`; `main`,
/// holding `caps`, returns at once after the cancel, while the child's
/// grace runs. The script writes the pids to check to `pids` before it
/// prints `ready`.
fn ending_program(script: &str, labels: &str, caps: &str) -> String {
    format!(
        r#"
fn runChild[proc](ch: Channel<str>) -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", {script:?}]{labels})
  p = started!
  _ <= p.stdout.read(max: 6)
  _ <= ch.send("ready")
  _ <= p.wait()
  null

fn main[{caps}]() -> null | IoError:
  ch = Channel<str>(capacity: 1)
  h = task runChild(ch)
  _ <= ch.receive()
  _ <= h.cancel()
  null
"#
    )
}

/// A fixture's busy loop that ends by itself after about 20 s or more
/// (400 sleeps of 50 ms), so nothing a failed run leaves needs a signal
/// from the test.
const LOOP: &str = "i=0; while [ $i -lt 400 ]; do sleep 0.05; i=$((i+1)); done";

/// A grandchild in the background that ignores TERM and runs `LOOP`, and
/// the wait until its trap is set (it writes `armed`), so the script's
/// `ready` never comes before it: a TERM sent before the trap would end
/// it, and the group with it. `$!` after this is the grandchild's pid.
const IGNORING: &str = "(trap '' TERM; : > armed; i=0; while [ $i -lt 400 ]; do sleep 0.05; i=$((i+1)); done) & while [ ! -e armed ]; do sleep 0.01; done";

/// Whether the fixture `pid`, whose command line holds `mark`, has ended
/// (gone, a zombie its new parent has yet to reap, or a pid the system
/// has given to a process without `mark`) within `ms` milliseconds, by
/// `ps`. A bare pid could name another process by then,
/// so the check is bound to the fixture by its mark, and sends nothing.
fn gone_within(pid: &str, mark: &str, ms: u64) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    loop {
        let out = Command::new("ps").args(["-o", "stat=", "-o", "args=", "-p", pid]).output().unwrap();
        let line = text(&out.stdout);
        let line = line.trim();
        if line.is_empty() || line.starts_with('Z') || !line.contains(mark) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// How a test runs its ending program: the capabilities `main` holds, the
/// build's `--test-clock-hook`, the environment, and a signal sent to the
/// program a set time after the script wrote its pids (the program is
/// this test's own child, unreaped until it is waited for, so the pid is
/// still its own).
struct Ending<'a> {
    caps: &'a str,
    hook: bool,
    env: Vec<(String, String)>,
    signal_after: Option<(&'a str, u64)>,
    /// Linux: watch the leader (the first pid the script wrote) in /proc
    /// while the program runs, and require that it stays this process,
    /// unreaped, until the program has ended, and is seen a zombie.
    watch_leader: bool,
    /// Linux: run the program under `SUBREAPER`, which reaps whatever the
    /// program left unreaped at its exit, and require that the leader is
    /// among them, whatever its status (one run on a PR build host saw it end
    /// by SIGPIPE, status 13, not by its trap's exit 3): then the
    /// program never reaped it, at any point up to its exit, the group's
    /// last SIGKILL included. The reaper gets only the program's own
    /// orphans, and an unreaped pid is never another process's, so the
    /// pid names the leader.
    /// Not with `signal_after` (the signal would go to the reaper).
    subreaper: bool,
}

impl Default for Ending<'_> {
    fn default() -> Self {
        Ending {
            caps: "proc, task",
            hook: false,
            env: Vec::new(),
            signal_after: None,
            watch_leader: false,
            subreaper: false,
        }
    }
}

/// A perl reaper for `Ending::subreaper`: it makes itself the child
/// subreaper (prctl PR_SET_CHILD_SUBREAPER, 36, by syscall number, its
/// first argument), starts the program (its arguments after the output
/// file, its second, and a timeout in seconds, its third), and polls for
/// it with WNOHANG waits every 20 ms up to the timeout (`ended_with` gives
/// 18 s, inside its own 20 s, so a hung program is killed and reaped by
/// the reaper, never left running when the harness kills the reaper; both
/// deadlines are on the monotonic clock, the reaper's by CLOCK_MONOTONIC
/// and the harness's by `Instant`, so a wall-clock change moves neither). It
/// sends SIGKILL only after a WNOHANG wait returned 0, while the program
/// is still its unreaped child, so the pid can't be another process's;
/// then it waits for the program. No alarm or signal handler is used, so
/// no kill can come after the reap. Then it writes `timeout` first if it
/// had to kill the program, and `<pid> <status>` for each process the
/// program's exit left to it that has already ended (the kernel reparents
/// them before the program can be waited for, so one WNOHANG pass finds
/// every such one; one still running is missed), and exits with the
/// program's code, or 128 plus the signal that ended it.
const SUBREAPER: &str = r#"my ($nr, $out, $secs, @cmd) = @ARGV;
syscall($nr, 36, 1, 0, 0, 0) == 0 or die "prctl: $!\n";
my $pid = fork() // die "fork: $!\n";
if (!$pid) { exec { $cmd[0] } @cmd or die "exec: $!\n" }
require Time::HiRes;
my $now = sub { Time::HiRes::clock_gettime(Time::HiRes::CLOCK_MONOTONIC()) };
my $end = $now->() + $secs;
my $r;
while (($r = waitpid($pid, 1)) == 0 && $now->() < $end) {
    select undef, undef, undef, 0.02;
}
my $late = $r == 0;
if ($late) { kill 'KILL', $pid; $r = waitpid($pid, 0) }
$r == $pid or die "wait: $!\n";
my $st = $?;
open my $fh, '>', $out or die "open: $!\n";
print $fh "timeout\n" if $late;
while ((my $p = waitpid(-1, 1)) > 0) { print $fh "$p $?\n" }
close $fh or die "close: $!\n";
exit($st & 127 ? 128 + ($st & 127) : $st >> 8);"#;

/// prctl's syscall number on this Linux architecture, for `SUBREAPER`.
fn prctl_number() -> String {
    syscall_numbers::prctl().to_string()
}

/// The state letter and start time (fields 3 and 22) of `pid`'s
/// /proc/<pid>/stat, or None when there is none (reaped, or not Linux).
fn proc_state(pid: &str) -> Option<(char, String)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = &stat[stat.rfind(')')? + 2..];
    let fields: Vec<&str> = rest.split_whitespace().collect();
    Some((fields.first()?.chars().next()?, fields.get(19)?.to_string()))
}

/// A fixture folder (LSC_TEST_HIDEPID_DIR, read only by a hooked Linux
/// build) whose /proc has no `hidepid=`, as tests/proc_group_size.rs's
/// `shows_all`: a hooked ending program's group counts then run on every
/// Linux host, the PR hosts' `hidepid=invisible` ones included (where a
/// plain build's count is refused and the end waits out the grace). Its
/// members are the test user's own processes, which hidepid never hides
/// from it, so the scans of the real /proc still see each of them.
fn shows_all(dir: &Path) -> PathBuf {
    let folder = dir.join("shows-all");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("mountinfo"), "22 1 0:21 / /proc rw - proc proc rw\n").unwrap();
    std::fs::write(folder.join("status"), "Gid:\t1\t1\t1\t1\nGroups:\t\n").unwrap();
    std::fs::write(folder.join("gid_map"), "         0          0 4294967295\n").unwrap();
    folder
}

/// `ending_program` built (with the hook, if asked; a hooked Linux run
/// gets `shows_all`'s folder) and run to its end
/// (20 s at most; under `SUBREAPER` the reaper kills and reaps the
/// program at 18 s and says so in its file, which counts as the timeout)
/// in a fresh directory: how long it ran, in ms, whether
/// each pid the script wrote had ended within 2 s of the program's end,
/// the exit status, and a report. The script's text starts with a mark of
/// its own, so `gone_within` can tell its processes from any that take
/// their pids later; `{dir}` in `script` is the run's directory and
/// `{mark}` the mark, for a process that must carry it too. Nothing
/// left running is signalled: each fixture loop ends by itself (`LOOP`).
fn ended_with(
    name: &str,
    script: &str,
    labels: &str,
    how: Ending,
) -> (u128, Vec<bool>, std::process::ExitStatus, String) {
    let dir = fresh(name);
    let mark = format!("lsc-grace-end-{}", dir.file_name().unwrap().to_string_lossy());
    let script =
        format!(": {mark}; {}", script.replace("{dir}", dir.to_str().unwrap()).replace("{mark}", &mark));
    let src = dir.join("main.lsc");
    std::fs::write(&src, ending_program(&script, labels, how.caps)).unwrap();
    let exe = dir.join("main");
    let mut args = vec!["build", "--dev"];
    if how.hook {
        args.push("--test-clock-hook");
    }
    args.extend([src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    let built = lsc(&args);
    assert!(built.status.success(), "build failed:\n{}", text(&built.stderr));
    let stdout = std::fs::File::create(dir.join("out.txt")).unwrap();
    let stderr = std::fs::File::create(dir.join("err.txt")).unwrap();
    assert!(!(how.subreaper && how.signal_after.is_some()), "a reaped run takes no signal");
    let reaped_file = dir.join("reaped");
    let mut cmd = if how.subreaper {
        let mut cmd = Command::new("perl");
        cmd.args(["-e", SUBREAPER, prctl_number().as_str()]).arg(&reaped_file).arg("18").arg(&exe);
        cmd
    } else {
        Command::new(&exe)
    };
    cmd.current_dir(&dir).stdout(stdout).stderr(stderr);
    for (key, value) in &how.env {
        cmd.env(key, value.replace("{dir}", dir.to_str().unwrap()));
    }
    if how.hook && cfg!(target_os = "linux") {
        cmd.env("LSC_TEST_HIDEPID_DIR", shows_all(&dir));
    }
    let begun = std::time::Instant::now();
    let mut child = cmd.spawn().unwrap();
    let deadline = begun + std::time::Duration::from_secs(20);
    let mut timed_out = false;
    let mut signalled_at = None;
    let mut pids_seen = None;
    // The leader's pid and start time, whether it was seen a zombie, and
    // what was seen of it while the program still ran, if it was gone.
    let mut leader: Option<(String, String)> = None;
    let mut leader_zombie = false;
    let mut leader_lost = None;
    let status = loop {
        let looked = match &leader {
            Some((pid, start)) => match proc_state(pid) {
                Some((state, now_start)) if now_start == *start => {
                    leader_zombie |= state == 'Z';
                    None
                }
                other => Some(format!("{other:?}")),
            },
            None => None,
        };
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        // The program had not ended after the look, so it ran then.
        if leader_lost.is_none() {
            leader_lost = looked;
        }
        let now = std::time::Instant::now();
        if pids_seen.is_none() && dir.join("pids").exists() {
            pids_seen = Some(now);
        }
        if how.watch_leader && leader.is_none() {
            let pids = std::fs::read_to_string(dir.join("pids")).unwrap_or_default();
            if pids.ends_with('\n') {
                let pid = pids.split_whitespace().next().unwrap().to_string();
                // A leader already gone at the first look never matches,
                // so the next look while the program runs records it.
                let start = proc_state(&pid).map_or_else(|| "none".to_string(), |(_, start)| start);
                leader = Some((pid, start));
            }
        }
        if let (Some((signal, after)), Some(seen), None) = (how.signal_after, pids_seen, signalled_at)
            && now >= seen + std::time::Duration::from_millis(after)
        {
            let pid = child.id().to_string();
            let _ = Command::new("kill").args([&format!("-{signal}"), &pid]).status();
            signalled_at = Some(now.duration_since(begun).as_millis());
        }
        if now >= deadline {
            timed_out = true;
            let _ = child.kill();
            break child.wait().unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let ms = begun.elapsed().as_millis();
    // The reaper's own 18 s timeout ends it before the 20 s deadline, so
    // its `timeout` line is what names a hung program as a timeout.
    if how.subreaper
        && std::fs::read_to_string(&reaped_file).unwrap_or_default().lines().any(|line| line == "timeout")
    {
        timed_out = true;
    }
    let pids = std::fs::read_to_string(dir.join("pids")).unwrap_or_default();
    let ended: Vec<bool> = pids.split_whitespace().map(|pid| gone_within(pid, &mark, 2000)).collect();
    let report = format!(
        "{name}: ran {ms} ms, signalled at {signalled_at:?} ms, timed out {timed_out}, status {status:?}, pids {pids:?}, ended {ended:?}\nstdout:\n{}\nstderr:\n{}",
        text(&std::fs::read(dir.join("out.txt")).unwrap_or_default()),
        text(&std::fs::read(dir.join("err.txt")).unwrap_or_default())
    );
    assert!(!timed_out, "{report}");
    assert!(!pids.trim().is_empty(), "the script wrote no pids:\n{report}");
    if how.signal_after.is_some() {
        assert!(signalled_at.is_some(), "the program ended before its signal:\n{report}");
    }
    if how.watch_leader {
        assert!(leader.is_some(), "the leader was never watched:\n{report}");
        assert_eq!(leader_lost, None, "the leader was reaped while the program ran:\n{report}");
        assert!(leader_zombie, "the leader was never seen a zombie:\n{report}");
    }
    if how.subreaper {
        let reaped = std::fs::read_to_string(&reaped_file).unwrap_or_default();
        let leader = pids.split_whitespace().next().unwrap();
        assert!(
            reaped.lines().any(|line| line.split_whitespace().next() == Some(leader)),
            "the leader was not left to the reaper, so the program reaped it: reaped {reaped:?}\n{report}"
        );
    }
    (ms, ended, status, report)
}

/// 9. The program's end waits out a grace still running: `main` cancels the task of a child that
///    ignores TERM and returns at once. The program ends no sooner than
///    the grace, and the child, or with `group:` its whole group (a
///    grandchild that ignores TERM too), has ended with it: the SIGKILL
///    went at the grace's end. Before, the program ended at once and the
///    child ran on.
#[test]
fn the_programs_end_waits_out_the_grace_then_kills() {
    let single = format!("trap '' TERM; echo $$ > pids; echo ready; {LOOP}");
    let group = format!("trap '' TERM; {IGNORING}; echo $$ $! > pids; echo ready; {LOOP}");
    for (name, script, labels, count) in [
        ("end-single", &single, ", stop_grace_ms: 1500", 1),
        ("end-group", &group, ", group: true, stop_grace_ms: 1500", 2),
    ] {
        let (ms, ended, status, report) = ended_with(name, script, labels, Ending::default());
        assert!(status.success(), "{report}");
        assert_eq!(ended.len(), count, "{report}");
        assert!(ms >= 1400, "the end did not wait out the grace:\n{report}");
        assert!(ms < 8000, "the end waited past the grace:\n{report}");
        assert!(ended.iter().all(|e| *e), "something outlived the program:\n{report}");
    }
}

/// 9. The wait ends early once the child, or its whole group, has ended:
///    with a 10 s grace, a child whose TERM trap exits after 300 ms ends
///    the program well before the grace; with `group:`, so does a group
///    whose grandchild exits on TERM and whose leader reaps it and exits.
///    A group whose leader exits at once but whose grandchild ignores TERM
///    holds the end to the grace (its leader stays a zombie, so the
///    group's count sees the grandchild), and the grandchild gets the
///    SIGKILL. On Linux the group cases run hooked with `shows_all`'s
///    folder, so their counts run on the PR hosts too (a plain build
///    there has its count refused by `hidepid=invisible`, and the end
///    then waits out the grace, as docs/reference.md's Processes item
///    1.10.2 says). On Linux the held group's leader is watched in /proc
///    while the program runs (`watch_leader`): it stays the same process, a zombie, unreaped, through
///    the whole wait and the group's SIGKILL, so the group's id is never
///    free for another group while the end signals it; an end that reaps
///    it early fails this. On Linux the early group runs under
///    `SUBREAPER` (`Ending::subreaper`): its leader must be left
///    unreaped to the reaper at the program's exit, so an end that reaps
///    it once the group is seen empty, before the group's last SIGKILL,
///    fails this too.
#[test]
fn the_programs_end_stops_waiting_once_the_child_has_ended() {
    let linux = cfg!(target_os = "linux");
    let counted = || Ending { hook: linux, ..Ending::default() };
    let single = format!("trap 'sleep 0.3; exit 3' TERM; echo $$ > pids; echo ready; {LOOP}");
    let group = format!(
        "(trap 'exit 4' TERM; {LOOP}) & g=$!; trap 'wait $g; exit 3' TERM; echo $$ $g > pids; echo ready; wait"
    );
    for (name, script, labels, how) in [
        ("early-single", &single, ", stop_grace_ms: 10000", Ending::default()),
        (
            "early-group",
            &group,
            ", group: true, stop_grace_ms: 10000",
            Ending { subreaper: linux, ..counted() },
        ),
    ] {
        let (ms, ended, status, report) = ended_with(name, script, labels, how);
        assert!(status.success(), "{report}");
        assert!(ms < 5000, "the end waited on after the child ended:\n{report}");
        assert!(ended.iter().all(|e| *e), "{report}");
    }
    let held = format!("trap 'exit 3' TERM; {IGNORING}; echo $$ $! > pids; echo ready; wait");
    let (ms, ended, status, report) = ended_with(
        "held-group",
        &held,
        ", group: true, stop_grace_ms: 1500",
        Ending { watch_leader: linux, ..counted() },
    );
    assert!(status.success(), "{report}");
    assert!(ms >= 1400, "the end did not wait for what is left of the group:\n{report}");
    assert!(ms < 8000, "{report}");
    assert!(ended.iter().all(|e| *e), "the grandchild outlived the program:\n{report}");
}

/// 9. A group the scans see as empty still gets its SIGKILL: the count is best-effort, so when it reads 0 the
///    end sends the group's SIGKILL anyway, which the leader's zombie
///    keeps to this group. The scan hook (`--test-clock-hook`,
///    LSC_TEST_GROUP_GONE; runtime/processes.lsc, `goneHook`) hides the
///    grandchild, which ignores TERM, from every scan, as a fork racing
///    the scan can: the end stops waiting at once, well inside the 10 s
///    grace, and the grandchild has ended with the program.
#[cfg(target_os = "linux")]
#[test]
fn the_programs_end_kills_a_group_its_count_missed() {
    // The member the scans miss is one process (the hook hides one pid; a
    // shell loop's `sleep`s would be seen): a perl sleep that carries the
    // mark, with TERM already ignored when it writes its pid.
    let missed = "trap 'exit 3' TERM; sh -c 'trap \"\" TERM; echo $$ > {dir}/gone; exec perl -e \"sleep 20\" {mark}' & while [ ! -s {dir}/gone ]; do sleep 0.01; done; echo $$ $(cat {dir}/gone) > pids; echo ready; wait";
    let how = Ending {
        hook: true,
        env: vec![("LSC_TEST_GROUP_GONE".to_string(), "{dir}/gone".to_string())],
        ..Ending::default()
    };
    let (ms, ended, status, report) =
        ended_with("missed-group", missed, ", group: true, stop_grace_ms: 10000", how);
    assert!(status.success(), "{report}");
    assert!(ms < 5000, "the end waited on a group its count saw empty:\n{report}");
    assert!(ended.iter().all(|e| *e), "the member the count missed outlived the program:\n{report}");
}

/// 9. A stop asked just before the end, which no pass made, is made by the
///    end. The test hook (`--test-clock-hook`,
///    LSC_TEST_STOP_PASS_OFF; runtime/processes.lsc, `stopPassOff`) keeps
///    the passes' `killStopping` and `letGo` from making a stop (a
///    leader's `reapLeader` stop is not hooked, and these fixtures'
///    leaders run on), so only the end can: without a grace
///    the child gets its SIGKILL at the end, and with one, its SIGTERM,
///    then the SIGKILL after the grace, which the end waits out; with
///    `group:` the whole group's. Without the end's first step each child
///    ran on. Linux only: the hook is Linux's, as `termStall`'s is.
#[cfg(target_os = "linux")]
#[test]
fn the_programs_end_makes_a_stop_no_pass_made() {
    let single = format!("trap '' TERM; echo $$ > pids; echo ready; {LOOP}");
    let group = format!("trap '' TERM; {IGNORING}; echo $$ $! > pids; echo ready; {LOOP}");
    for (name, script, labels, waits) in [
        ("pending-kill", &single, "", false),
        ("pending-grace", &single, ", stop_grace_ms: 1500", true),
        ("pending-group", &group, ", group: true, stop_grace_ms: 1500", true),
    ] {
        let how = Ending {
            hook: true,
            env: vec![("LSC_TEST_STOP_PASS_OFF".to_string(), "1".to_string())],
            ..Ending::default()
        };
        let (ms, ended, status, report) = ended_with(name, script, labels, how);
        assert!(status.success(), "{report}");
        assert!(ended.iter().all(|e| *e), "the stop was never made:\n{report}");
        if waits {
            assert!(ms >= 1400, "the end did not wait out the grace it started:\n{report}");
        }
        assert!(ms < 8000, "{report}");
    }
}

/// 9. Signals during the end's wait. A program
///    that holds `signals` handles SIGTERM itself, so a SIGTERM 300 ms into
///    the wait does not cut it short: the program still ends after the
///    1.5 s grace, by its own exit, and its child got the SIGKILL. One that
///    does not hold `signals` ends by that SIGTERM, early, as "Cleanups"
///    item 1.3 says.
#[test]
fn a_sigterm_during_the_ends_wait() {
    let single = format!("trap '' TERM; echo $$ > pids; echo ready; {LOOP}");
    let held = Ending { caps: "proc, task, signals", signal_after: Some(("TERM", 300)), ..Ending::default() };
    let (ms, ended, status, report) = ended_with("signal-held", &single, ", stop_grace_ms: 1500", held);
    assert!(status.success(), "a program that holds `signals` ended by the SIGTERM:\n{report}");
    assert!(ms >= 1400, "the SIGTERM cut the wait short:\n{report}");
    assert!(ended.iter().all(|e| *e), "{report}");
    let plain = Ending { signal_after: Some(("TERM", 300)), ..Ending::default() };
    let (ms, _, status, report) = ended_with("signal-plain", &single, ", stop_grace_ms: 3000", plain);
    assert!(!status.success(), "the SIGTERM did not end the program:\n{report}");
    assert!(ms < 2500, "the SIGTERM did not cut the wait short:\n{report}");
}

/// 10. A stale readiness event for a reused exit-watch number never marks
///     the new child's watch as fired. The test hook (`--test-clock-hook`,
///     LSC_TEST_STALE_WATCH; runtime/processes.lsc, `staleTestEvents`)
///     adds to every pass's events, before the reap, one for each child's
///     watch, as a stale one is. A waited child under those events must
///     still be reaped at its exit: its `wait()` returns about 1 s after
///     the start, not never. The program holds a running child while short children's
///     exits make passes, then releases it: its watch must still be open,
///     since only a watch that polls readable counts as fired
///     (`watchFired`), and a release closes the watch only of a child
///     that has ended or is stopping (`releaseWatch`). Before the check,
///     the first pass set the fired flag for good, so the release closed
///     the watch of a child that was still running, and every pass tried
///     it with a wait4. Once it has ended, its watch goes at its reap.
///     Linux only: macOS has no pidfd.
#[cfg(target_os = "linux")]
#[test]
fn a_stale_watch_event_does_not_fire_a_running_childs_watch() {
    let source = r#"fn pidfds[fs]() -> int:
  names <= fs.list("/dev/fd")
  if names is IoError: return -1
  let n = 0
  for name in names:
    t <= fs.readLink("/dev/fd/" + name)
    if t is str and t.contains("pidfd"): now n = n.add(1, saturate)
  n

fn heldThenReleased[fs, proc]() -> int:
  p <= proc.start(
    "/bin/sleep"
    args: ["1"]
    stdin: "/dev/null"
    stdout: "/dev/null"
    stderr: "/dev/null"
  )
  if p is IoError: return -1
  let round = 0
  while round < 5:
    q <= proc.start("/bin/true", args: [], stdin: "/dev/null", stdout: "/dev/null", stderr: "/dev/null")
    if q is Process: _ <= q.wait()
    now round = round.add(1, saturate)
  -2

fn waitedMs[proc, clock]() -> int:
  t0 = clock.monoMs()
  p <= proc.start("/bin/sleep", args: ["1"], stdin: "/dev/null", stdout: "/dev/null", stderr: "/dev/null")
  if p is IoError: return -1
  _ <= p.wait()
  t1 = clock.monoMs()
  t1.sub(t0, saturate)

fn main[fs, proc, clock, log]():
  warm <= proc.start("/bin/true", args: [], stdin: "/dev/null", stdout: "/dev/null", stderr: "/dev/null")
  if warm is Process: _ <= warm.wait()
  await clock.sleepMs(300)
  before <= pidfds()
  started <= heldThenReleased()
  held <= pidfds()
  await clock.sleepMs(1800)
  after <= pidfds()
  log(f'started=${started}')
  log(f'before=${before}')
  log(f'held=${held}')
  log(f'after=${after}')
  waited <= waitedMs()
  log(f'waited_ms=${waited}')
"#;
    let dir = fresh("stale-watch");
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let built =
        lsc(&["build", "--dev", "--test-clock-hook", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(built.status.success(), "build failed:\n{}", text(&built.stderr));
    let (out, timed_out) = run_within(&dir, &exe, &[("LSC_TEST_STALE_WATCH", "1")], 30);
    let stdout = text(&out.stdout);
    assert!(!timed_out && out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "started"), "-2", "the child started:\n{stdout}");
    let before: i64 = field(&stdout, "before").parse().unwrap();
    assert!(before >= 0, "/dev/fd read:\n{stdout}");
    assert_eq!(
        field(&stdout, "held"),
        (before + 1).to_string(),
        "the released running child kept its watch:\n{stdout}"
    );
    assert_eq!(field(&stdout, "after"), before.to_string(), "its watch went at its reap:\n{stdout}");
    let waited: i64 = field(&stdout, "waited_ms").parse().unwrap();
    assert!(
        (900..4000).contains(&waited),
        "a waited child under stale events was reaped at its exit, its wait() not hung:\n{stdout}"
    );
}

/// 11. Cancelling a task that owns a `group: true, stop_grace_ms:` child with
///     default pipes delivers SIGTERM cleanly without closing stderr under
///     the shell. With `group: true`, SIGTERM ends `/bin/sh`'s foreground
///     `sleep`, and dash writes `"Terminated\n"` to fd 2 before running its
///     `trap ... TERM`: when `Process` drop closed the pipes at cancel, dash
///     died by SIGPIPE before its trap ran.
#[test]
fn a_cancelled_group_child_traps_term_with_default_pipes() {
    let source = r#"
fn runChild[proc](ready: Channel<bool>, mark: str) -> null | IoError:
  script = "trap 'echo ok > \"" + mark + "\"; exit 8' TERM; echo ready; while :; do sleep 0.05; done"
  started <= proc.start("/bin/sh", args: ["-c", script], group: true, stop_grace_ms: 5000)
  p = started!
  _ <= p.stdout.read(max: 6)
  _ <= ready.send(true)
  _ <= p.wait()
  null

fn main[proc, fs, clock, task, log]():
  let seen = 0
  let i = 0
  while i < 20:
    mark = f'term_${i}'
    ready = Channel<bool>(capacity: 1)
    h = task runChild(ready, mark)
    _ <= ready.receive()
    r <= h.cancel()
    if not (r is CancelledError):
      log(f'round=${i} not_cancelled')
    let waited = 0
    let ok = false
    while waited < 5000 and not ok:
      exists <= fs.exists(mark)
      if exists is bool and exists:
        now ok = true
      else:
        await clock.sleepMs(20)
        now waited = waited.add(20, saturate)
    if ok: now seen = seen.add(1, saturate)
    now i = i.add(1, saturate)
  log(f'seen=${seen}')
"#;
    let (_, out) = ran("cancel-group-pipes", source, &[]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "seen"), "20", "every cancelled group child saw SIGTERM:\n{stdout}");
}

/// 11. Dropped child-to-parent pipes (`stdout`, `stderr`, and extra
///     child-to-parent `pipes:` beyond the three inline slots) stay open and
///     drained through `stop_grace_ms:`, including when sibling capture tasks
///     cancel alongside the starter task; once the child exits or its grace
///     ends, every adopted descriptor closes cleanly with no leak.
#[test]
fn a_cancelled_child_drains_pipes_through_the_grace() {
    let source = r#"
fn openCount[fs]() -> int:
  names <= fs.list("/dev/fd")
  if names is IoError: -1 else: names.length()

fn drain(s: Stream) -> int:
  let total = 0
  while true:
    chunk <= s.read(max: 4096)
    if chunk is not Bytes: break
    now total = total.add(chunk.length(), saturate)
  total

fn runWithCaptures[proc, task](ready: Channel<bool>, mark: str) -> null | IoError:
  script = "trap 'head -c 200000 /dev/zero || exit 9; head -c 200000 /dev/zero >&2 || exit 9; echo ok > \"" + mark + "\"; exit 8' TERM; echo ready; while :; do sleep 0.05; done"
  started <= proc.start("/bin/sh", args: ["-c", script], group: true, stop_grace_ms: 5000)
  p = started!
  _ <= p.stdout.read(max: 6)
  out_t = task drain(p.stdout)
  err_t = task drain(p.stderr)
  _ <= ready.send(true)
  _ <= p.wait()
  _ <= out_t
  _ <= err_t
  null

fn runWithExtraPipes[proc](ready: Channel<bool>, mark: str) -> null | IoError:
  script = "trap 'head -c 150000 /dev/zero || exit 9; head -c 150000 /dev/zero >&2 || exit 9; head -c 150000 /dev/zero >&3 || exit 9; head -c 150000 /dev/zero >&4 || exit 9; echo ok > \"" + mark + "\"; exit 8' TERM; echo ready; while :; do sleep 0.05; done"
  started <= proc.start(
    "/bin/sh"
    args: ["-c", script]
    group: true
    stop_grace_ms: 5000
    pipes: [proc.Pipe(fd: 3, direction: .write), proc.Pipe(fd: 4, direction: .write)]
  )
  p = started!
  _ <= p.stdout.read(max: 6)
  _ <= ready.send(true)
  _ <= p.wait()
  null

fn runIgnoring[proc](ready: Channel<bool>) -> null | IoError:
  script = "trap '' TERM; echo ready; while :; do sleep 0.05; done"
  started <= proc.start("/bin/sh", args: ["-c", script], group: true, stop_grace_ms: 200)
  p = started!
  _ <= p.stdout.read(max: 6)
  _ <= ready.send(true)
  _ <= p.wait()
  null

fn waitMark[fs, clock](mark: str) -> bool:
  let waited = 0
  while waited < 5000:
    exists <= fs.exists(mark)
    if exists is bool and exists: return true
    await clock.sleepMs(20)
    now waited = waited.add(20, saturate)
  false

fn main[proc, fs, clock, task, log]():
  warm <= proc.start("/bin/true", args: [], stdin: "/dev/null", stdout: "/dev/null", stderr: "/dev/null")
  if warm is Process: _ <= warm.wait()
  await clock.sleepMs(200)
  before <= openCount()

  r1 = Channel<bool>(capacity: 1)
  h1 = task runWithCaptures(r1, "mark_cap")
  _ <= r1.receive()
  _ <= h1.cancel()
  cap_ok <= waitMark("mark_cap")

  r2 = Channel<bool>(capacity: 1)
  h2 = task runWithExtraPipes(r2, "mark_extra")
  _ <= r2.receive()
  _ <= h2.cancel()
  extra_ok <= waitMark("mark_extra")

  r3 = Channel<bool>(capacity: 1)
  h3 = task runIgnoring(r3)
  _ <= r3.receive()
  _ <= h3.cancel()
  await clock.sleepMs(600)

  after <= openCount()
  log(f'cap_ok=${cap_ok}')
  log(f'extra_ok=${extra_ok}')
  log(f'before=${before}')
  log(f'after=${after}')
"#;
    let (_, out) = ran("cancel-drains-pipes", source, &[]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(
        field(&stdout, "cap_ok"),
        "true",
        "capture tasks cancelled: trap wrote 400 KiB cleanly:\n{stdout}"
    );
    assert_eq!(
        field(&stdout, "extra_ok"),
        "true",
        "extra child-to-parent pipes (overflow list) drained cleanly:\n{stdout}"
    );
    assert_eq!(
        field(&stdout, "after"),
        field(&stdout, "before"),
        "all adopted grace pipes closed after exit and SIGKILL:\n{stdout}"
    );
}

/// 11. Early handoff (`graceActiveLocked`'s state-0 branch): when a task
///     parked on a channel cancels and drops its pipes before `killStopping`
///     has moved the child into its grace (`LSC_TEST_STOP_PASS_OFF=1` keeps
///     readiness passes from starting the stop), `graceAdoptLocked` still
///     adopts the pipes while `state == 0`, and `settleGraces` at program end
///     both starts the grace (sending SIGTERM) and drains more than 64 KiB
///     from each pipe until the trap finishes. Linux only (`--test-clock-hook`).
#[cfg(target_os = "linux")]
#[test]
fn an_early_cancel_handoff_drains_through_settle_graces() {
    let source = r#"
fn runChild[proc](ready: Channel<bool>, never: Channel<bool>) -> null | IoError:
  script = "trap 'head -c 150000 /dev/zero || exit 9; head -c 150000 /dev/zero >&2 || exit 9; echo ok > mark; exit 8' TERM; echo ready; while :; do sleep 0.05; done"
  started <= proc.start("/bin/sh", args: ["-c", script], group: true, stop_grace_ms: 1500)
  p = started!
  _ <= p.stdout.read(max: 6)
  _ <= ready.send(true)
  _ <= never.receive()
  _ = p
  null

fn main[proc, task]():
  ready = Channel<bool>(capacity: 1)
  never = Channel<bool>(capacity: 1)
  h = task runChild(ready, never)
  _ <= ready.receive()
  _ <= h.cancel()
"#;
    let dir = fresh("cancel-early-handoff");
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let build =
        lsc(&["build", "--dev", "--test-clock-hook", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "build failed:\n{}", text(&build.stderr));
    let begun = std::time::Instant::now();
    let out = Command::new(&exe).env("LSC_TEST_STOP_PASS_OFF", "1").current_dir(&dir).output().unwrap();
    let ms = begun.elapsed().as_millis();
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    assert!(
        dir.join("mark").exists(),
        "state-0 early handoff kept pipes open for settleGraces to send SIGTERM and drain >64 KiB ({ms} ms)"
    );
    assert!(ms < 4000, "settleGraces did not outrun its 1500 ms grace ({ms} ms)");
}

/// 11. Program end (`settleGraces`) drains dropped pipes of a graced child
///     that writes more than 64 KiB after `main` has already returned, and a
///     task parked on a channel releases every adopted descriptor back to
///     baseline once its child exits.
#[test]
fn the_programs_end_drains_dropped_pipes_through_the_grace() {
    let source = r#"
fn openCount[fs]() -> int:
  names <= fs.list("/dev/fd")
  if names is IoError: -1 else: names.length()

fn waitMark[fs, clock](mark: str) -> bool:
  let waited = 0
  while waited < 5000:
    exists <= fs.exists(mark)
    if exists is bool and exists: return true
    await clock.sleepMs(20)
    now waited = waited.add(20, saturate)
  false

fn runOnChannel[proc](ready: Channel<bool>, never: Channel<bool>, script: str) -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", script], stop_grace_ms: 5000)
  p = started!
  _ <= p.stdout.read(max: 6)
  _ <= ready.send(true)
  _ <= never.receive()
  _ = p
  null

fn main[proc, fs, clock, task, log]():
  warm <= proc.start("/bin/true", args: [], stdin: "/dev/null", stdout: "/dev/null", stderr: "/dev/null")
  if warm is Process: _ <= warm.wait()
  await clock.sleepMs(200)
  before <= openCount()

  live_script = "trap 'head -c 150000 /dev/zero || exit 9; head -c 150000 /dev/zero >&2 || exit 9; echo ok > mark_live; exit 8' TERM; echo ready; while :; do sleep 0.05; done"
  r1 = Channel<bool>(capacity: 1)
  n1 = Channel<bool>(capacity: 1)
  h1 = task runOnChannel(r1, n1, live_script)
  _ <= r1.receive()
  _ <= h1.cancel()
  live_ok <= waitMark("mark_live")
  await clock.sleepMs(100)
  after_live <= openCount()
  log(f'live_ok=${live_ok}')
  log(f'before=${before}')
  log(f'after_live=${after_live}')

  end_script = "trap 'sleep 0.15; head -c 150000 /dev/zero || exit 9; head -c 150000 /dev/zero >&2 || exit 9; echo ok > mark_end; exit 8' TERM; echo ready; while :; do sleep 0.05; done"
  r2 = Channel<bool>(capacity: 1)
  n2 = Channel<bool>(capacity: 1)
  h2 = task runOnChannel(r2, n2, end_script)
  _ <= r2.receive()
  _ <= h2.cancel()
"#;
    let dir = fresh("cancel-program-end-pipes");
    let exe = built(&dir, source);
    let begun = std::time::Instant::now();
    let out = Command::new(&exe).current_dir(&dir).output().unwrap();
    let ms = begun.elapsed().as_millis();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(field(&stdout, "live_ok"), "true", "channel-parked task drained cleanly:\n{stdout}");
    assert_eq!(
        field(&stdout, "after_live"),
        field(&stdout, "before"),
        "adopted descriptors returned to baseline:\n{stdout}"
    );
    assert!(
        dir.join("mark_end").exists(),
        "settleGraces drained dropped pipes through the grace at program end ({ms} ms):\n{stdout}"
    );
    assert!(ms < 4500, "settleGraces finished well inside the 5000 ms grace ({ms} ms):\n{stdout}");
}

/// 11. A `pty:` child with `stop_grace_ms:` hands its master descriptor over
///     on cancellation, drains more than 64 KiB written to the terminal during
///     its SIGTERM trap, and closes the master cleanly (handling EIO/EOF once
///     the slave closes, and closing on SIGKILL escalation) so `/dev/fd`
///     returns to baseline.
#[test]
fn a_cancelled_pty_child_drains_through_the_grace() {
    let source = r#"
fn openCount[fs]() -> int:
  names <= fs.list("/dev/fd")
  if names is IoError: -1 else: names.length()

fn waitMark[fs, clock](mark: str) -> bool:
  let waited = 0
  while waited < 5000:
    exists <= fs.exists(mark)
    if exists is bool and exists: return true
    await clock.sleepMs(20)
    now waited = waited.add(20, saturate)
  false

fn runPtyTrapping[proc](ready: Channel<bool>, mark: str) -> null | IoError:
  script = "trap 'head -c 150000 /dev/zero || exit 9; echo ok > \"" + mark + "\"; exit 8' TERM; echo ready; while :; do sleep 0.05; done"
  started <= proc.start("/bin/sh", args: ["-c", script], pty: proc.Pty(rows: 24, cols: 80), stop_grace_ms: 3000)
  p = started!
  _ <= p.pty.read(max: 6)
  _ <= ready.send(true)
  _ <= p.wait()
  null

fn runPtyIgnoring[proc](ready: Channel<bool>) -> null | IoError:
  script = "trap '' TERM; echo ready; while :; do sleep 0.05; done"
  started <= proc.start("/bin/sh", args: ["-c", script], pty: proc.Pty(rows: 24, cols: 80), stop_grace_ms: 200)
  p = started!
  _ <= p.pty.read(max: 6)
  _ <= ready.send(true)
  _ <= p.wait()
  null

fn main[proc, fs, clock, task, log]():
  warm <= proc.start("/bin/true", args: [], stdin: "/dev/null", stdout: "/dev/null", stderr: "/dev/null")
  if warm is Process: _ <= warm.wait()
  await clock.sleepMs(200)
  before <= openCount()

  r1 = Channel<bool>(capacity: 1)
  h1 = task runPtyTrapping(r1, "mark_pty")
  _ <= r1.receive()
  _ <= h1.cancel()
  pty_ok <= waitMark("mark_pty")
  await clock.sleepMs(150)
  after_trap <= openCount()

  r2 = Channel<bool>(capacity: 1)
  h2 = task runPtyIgnoring(r2)
  _ <= r2.receive()
  _ <= h2.cancel()
  await clock.sleepMs(600)
  after_kill <= openCount()

  log(f'pty_ok=${pty_ok}')
  log(f'before=${before}')
  log(f'after_trap=${after_trap}')
  log(f'after_kill=${after_kill}')
"#;
    let (_, out) = ran("cancel-pty-grace", source, &[]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(
        field(&stdout, "pty_ok"),
        "true",
        "cancelled pty child wrote >64 KiB in its SIGTERM trap cleanly:\n{stdout}"
    );
    assert_eq!(
        field(&stdout, "after_trap"),
        field(&stdout, "before"),
        "pty master fd closed on slave exit (EIO/EOF):\n{stdout}"
    );
    assert_eq!(
        field(&stdout, "after_kill"),
        field(&stdout, "before"),
        "pty master fd closed on SIGKILL escalation:\n{stdout}"
    );
}
