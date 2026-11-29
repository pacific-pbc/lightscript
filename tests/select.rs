//! S2-18: `select:` (docs/m7-tasks.md, "Select"), natively and on node, and
//! on node under `tests/golden_node.rs`'s poisoned prelude. The programs
//! are in tests/select/, each with its expected output beside it (`.out`):
//! the arms and `else:` (`basics`), cancellation in a select (`cancel`),
//! fairness and no lost values (`fairness`), a Ticker and a Semaphore
//! (`limits`), a Semaphore's permits under cancels and contention
//! (`permits`), a permit that goes back as the call or the loop's pass
//! that took it ends (`scoped`), `parallelMap` with `limit:` (`pmap`),
//! a trigger source's supervisor loop of 50,000 polls (`supervisor`),
//! a select in a block (`blocks`), the permits of a block call's loop
//! passes (`block-permits`), and, natively only, a Watch's arm (`watch`),
//! the signals' arm (`signals`), and a Watch made in its arm, a `return`,
//! a `!` and a stop from an arm's body and 20 SIGHUPs through both kinds
//! of signals arm (`arm-exits`). Each program starts with SIGHUP and
//! SIGTERM at their defaults, whatever this test inherited (`nohup`
//! leaves SIGHUP ignored, and a signal a program starts with ignored stays
//! ignored, tests/m13_nohup.rs), so the signals programs get theirs.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How long a program may run. Each waits 60 s in a select it then cancels,
/// so a run that ends within this limit shows that each stop was prompt.
const LIMIT: Duration = Duration::from_secs(60);

/// The time a native run of tests/select/supervisor.lsc may take to start
/// its workers before its scenario (`warmPool`, which gives up after 20 s),
/// on top of `LIMIT`.
const WARM_UP: Duration = Duration::from_secs(20);

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("select")
        .join(format!("{name}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn program(name: &str) -> (String, String) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/select");
    let source = std::fs::read_to_string(dir.join(format!("{name}.lsc"))).unwrap();
    let expected = std::fs::read_to_string(dir.join(format!("{name}.out"))).unwrap();
    (source, expected)
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// A raw string constant from `tests/golden_node.rs`, so that this test
/// poisons exactly the same built-ins.
fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    let prelude = golden_const("POISON_PRELUDE");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{after}")).unwrap();
    out
}

fn run(cmd: Command) -> Output {
    run_within(cmd, LIMIT)
}

unsafe extern "C" {
    fn signal(signal: std::os::raw::c_int, handler: usize) -> usize;
}

/// `cmd` set to start its program with SIGHUP and SIGTERM at their
/// defaults: under a `nohup` runner they would start ignored, and the
/// runtime never takes a signal that starts out ignored, so signals.lsc's
/// arms would wait out their 30 s.
fn with_stop_signals_at_default(cmd: &mut Command) {
    // SAFETY: only signal(2), which is async-signal-safe, runs between
    // fork and exec.
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(cmd, || {
            signal(1, 0);
            signal(15, 0);
            Ok(())
        });
    }
}

/// `run`, killing the program after `limit`. The program starts with
/// SIGHUP and SIGTERM at their defaults (`with_stop_signals_at_default`).
fn run_within(mut cmd: Command, limit: Duration) -> Output {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    with_stop_signals_at_default(&mut cmd);
    let start = Instant::now();
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(limit) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than {limit:?} ({:?})", start.elapsed());
        }
    }
}

fn check(what: &str, out: &Output, expected: &str) {
    assert_eq!(text(&out.stdout), expected, "{what}: stderr: {}", text(&out.stderr));
    assert!(out.status.success(), "{what}: {:?}: {}", out.status, text(&out.stderr));
}

/// Builds tests/select/`name`.lsc natively and runs it with `args`: the
/// program's source in its own directory, and what it should print.
fn expect_natively(name: &str, args: &[&str]) -> (PathBuf, String) {
    expect_natively_with(name, args, &[], LIMIT)
}

