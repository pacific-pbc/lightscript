//! `signals` on `--target node` (docs/j1-js-backend.md, "signals"): the
//! programs of tests/m13.rs and tests/bounded_waits.rs, built for node, give
//! native's output for the same signals (docs/m13-signals.md).
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// `source`, built with `lsc build --target node --main`.
fn build(name: &str, source: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_signals").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let out = dir.join("main.mjs");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--target", "node", "--main"])
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(built.status.success(), "{name}: {}", String::from_utf8_lossy(&built.stderr));
    out
}

fn start(module: &PathBuf) -> Child {
    Command::new("node").arg(module).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap()
}

fn signal(child: &Child, name: &str) {
    let pid = child.id().to_string();
    assert!(Command::new("kill").arg(format!("-{name}")).arg(pid).status().unwrap().success());
}

fn wait(child: &mut Child) -> ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("the program did not exit");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_program_holding_signals_reads_them_in_order_and_exits_by_choice() {
    if !node_available() {
        return;
    }
    let module = build(
        "events",
        "fn main[signals, log]() -> int in 0..255:\n  print(\"ready\")\n  let count = 0\n  while count < 3:\n    sig <= signals.next()\n    print(sig ?: \"stopped\")\n    now count = count + 1\n  4\n",
    );
    let mut child = start(&module);
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(lines.next().unwrap().unwrap(), "ready");
    for (name, expected) in [("HUP", "hup"), ("INT", "int"), ("TERM", "term")] {
        signal(&child, name);
        assert_eq!(lines.next().unwrap().unwrap(), expected);
    }
    assert_eq!(wait(&mut child).code(), Some(4), "it exits by its own choice");
}

/// Events that come while nobody waits are kept in order, one per kind: the second SIGHUP merges into the
/// first (docs/m13-signals.md). The program reads only after a 5 s sleep, so all three signals must reach
/// it within that window: on a loaded host, a 1 s window let the second SIGHUP come after the first was
/// read ("hup\nhup\nint\n"). The window is timed from before the spawn, an upper bound on the time since
/// the sleep began.
#[test]
fn unread_signals_are_kept_once_per_kind() {
    if !node_available() {
        return;
    }
    let module = build(
        "merged",
        "fn main[signals, clock, log]():\n  print(\"ready\")\n  <= clock.sleepMs(5000)\n  let count = 0\n  while count < 3:\n    sig <= signals.next(timeout_ms: 300)\n    if sig is IoError: print(sig.message)\n    else: print(sig ?: \"stopped\")\n    now count = count + 1\n",
    );
    let spawned = Instant::now();
    let mut child = start(&module);
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    assert_eq!(line, "ready\n");
    for name in ["HUP", "HUP", "INT"] {
        signal(&child, name);
        std::thread::sleep(Duration::from_millis(50));
    }
    let sent = spawned.elapsed();
    assert!(
        sent < Duration::from_millis(4500),
        "the host took {sent:?} to start node and send the signals, near the program's 5 s sleep: this run checks nothing"
    );
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    assert!(wait(&mut child).success());
    assert_eq!(rest, "hup\nint\ntimed out\n");
}

/// tests/bounded_waits/signals.lsc: `signals.next(timeout_ms: t)` ends at
/// its deadline with no signal, gives one that comes within it, and null
/// once stopped.
#[test]
fn signals_next_takes_a_deadline() {
    if !node_available() {
        return;
    }
    let module = build("deadline", include_str!("bounded_waits/signals.lsc"));
    let mut child = start(&module);
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut seen = String::new();
    while !seen.ends_with("ready\n") {
        let mut line = String::new();
        assert!(stdout.read_line(&mut line).unwrap() > 0, "the program ended early: {seen}");
        seen.push_str(&line);
    }
    signal(&child, "TERM");
    stdout.read_to_string(&mut seen).unwrap();
    assert!(wait(&mut child).success());
    assert_eq!(seen, include_str!("bounded_waits/signals.out"));
}

#[test]
fn stop_ends_a_blocked_watcher_so_main_can_return() {
    if !node_available() {
        return;
    }
    let module = build(
        "stop",
        "fn watch[signals, log]():\n  sig <= signals.next()\n  print(sig ?: \"stopped\")\n\nfn main[signals, clock, task, log]():\n  watcher = task watch()\n  <= clock.sleepMs(100)\n  signals.stop()\n  <= watcher\n  after <= signals.next()\n  print(after ?: \"stopped\")\n",
    );
    let started = Instant::now();
    let out = Command::new("node").arg(&module).output().unwrap();
    assert!(out.status.success(), "{:?} {}", out.status, String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "stopped\nstopped\n");
    assert!(started.elapsed() < Duration::from_secs(10), "the watcher did not end");
}

