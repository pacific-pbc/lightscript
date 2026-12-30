//! A built-in wait whose deadline needs the monotonic clock, and
//! whose read of it fails, gives an error at once, never a guessed
//! deadline. Before, `millis()` (runtime/streams.lsc) answered 0 for a
//! failed read, so a deadline set while the clock failed ended its wait
//! early once the clock came back, and a clock that stayed unreadable
//! never ended it at all.
//!
//! The runtime's test hook fakes the failed reads: `LSC_TEST_CLOCK_FAIL`,
//! `<from>` or `<from>-<to>` in milliseconds since the first read of the
//! waits' clock, makes every read of it in that window fail, and
//! `monoNs:<n>` makes every read fail from the n-th call of `lsc.mono_ns`
//! on (runtime/linux.lsc, `waitClockRead` and `monoClockRead`). Native
//! only: node reads its own clock.
//! The last test uses a second runtime hook under the same flag,
//! `LSC_TEST_STOP_SUBMIT` (runtime/streams.lsc, `stopTestStart`).
//!
//! The program is tests/wait_clock/waits.lsc. Most fixture deadlines are
//! 20 seconds; zero, prod, select-mid and select-zero use shorter values.
//! run_with limits execution to 15 seconds. run_settled uses separate
//! limits for diagnostic arrival and process exit.

#[path = "bounded_waits/support.rs"]
mod support;
#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;
use support::*;

/// How `support::build` builds a program: with the `lsc` under test, as a
/// dev build with the test-only `--test-clock-hook`, under which its
/// runtime's test hooks (the clock's and the stop's) run (lsc's own form
/// takes the flag too, also only with `--dev`, for the timed lookup's test
/// below).
#[allow(dead_code)]
fn native_build(source: &Path, exe: &Path) -> Output {
    lsc(&["build", "--dev", "--test-clock-hook", source.to_str().unwrap(), "-o", exe.to_str().unwrap()])
}

#[allow(dead_code)]
const BUILDS_WITH_LSC: bool = false;

#[allow(dead_code)]
const LSC_STANDS_ASIDE_AT_WATCH: bool = false;

const CLOCK: &str = "the monotonic clock could not be read";

