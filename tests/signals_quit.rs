//! `signals.capture("quit")`: SIGQUIT as the event "quit" of
//! `signals.next()`, beside "hup", "int" and "term" (docs/reference.md,
//! the capabilities table). Asked for by the LightScript port of a slot-lock
//! tool: a QUIT must not end a program before it has stopped its
//! child's group.
//!
//! 1. A program that holds `signals` and never asks still ends on SIGQUIT
//!    (unless it started with SIGQUIT ignored or blocked, as before): a
//!    program that never captures SIGQUIT keeps its previous SIGQUIT
//!    behavior, `signals.capture("int")` or not.
//! 2. Once asked, SIGQUIT is the event "quit", natively and on node, and a
//!    child started afterwards still gets SIGQUIT's default action.
//! 3. `signals.stop()` gives SIGQUIT its default back.
//! 4. A program started with SIGQUIT ignored keeps it ignored and takes no
//!    event, as `nohup`'s SIGHUP is kept (native only).
//! 5. While a `terminal:` child lives, a terminal-generated SIGQUIT gives
//!    no event; a captured SIGQUIT a process sends gives one natively on
//!    Linux and is ignored on macOS and node. Full capture resumes at the
//!    last reap unless `signals.stop()` has run.
//! 6. Only the String literals `"quit"` and `"int"` compile; the `signals`
//!    capability is required.
//! 7. macOS arm64 builds it; it is cross-built only here.
//! 8. A program started with SIGQUIT blocked keeps it blocked, asked or
//!    not, and takes no event (native only).
//! 9. A capture taken before a `terminal:` child is back at its reap, and
//!    `signals.stop()` while one lives gives SIGQUIT its default there.

#![cfg(unix)]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader};
use std::os::raw::c_int;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn signal(signal: c_int, handler: usize) -> usize;
    fn sigprocmask(how: c_int, set: *const [u64; 16], old: *mut [u64; 16]) -> c_int;
}

const SIGQUIT: i32 = 3;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused, so no test removes
/// anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("signals_quit")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `lsc` in `dir`, with a cache of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// `source` as `dir/main`, a dev build (`print` works only there), for
/// `target` when one is given.
fn build(dir: &Path, source: &str, target: Option<&str>) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out_name = if target == Some("node") { "main.mjs" } else { "main" };
    let mut args = vec!["build", "--dev"];
    if let Some(target) = target {
        args.extend(["--target", target]);
        if target == "node" {
            args.push("--main");
        }
    }
    args.extend(["main.lsc", "-o", out_name]);
    let out = lsc(dir, &args);
    assert!(out.status.success(), "lsc build: {}\n{source}", text(&out.stderr));
    dir.join(out_name)
}

struct Program {
    child: Child,
    lines: Receiver<String>,
    /// A file this test's `terminal:` child waits for: written when the
    /// program is dropped, so a failed test releases that child too.
    release: Option<PathBuf>,
}

impl Program {
    /// Starts `command` with SIGHUP, SIGINT, SIGQUIT and SIGTERM at their
    /// defaults whatever this test runs under, then SIGQUIT ignored when
    /// `quit_ignored` is true, as a shell without job control starts a
    /// background job.
    fn start(command: Command, quit_ignored: bool) -> Self {
        Self::start_with(command, quit_ignored, false)
    }

    /// `start`, with SIGQUIT also blocked from the start when
    /// `quit_blocked` is true (Linux's sigset: bit n - 1 for signal n).
    fn start_with(mut command: Command, quit_ignored: bool, quit_blocked: bool) -> Self {
        unsafe {
            command.pre_exec(move || {
                for number in [1, 2, 3, 15] {
                    signal(number, 0);
                }
                if quit_ignored {
                    signal(SIGQUIT, 1);
                }
                if quit_blocked {
                    let mut set = [0u64; 16];
                    set[0] = 1 << (SIGQUIT - 1);
                    let mut old = [0u64; 16];
                    // SIG_BLOCK (0).
                    sigprocmask(0, &set, &mut old);
                }
                Ok(())
            });
        }
        let mut child =
            command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if sender.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        Self { child, lines, release: None }
    }