/// A program that waits for a signal and holds nothing else is waiting, not
/// deadlocked: it ends when the signal comes.
#[test]
fn a_lone_wait_is_not_a_deadlock() {
    if !node_available() {
        return;
    }
    let module = build(
        "lone",
        "fn main[signals, log]():\n  print(\"ready\")\n  sig <= signals.next()\n  print(sig ?: \"stopped\")\n  signals.stop()\n",
    );
    let mut child = start(&module);
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(lines.next().unwrap().unwrap(), "ready");
    std::thread::sleep(Duration::from_millis(300));
    assert!(child.try_wait().unwrap().is_none(), "the program ended while it waited for a signal");
    signal(&child, "INT");
    assert_eq!(lines.next().unwrap().unwrap(), "int");
    assert!(wait(&mut child).success());
}

#[test]
fn after_stop_a_signal_takes_its_default_action_again() {
    if !node_available() {
        return;
    }
    let module = build(
        "stop-default",
        "fn main[signals, clock, log]():\n  signals.stop()\n  print(\"stopped\")\n  <= clock.sleepMs(10000)\n",
    );
    let mut child = start(&module);
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(lines.next().unwrap().unwrap(), "stopped");
    signal(&child, "TERM");
    assert_eq!(wait(&mut child).signal(), Some(15), "an operator's kill works after stop");
}

/// `source` built natively as `name` beside the node module, a dev build
/// (`print` works only there), so a test can hold node to native's answer.
fn build_native(name: &str, source: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_signals").join(format!("{name}-native"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let out = dir.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "{name}: {}", String::from_utf8_lossy(&built.stderr));
    out
}

/// Runs `program` (node with a module, or a native executable), waits for
/// its first stdout line, `ready`, sends SIGTERM 300 ms later, and returns
/// its exit status, the rest of its stdout, its stderr and how long it ran
/// after the signal.
fn term_during_sleep(program: &mut Command) -> (ExitStatus, String, String, Duration) {
    let mut child =
        program.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut stderr = child.stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    assert_eq!(line, "ready\n");
    std::thread::sleep(Duration::from_millis(300));
    signal(&child, "TERM");
    let sent = Instant::now();
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    let status = wait(&mut child);
    (status, rest, reader.join().unwrap(), sent.elapsed())
}

/// The same, where the sleep begins inside an I/O callback: `main` reads
/// standard input (at its end, from `Stdio::null()`) first, so the read's
/// callback wakes it in node's poll phase and its sleep runs from there.
/// An immediate set then runs in that turn's check phase with no poll
/// after the wait, so the scheduler goes on only after the next turn's
/// poll (jsgen-runtime-caps.js, `$afterWaitPoll`).
#[test]
fn a_term_during_a_sleep_begun_in_an_io_callback_ends_the_program_by_the_signal() {
    if !node_available() {
        return;
    }
    let source = "fn main[clock, stdio]():\n  _ <= stdio.error.write(\"held \".bytes())\n  _ <= stdio.input.read(max: 16)\n  print(\"ready\")\n  <= clock.sleepMs(3000)\n";
    let module = build("term-sleep-after-read", source);
    let native = build_native("term-sleep-after-read", source);
    for (label, mut program) in [("node", Command::new("node")), ("native", Command::new(&native))] {
        if label == "node" {
            program.arg(&module);
        }
        let (status, rest, stderr, after) = term_during_sleep(&mut program);
        assert_eq!(
            (status.code(), status.signal(), rest.as_str(), stderr.as_str()),
            (None, Some(15), "", "held "),
            "{label}: ended {after:?} after the signal"
        );
        assert!(after < Duration::from_millis(500), "{label}: ended {after:?} after the signal");
    }
}

/// A SIGTERM that comes while `main` blocks in `clock.sleepMs` with a partial standard error line
/// held (scrub-on-write) ends the program by the signal, its held line released first, as on
/// native; the sleep is the last thing `main` does. It used to be lost: node went on from the sleep
/// without a turn of its event loop, `main` returned, and the program exited 0 (a triage run, 3 of
/// 3). Native ends at the signal; node, within one slice of its wait (`$signalSliceMs`, 100 ms), so
/// both must end within 0.5 s of the signal, well before the sleep's end.
#[test]
fn a_term_during_a_last_sleep_with_a_held_line_ends_the_program_by_the_signal() {
    if !node_available() {
        return;
    }
    let source = "fn main[stdio.error, clock]():\n  _ <= stdio.error.write(\"held \".bytes())\n  print(\"ready\")\n  <= clock.sleepMs(3000)\n";
    let module = build("term-sleep-held", source);
    let native = build_native("term-sleep-held", source);
    for (label, mut program) in [("node", Command::new("node")), ("native", Command::new(&native))] {
        if label == "node" {
            program.arg(&module);
        }
        let (status, rest, stderr, after) = term_during_sleep(&mut program);
        assert_eq!(
            (status.code(), status.signal(), rest.as_str(), stderr.as_str()),
            (None, Some(15), "", "held "),
            "{label}: ended {after:?} after the signal"
        );
        // Heard within a slice of the wait (100 ms on node), not at the
        // sleep's end 2.7 s later; the bound leaves room for a loaded host.
        assert!(after < Duration::from_millis(500), "{label}: ended {after:?} after the signal");
    }
}