/// tests/wait_clock/waits.lsc, built once per test.
fn build() -> std::path::PathBuf {
    let source =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wait_clock/waits.lsc"))
            .unwrap();
    let dir = fresh("wait-clock-build");
    let src = dir.join("waits.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("waits");
    let out = native_build(&src, &exe);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    exe
}

/// Runs the program with the hook set to `hook` (a window or
/// `monoNs:<n>`) and `args`, within 15 s.
fn run_with(hook: &str, args: &[&str]) -> Output {
    let exe = build();
    let mut cmd = Command::new(&exe);
    cmd.args(args).env("LSC_TEST_CLOCK_FAIL", hook);
    let out = run(cmd, Duration::from_secs(15));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    out
}

/// The clock never reads: each wait gives its error at once. The I/O
/// waits give `OtherIoError` with the clock's message; a channel's
/// receive and a semaphore's acquire, whose one error is
/// `TimedOutError`, give that at once; `clock.sleepMs`, which has no
/// error, ends at once.
#[test]
fn every_timed_wait_fails_when_the_clock_never_reads() {
    let dir = fresh("wait-clock-all");
    let port = free_port().to_string();
    let out = run_with("0", &["all", dir.to_str().unwrap(), &port]);
    let expected = [
        format!("p.wait: other {CLOCK}"),
        format!("s.read: other {CLOCK}"),
        format!("r.readLine: other {CLOCK}"),
        format!("proc.output: other {CLOCK}"),
        format!("l.accept: other {CLOCK}"),
        format!("net.connect: other {CLOCK}"),
        format!("signals.next: other {CLOCK}"),
        format!("w.next: other {CLOCK}"),
        format!("fs.lock: other {CLOCK}"),
        format!("writeText: other {CLOCK}"),
        "ch.receive: TimedOutError".to_string(),
        "s.acquire: TimedOutError".to_string(),
        "clock.sleepMs: ended".to_string(),
    ]
    .join("\n")
        + "\n";
    assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
    // The sleep's line comes from a thread of its own, which the program's
    // end need not wait for: at most once here
    // (`a_sleep_without_a_clock_says_so_while_the_program_runs` waits for it).
    let stderr = text(&out.stderr);
    let line = format!("lsc: {CLOCK}: clock.sleepMs ended early\n");
    assert!(stderr.matches(&line).count() <= 1, "stderr: {stderr}");
}

/// The clock fails as the deadline is set, then reads again: the wait
/// gives the clock's error, where before it timed out at once.
#[test]
fn a_deadline_set_while_the_clock_fails_is_an_error_not_an_early_timeout() {
    let out = run_with("0-300", &["first"]);
    assert_eq!(text(&out.stdout), format!("p.wait: other {CLOCK}\n"), "stderr: {}", text(&out.stderr));
}

/// The clock reads as the deadline is set, then stops reading: the wait
/// gives the clock's error, where before it never ended.
#[test]
fn a_clock_that_stops_reading_mid_wait_ends_the_wait_with_an_error() {
    let out = run_with("300", &["first"]);
    assert_eq!(text(&out.stdout), format!("p.wait: other {CLOCK}\n"), "stderr: {}", text(&out.stderr));
}

/// A deadline of 0 needs no clock: with every read failing, each wait
/// still checks once and times out, as it does with a clock.
#[test]
fn a_zero_deadline_times_out_without_a_clock() {
    let dir = fresh("wait-clock-zero");
    let port = free_port().to_string();
    let out = run_with("0", &["zero", dir.to_str().unwrap(), &port]);
    let expected = [
        "p.wait: timedOut timed out",
        "s.read: timedOut timed out",
        "l.accept: timedOut timed out",
        "net.connect: timedOut timed out",
        "w.next: timedOut timed out",
        "fs.lock: timedOut timed out",
        "ch.receive: TimedOutError",
    ]
    .join("\n")
        + "\n";
    assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
}

/// What has come, or an end, is still given with no clock: a line already
/// written and the stream's end, a change already made, a closed watch.
#[test]
fn what_has_come_is_given_without_a_clock() {
    let dir = fresh("wait-clock-ready");
    let out = run_with("0", &["ready", dir.to_str().unwrap()]);
    let expected = "r.readLine: hi\nr.readLine: End\nw.next: created\nw.next: ended\n";
    assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
}

/// `proc.output` whose clock fails after its child started gives the
/// clock's error, and stops and waits for the child rather than leave it
/// running: the call ends well within the child's 30 s.
#[test]
fn proc_output_whose_clock_fails_mid_call_stops_its_child() {
    let out = run_with("300", &["output"]);
    assert_eq!(text(&out.stdout), format!("proc.output: other {CLOCK}\n"), "stderr: {}", text(&out.stderr));
}

/// Both of `proc.output`'s drains end and only its final
/// `remaining()` finds the clock gone (compiler/lsc/carried/
/// proc_output.lsc, `collect`). The call gives the clock's error, and
/// stops and waits for its child, which closed its pipes and runs on:
/// the child never makes its file. The hook's `monoNs:<n>` fails the
/// clock from the n-th call of `lsc.mono_ns` (here `clock.monoNs()`) on;
/// the "last" mode's fourth is the final `remaining()`, as the fifth
/// shows: with it the final read succeeds, and the call waits for the
/// child, which makes its file and exits 0.
#[test]
fn proc_output_whose_final_deadline_read_fails_stops_its_child() {
    let dir = fresh("wait-clock-last");
    let late = dir.join("late");
    let out = run_with("monoNs:4", &["last", late.to_str().unwrap()]);
    assert_eq!(text(&out.stdout), format!("proc.output: other {CLOCK}\n"), "stderr: {}", text(&out.stderr));
    // The child, left running, would make its file 1 s after it started.
    std::thread::sleep(Duration::from_millis(2500));
    assert!(!late.exists(), "the call left its child running");
    let waited = dir.join("waited");
    let out = run_with("monoNs:5", &["last", waited.to_str().unwrap()]);
    assert_eq!(text(&out.stdout), "proc.output: exited 0\n", "stderr: {}", text(&out.stderr));
    assert!(waited.exists(), "the call did not wait for its child");
}

/// `clock.sleepMs` whose clock fails ends at once and says so on standard
/// error while the program still runs, once: the program waits for its
/// standard input to end, which the test closes only after the line came.
#[test]
fn a_sleep_without_a_clock_says_so_while_the_program_runs() {
    let exe = build();
    let mut child = Command::new(&exe)
        .arg("sleep")
        .env("LSC_TEST_CLOCK_FAIL", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(stderr).read_line(&mut line);
        let _ = send.send(line);
    });
    let line = receive.recv_timeout(Duration::from_secs(15));
    let stdin = child.stdin.take();
    drop(stdin);
    let out = bounded(child, Duration::from_secs(15));
    assert_eq!(line.ok(), Some(format!("lsc: {CLOCK}: clock.sleepMs ended early\n")));
    assert_eq!(text(&out.stdout), "slept\n");
    assert!(out.status.success(), "{:?}", out.status);
}