    fn native(exe: &Path, quit_ignored: bool) -> Self {
        Self::start(Command::new(exe), quit_ignored)
    }

    /// `start`, with `go` written when the program is dropped, from the
    /// moment it starts.
    fn start_released(command: Command, go: PathBuf) -> Self {
        let mut program = Self::start(command, false);
        program.release = Some(go);
        program
    }

    fn line(&self) -> String {
        self.lines.recv_timeout(Duration::from_secs(20)).expect("the program did not print a line")
    }

    fn signal(&self, name: &str) {
        let sent =
            Command::new("kill").arg(format!("-{name}")).arg(self.child.id().to_string()).status().unwrap();
        assert!(sent.success(), "kill -{name}");
    }

    /// The program's exit, within 20 seconds.
    fn status(&mut self) -> ExitStatus {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "the program did not exit");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Whether the program still runs `ms` milliseconds from now.
    fn alive_after(&mut self, ms: u64) -> bool {
        std::thread::sleep(Duration::from_millis(ms));
        self.child.try_wait().unwrap().is_none()
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        if let Some(go) = &self.release {
            let _ = std::fs::write(go, "");
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Holds `signals` and waits for an event, never asking for "quit".
const UNASKED: &str = r#"
fn main[signals, log]():
  print("ready")
  value <= signals.next()
  print(value ?: "stopped")
"#;

#[test]
fn quit_still_ends_a_program_that_never_asks() {
    let dir = fresh("unasked");
    let exe = build(&dir, UNASKED, None);
    let mut program = Program::native(&exe, false);
    assert_eq!(program.line(), "ready");
    program.signal("QUIT");
    let status = program.status();
    assert_eq!(status.signal(), Some(SIGQUIT), "{status:?}");
}

/// Asks for "quit", then prints the next two events. A child it starts
/// afterwards sends itself SIGQUIT: it ends of it, as its status shows.
const ASKED: &str = r#"
fn main[signals, proc, log]():
  signals.capture("quit")
  child <= proc.output("/bin/sh", args: ["-c", "kill -QUIT $$; echo alive"], timeout_ms: 10000)
  if child is IoError:
    print("child failed")
    return
  print(f'child ${child.status} ${child.stdout.length()}')
  print("ready")
  first <= signals.next()
  print(first ?: "stopped")
  second <= signals.next()
  print(second ?: "stopped")
"#;

/// Asks for "int" only, never for "quit": SIGQUIT still ends it, natively
/// and on node, where `signals.capture("int")` does nothing.
const INT_ONLY: &str = r#"
fn main[signals, log]():
  signals.capture("int")
  print("ready")
  value <= signals.next()
  print(value ?: "stopped")
"#;

#[test]
fn quit_still_ends_a_program_that_asks_only_for_int() {
    let dir = fresh("int-only");
    let exe = build(&dir, INT_ONLY, None);
    let mut program = Program::native(&exe, false);
    assert_eq!(program.line(), "ready");
    program.signal("QUIT");
    let status = program.status();
    assert_eq!(status.signal(), Some(SIGQUIT), "{status:?}");
}

#[test]
fn quit_still_ends_a_program_that_asks_only_for_int_on_node() {
    if !node_available() {
        eprintln!("node is not installed; skipping");
        return;
    }
    let dir = fresh("int-only-node");
    let script = build(&dir, INT_ONLY, Some("node"));
    let mut node = Command::new("node");
    node.arg(&script);
    let mut program = Program::start(node, false);
    assert_eq!(program.line(), "ready");
    program.signal("QUIT");
    let status = program.status();
    assert_eq!(status.signal(), Some(SIGQUIT), "{status:?}");
}

#[test]
fn quit_is_an_event_once_asked() {
    let dir = fresh("asked");
    let exe = build(&dir, ASKED, None);
    let mut program = Program::native(&exe, false);
    assert_eq!(program.line(), "child 131 0");
    assert_eq!(program.line(), "ready");
    program.signal("QUIT");
    assert_eq!(program.line(), "quit");
    program.signal("TERM");
    assert_eq!(program.line(), "term");
    let status = program.status();
    assert!(status.success(), "{status:?}");
}

#[test]
fn quit_is_an_event_once_asked_on_node() {
    if !node_available() {
        eprintln!("node is not installed; skipping");
        return;
    }
    let dir = fresh("node");
    let script = build(&dir, ASKED, Some("node"));
    let mut node = Command::new("node");
    node.arg(&script);
    let mut program = Program::start(node, false);
    assert_eq!(program.line(), "child 131 0");
    assert_eq!(program.line(), "ready");
    program.signal("QUIT");
    assert_eq!(program.line(), "quit");
    program.signal("TERM");
    assert_eq!(program.line(), "term");
    let status = program.status();
    assert!(status.success(), "{status:?}");
}

#[test]
fn stop_gives_quit_its_default_back() {
    let dir = fresh("stopped");
    let exe = build(
        &dir,
        r#"
fn main[signals, clock, log]():
  signals.capture("quit")
  signals.stop()
  print("ready")
  await clock.sleepMs(20000)
  print("slept")
"#,
        None,
    );
    let mut program = Program::native(&exe, false);
    assert_eq!(program.line(), "ready");
    program.signal("QUIT");
    let status = program.status();
    assert_eq!(status.signal(), Some(SIGQUIT), "{status:?}");
}

#[test]
fn quit_started_ignored_stays_ignored() {
    let dir = fresh("ignored");
    let exe = build(
        &dir,
        r#"
fn main[signals, log]():
  signals.capture("quit")
  print("ready")
  value <= signals.next()
  print(value ?: "stopped")
"#,
        None,
    );
    let mut program = Program::native(&exe, true);
    assert_eq!(program.line(), "ready");
    program.signal("QUIT");
    assert!(program.alive_after(200), "SIGQUIT, started ignored, ended the program");
    program.signal("TERM");
    assert_eq!(program.line(), "term");
    let status = program.status();
    assert!(status.success(), "{status:?}");
}

/// A `terminal:` child that waits for the file `go`, at most 20 s by the
/// clock; a failed test writes `go` as it drops the program, so it leaves
/// no shell behind. The program asks for
/// "quit" while it lives, then reaps it, shows whether an event is queued
/// (a QUIT sent to the program alone during the child's life is an event
/// natively on Linux and is ignored on macOS and node; the child never
/// receives it), and waits for an event.
const TERMINAL: &str = r#"
fn main[signals, proc, stdio, log]():
  p <= proc.start("/bin/sh", args: ["-c", "end=$(($(date +%s) + 20)); while [ ! -e '{dir}/go' ] && [ $(date +%s) -lt $end ]; do sleep 0.01; done"], terminal: true)
  if p is IoError:
    print("start failed")
    return
  signals.capture("quit")
  print("captured")
  code <= p.wait()
  if code is IoError:
    print("wait failed")
    return
  print(f'reaped ${code}')
  queued <= signals.next(timeout_ms: 300)
  if queued is IoError:
    print("none queued")
  else:
    print(f'queued ${queued ?: "stopped"}')
  value <= signals.next()
  print(value ?: "stopped")
"#;

fn check_terminal(label: &str, dir: &Path, mut program: Program) {
    assert_eq!(program.line(), "captured", "{label}");
    // Sent to the program alone, not its group: the child never sees it.
    program.signal("QUIT");
    assert!(program.alive_after(200), "{label}: SIGQUIT ended the program while its terminal child lived");
    std::fs::write(dir.join("go"), "").unwrap();
    assert_eq!(program.line(), "reaped 0", "{label}");
    // A QUIT sent to the program alone is an event natively on Linux and
    // is ignored on macOS and node; the child never receives it
    // (docs/m8-processes-sockets.md, "A child on this program's terminal",
    // item 5.4).
    let queued = if label == "native" && cfg!(target_os = "linux") { "queued quit" } else { "none queued" };
    assert_eq!(program.line(), queued, "{label}: the QUIT sent during the child's life");
    program.signal("QUIT");
    assert_eq!(program.line(), "quit", "{label}");
    let status = program.status();
    assert!(status.success(), "{label}: {status:?}");
}

#[test]
fn quit_sent_while_a_terminal_child_lives_is_an_event_on_linux() {
    let dir = fresh("terminal");
    let exe = build(&dir, &TERMINAL.replace("{dir}", dir.to_str().unwrap()), None);
    check_terminal("native", &dir, Program::start_released(Command::new(&exe), dir.join("go")));
}

#[test]
fn quit_sent_during_a_terminal_child_is_ignored_on_node() {
    if !node_available() {
        eprintln!("node is not installed; skipping");
        return;
    }
    let dir = fresh("terminal-node");
    let script = build(&dir, &TERMINAL.replace("{dir}", dir.to_str().unwrap()), Some("node"));
    let mut node = Command::new("node");
    node.arg(&script);
    let go = dir.join("go");
    check_terminal("node", &dir, Program::start_released(node, go));
}

/// The capture taken before a `terminal:` child starts: it is saved while
/// the child lives (a terminal-generated SIGQUIT gives no event; one a
/// process sends gives one natively on Linux) and back in full at the
/// reap.
const TERMINAL_AFTER: &str = r#"
fn main[signals, proc, stdio, log]():
  signals.capture("quit")
  p <= proc.start("/bin/sh", args: ["-c", "end=$(($(date +%s) + 20)); while [ ! -e '{dir}/go' ] && [ $(date +%s) -lt $end ]; do sleep 0.01; done"], terminal: true)
  if p is IoError:
    print("start failed")
    return
  print("captured")
  code <= p.wait()
  if code is IoError:
    print("wait failed")
    return
  print(f'reaped ${code}')
  queued <= signals.next(timeout_ms: 300)
  if queued is IoError:
    print("none queued")
  else:
    print(f'queued ${queued ?: "stopped"}')
  value <= signals.next()
  print(value ?: "stopped")
"#;

#[test]
fn a_capture_before_a_terminal_child_is_back_at_its_reap() {
    // Every build first, so no program's child waits on another's build.
    let dir = fresh("terminal-after");
    let exe = build(&dir, &TERMINAL_AFTER.replace("{dir}", dir.to_str().unwrap()), None);
    let node_run = if node_available() {
        let node_dir = fresh("terminal-after-node");
        let script =
            build(&node_dir, &TERMINAL_AFTER.replace("{dir}", node_dir.to_str().unwrap()), Some("node"));
        Some((node_dir, script))
    } else {
        None
    };
    check_terminal("native", &dir, Program::start_released(Command::new(&exe), dir.join("go")));
    if let Some((node_dir, script)) = node_run {
        let mut node = Command::new("node");
        node.arg(&script);
        let go = node_dir.join("go");
        check_terminal("node", &node_dir, Program::start_released(node, go));
    }
}

/// `signals.stop()` after the capture while a `terminal:` child lives: a
/// SIGQUIT sent to the program alone is ignored until the terminal child
/// is reaped; a later SIGQUIT ends the program.
const STOP_DURING_TERMINAL: &str = r#"
fn main[signals, proc, stdio, clock, log]():
  signals.capture("quit")
  p <= proc.start("/bin/sh", args: ["-c", "end=$(($(date +%s) + 20)); while [ ! -e '{dir}/go' ] && [ $(date +%s) -lt $end ]; do sleep 0.01; done"], terminal: true)
  if p is IoError:
    print("start failed")
    return
  signals.stop()
  print("stopped")
  code <= p.wait()
  print(f'reaped ${code is int}')
  await clock.sleepMs(20000)
  print("slept")
"#;

#[test]
fn a_stop_while_a_terminal_child_lives_gives_quit_its_default_at_the_reap() {
    // Every build first; each program starts, with its release armed, only
    // when its own checks begin.
    let mut runs: Vec<(&str, PathBuf, Command)> = vec![];
    let dir = fresh("stop-terminal");
    let exe = build(&dir, &STOP_DURING_TERMINAL.replace("{dir}", dir.to_str().unwrap()), None);
    runs.push(("native", dir, Command::new(&exe)));
    if node_available() {
        let dir = fresh("stop-terminal-node");
        let script = build(&dir, &STOP_DURING_TERMINAL.replace("{dir}", dir.to_str().unwrap()), Some("node"));
        let mut node = Command::new("node");
        node.arg(&script);
        runs.push(("node", dir, node));
    }
    for (label, dir, command) in runs {
        let mut program = Program::start_released(command, dir.join("go"));
        assert_eq!(program.line(), "stopped", "{label}");
        program.signal("QUIT");
        assert!(
            program.alive_after(200),
            "{label}: SIGQUIT ended the program while its terminal child lived"
        );
        std::fs::write(dir.join("go"), "").unwrap();
        assert_eq!(program.line(), "reaped true", "{label}");
        program.signal("QUIT");
        let status = program.status();
        assert_eq!(status.signal(), Some(SIGQUIT), "{label}: {status:?}");
    }
}

/// Started with SIGQUIT blocked, as main left it before: a program that
/// never asks neither ends nor takes an event, and one that asks takes
/// none either; SIGTERM still comes. Native only.
#[cfg(target_os = "linux")]
#[test]
fn quit_blocked_at_start_stays_blocked() {
    for (name, source) in [("unasked", UNASKED), ("asked", ASKED_SIMPLE)] {
        let dir = fresh(&format!("blocked-{name}"));
        let exe = build(&dir, source, None);
        let mut program = Program::start_with(Command::new(&exe), false, true);
        assert_eq!(program.line(), "ready", "{name}");
        program.signal("QUIT");
        assert!(program.alive_after(200), "{name}: a blocked SIGQUIT ended the program");
        program.signal("TERM");
        assert_eq!(program.line(), "term", "{name}: SIGQUIT, blocked, became an event");
        let status = program.status();
        assert!(status.success(), "{name}: {status:?}");
    }
}

/// Asks for "quit", then prints the next event.
#[cfg(target_os = "linux")]
const ASKED_SIMPLE: &str = r#"
fn main[signals, log]():
  signals.capture("quit")
  print("ready")
  value <= signals.next()
  print(value ?: "stopped")
"#;

/// `lsc check --dev` of `source`: whether it passed, and its standard
/// error.
fn check(name: &str, source: &str) -> (bool, String) {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["check", "--dev", "main.lsc"]);
    (out.status.success(), text(&out.stderr))
}

#[test]
fn only_quit_and_int_compile() {
    let cases: [(&str, &str); 5] = [
        ("hup", "fn main[signals]():\n  signals.capture(\"hup\")\n"),
        ("term", "fn main[signals]():\n  signals.capture(\"term\")\n"),
        ("usr1", "fn main[signals]():\n  signals.capture(\"usr1\")\n"),
        ("variable", "fn main[signals]():\n  name = \"quit\"\n  signals.capture(name)\n"),
        ("no-signals", "fn main[log]():\n  signals.capture(\"quit\")\n"),
    ];
    let expected = [
        "`signals.capture` does not take \"hup\": it is an event already",
        "`signals.capture` does not take \"term\": it is an event already",
        "`signals.capture` has no signal \"usr1\"",
        "`signals.capture` takes the signal's name as a string literal",
        "`signals.capture` needs `signals`",
    ];
    for ((name, source), want) in cases.iter().zip(expected) {
        let (ok, stderr) = check(name, source);
        assert!(!ok, "{name} compiled:\n{stderr}");
        assert!(stderr.contains(want), "{name}: expected {want}\n{stderr}");
    }
    for name in ["quit", "int"] {
        let (ok, stderr) = check(name, &format!("fn main[signals]():\n  signals.capture(\"{name}\")\n"));
        assert!(ok, "{name}: {stderr}");
    }
}

/// `signals.capture("int")` builds for each target: on macOS it changes
/// nothing (no siginfo tells a terminal's SIGINT from a sent one), and on
/// node it is `null`.
#[test]
fn capture_int_builds_for_macos_and_node() {
    let source = "fn main[signals, log]():\n  signals.capture(\"int\")\n  signals.stop()\n  print(\"ok\")\n";
    build(&fresh("int-macos"), source, Some("arm64-macos"));
    build(&fresh("int-node"), source, Some("node"));
}

#[test]
fn capture_builds_for_macos() {
    let dir = fresh("macos");
    build(&dir, ASKED, Some("arm64-macos"));
}
