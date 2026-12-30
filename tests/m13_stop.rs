//! Stop is permanent, wakes every watcher, and leaves signal capture installed.

#![cfg(unix)]

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader, Write};
use std::os::raw::c_int;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
mod signal_thread;

unsafe extern "C" {
    fn signal(signal: c_int, handler: usize) -> usize;
}

/// `source` built as `directory/<name>` by the lsc under test, a dev build
/// (`print` works only there), with a cache of the directory's own.
fn build(directory: &Path, name: &str, source: &str) -> PathBuf {
    let file = directory.join(format!("{name}.lsc"));
    std::fs::write(&file, source).unwrap();
    let executable = directory.join(name);
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", file.to_str().unwrap(), "-o", executable.to_str().unwrap()])
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "lsc build {name}: {stderr}\n{source}");
    executable
}

struct Program {
    child: Child,
    lines: Receiver<String>,
}

impl Program {
    fn start(name: &str, source: &str) -> Self {
        Self::start_with(name, source, &[])
    }

    /// As `start`, with `args` on the program's command line.
    fn start_with(name: &str, source: &str, args: &[&str]) -> Self {
        // The Rust lsc's library also checked that the generated LLVM IR held
        // no trap, abort or panic; lsc makes no LLVM IR, and its own check
        // of the program for traps is `--no-traps`
        // (tests/compiler_lsc_no_traps.rs).
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m13-stop");
        std::fs::create_dir_all(&directory).unwrap();
        let executable = build(&directory, name, source);
        let mut command = Command::new(executable);
        command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped());
        // SIGHUP, SIGINT, SIGQUIT and SIGTERM start at their defaults,
        // whatever this test runs under, as tests/signals_quit.rs starts its
        // programs: a program started with one ignored keeps it ignored, and
        // `a_sigquit_at_its_default_is_left_to_it` needs SIGQUIT's default.
        // SAFETY: only `signal`, which is async-signal-safe, runs between the
        // fork and the exec.
        unsafe {
            command.pre_exec(|| {
                for number in [1, 2, 3, 15] {
                    signal(number, 0);
                }
                Ok(())
            });
        }
        let mut child = command.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if sender.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        Self { child, lines }
    }

    fn line(&self) -> String {
        self.line_within(5)
    }

    /// The next line, waiting up to `secs`: longer where a step waits on a
    /// held thread and a loaded test host.
    fn line_within(&self, secs: u64) -> String {
        self.lines.recv_timeout(Duration::from_secs(secs)).expect("program did not print a line")
    }

    fn input(&mut self) {
        self.child.stdin.as_mut().unwrap().write_all(b"x").unwrap();
    }

    fn signal(&self, name: &str) {
        assert!(
            Command::new("kill")
                .arg(format!("-{name}"))
                .arg(self.child.id().to_string())
                .status()
                .unwrap()
                .success()
        );
    }

    fn finish(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "{status:?}");
                break;
            }
            assert!(Instant::now() < deadline, "program did not exit");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(self.lines.recv_timeout(Duration::from_secs(5)).is_err(), "unexpected output");
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn stop_requires_a_capability_and_zero_arguments_without_a_wait_operator() {
    for (source, expected) in [
        ("fn main():\n  signals.stop()\n", "`signals.stop` needs `signals`"),
        ("fn main[signals]():\n  signals.stop(1)\n", "`signals.stop` takes 0 arguments"),
        ("fn main[signals]():\n  <= signals.stop()\n", "nothing to wait for"),
        ("fn main[signals]():\n  value: str <= signals.next()\n", "expected `str`, found `str | null`"),
    ] {
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("m13-stop")
            .join(format!("check-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("main.lsc");
        std::fs::write(&file, source).unwrap();
        let checked = Command::new(lsc_test_compiler::path())
            .args(["check", "--dev", file.to_str().unwrap()])
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .output()
            .unwrap();
        let message = String::from_utf8_lossy(&checked.stderr);
        assert!(!checked.status.success(), "a diagnostic for {source:?}");
        assert!(message.contains(expected), "{message}; expected {expected}");
    }
}

#[test]
fn stop_before_first_wait_is_idempotent_and_helpers_return_null() {
    let mut program = Program::start(
        "early",
        r#"
fn receive[signals]() -> str | null:
  value <= signals.next()
  value
fn main[signals, log]():
  signals.stop()
  signals.stop()
  value <= receive[signals]()
  print(value ?: "stopped")
  let later <= signals.next()
  now later <= signals.next()
  print(later ?: "stopped")
  <= signals.next()
"#,
    );
    assert_eq!(program.line(), "stopped");
    assert_eq!(program.line(), "stopped");
    program.finish();
}

#[test]
fn stop_wakes_all_watchers_and_handles_concurrent_registration() {
    let mut program = Program::start(
        "watchers",
        r#"
fn watch[signals, task](done: Channel<str>):
  value <= signals.next()
  _ <= done.send(value ?: "stopped")
fn main[signals, task, clock, log]():
  tasks.all:
    done = Channel<str>(capacity: 64)
    let count = 0
    while count < 32:
      task watch(done)
      now count = count + 1
    <= clock.sleepMs(50)
    while count < 64:
      task watch(done)
      now count = count + 1
    signals.stop()
    signals.stop()
    now count = 0
    while count < 64:
      value <= done.receive()
      print(value ?: "missing")
      now count = count + 1
"#,
    );
    for _ in 0..64 {
        assert_eq!(program.line(), "stopped");
    }
    program.finish();
}

#[test]
fn stop_discards_queued_signals_without_cancelling_stream_waits() {
    let mut program = Program::start(
        "discard",
        r#"
fn input[stdio, log]():
  _ <= stdio.input.read(max: 1)
  print("input")
fn main[signals, stdio, task, clock, log]():
  print("ready")
  _ <= stdio.input.read(max: 1)
  reader = task input()
  <= clock.sleepMs(50)
  signals.stop()
  value <= signals.next()
  print(value ?: "stopped")
  <= reader
  after <= signals.next()
  print(after ?: "stopped")
"#,
    );
    assert_eq!(program.line(), "ready");
    for name in ["HUP", "INT", "TERM"] {
        program.signal(name);
        std::thread::sleep(Duration::from_millis(20));
    }
    program.input();
    assert_eq!(program.line(), "stopped");
    // Signals after stop take their default actions again (see
    // after_stop_a_signal_takes_its_default_action_again in tests/m13.rs).
    program.input();
    assert_eq!(program.line(), "input");
    assert_eq!(program.line(), "stopped");
    program.finish();
}

/// Linux: a signal that arrived before `signals.stop()` is dropped even if
/// the signal thread has not taken it yet (docs/m13-signals.md, item 3), as
/// on a loaded machine. The thread is held while SIGHUP, SIGINT, SIGQUIT
/// (captured) and SIGTERM arrive and `stop()` runs; once it runs
/// again, none of them may take its default action.
#[cfg(target_os = "linux")]
#[test]
fn stop_drops_a_signal_that_the_signal_thread_has_not_taken() {
    let source = r#"
fn main[proc, args, signals, log]() -> int in 0..255:
  gate = args.list().get(0) ?: "exit 99"
  hold = args.list().get(1) ?: "exit 99"
  // SIGQUIT is captured too, so the stop must drop it as well.
  signals.capture("quit")
  g <= proc.start("/bin/sh", args: ["-c", gate])
  if g is IoError: return 1
  opened <= g.wait()
  if opened is IoError: return 1
  signals.stop()
  print("stopped")
  q <= proc.start("/bin/sh", args: ["-c", hold])
  if q is IoError: return 2
  held <= q.wait()
  if held is IoError: return 2
  0
"#;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("m13-stop")
        .join(format!("untaken-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let executable = build(&directory, "untaken", source);
    let (ready, go, holding, release) =
        (directory.join("ready"), directory.join("go"), directory.join("holding"), directory.join("release"));
    let gate = format!(": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done", ready.display(), go.display());
    let hold =
        format!(": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done", holding.display(), release.display());
    let mut child = Command::new(executable)
        .args([&gate, &hold])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let await_file = |path: &PathBuf| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !path.exists() {
            assert!(Instant::now() < deadline, "{} never appeared", path.display());
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    await_file(&ready);
    let held = signal_thread::Held::hold(pid);
    for name in ["HUP", "INT", "QUIT", "TERM"] {
        assert!(
            Command::new("kill").arg(format!("-{name}")).arg(pid.to_string()).status().unwrap().success()
        );
    }
    std::fs::write(&go, b"").unwrap();
    // The program has stopped its watch and printed.
    await_file(&holding);
    if let Some(held) = held {
        held.release();
    }
    std::fs::write(&release, b"").unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("the program did not exit");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take().unwrap(), &mut out).unwrap();
    assert_eq!(out, "stopped\n");
    assert!(status.success(), "{status:?}");
}

/// Linux: a signal still pending in the kernel, untaken by the signal
/// thread, when a watch begins reaches that watch, and the watch takes it
/// itself, the thread held or not (runtime/signals.lsc,
/// `takeKernelPending`): the pair of
/// `stop_drops_a_signal_that_the_signal_thread_has_not_taken`, with no
/// `signals.stop()` before the watch. A program relies on it when its
/// `main` holds `signals`, starts a command as a task and watches
/// `signals.next()` until the command ends, as a certificate
/// tool's `core.untilSignal` does: a signal that came while the program
/// started must still stop the command. Here the thread is held while
/// SIGTERM arrives and the command starts; the watch reads `term` while it
/// is still held, cancels the command (which may have said `waiting`
/// first) and, once the test lets it go on, returns 143. Until Nov 21 2026
/// the watch read only what the thread had handled, so it waited for the
/// thread's release. The program's end waits for the release, so it never
/// exits with a thread in a ptrace stop. Where this machine refuses ptrace
/// (outside CI), the thread runs freely, and the same end is checked.
#[cfg(target_os = "linux")]
#[test]
fn untaken_signal_reaches_a_later_watch() {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("m13-stop")
        .join(format!("later-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let release = directory.join("release");
    // The program's end waits for `release`, for 60 s at most, so a run that
    // fails before writing it leaves no shell looping on the test host.
    let hold = format!(
        "n=0; while [ ! -e '{}' ] && [ $n -lt 1200 ]; do sleep 0.05; n=$((n+1)); done",
        release.display()
    );
    let mut program = Program::start_with(
        "later_watch",
        r#"
fn command[log](r: Reader) -> int in 0..255:
  print("waiting")
  _ <= r.readLine()
  0
fn main[signals, stdio, task, proc, args, log]() -> int in 0..255:
  hold = args.list().get(0) ?: "exit 99"
  print("held")
  r = stdio.input.reader()
  _ <= r.readLine()
  running = task command(r)
  sig <= signals.next()
  _ <= running.cancel()
  print("stopped " + (sig ?: "none"))
  q <= proc.start("/bin/sh", args: ["-c", hold])
  if q is IoError: return 2
  held <= q.wait()
  if held is IoError: return 2
  143
"#,
        &[&hold],
    );
    // It has started, holds `signals`, and waits on its first line.
    assert_eq!(program.line(), "held");
    let held = signal_thread::Held::hold(program.child.id());
    program.signal("TERM");
    program.child.stdin.as_mut().unwrap().write_all(b"go\n").unwrap();
    // 20 s, as the test this came from waited: under a loaded
    // nextest, 5 s is the likeliest flake here.
    let mut said = program.line_within(20);
    if said == "waiting" {
        said = program.line_within(20);
    }
    assert_eq!(
        said,
        "stopped term",
        "the watch did not take the SIGTERM that came before it began{}",
        if held.is_some() { ", with the signal thread held" } else { "" }
    );
    if let Some(held) = held {
        held.release();
    }
    std::fs::write(&release, b"").unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = program.child.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "the program did not exit once the watch had the signal");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(status.code(), Some(143), "{status:?}");
}

/// Linux: `signals.next(timeout_ms: 0)` takes a signal the kernel still
/// holds, untaken by the signal thread, at once, and takes those it holds
/// lowest number first (runtime/signals.lsc, `takeKernelPending`;
/// docs/m13-signals.md, item 4.1). The thread is held while SIGTERM and
/// then SIGHUP arrive, so both stay in the kernel; the program's three
/// zero-wait asks read `hup`, `term`, then none. Until Nov 21 2026 a
/// zero-wait `next` read only what the thread had handled, so all three
/// timed out while it was held: an end-to-end test missed a SIGINT
/// on a loaded CI host that way (test_e2e_carry, 299de1b2).
/// The program's end waits for the release, as above. Where this machine
/// refuses ptrace (outside CI), the thread runs freely and may hand over
/// the two in the order they came, so only that both come is checked.
#[cfg(target_os = "linux")]
#[test]
fn next_zero_takes_a_signal_the_signal_thread_has_not_taken() {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("m13-stop")
        .join(format!("zero-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let release = directory.join("release");
    // The program's end waits for `release`, for 60 s at most, so a run that
    // fails before writing it leaves no shell looping on the test host.
    let hold = format!(
        "n=0; while [ ! -e '{}' ] && [ $n -lt 1200 ]; do sleep 0.05; n=$((n+1)); done",
        release.display()
    );
    let mut program = Program::start_with(
        "zero_wait",
        r#"
fn shown(r: str | null | IoError) -> str:
  if r is str: return r
  if r is null: return "stopped"
  "none"
fn main[signals, stdio, proc, args, log]() -> int in 0..255:
  hold = args.list().get(0) ?: "exit 99"
  print("ready")
  r = stdio.input.reader()
  _ <= r.readLine()
  first <= signals.next(timeout_ms: 0)
  second <= signals.next(timeout_ms: 0)
  third <= signals.next(timeout_ms: 0)
  print(shown(first) + " " + shown(second) + " " + shown(third))
  q <= proc.start("/bin/sh", args: ["-c", hold])
  if q is IoError: return 2
  held <= q.wait()
  if held is IoError: return 2
  0
"#,
        &[&hold],
    );
    assert_eq!(program.line(), "ready");
    let held = signal_thread::Held::hold(program.child.id());
    program.signal("TERM");
    program.signal("HUP");
    program.child.stdin.as_mut().unwrap().write_all(b"go\n").unwrap();
    let said = program.line_within(20);
    if held.is_some() {
        assert_eq!(said, "hup term none", "the zero-wait asks, with the signal thread held");
    } else {
        assert!(said == "hup term none" || said == "term hup none", "the zero-wait asks: {said}");
    }
    if let Some(held) = held {
        held.release();
    }
    std::fs::write(&release, b"").unwrap();
    program.finish();
}

/// Linux: a zero-wait `next` leaves a signal whose action is not the capture
/// to that action (runtime/signals.lsc, `takeKernelPending`;
/// docs/m13-signals.md, item 4.1.1). A program that holds `signals` but never
/// asks for "quit" keeps SIGQUIT at its default (tests/signals_quit.rs, item
/// 1). With the signal thread held, a SIGQUIT arrives and stays in the
/// kernel; the program's zero-wait ask must read none, and once the thread
/// runs again the SIGQUIT must still end the program. Taken by mistake, it
/// would vanish without a trace. Where this machine refuses ptrace (outside
/// CI), the SIGQUIT ends the program at once, so only that end is checked.
#[cfg(target_os = "linux")]
#[test]
fn a_sigquit_at_its_default_is_left_to_it() {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("m13-stop")
        .join(format!("quit-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let release = directory.join("release");
    // As above: 60 s at most, so a failed run leaves no shell looping.
    let hold = format!(
        "n=0; while [ ! -e '{}' ] && [ $n -lt 1200 ]; do sleep 0.05; n=$((n+1)); done",
        release.display()
    );
    let mut program = Program::start_with(
        "quit_default",
        r#"
fn shown(r: str | null | IoError) -> str:
  if r is str: return r
  if r is null: return "stopped"
  "none"
fn main[signals, stdio, proc, args, log]() -> int in 0..255:
  hold = args.list().get(0) ?: "exit 99"
  print("ready")
  r = stdio.input.reader()
  _ <= r.readLine()
  first <= signals.next(timeout_ms: 0)
  print(shown(first))
  q <= proc.start("/bin/sh", args: ["-c", hold])
  if q is IoError: return 2
  held <= q.wait()
  if held is IoError: return 2
  0
"#,
        &[&hold],
    );
    assert_eq!(program.line(), "ready");
    let held = signal_thread::Held::hold(program.child.id());
    program.signal("QUIT");
    // With the thread running freely, the SIGQUIT may have ended the program
    // already, so the write may find no reader.
    let _ = program.child.stdin.as_mut().unwrap().write_all(b"go\n");
    if held.is_some() {
        assert_eq!(program.line_within(20), "none", "a zero-wait ask took a SIGQUIT at its default");
    }
    if let Some(held) = held {
        held.release();
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = program.child.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "the SIGQUIT did not end the program once the thread ran");
        std::thread::sleep(Duration::from_millis(10));
    };
    std::fs::write(&release, b"").unwrap();
    assert_eq!(std::os::unix::process::ExitStatusExt::signal(&status), Some(3), "{status:?}");
}

/// Linux: a zero-wait `next` takes a SIGINT a process sent while a
/// `terminal:` child lives and the program asked for "int", through the
/// terminal filter (runtime/signals.lsc, `takeKernelPending` and
/// `sortPending`; docs/m13-signals.md, item 4.1.1): one a process sent is
/// the capture's event, the terminal's is dropped. With the signal thread
/// held, `kill -INT` reaches the program alone, not the child, and stays in
/// the kernel; the program's zero-wait ask must read `int`. Until Nov 21 2026
/// it read none while the thread was held. The child and the program's end
/// wait for the release, so neither ends with the thread held. Where this
/// machine refuses ptrace (outside CI), the thread runs freely, so only that
/// the ask ends is checked.
#[cfg(target_os = "linux")]
#[test]
fn next_zero_takes_a_sent_sigint_under_the_terminal_filter() {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("m13-stop")
        .join(format!("filter-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let (ready, go, release) = (directory.join("ready"), directory.join("go"), directory.join("release"));
    // Each waits 60 s at most, so a failed run leaves no shell looping.
    let child = format!(
        ": > '{}'; n=0; while [ ! -e '{}' ] && [ $n -lt 1200 ]; do sleep 0.05; n=$((n+1)); done",
        ready.display(),
        release.display()
    );
    let gate =
        format!("n=0; while [ ! -e '{}' ] && [ $n -lt 1200 ]; do sleep 0.05; n=$((n+1)); done", go.display());
    let hold = format!(
        "n=0; while [ ! -e '{}' ] && [ $n -lt 1200 ]; do sleep 0.05; n=$((n+1)); done",
        release.display()
    );
    let mut program = Program::start_with(
        "terminal_filter",
        r#"
fn shown(r: str | null | IoError) -> str:
  if r is str: return r
  if r is null: return "stopped"
  "none"
fn main[proc, stdio, args, signals, log]() -> int in 0..255:
  child = args.list().get(0) ?: "exit 99"
  gate = args.list().get(1) ?: "exit 99"
  hold = args.list().get(2) ?: "exit 99"
  signals.capture("int")
  p <= proc.start("/bin/sh", args: ["-c", child], terminal: true)
  if p is IoError: return 1
  g <= proc.start("/bin/sh", args: ["-c", gate])
  if g is IoError: return 1
  opened <= g.wait()
  if opened is IoError: return 1
  first <= signals.next(timeout_ms: 0)
  print(shown(first))
  q <= proc.start("/bin/sh", args: ["-c", hold])
  if q is IoError: return 2
  held <= q.wait()
  if held is IoError: return 2
  code <= p.wait()
  if code is IoError: return 1
  0
"#,
        &[&child, &gate, &hold],
    );
    // The terminal child has started, so the filter has SIGINT.
    let deadline = Instant::now() + Duration::from_secs(20);
    while !ready.exists() {
        assert!(Instant::now() < deadline, "the terminal child never started");
        std::thread::sleep(Duration::from_millis(10));
    }
    let held = signal_thread::Held::hold(program.child.id());
    program.signal("INT");
    std::fs::write(&go, b"").unwrap();
    let said = program.line_within(20);
    if held.is_some() {
        assert_eq!(said, "int", "the zero-wait ask, with the signal thread held");
    } else {
        assert!(said == "int" || said == "none", "the zero-wait ask: {said}");
    }
    if let Some(held) = held {
        held.release();
    }
    std::fs::write(&release, b"").unwrap();
    program.finish();
}