/// `child`'s output once it ends within `limit`; else it is killed and
/// reaped (this test's own child, by its pid) and the test fails.
fn bounded(child: std::process::Child, limit: Duration) -> Output {
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(limit) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            let _ = receive.recv_timeout(Duration::from_secs(5));
            panic!("the program did not end within {limit:?}");
        }
    }
}

/// Runs mode `mode` under the hook's `window`; the program waits for its
/// standard input to end once its waits are done. Where `line` is
/// expected, the test waits for the sleep's line (by 15 s), since the
/// program's end does not wait for that line's thread, then one second
/// more, by which a wrongly written second line has long come; where none
/// is expected, it waits that second only. Gives the program's output and the line it saw first,
/// which the caller checks, with the rest of standard error, in the output.
fn run_settled(mode: &str, window: &str, line: bool) -> (Option<String>, Output) {
    let exe = build();
    let mut child = Command::new(&exe)
        .arg(mode)
        .env("LSC_TEST_CLOCK_FAIL", window)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut lines = BufReader::new(stderr);
        let mut first = String::new();
        let _ = lines.read_line(&mut first);
        let _ = send.send(first.clone());
        let mut rest = String::new();
        let _ = std::io::Read::read_to_string(&mut lines, &mut rest);
        first + &rest
    });
    let first = if line {
        receive.recv_timeout(Duration::from_secs(15)).ok()
    } else {
        receive.recv_timeout(Duration::from_secs(1)).ok()
    };
    if line {
        std::thread::sleep(Duration::from_secs(1));
    }
    drop(child.stdin.take());
    let mut out = bounded(child, Duration::from_secs(15));
    out.stderr = reader.join().unwrap().into_bytes();
    assert!(out.status.success(), "{mode}: {:?}: {}", out.status, text(&out.stderr));
    (first.filter(|l| !l.is_empty()), out)
}

/// The sleep's line.
fn sleep_line() -> String {
    format!("lsc: {CLOCK}: clock.sleepMs ended early\n")
}

/// Two sleeps whose clock fails: both end at once, and the line comes
/// once in the process.
#[test]
fn a_second_failed_sleep_says_nothing_more() {
    let (first, out) = run_settled("sleeps", "0", true);
    assert_eq!(first, Some(sleep_line()));
    assert_eq!(text(&out.stdout), "slept twice\n");
    assert_eq!(text(&out.stderr), sleep_line());
}

/// A `select` whose sleep arm ends because the clock can't be read says
/// so, as a sleep does: with no clock from the start (the arm's deadline
/// can't be set), and with one that fails after the select started, at
/// 300 ms, under a 1 s sleep arm whose deadline the scheduler's own clock
/// keeps, so the select wakes at it and finds the waits' clock gone.
#[test]
fn a_select_sleep_arm_without_a_clock_says_so() {
    for (mode, window) in [("select", "0"), ("select-mid", "300")] {
        let (first, out) = run_settled(mode, window, true);
        assert_eq!(first, Some(sleep_line()), "{mode}");
        assert_eq!(text(&out.stdout), "select: slept\n", "{mode}");
        assert_eq!(text(&out.stderr), sleep_line(), "{mode}");
    }
}

/// A `select`'s `clock.sleepMs(0)` arm needs no clock: it is ready at
/// once and writes no line, whatever the clock does.
#[test]
fn a_zero_select_sleep_arm_writes_no_line() {
    let (first, out) = run_settled("select-zero", "0", false);
    assert_eq!(first, None);
    assert_eq!(text(&out.stdout), "select: slept\n");
    assert_eq!(text(&out.stderr), "");
}

/// A timed acquire, built on a sleep arm, gives its `TimedOutError` and
/// writes no sleep line.
#[test]
fn a_timed_acquire_without_a_clock_writes_no_sleep_line() {
    let (first, out) = run_settled("acquire", "0", false);
    assert_eq!(first, None);
    assert_eq!(text(&out.stdout), "s.acquire: TimedOutError\n");
    assert_eq!(text(&out.stderr), "");
}