/// `expect_natively`, with `env` set for the program's run, which may take
/// up to `limit`.
fn expect_natively_with(
    name: &str,
    args: &[&str],
    env: &[(&str, &str)],
    limit: Duration,
) -> (PathBuf, String) {
    let (source, expected) = program(name);
    let dir = fresh(name);
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let exe = dir.join(name);
    let out = lsc(&["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: native build warns: {}", text(&out.stderr));
    let mut cmd = Command::new(&exe);
    cmd.args(args).envs(env.iter().copied());
    check(&format!("{name} (native)"), &run_within(cmd, limit), &expected);
    (src, expected)
}

/// Builds tests/select/`name`.lsc natively and runs it with `args`; then
/// for node, plain and poisoned, when node is here.
fn expect_everywhere(name: &str, args: &[&str]) {
    expect_everywhere_with(name, args, &[], LIMIT, args);
}

/// `expect_everywhere`, with `native_args` and `native_env` for the native
/// run, which may take up to `native_limit`, and `node_args` for node's.
fn expect_everywhere_with(
    name: &str,
    native_args: &[&str],
    native_env: &[(&str, &str)],
    native_limit: Duration,
    node_args: &[&str],
) {
    let (src, expected) = expect_natively_with(name, native_args, native_env, native_limit);
    let dir = src.parent().unwrap().to_path_buf();
    if std::env::var_os("LSC_SKIP_NODE").is_some() || !node_available() {
        return;
    }
    let js = dir.join(format!("{name}.mjs"));
    let out =
        lsc(&["build", "--target", "node", "--main", src.to_str().unwrap(), "-o", js.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    for script in [js.clone(), poisoned(&js)] {
        let mut cmd = Command::new("node");
        cmd.arg(&script).args(node_args);
        check(&format!("{name} ({})", script.display()), &run(cmd), &expected);
    }
}

/// Waiting senders and receivers are served in the order they came,
/// natively and on node. Natively on one worker, so that the tasks wait in
/// the order they start (tests/select/channel-order.lsc says why).
#[test]
fn a_channel_serves_its_waiters_in_the_order_they_came() {
    expect_everywhere_with("channel-order", &[], &[("LSC_CPU_WORKERS", "1")], LIMIT, &[]);
}

/// One give-back case: its argument, its hook variables, its exact
/// standard output, and the note line it must write, if any.
type GiveBackCase =
    (&'static str, &'static [(&'static str, &'static str)], &'static str, Option<&'static str>);

/// The paths of a waiting select that keeps its
/// turn, each forced by a test-only hook of a `--test-clock-hook` build
/// (runtime/channels.lsc, `selectTestMs`): a value and a close that come
/// while the select holds its claim (`selectRequeue`), the give-back of a
/// Watch event and of a signal that a look took while a value won, and a
/// stop that a Watch look sees. Natively only, on 1 and on 2 workers. Each
/// case's counts must be exact, and LSC_SELECT_GIVE_BACK_NOTE's lines on
/// standard error show the give-back and stop paths ran.
#[test]
fn a_select_keeps_its_turn_through_its_held_claim_and_its_looks() {
    let dir = fresh("give-back");
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/select/give-back.lsc");
    let exe = dir.join("give-back");
    let out =
        lsc(&["build", "--dev", "--test-clock-hook", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "give-back: build: {}", text(&out.stderr));
    let cases: [GiveBackCase; 4] = [
        ("held", &[("LSC_TEST_SELECT_HOLD_MS", "40")], "held: sum 15\n", None),
        (
            "watch",
            &[("LSC_TEST_SELECT_LOOK_MS", "40"), ("LSC_SELECT_GIVE_BACK_NOTE", "1")],
            "watch: 6 values, 6 events of 6\n",
            Some("lsc: a select gave back a Watch event"),
        ),
        (
            "signal",
            &[("LSC_TEST_SELECT_LOOK_MS", "40"), ("LSC_SELECT_GIVE_BACK_NOTE", "1")],
            "signal: 6 values, 6 signals of 6\n",
            Some("lsc: a select gave back a signal"),
        ),
        (
            "stop",
            &[("LSC_TEST_SELECT_LOOK_MS", "200"), ("LSC_SELECT_GIVE_BACK_NOTE", "1")],
            "stop: some stopped, 6 events of 6, 0 stale\n",
            Some("lsc: a select's Watch look saw a stop"),
        ),
    ];
    for workers in ["1", "2"] {
        for (case, env, expected, note) in cases {
            let mut cmd = Command::new(&exe);
            cmd.arg(case).env("LSC_CPU_WORKERS", workers).envs(env.iter().copied());
            let got = run_within(cmd, LIMIT);
            let stdout = text(&got.stdout);
            let stderr = text(&got.stderr);
            assert_eq!(stdout, expected, "give-back {case} on {workers} worker(s): stderr: {stderr}");
            if let Some(line) = note {
                let n = stderr.lines().filter(|l| *l == line).count();
                assert!(n > 0, "give-back {case} on {workers} worker(s): no `{line}` line: {stderr}");
            }
        }
    }
}

/// Each arm kind runs: a receive (null once its channel is closed), a
/// send (`ChannelClosed` on a closed channel), a task, a sleep, and
/// `else:` when no arm is ready at once. The operands run once, in order.
#[test]
fn a_select_runs_one_ready_arm() {
    expect_everywhere("basics", &[]);
}

/// A select is a stop point: a task asked to stop while it waits in one
/// stops there and takes nothing; `within` bounds a call that waits in
/// one; a value an arm took is not lost to a stop that comes after it.
#[test]
fn a_cancelled_task_stops_inside_a_select() {
    expect_everywhere("cancel", &[]);
}

/// Three channels that are always ready share 30,000 selects within 20% of
/// even, and each value taken reaches its arm.
#[test]
fn a_select_is_fair_and_loses_no_value() {
    expect_everywhere("fairness", &[]);
}

/// A Ticker takes the ticks it missed and stays on its grid; a Semaphore
/// lets two of six workers in at once, `tryAcquire` never waits, a timed
/// acquire gives `TimedOutError`, and an acquire is a select arm.
#[test]
fn a_ticker_keeps_time_and_a_semaphore_limits() {
    expect_everywhere("limits", &[]);
}

/// S2-18 review 2: a stopped holder's permits go back, by a cancel or by
/// `within`, as do those of a call that ends without a release; a release
/// gives back only the call's own; 200 cancels that race acquires leak
/// none; a timed acquire that gives up and an arm that loses leave the
/// queue; and eight tasks on one permit each get at least half their
/// share, by plain acquires and by select arms.
#[test]
fn a_semaphore_gives_back_a_stopped_holders_permit_and_is_fair() {
    expect_everywhere("permits", &[]);
}

/// S2-18 review 3: a permit belongs to the function call that took it. A
/// trigger source whose helper leaves early (by `!`, by a `return` before
/// the release, or with no release) keeps no permit between polls; a
/// loop's pass that skips its release by `continue` or `break` keeps
/// none; a permit taken before a loop lasts through its passes; a
/// helper's release gives back none of its caller's; a source beside a
/// heartbeat task runs all its polls; and `parallelMap(limit: 4)` over
/// agent calls that fail before their release starves none.
#[test]
fn a_semaphore_permit_goes_back_as_the_call_that_took_it_ends() {
    expect_everywhere("scoped", &[]);
}

/// S2-18 review 4: the shapes the checker accepts for a permit taken in
/// a `select` arm or an `if` branch, and for loops that start tasks: a
/// select loop whose requests take their own permits, a take and release
/// in one branch, a take in a branch that goes on with its release after
/// the `if`, an acquire arm that releases in its body, a `for` loop in
/// `tasks.all:` whose handlers take their own permits, and a pass
/// that waits for its tasks in a task block. None runs more at once than
/// the permits.
#[test]
fn a_permit_taken_in_an_arm_or_branch_bounds_its_work() {
    expect_everywhere("branches", &[]);
}

/// S2-18: `xs.parallelMap(f, limit: n)`: at most `n` calls at once of a
/// closure that waits, the results in order, and a stop that starts no
/// more calls. A closure takes no permit: the function it calls does.
#[test]
fn parallel_map_with_a_limit_runs_waiting_closures() {
    expect_everywhere("pmap", &[]);
}

/// A trigger source's loop: polls, backs off 1, 2, 4, 8, 8 ms over five
/// errors in a row, wakes early on a message, stops on cancel, and runs
/// 50,000 polls after a warm-up of 10,000 with its resident memory within
/// 4 MiB of where the warm-up left it. Then 1,000 wakes of a select that
/// is parked (a 60 s sleep arm, a waker that pauses first) keep its
/// threads and open files and its memory, and so do 100,000 timed
/// acquires that each get their permit (review 3). The program reads
/// those from /proc, so it checks them on Linux only; on macOS this test
/// bounds the native program's peak memory instead (`/usr/bin/time -l`),
/// and checks no threads or files. The native runtime starts its workers
/// when work needs them (`lazyThreads`, runtime/tasks.lsc), so the native
/// run has `SUPERVISOR_WORKERS` workers and the program first starts them
/// all and the I/O thread that starts with the second (its third
/// argument), within `WARM_UP` on top of the scenario's `LIMIT`. As that
/// gives the run more than the 60 s sleep arm, each cancel is bounded on
/// its own: the program says `cancelled: true` only for a cancel that
/// ended within 5 s; node's
/// run warms nothing ("0").
#[test]
fn a_supervisor_loop_runs_ten_thousand_polls_without_leaks() {
    const SUPERVISOR_WORKERS: &str = "4";
    let status = if Path::new("/proc/self/status").exists() { "/proc/self/status" } else { "" };
    let fds = if Path::new("/proc/self/fd").exists() { "/proc/self/fd" } else { "" };
    if cfg!(target_os = "linux") {
        assert!(!status.is_empty() && !fds.is_empty(), "Linux shows /proc/self/status and /proc/self/fd");
    }
    expect_everywhere_with(
        "supervisor",
        &[status, fds, SUPERVISOR_WORKERS],
        &[("LSC_CPU_WORKERS", SUPERVISOR_WORKERS)],
        LIMIT + WARM_UP,
        &[status, fds, "0"],
    );
    if cfg!(target_os = "macos") {
        supervisor_peak_memory();
    }
}

/// macOS has no /proc, so the supervisor program's own checks pass at
/// once there. Its native build's peak resident memory, as
/// `/usr/bin/time -l` reports it, stays under `PEAK`: about 3 MiB when
/// nothing leaks, while a leak of 55 bytes a timed acquire (review 3's)
/// or of 100 a poll would add 6 MiB or more over its 120,000 acquires and
/// 60,000 polls.
fn supervisor_peak_memory() {
    const PEAK: u64 = 8 << 20;
    let (source, expected) = program("supervisor");
    let dir = fresh("supervisor-peak");
    let src = dir.join("supervisor.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("supervisor");
    let out = lsc(&["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let mut cmd = Command::new("/usr/bin/time");
    cmd.arg("-l").arg(&exe).args(["", ""]);
    let out = run(cmd);
    check("supervisor (native, timed)", &out, &expected);
    let report = text(&out.stderr);
    let peak = report
        .lines()
        .find(|line| line.contains("maximum resident set size"))
        .and_then(|line| line.split_whitespace().next())
        .and_then(|bytes| bytes.parse::<u64>().ok())
        .unwrap_or_else(|| panic!("no peak memory in: {report}"));
    assert!(peak < PEAK, "peak resident memory {peak} bytes, over {PEAK}: {report}");
}

/// S2-18 review 2: a Watch's arm and the signals' arm, natively (node's
/// `select` has neither). A channel arm beside a signals arm still answers
/// at once (within the 10 ms looks of the signals' arm); a file made in a
/// watched directory wakes the Watch's arm, with its `WatchEvent` (S2-02);
/// a SIGHUP wakes the signals' arm.
const WATCH_AND_SIGNALS: &str = "\
fn ping[clock](ch: Channel<int>) -> null:
  await clock.sleepMs(20)
  _ <= ch.send(1)
  null

fn main[args, fs, clock, task, signals, log]():
  dir = args.list().get(0) ?: \"\"
  w <= fs.watch(dir)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  ch = Channel<int>(capacity: 1)
  t = task ping(ch)
  start = clock.monoMs()
  select:
    v <= ch.receive():
      _ <= log.out(f'channel: ${v ?: -1}, prompt: ${clock.monoMs() - start < 2000}')
    sig <= signals.next():
      _ <= log.out(\"a signal (not here)\")
    e <= w.next():
      _ <= log.out(\"a change (not here)\")
  await t
  _ <= log.out(\"ready\")
  select:
    e <= w.next():
      _ <= log.out(f'watch: ${if e is WatchEvent: e.path.endsWith(\"/made\") else: false}')
    sig <= signals.next():
      _ <= log.out(\"a signal (not here)\")
    await clock.sleepMs(30000):
      _ <= log.out(\"watch timed out\")
  _ <= log.out(\"waiting for a signal\")
  select:
    sig <= signals.next():
      _ <= log.out(f'signal: ${sig ?: \"null\"}')
    await clock.sleepMs(30000):
      _ <= log.out(\"signal timed out\")
";

#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn watch_and_signals_arms_wake_a_native_select() {
    use std::io::{BufRead, BufReader};
    let dir = fresh("watch-signals");
    let src = dir.join("main.lsc");
    std::fs::write(&src, WATCH_AND_SIGNALS).unwrap();
    let exe = dir.join("main");
    let out = lsc(&["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let watched = dir.join("watched");
    std::fs::create_dir_all(&watched).unwrap();
    let mut command = Command::new(&exe);
    command.arg(&watched).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    with_stop_signals_at_default(&mut command);
    let mut child = command.spawn().unwrap();
    let pid = child.id();
    let stdout = child.stdout.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if send.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    let mut lines = Vec::new();
    let deadline = Instant::now() + LIMIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let Ok(line) = receive.recv_timeout(left) else {
            let _ = child.kill();
            panic!("no more output after {lines:?}");
        };
        match line.as_str() {
            // A file made in the watched directory, after the watch began.
            "ready" => std::fs::write(watched.join("made"), "x").unwrap(),
            "waiting for a signal" => {
                // The signals' arm looked before this line, so its handler
                // is in place: SIGHUP no longer ends the process.
                assert!(Command::new("kill").arg("-HUP").arg(pid.to_string()).status().unwrap().success());
            }
            _ => {}
        }
        let last = line.starts_with("signal") || line.starts_with("failed");
        lines.push(line);
        if last {
            break;
        }
    }
    let status = child.wait().unwrap();
    assert!(status.success(), "{status:?}");
    assert_eq!(
        lines,
        ["channel: 1, prompt: true", "ready", "watch: true", "waiting for a signal", "signal: hup"],
        "{lines:?}"
    );
}

/// A Watch's arm, as the program alone drives it (node's `select`
/// has none): a ready channel beside it answers at once, a file another
/// task makes wakes it with its `WatchEvent`, an arm with no name drops its
/// event, and a closed watch's arm gives null. tests/compiler_lsc2_n9.rs
/// runs lsc2's build of it against lsc's.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn a_watch_arm_takes_a_change_natively() {
    expect_natively("watch", &[]);
}

/// The signals' arm, as the program alone drives it (node's
/// `select` has none): a ready channel beside it answers at once, a SIGHUP
/// the program sends itself wakes it with "hup", an arm with no name drops
/// a SIGTERM, and once the signals have stopped the arm gives null.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn a_signals_arm_takes_a_signal_natively() {
    expect_natively("signals", &[]);
}

/// A new Watch made in its arm's own expression wakes at a
/// change; a `return` from a signals arm's body, a `!` from a Watch's
/// arm's body and a stop of a task while its signals arm's body waits each
/// leave the select; and 20 SIGHUPs, each through a bound signals arm and
/// then an unbound one, are each named "hup" and each taken, so no arm
/// releases the shared signal name once too often.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn select_arms_leave_and_take_their_signals_natively() {
    expect_natively("arm-exits", &[]);
}

/// A `select` inside a block: each call of the block copies its arms into
/// the caller, and each copy's arm binds its own name, apart from the
/// block function's local of the same name (src/inline.rs).
#[test]
fn a_select_in_a_block_runs_in_each_copy() {
    expect_everywhere("blocks", &[]);
}

/// A `return` or `!` that leaves a pass of a block
/// call's region's loop gives back the permit that pass took, and each
/// other pass it leaves (two nested passes, or a block's `return` out of
/// an outer region), while a loop around the region keeps its pass's
/// permit until that pass ends, as a block's `break` or `continue` does
/// (src/codegen/ownership.rs, `cleanup_from`).
#[test]
fn a_region_exit_gives_back_the_permits_of_the_passes_it_leaves() {
    expect_everywhere("block-permits", &[]);
}