/// A full standard error that no one reads holds neither the sleep nor
/// the program's end: the line's write waits on a thread of its own.
#[test]
fn a_full_stderr_holds_neither_the_sleep_nor_the_end() {
    let exe = build();
    let (reader, writer) = std::io::pipe().unwrap();
    // A pipe holds 65,536 bytes by default, or as little as 8,192 when the
    // user's pipes are over their soft limit, so a thread fills it with
    // whatever it takes, as tests/cleanups.rs does. Its last write blocks
    // until the reader goes at the end, then fails, and the thread ends.
    let mut filler = writer.try_clone().unwrap();
    let written = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = written.clone();
    std::thread::spawn(move || {
        while filler.write_all(&[b'x'; 4096]).is_ok() {
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    });
    // Until the count stands still, or 10 s.
    let mut last = usize::MAX;
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(200));
        let now = written.load(std::sync::atomic::Ordering::SeqCst);
        if now == last && now >= 1 {
            break;
        }
        last = now;
    }
    let mut cmd = Command::new(&exe);
    cmd.arg("sleep").env("LSC_TEST_CLOCK_FAIL", "0").stderr(writer);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped());
    let child = cmd.spawn().unwrap();
    drop(cmd);
    let out = bounded(child, Duration::from_secs(15));
    drop(reader);
    assert_eq!(text(&out.stdout), "slept\n");
    assert!(out.status.success(), "{:?}", out.status);
}

/// Runs mode `args[0]` under the hook's `window` and checks its one line.
fn expect_line(window: &str, args: &[&str], line: &str) {
    let out = run_with(window, args);
    assert_eq!(text(&out.stdout), format!("{line}\n"), "{window} {args:?}; stderr: {}", text(&out.stderr));
}

/// `s.write` that fills a pipe no one reads, its clock unreadable from
/// the start.
#[test]
fn a_timed_write_without_a_clock_fails() {
    expect_line("0", &["write"], &format!("s.write: other {CLOCK}"));
}

/// `p.waitTree` of a contained child, its clock unreadable from the
/// start; where the host gives no containment the program says so and
/// the test says it skipped.
#[test]
fn a_timed_tree_wait_without_a_clock_fails() {
    let out = run_with("0", &["tree"]);
    let got = text(&out.stdout);
    if got.starts_with("p.waitTree: skipped") {
        eprintln!("skipped: {got}");
        return;
    }
    assert_eq!(got, format!("p.waitTree: other {CLOCK}\n"), "stderr: {}", text(&out.stderr));
}

/// `w.next` and `fs.lock` whose clock stops reading mid-wait: the
/// readiness thread's failed pass ends the watch's wait, and the lock's
/// pause or its next look at the clock ends the lock's.
#[test]
fn a_watch_and_a_lock_whose_clock_fails_mid_wait_fail() {
    let dir = fresh("wait-clock-watch");
    expect_line("300", &["watch", dir.to_str().unwrap()], &format!("w.next: other {CLOCK}"));
    let dir = fresh("wait-clock-lock");
    expect_line("300", &["lock", dir.to_str().unwrap()], &format!("fs.lock: other {CLOCK}"));
}

/// `w.next` whose clock fails as it starts and reads again after 300 ms:
/// the failure stands for the whole call, which never waits its 20 s.
#[test]
fn a_watch_whose_clock_fails_then_recovers_still_fails() {
    let dir = fresh("wait-clock-watch-back");
    expect_line("0-300", &["watch", dir.to_str().unwrap()], &format!("w.next: other {CLOCK}"));
}

/// A Reader whose line comes after 20 s, its clock failing for the first
/// 300 ms: `readLine` and `r.lines()` give the clock's error at once, and
/// never wait for the line when the clock reads again.
#[test]
fn a_reader_whose_clock_fails_then_recovers_still_fails() {
    expect_line("0-300", &["line"], &format!("r.readLine: other {CLOCK}"));
    expect_line("0-300", &["lines"], &format!("r.lines: other {CLOCK}"));
}

/// `proc.output` with `input:` that a child never reads: the clock fails
/// while its write waits, and the call gives the clock's error and stops
/// the child.
#[test]
fn proc_output_with_input_whose_clock_fails_mid_write_fails() {
    expect_line("300", &["input"], &format!("proc.output: other {CLOCK}"));
}

/// `fs.writeText` to a FIFO with no reader waits in the runtime's own
/// pauses; with no clock they fail the write with the clock's error,
/// rather than spin, and the program says nothing about `clock.sleepMs`.
#[test]
fn a_fifo_write_without_a_clock_fails_rather_than_spin() {
    let dir = fresh("wait-clock-fifo");
    let fifo = dir.join("fifo");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let out = run_with("0", &["fifo", fifo.to_str().unwrap()]);
    assert_eq!(text(&out.stdout), format!("fs.writeText: other {CLOCK}\n"), "stderr: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("clock.sleepMs"), "stderr: {}", text(&out.stderr));
}

/// `fs.appendText` to a FIFO with no reader waits on the same event-loop
/// backoff via `lsc_fs_write_file`; with no clock it fails with the clock's
/// error rather than spin.
#[test]
fn a_fifo_append_without_a_clock_fails_rather_than_spin() {
    let dir = fresh("wait-clock-fifo-append");
    let fifo = dir.join("fifo");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let out = run_with("0", &["fifo-append", fifo.to_str().unwrap()]);
    assert_eq!(text(&out.stdout), format!("fs.appendText: other {CLOCK}\n"), "stderr: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("clock.sleepMs"), "stderr: {}", text(&out.stderr));
}

/// A timed connect to a peer that never answers, whose clock fails while
/// the connect waits.
#[test]
fn a_connect_whose_clock_fails_mid_wait_fails() {
    let peer = silent_peer();
    let port = peer.port.to_string();
    expect_line("300", &["connect", &peer.host, &port], &format!("net.connect: other {CLOCK}"));
}

/// A timed connect to a name whose lookup waits on a name server that
/// never answers, its clock failing while the lookup waits: the clock's
/// error, not "not found". This test checks a timed lookup while the
/// clock remains unreadable. It does not independently test propagation
/// of the resolver's -11 or clockLost result: the subsequent
/// deadlinePassed check would return the same error without that guard.
/// Built by lsc's own form, for this machine's architecture, with its
/// test-only `--test-resolver`, which points the resolver at this test's
/// resolv.conf and silent server, and `--test-clock-hook`, each only with
/// `--dev`.
#[cfg(target_os = "linux")]
#[test]
fn a_lookup_whose_clock_fails_mid_wait_fails() {
    let dir = fresh("wait-clock-dns");
    let server = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let dns_port = server.local_addr().unwrap().port();
    let conf = dir.join("resolv.conf");
    std::fs::write(&conf, "nameserver 127.0.0.1\noptions timeout:1 attempts:2\n").unwrap();
    let source =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wait_clock/waits.lsc"))
            .unwrap();
    let src = dir.join("waits.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("waits");
    let resolver = format!("{dns_port}:{}", conf.display());
    // lsc's own form builds for x86_64-linux unless told; the fixture runs
    // here, so build it for this machine (tests/support/lsc_build.rs,
    // `HOST_TARGET`).
    let built = lsc(&[
        "--scheduled",
        "--dev",
        "--test-resolver",
        &resolver,
        "--test-clock-hook",
        "--target",
        HOST_TARGET,
        src.to_str().unwrap(),
        "-o",
        exe.to_str().unwrap(),
    ]);
    assert!(built.status.success(), "lsc build: {}", text(&built.stderr));
    let mut cmd = Command::new(&exe);
    cmd.args(["connect", "silent.example.test", "9"]).env("LSC_TEST_CLOCK_FAIL", "300");
    let out = run(cmd, Duration::from_secs(15));
    drop(server);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), format!("net.connect: other {CLOCK}\n"), "stderr: {}", text(&out.stderr));
}

/// A timed `net.unix`, its clock unreadable from the start: the clock's
/// error before any socket opens, not the missing path's.
#[test]
fn a_unix_connect_without_a_clock_fails() {
    let dir = fresh("wait-clock-unix-none");
    expect_unix_line(&dir, "0", "none.sock");
}

/// A timed `net.unix` to a listener whose queue is full (Linux waits for
/// room, in ticks between tries), whose clock fails while it waits.
#[cfg(target_os = "linux")]
#[test]
fn a_unix_connect_whose_clock_fails_mid_wait_fails() {
    let dir = fresh("wait-clock-unix-full");
    let _peer = full_unix_peer(&dir);
    expect_unix_line(&dir, "300", "full.sock");
}

/// Runs the program's "unix" mode in `dir`, with the hook set to `window`,
/// on `name`, a path relative to `dir` (a socket's path is at most 107
/// bytes, which a test folder's own path may pass), and expects the
/// clock's error.
fn expect_unix_line(dir: &Path, window: &str, name: &str) {
    let exe = build();
    let mut cmd = Command::new(&exe);
    cmd.current_dir(dir).args(["unix", name]).env("LSC_TEST_CLOCK_FAIL", window);
    let out = run(cmd, Duration::from_secs(15));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        format!("net.unix: other {CLOCK}\n"),
        "{window}; stderr: {}",
        text(&out.stderr)
    );
}

/// lsc2's own form, like `lsc build`, takes its test-only flags,
/// `--test-resolver` and `--test-clock-hook`, only with `--dev`: without
/// it, each alone, both together and either beside `--tests` are refused,
/// naming the flag, before anything is built. `--dev` given twice is
/// refused too. The timed lookup's test above builds with `--dev`.
#[test]
fn lscs_own_form_takes_the_test_flags_only_with_dev() {
    let source =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wait_clock/waits.lsc"))
            .unwrap();
    let dir = fresh("wait-clock-own-dev");
    let src = dir.join("waits.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("waits");
    let src_arg = src.to_str().unwrap();
    let exe_arg = exe.to_str().unwrap();
    let resolver = ["--test-resolver", "53:/nonexistent/resolv.conf"];
    let hook = ["--test-clock-hook"];
    let both = ["--test-resolver", "53:/nonexistent/resolv.conf", "--test-clock-hook"];
    let cases: [(&[&str], &str); 5] = [
        (&resolver, "--test-resolver"),
        (&hook, "--test-clock-hook"),
        (&both, "--test-resolver"),
        (&["--tests", "--test-clock-hook"], "--test-clock-hook"),
        (&["--test-resolver", "53:/nonexistent/resolv.conf", "--tests"], "--test-resolver"),
    ];
    for (flags, named) in cases {
        let mut words = vec!["--scheduled"];
        words.extend_from_slice(flags);
        words.extend_from_slice(&[src_arg, "-o", exe_arg]);
        let refused = lsc(&words);
        assert!(!refused.status.success(), "{flags:?} built without --dev");
        assert!(
            text(&refused.stderr).contains(&format!("`{named}` is a dev build's: add `--dev`")),
            "{flags:?}: {}",
            text(&refused.stderr)
        );
        assert!(!exe.exists(), "{flags:?} wrote the program");
    }
    let twice = lsc(&["--dev", "--scheduled", "--dev", "--test-clock-hook", src_arg, "-o", exe_arg]);
    assert!(!twice.status.success(), "took --dev twice");
    assert!(text(&twice.stderr).contains("`--dev` is given twice"), "{}", text(&twice.stderr));
    assert!(!exe.exists(), "--dev twice wrote the program");
}

/// A prod build, which is what ships, runs neither test hook, and nor does
/// a plain dev build: each, built without `--test-clock-hook`, times out a
/// short timed wait and sleeps as with no variable when run with
/// `LSC_TEST_CLOCK_FAIL=0` or `monoNs:1`, ends its "stop" run with
/// `LSC_TEST_STOP_SUBMIT=1` as with no variable, and stderr says nothing.
/// `--test-clock-hook` without `--dev` is refused. Every build here
/// shares one build cache, and the hooked build of the same source to
/// the same output comes first: a build cache key without the flag would
/// hand the plain builds its hooked image (a hit), which these runs would
/// show.
#[test]
fn a_build_without_the_flag_ignores_the_hook() {
    let source =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wait_clock/waits.lsc"))
            .unwrap();
    let dir = fresh("wait-clock-prod");
    let src = dir.join("waits.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("waits");
    let src_arg = src.to_str().unwrap();
    let exe_arg = exe.to_str().unwrap();
    let cache = dir.join("cache");
    // One build with the shared cache: whether it built or took an entry.
    let build = |flags: &[&str]| -> String {
        let mut words = vec!["build"];
        words.extend_from_slice(flags);
        words.extend_from_slice(&[src_arg, "-o", exe_arg]);
        let out = Command::new(lsc_test_compiler_path())
            .args(&words)
            .env("XDG_CACHE_HOME", &cache)
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env_remove("LSC_BUILD_CACHE")
            .output()
            .unwrap();
        let err = text(&out.stderr);
        assert!(out.status.success(), "{flags:?} build: {err}");
        for word in ["hit", "miss"] {
            if err.lines().any(|line| line == format!("lsc build: cache {word}")) {
                return word.to_string();
            }
        }
        panic!("{flags:?}: no cache line: {err}")
    };
    // Without `--dev`, a prod build and a `--tests` build (which is no
    // prod build either) refuse the flag.
    for flags in [&[][..], &["--tests"][..]] {
        let mut words = vec!["build"];
        words.extend_from_slice(flags);
        words.extend_from_slice(&["--test-clock-hook", src_arg, "-o", exe_arg]);
        let refused = lsc(&words);
        assert!(!refused.status.success(), "{flags:?} took --test-clock-hook");
        assert!(
            text(&refused.stderr).contains("`--test-clock-hook` is a dev build's: add `--dev`"),
            "{flags:?}: {}",
            text(&refused.stderr)
        );
    }
    assert_eq!(build(&["--dev", "--test-clock-hook"]), "miss");
    assert_eq!(build(&["--dev", "--test-clock-hook"]), "hit", "the cache is in use");
    for flags in [&["--dev"][..], &[][..]] {
        assert_eq!(build(flags), "miss", "{flags:?} took the hooked build's entry");
        for hook in ["0", "monoNs:1"] {
            let mut cmd = Command::new(&exe);
            cmd.arg("prod").env("LSC_TEST_CLOCK_FAIL", hook);
            let out = run(cmd, Duration::from_secs(15));
            let expected = "p.wait: timedOut timed out\nclock.sleepMs: true\n";
            assert_eq!(text(&out.stdout), expected, "{flags:?} {hook}");
            assert_eq!(text(&out.stderr), "", "{flags:?} {hook}");
            assert!(out.status.success(), "{flags:?} {hook}: {:?}", out.status);
        }
        let mut cmd = Command::new(&exe);
        cmd.arg("stop").env("LSC_TEST_STOP_SUBMIT", "1");
        let out = run(cmd, Duration::from_secs(15));
        assert_eq!(text(&out.stdout), "slept\n", "{flags:?} stop");
        assert_eq!(text(&out.stderr), "", "{flags:?} stop");
        assert!(out.status.success(), "{flags:?} stop: {:?}", out.status);
    }
}

/// A failed sleep needs no I/O worker: with all four held by tasks whose
/// opens of FIFOs wait for a writer, the sleep still ends at once. The
/// test sees the four opens blocked (each a thread of the program in
/// openat(2), by /proc/<pid>/task/*/syscall) before it lets the program
/// sleep, then opens each FIFO for writing, so the tasks end too. Linux
/// only, for /proc.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_sleep_needs_no_free_io_worker() {
    let openat = format!("{} ", syscall_numbers::openat());
    let exe = build();
    let dir = fresh("wait-clock-busy");
    for i in 0..4 {
        assert!(Command::new("mkfifo").arg(dir.join(format!("fifo{i}"))).status().unwrap().success());
    }
    let mut child = Command::new(&exe)
        .args(["busy", dir.to_str().unwrap()])
        .env("LSC_TEST_CLOCK_FAIL", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    // Until four of its threads wait in openat, or 10 s.
    let mut blocked = 0;
    for _ in 0..100 {
        blocked = std::fs::read_dir(format!("/proc/{pid}/task"))
            .map(|tasks| {
                tasks
                    .filter_map(|task| task.ok())
                    .filter(|task| {
                        std::fs::read_to_string(task.path().join("syscall"))
                            .is_ok_and(|s| s.starts_with(&openat))
                    })
                    .count()
            })
            .unwrap_or(0);
        if blocked >= 4 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut stdin = child.stdin.take().unwrap();
    let _ = stdin.write_all(b"go\n");
    drop(stdin);
    let stdout = child.stdout.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(stdout).read_line(&mut line);
        let _ = send.send(line);
    });
    let line = receive.recv_timeout(Duration::from_secs(15));
    // Each open waits for the program's reader; on a hang the opens would
    // block, so they run on threads.
    for i in 0..4 {
        let path = dir.join(format!("fifo{i}"));
        std::thread::spawn(move || {
            let _ = std::fs::OpenOptions::new().write(true).open(path);
        });
    }
    let out = bounded(child, Duration::from_secs(15));
    assert!(blocked >= 4, "only {blocked} of the program's threads waited in openat");
    assert_eq!(line.ok().as_deref(), Some("slept\n"), "stderr: {}", text(&out.stderr));
    assert!(out.status.success(), "{:?}", out.status);
}

/// A sleep ends, and a task blocked in a sleep stops, while another
/// thread holds the I/O lock (`guard`): the runtime's hook
/// (LSC_TEST_HOLD_IO, runtime/streams.lsc, `holdTestStart`) holds it twice
/// for 600 ms, and "held" cancels a sleeping task inside the first and
/// sleeps 10 ms inside the second. Sleeps wait off that lock (`sleepers`)
/// and end even while the readiness pass waits for it
/// (`lockServingSleeps`); a stop with a sleep waiting or a held I/O lock
/// writes the wake pipe without waiting on that lock (`stopWake`). On
/// main's runtime with only the hook added, both waited
/// for the lock: "held: sleep 509 ms, cancel 539 ms" in 3 runs of 3, where
/// this gives 10 ms and 0 ms.
#[cfg(target_os = "linux")]
#[test]
fn a_sleep_ends_and_a_sleeping_task_stops_while_the_io_lock_is_held() {
    let exe = build();
    for round in 0..3 {
        let mut cmd = Command::new(&exe);
        cmd.arg("held").env("LSC_TEST_HOLD_IO", "1");
        let out = run(cmd, Duration::from_secs(15));
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "round {round}: {:?}: {}", out.status, text(&out.stderr));
        let line = stdout.trim_end();
        let numbers: Vec<u64> = line
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().unwrap())
            .collect();
        assert!(line.starts_with("held: sleep ") && line.ends_with(", cancelled"), "round {round}: {line}");
        assert!(numbers.len() == 2 && numbers[0] < 200 && numbers[1] < 200, "round {round}: {line}");
    }
}

/// Cancelling a task that is not in `sleepers` (blocked on `Channel.receive`
/// with no timeout) while another thread holds `guard` does not block on
/// `guard`: `stopWake` writes the wake byte directly when `guard` is held
/// and `wakeEnd(1)` is open. Before that branch, `stopWake` called
/// `lock(guard())` whenever `sleepers` was empty and waited ~540 ms for the
/// first 600 ms hold to end.
#[cfg(target_os = "linux")]
#[test]
fn a_non_sleeping_task_stops_while_the_io_lock_is_held() {
    let exe = build();
    for round in 0..3 {
        let mut cmd = Command::new(&exe);
        cmd.arg("held-channel").env("LSC_TEST_HOLD_IO", "1");
        let out = run(cmd, Duration::from_secs(15));
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "round {round}: {:?}: {}", out.status, text(&out.stderr));
        let line = stdout.trim_end();
        let numbers: Vec<u64> = line
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().unwrap())
            .collect();
        assert!(
            line.starts_with("held-channel: cancel ") && line.ends_with(", cancelled"),
            "round {round}: {line}"
        );
        assert!(numbers.len() == 1 && numbers[0] < 200, "round {round}: {line}");
    }
}

/// A request submitted from outside the scheduler while its stop
/// closes the epoll set. The runtime's hook (`LSC_TEST_STOP_SUBMIT`,
/// runtime/streams.lsc, `stopTestStart`, under the same test-only
/// `--test-clock-hook`) starts a thread just after the set closes, which
/// submits a read on a new, empty pipe, then writes the byte it waits
/// for. The stop holds the lock from the close until `started` is clear,
/// so the submit waits, starts the I/O again on a new set, adds its
/// interest there, and the restarted readiness thread completes the read.
/// On main's order (the close, the -1 and the clear outside the lock) the
/// submit ran at once against the closed set, or a pipe that took its
/// number, and the add failed: "refused". Three runs, each about 1 s.
#[test]
fn a_submit_inside_the_stop_registers_on_a_live_set() {
    let exe = build();
    for round in 0..3 {
        let mut cmd = Command::new(&exe);
        cmd.arg("stop").env("LSC_TEST_STOP_SUBMIT", "1");
        let out = run(cmd, Duration::from_secs(15));
        let stderr = text(&out.stderr);
        assert!(out.status.success(), "round {round}: {:?}: {stderr}", out.status);
        assert_eq!(text(&out.stdout), "slept\n", "round {round}: stderr: {stderr}");
        assert!(
            stderr.contains("lsc test: stop submit completed\n"),
            "round {round}: the read submitted inside the stop did not complete: {stderr}"
        );
    }
    // Without the variable the hook does nothing.
    let mut cmd = Command::new(&exe);
    cmd.arg("stop");
    let out = run(cmd, Duration::from_secs(15));
    assert_eq!(text(&out.stderr), "");
}
