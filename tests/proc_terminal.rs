//! `proc.start(..., terminal: true)` (docs/m8-processes-sockets.md, "A
//! child on this program's terminal"): the child gets this program's own
//! descriptors 0 to 2, with no pipe and no copy in between, and `p.wait()`
//! yields its status for `main` to return, 128 plus the signal number for a
//! signal death. A test cannot open a terminal without a pty, so each run
//! checks descriptor identity another way: the child reads the test's stdin
//! and writes straight to the test's stdout and stderr, and `[ -p ]` and
//! `[ -f ]` see the same kind of file that the test gave the parent. Each
//! program runs natively, on node, and on node under `tests/golden_node.rs`'s
//! poisoned prelude plus its `PROC_GATES`, as tests/proc_env.rs does.

#[path = "support/child_stdin.rs"]
mod child_stdin;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::Write;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[cfg(target_os = "linux")]
mod signal_thread;

unsafe extern "C" {
    fn signal(signal: std::ffi::c_int, handler: usize) -> usize;
}

/// Starts `cmd` with SIGHUP, SIGINT, SIGQUIT and SIGTERM at their defaults,
/// whatever this test runs under, as tests/m13_stop.rs and
/// tests/stdio_terminal.rs start theirs: a program started
/// with one ignored keeps it ignored, and so does its terminal child, where
/// these tests send SIGINT and SIGQUIT and expect their defaults.
fn at_defaults(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: only `signal`, which is async-signal-safe, runs between the
    // fork and the exec.
    unsafe {
        cmd.pre_exec(|| {
            for number in [1, 2, 3, 15] {
                signal(number, 0);
            }
            Ok(())
        });
    }
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn unique() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    format!("{}-{stamp}-{n}", std::process::id())
}

/// A fresh directory, never reused, so no test removes anything.
fn fresh(name: &str) -> PathBuf {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("proc_terminal").join(format!("{name}-{}", unique()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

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
    let gates = golden_const("PROC_GATES");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{gates}\n{after}")).unwrap();
    out
}

/// The program: it prints a line, runs `/bin/sh -c <its first argument>` on
/// its own standard streams, waits, shows that the handle's streams are not
/// pipes, prints the status and returns it. With a second argument, it
/// then runs that as an ordinary child (pipes, no `terminal:`) and waits.
const SOURCE: &str = "fn main[proc, stdio, args, log]() -> int in 0..255:
  print(\"before\")
  script = args.list().get(0) ?: \"exit 99\"
  second = args.list().get(1)
  p <= proc.start(\"/bin/sh\", args: [\"-c\", script], terminal: true)
  if p is IoError:
    print(\"start: \" + p.message)
    return 1
  code <= p.wait()
  if code is IoError: return 1
  out <= p.stdout.read(max: 16)
  if out is IoError: print(\"p.stdout: I/O failed\")
  w <= p.stdin.write(\"x\".bytes())
  if w is IoError: print(\"p.stdin: I/O failed\")
  print(f'after ${code}')
  if second is str:
    q <= proc.start(\"/bin/sh\", args: [\"-c\", second])
    if q is IoError: return 2
    later <= q.wait()
    if later is IoError: return 2
  if code >= 0 and code <= 255: code else: 1
";

/// Each way to run the built program: native, node, node poisoned.
fn commands() -> Vec<(&'static str, Command)> {
    let dir = fresh("build");
    let src = dir.join("terminal.lsc");
    std::fs::write(&src, SOURCE).unwrap();
    let native = dir.join("terminal");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let mut runs = vec![("native", Command::new(&native))];
    if node_available() {
        let script = dir.join("terminal.mjs");
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            "node",
            "--main",
            src.to_str().unwrap(),
            "-o",
            script.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "node build: {}", text(&out.stderr));
        let poisoned = poisoned(&script);
        for (label, file) in [("node", script), ("poisoned", poisoned)] {
            let mut cmd = Command::new("node");
            cmd.arg(file);
            runs.push((label, cmd));
        }
    }
    runs
}

/// Runs `cmd` with `input` on its stdin and pipes for stdout and stderr, or
/// with stdout on `file` when it is given, in a process group of its own.
/// Fails after 30 seconds, and then kills that whole group, so a terminal
/// child does not outlive the test (as `run_interrupted` and `run_acting`).
fn run(mut cmd: Command, script: &str, input: &[u8], file: Option<&Path>) -> Output {
    use std::os::unix::process::CommandExt;
    cmd.arg(script).stdin(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
    at_defaults(&mut cmd);
    match file {
        Some(path) => cmd.stdout(std::fs::File::create(path).unwrap()),
        None => cmd.stdout(Stdio::piped()),
    };
    let mut child = cmd.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    child_stdin::feed(&mut stdin, input);
    drop(stdin);
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").args(["-9", "--", &format!("-{pid}")]).status();
            panic!("took longer than 30 seconds");
        }
    }
}

const AFTER: &str = "p.stdout: I/O failed\np.stdin: I/O failed\n";

/// The child reads the test's own stdin and writes straight to the test's
/// stdout and stderr, in order with the parent's lines; its exit status
/// passes through `p.wait()` and `main`.
#[test]
fn the_child_uses_this_programs_streams_and_its_status_passes_through() {
    for (label, cmd) in commands() {
        let out = run(cmd, "read line; echo \"got $line\"; echo \"to stderr\" >&2; exit 7", b"hello\n", None);
        assert_eq!(text(&out.stdout), format!("before\ngot hello\n{AFTER}after 7\n"), "{label}");
        assert_eq!(text(&out.stderr), "to stderr\n", "{label}");
        assert_eq!(out.status.code(), Some(7), "{label}");
    }
}

/// A zero status is 0, and a signal death is 128 plus the signal number, as
/// the shell reports it: SIGTERM is 143.
#[test]
fn zero_and_signal_deaths_are_reported_as_the_shell_does() {
    for (label, cmd) in commands() {
        let out = run(cmd, "echo fine", b"", None);
        assert_eq!(text(&out.stdout), format!("before\nfine\n{AFTER}after 0\n"), "{label}");
        assert_eq!(out.status.code(), Some(0), "{label}");
    }
    for (label, cmd) in commands() {
        let out = run(cmd, "kill -TERM $$", b"", None);
        assert_eq!(text(&out.stdout), format!("before\n{AFTER}after 143\n"), "{label}");
        assert_eq!(out.status.code(), Some(143), "{label}");
        assert_eq!(out.status.signal(), None, "{label}: the parent itself exits");
    }
}

/// The child's descriptors are the parent's own, never a pipe this program
/// made: with stdout on a pipe, the child sees a pipe; with stdout on a
/// regular file, the child sees that file and appends to it in place.
/// The script asks of /dev/fd/1, not /dev/stdout: a Mac CI host's sandbox
/// refuses any look at /dev/stdout (EPERM), so the test there said
/// "other" for either kind, and /dev/fd/1 is the same descriptor
/// on both systems.
#[test]
fn the_childs_stdout_is_the_same_kind_of_file_as_the_parents() {
    let script =
        "if [ -p /dev/fd/1 ]; then echo pipe; elif [ -f /dev/fd/1 ]; then echo file; else echo other; fi";
    for (label, cmd) in commands() {
        let out = run(cmd, script, b"", None);
        assert_eq!(text(&out.stdout), format!("before\npipe\n{AFTER}after 0\n"), "{label} on a pipe");
    }
    // Poisoned too: the poisoned prelude's own `process.stdout.write("")`
    // warm-up (tests/golden_node.rs) runs before its poisons, so it passes
    // when stdout is a regular file.
    for (label, cmd) in commands() {
        let file = fresh("file").join("stdout.txt");
        let out = run(cmd, script, b"", Some(&file));
        assert_eq!(out.status.code(), Some(0), "{label}: {}", text(&out.stderr));
        let written = std::fs::read_to_string(&file).unwrap();
        assert_eq!(written, format!("before\nfile\n{AFTER}after 0\n"), "{label} on a file");
    }
}

/// Runs `cmd` with `scripts` as its arguments, in a new process group of its
/// own. When `marker` appears, it sends SIGINT to that whole group (as a
/// terminal's Ctrl-C does) or, with `group: false`, to the program alone.
/// Fails after 30 seconds.
fn run_interrupted(mut cmd: Command, scripts: &[&str], marker: &Path, group: bool) -> Output {
    use std::os::unix::process::CommandExt;
    cmd.args(scripts).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
    at_defaults(&mut cmd);
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    let start = std::time::Instant::now();
    while !marker.exists() {
        assert!(start.elapsed() < Duration::from_secs(20), "the child never started");
        std::thread::sleep(Duration::from_millis(20));
    }
    let target = if group { format!("-{pid}") } else { pid.to_string() };
    assert!(Command::new("kill").args(["-INT", "--", &target]).status().unwrap().success());
    match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").args(["-9", "--", &format!("-{pid}")]).status();
            panic!("took longer than 30 seconds");
        }
    }
}

/// As system(3): while a terminal child runs, a Ctrl-C (SIGINT to the whole
/// foreground group) reaches only the child. The program survives and
/// returns the child's status: 130 when SIGINT ends the child, or the
/// child's own code when it traps the signal.
#[test]
fn ctrl_c_reaches_only_the_terminal_child() {
    for (label, cmd) in commands() {
        let marker = fresh("int").join("ready");
        let script = format!(": > '{}'; exec sleep 20", marker.display());
        let out = run_interrupted(cmd, &[&script], &marker, true);
        assert_eq!(
            text(&out.stdout),
            format!("before\n{AFTER}after 130\n"),
            "{label}: {}",
            text(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(130), "{label}");
    }
    for (label, cmd) in commands() {
        let marker = fresh("trap").join("ready");
        let script = format!(
            "trap 'echo trapped; exit 42' INT; sleep 20 </dev/null >/dev/null 2>&1 & : > '{}'; wait",
            marker.display()
        );
        let out = run_interrupted(cmd, &[&script], &marker, true);
        assert_eq!(
            text(&out.stdout),
            format!("before\ntrapped\n{AFTER}after 42\n"),
            "{label}: {}",
            text(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(42), "{label}");
    }
}

/// SIGINT sent to the program alone, while the terminal child runs, does
/// not end the program either; the child finishes and its status passes
/// through.
#[test]
fn sigint_to_the_program_alone_is_ignored_while_the_child_runs() {
    for (label, cmd) in commands() {
        let dir = fresh("alone");
        let marker = dir.join("ready");
        let release = dir.join("release");
        let script = format!(
            ": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done; exit 5",
            marker.display(),
            release.display()
        );
        let releaser = {
            let release = release.clone();
            let marker = marker.clone();
            std::thread::spawn(move || {
                while !marker.exists() {
                    std::thread::sleep(Duration::from_millis(20));
                }
                // After the SIGINT below has been sent and handled.
                std::thread::sleep(Duration::from_millis(500));
                std::fs::write(release, b"").unwrap();
            })
        };
        let out = run_interrupted(cmd, &[&script], &marker, false);
        releaser.join().unwrap();
        assert_eq!(text(&out.stdout), format!("before\n{AFTER}after 5\n"), "{label}: {}", text(&out.stderr));
        assert_eq!(out.status.code(), Some(5), "{label}");
    }
}

/// Once the terminal child has ended, the old dispositions are back: a
/// SIGINT while the program waits for an ordinary child ends the program by
/// SIGINT, as it would without `terminal:`.
#[test]
fn sigint_ends_the_program_again_after_the_terminal_child() {
    for (label, cmd) in commands() {
        let marker = fresh("restore").join("ready");
        let second = format!(": > '{}'; exec sleep 20", marker.display());
        let out = run_interrupted(cmd, &["exit 3", &second], &marker, false);
        assert_eq!(text(&out.stdout), format!("before\n{AFTER}after 3\n"), "{label}: {}", text(&out.stderr));
        assert_eq!(out.status.signal(), Some(2), "{label}: {:?}", out.status);
    }
}

/// The `signals` program, tested natively: it runs `/bin/sh -c <its first
/// argument>` on its terminal, waits, stops its signal watch, prints the
/// status and returns it. With a second argument,
/// it runs that as an ordinary child and waits before it returns.
const SIGNALS_SOURCE: &str = "fn main[proc, stdio, args, signals, log]() -> int in 0..255:
  script = args.list().get(0) ?: \"exit 99\"
  hold = args.list().get(1)
  p <= proc.start(\"/bin/sh\", args: [\"-c\", script], terminal: true)
  if p is IoError: return 1
  code <= p.wait()
  signals.stop()
  if code is IoError: return 1
  print(f'after ${code}')
  if hold is str:
    q <= proc.start(\"/bin/sh\", args: [\"-c\", hold])
    if q is IoError: return 2
    held <= q.wait()
    if held is IoError: return 2
  if code >= 0 and code <= 255: code else: 1
";

/// `source` built natively in a fresh directory: the directory and the
/// program.
fn native(name: &str, source: &str) -> (PathBuf, PathBuf) {
    let dir = fresh(name);
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let program = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", program.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    (dir, program)
}

/// Native, with `signals`: `terminal:` saves and restores M13's capture
/// handler around the child; the Ctrl-C ends the child, and the program,
/// which still holds `signals`, returns 130.
///
/// The child traps the Ctrl-C and dies of SIGINT only once `release`
/// exists, which the test writes after `kill` has returned, so the
/// program's own SIGINT arrives while the child lives. macOS signals a
/// group one process at a time, newest first (xnu's `pgrp_iterate`), so
/// with `exec sleep 20` a loaded Mac could end the child, and the program
/// reap it and call `signals.stop()`, before the program's SIGINT came; a
/// SIGINT after `stop()` ends the program (docs/m13-signals.md, item 3).
#[test]
fn a_program_holding_signals_survives_ctrl_c_during_a_terminal_child() {
    let (dir, program) = native("signals", SIGNALS_SOURCE);
    let (marker, release) = (dir.join("ready"), dir.join("release"));
    let script = format!(
        "trap 'while [ ! -e \"{}\" ]; do sleep 0.05; done; trap - INT; kill -INT $$' INT; : > '{}'; sleep 20",
        release.display(),
        marker.display()
    );
    let out = run_acting(Command::new(&program), &[&script], move |pid| {
        await_file(&marker);
        kill("-INT", &format!("-{pid}"));
        std::fs::write(release, b"").unwrap();
    });
    assert_eq!(text(&out.stdout), "after 130\n", "{}", text(&out.stderr));
    assert_eq!(out.status.code(), Some(130), "{:?}", out.status);
}

/// Linux: the flake of the test above as a health check saw it
/// (Oct 10: `after 130`, then a death by SIGINT), made certain. While the
/// terminal child lives the program ignores SIGINT, but with `signals`
/// every thread except the signal thread blocks it, and Linux queues a
/// blocked signal even when it is ignored. Here the signal thread is held
/// from before the Ctrl-C until after the reap, `signals.stop()` and the
/// print, as a loaded machine can hold it; the reap must drop the queued
/// SIGINT, so the thread finds none when it runs again.
#[cfg(target_os = "linux")]
#[test]
fn a_ctrl_c_still_queued_at_the_reap_does_not_end_the_program_after_stop() {
    let (dir, program) = native("queued", SIGNALS_SOURCE);
    let (marker, holding, release) = (dir.join("ready"), dir.join("holding"), dir.join("release"));
    let script = format!(": > '{}'; exec sleep 20", marker.display());
    let hold =
        format!(": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done", holding.display(), release.display());
    let out = run_acting(Command::new(&program), &[&script, &hold], move |pid| {
        await_file(&marker);
        let held = signal_thread::Held::hold(pid);
        kill("-INT", &format!("-{pid}"));
        // The program has reaped the child, stopped its watch and printed.
        await_file(&holding);
        if let Some(held) = held {
            held.release();
        }
        std::fs::write(release, b"").unwrap();
    });
    assert_eq!(text(&out.stdout), "after 130\n", "{}", text(&out.stderr));
    assert_eq!(out.status.code(), Some(130), "{:?}", out.status);
}

/// Linux: a Ctrl-C during a terminal child is never a `signals.next()`
/// event (docs/m8-processes-sockets.md, "A child on this program's
/// terminal", item 5.4), even when the signal thread had not taken it by
/// the reap. The thread is held from before the Ctrl-C until after the
/// reap; then a SIGTERM must be the first event the program reads.
#[cfg(target_os = "linux")]
#[test]
fn a_ctrl_c_during_a_terminal_child_is_never_a_signal_event() {
    let source = "fn main[proc, stdio, args, signals, log]() -> int in 0..255:
  script = args.list().get(0) ?: \"exit 99\"
  hold = args.list().get(1) ?: \"exit 99\"
  p <= proc.start(\"/bin/sh\", args: [\"-c\", script], terminal: true)
  if p is IoError: return 1
  code <= p.wait()
  if code is IoError: return 1
  print(f'after ${code}')
  q <= proc.start(\"/bin/sh\", args: [\"-c\", hold])
  if q is IoError: return 2
  held <= q.wait()
  if held is IoError: return 2
  sig <= signals.next()
  print(\"signal \" + (sig ?: \"none\"))
  signals.stop()
  if code >= 0 and code <= 255: code else: 1
";
    let (dir, program) = native("never", source);
    let (marker, holding, release) = (dir.join("ready"), dir.join("holding"), dir.join("release"));
    let script = format!(": > '{}'; exec sleep 20", marker.display());
    let hold =
        format!(": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done", holding.display(), release.display());
    let out = run_acting(Command::new(&program), &[&script, &hold], move |pid| {
        await_file(&marker);
        let held = signal_thread::Held::hold(pid);
        kill("-INT", &format!("-{pid}"));
        await_file(&holding);
        if let Some(held) = held {
            held.release();
        }
        kill("-TERM", &pid.to_string());
        std::fs::write(release, b"").unwrap();
    });
    assert_eq!(text(&out.stdout), "after 130\nsignal term\n", "{}", text(&out.stderr));
    assert_eq!(out.status.code(), Some(130), "{:?}", out.status);
}

/// Two terminal children at once: it starts both, waits for the first and
/// prints its status, then the second, then runs an optional third, ordinary
/// child (pipes, no `terminal:`) and returns 0. Both terminal children share
/// this program's own descriptors 0 to 2: there is one terminal, not one
/// each.
const TWO_SOURCE: &str = "fn main[proc, stdio, args, log]() -> int in 0..255:
  first = args.list().get(0) ?: \"exit 99\"
  second = args.list().get(1) ?: \"exit 99\"
  third = args.list().get(2)
  a <= proc.start(\"/bin/sh\", args: [\"-c\", first], terminal: true)
  if a is IoError: return 1
  b <= proc.start(\"/bin/sh\", args: [\"-c\", second], terminal: true)
  if b is IoError: return 1
  ca <= a.wait()
  if ca is IoError: return 1
  print(f'a ${ca}')
  cb <= b.wait()
  if cb is IoError: return 1
  print(f'b ${cb}')
  if third is str:
    q <= proc.start(\"/bin/sh\", args: [\"-c\", third])
    if q is IoError: return 2
    later <= q.wait()
    if later is IoError: return 2
  0
";

/// TWO_SOURCE built each way: native, node, node poisoned.
fn two_commands() -> Vec<(&'static str, Command)> {
    let dir = fresh("two-build");
    let src = dir.join("two.lsc");
    std::fs::write(&src, TWO_SOURCE).unwrap();
    let native = dir.join("two");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let mut runs = vec![("native", Command::new(&native))];
    if node_available() {
        let script = dir.join("two.mjs");
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            "node",
            "--main",
            src.to_str().unwrap(),
            "-o",
            script.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "node build: {}", text(&out.stderr));
        let poisoned = poisoned(&script);
        for (label, file) in [("node", script), ("poisoned", poisoned)] {
            let mut cmd = Command::new("node");
            cmd.arg(file);
            runs.push((label, cmd));
        }
    }
    runs
}

/// Runs `cmd` with `scripts` as its arguments, in a process group of its
/// own, with `act` (given the program's pid) on another thread meanwhile.
/// Fails after 30 seconds.
fn run_acting(mut cmd: Command, scripts: &[&str], act: impl FnOnce(u32) + Send + 'static) -> Output {
    use std::os::unix::process::CommandExt;
    cmd.args(scripts).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
    at_defaults(&mut cmd);
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let actor = std::thread::spawn(move || act(pid));
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    let out = match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").args(["-9", "--", &format!("-{pid}")]).status();
            panic!("took longer than 30 seconds");
        }
    };
    actor.join().unwrap();
    out
}

/// Waits up to 20 seconds for `path` to exist.
fn await_file(path: &Path) {
    let start = std::time::Instant::now();
    while !path.exists() {
        assert!(start.elapsed() < Duration::from_secs(20), "{} never appeared", path.display());
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn kill(signal: &str, pid: &str) {
    assert!(Command::new("kill").args([signal, "--", pid]).status().unwrap().success());
}

/// Both children write straight to the one stdout they share with the
/// program, in the order they run, and each `p.wait()` yields that child's
/// own status.
#[test]
fn two_terminal_children_share_the_streams_and_keep_their_own_status() {
    for (label, cmd) in two_commands() {
        let dir = fresh("two-share");
        let turn = dir.join("turn");
        let written = dir.join("written");
        // The first child exits only after the second has written, so
        // `a 7` cannot come before `from-b`. On a loaded Mac the program
        // once printed `a 7` while the second child still slept.
        let first = format!(
            "echo from-a; : > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done; exit 7",
            turn.display(),
            written.display()
        );
        let second = format!(
            "while [ ! -e '{}' ]; do sleep 0.05; done; echo from-b; echo b-err >&2; : > '{}'; exit 9",
            turn.display(),
            written.display()
        );
        let out = run_acting(cmd, &[&first, &second], |_| {});
        assert_eq!(text(&out.stdout), "from-a\nfrom-b\na 7\nb 9\n", "{label}: {}", text(&out.stderr));
        assert_eq!(text(&out.stderr), "b-err\n", "{label}");
        assert_eq!(out.status.code(), Some(0), "{label}");
    }
}

/// SIGINT and SIGQUIT stay ignored until the last terminal child is reaped,
/// not the first: with the first child reaped and the second still running,
/// a SIGINT to the program alone is still ignored.
#[test]
fn sigint_stays_ignored_until_the_last_terminal_child_is_reaped() {
    for (label, cmd) in two_commands() {
        let dir = fresh("two-count");
        let (pid_file, ready, release) = (dir.join("a-pid"), dir.join("ready"), dir.join("release"));
        let first = format!("echo $$ > '{}'; exit 3", pid_file.display());
        // `kill -0` succeeds on a zombie, so the loop ends only once the
        // program has reaped the first child.
        let second = format!(
            "while [ ! -s '{p}' ]; do sleep 0.05; done; a=$(cat '{p}'); while kill -0 \"$a\" 2>/dev/null; do sleep 0.05; done; : > '{r}'; while [ ! -e '{x}' ]; do sleep 0.05; done; exit 5",
            p = pid_file.display(),
            r = ready.display(),
            x = release.display()
        );
        let out = run_acting(cmd, &[&first, &second], move |pid| {
            await_file(&ready);
            kill("-INT", &pid.to_string());
            // After the SIGINT has been sent and handled.
            std::thread::sleep(Duration::from_millis(500));
            std::fs::write(release, b"").unwrap();
        });
        assert_eq!(text(&out.stdout), "a 3\nb 5\n", "{label}: {}", text(&out.stderr));
        assert_eq!(out.status.code(), Some(0), "{label}: {:?}", out.status);
    }
}

/// Once both terminal children are reaped, the old dispositions are back: a
/// SIGINT while the program waits for an ordinary child ends the program by
/// SIGINT.
#[test]
fn sigint_ends_the_program_again_after_both_terminal_children() {
    for (label, cmd) in two_commands() {
        let ready = fresh("two-restore").join("ready");
        let third = format!(": > '{}'; exec sleep 20", ready.display());
        let out = run_acting(cmd, &["exit 3", "exit 4", &third], move |pid| {
            await_file(&ready);
            kill("-INT", &pid.to_string());
        });
        assert_eq!(text(&out.stdout), "a 3\nb 4\n", "{label}: {}", text(&out.stderr));
        assert_eq!(out.status.signal(), Some(2), "{label}: {:?}", out.status);
    }
}

/// A signal sent to one terminal child's pid ends that child only: the first
/// dies of SIGTERM (143) and the second exits with its own code.
#[test]
fn a_signal_to_one_terminal_child_ends_only_that_child() {
    for (label, cmd) in two_commands() {
        let dir = fresh("two-signal");
        let (pid_file, release) = (dir.join("a-pid"), dir.join("release"));
        let first = format!("echo $$ > '{}'; exec sleep 20", pid_file.display());
        let second = format!("while [ ! -e '{}' ]; do sleep 0.05; done; exit 9", release.display());
        let out = run_acting(cmd, &[&first, &second], move |_| {
            await_file(&pid_file);
            let mut a = std::fs::read_to_string(&pid_file).unwrap();
            while !a.ends_with('\n') {
                std::thread::sleep(Duration::from_millis(20));
                a = std::fs::read_to_string(&pid_file).unwrap();
            }
            kill("-TERM", a.trim());
            std::fs::write(release, b"").unwrap();
        });
        assert_eq!(text(&out.stdout), "a 143\nb 9\n", "{label}: {}", text(&out.stderr));
        assert_eq!(out.status.code(), Some(0), "{label}");
    }
}

/// The forwarding program (tested natively on Linux): it runs `/bin/sh -c
/// <its first argument>` on its terminal, having asked for SIGINT with
/// `signals.capture("int")` before, or after with a second argument
/// `late-int`; with a second argument `quit` it also captures SIGQUIT
/// before that child starts, with `late` after. Then it
/// runs its third argument as an ordinary child and waits, so the test
/// knows the capture is in force; then it waits for one `signals.next()`
/// event, prints it and passes it on to the child as SIGINT, and waits for
/// the child and prints its status.
#[cfg(target_os = "linux")]
const FORWARD_SOURCE: &str = "fn main[proc, stdio, args, signals, log]() -> int in 0..255:
  script = args.list().get(0) ?: \"exit 99\"
  quit = args.list().get(1) ?: \"\"
  mark = args.list().get(2) ?: \"exit 99\"
  if quit != \"late-int\": signals.capture(\"int\")
  if quit == \"quit\": signals.capture(\"quit\")
  p <= proc.start(\"/bin/sh\", args: [\"-c\", script], terminal: true)
  if p is IoError: return 1
  if quit == \"late\": signals.capture(\"quit\")
  if quit == \"late-int\": signals.capture(\"int\")
  q <= proc.start(\"/bin/sh\", args: [\"-c\", mark])
  if q is IoError: return 2
  marked <= q.wait()
  if marked is IoError: return 2
  sig <= signals.next()
  print(\"signal \" + (sig ?: \"none\"))
  sent = proc.sendSignal(p, \"int\")
  if sent is IoError: print(\"send: \" + sent.message)
  code <= p.wait()
  signals.stop()
  if code is IoError: return 1
  print(f'after ${code}')
  if code >= 0 and code <= 255: code else: 1
";

/// Runs the forwarding program with `quit` (its second argument), sends
/// `signal` to the program alone once the capture is in force, and returns
/// its output.
#[cfg(target_os = "linux")]
fn forwarded(name: &str, quit: &str, signal: &'static str) -> Output {
    let (dir, program) = native(name, FORWARD_SOURCE);
    let marker = dir.join("captured");
    let mark = format!(": > '{}'", marker.display());
    run_acting(Command::new(&program), &["exec sleep 20", quit, &mark], move |pid| {
        await_file(&marker);
        kill(signal, &pid.to_string());
    })
}

/// Linux: once `signals.capture("int")` has run, before the terminal child
/// started or while it lives, a SIGINT a process sends to the program
/// alone while that child lives is a `signals.next()` event, so a wrapper
/// can pass it on to the child (as a payment CLI does). Only the
/// terminal's own Ctrl-C is the child's alone (the pty tests below). macOS
/// gives the two the same siginfo, so there SIGINT stays ignored
/// meanwhile.
#[cfg(target_os = "linux")]
#[test]
fn a_sigint_sent_to_the_program_during_a_terminal_child_is_an_event_once_asked() {
    for when in ["", "late-int"] {
        let out = forwarded("forward", when, "-INT");
        assert_eq!(text(&out.stdout), "signal int\nafter 130\n", "{when}: {}", text(&out.stderr));
        assert_eq!(out.status.code(), Some(130), "{when}: {:?}", out.status);
    }
}

/// Linux: a program that holds `signals` and never asks with
/// `signals.capture("int")` ignores a SIGINT a process sends while its
/// terminal child lives, as before and as system(3) does: no event
/// at the reap or after, so a wrapper that stops its child on any event
/// keeps doing what it did.
#[cfg(target_os = "linux")]
#[test]
fn a_sigint_sent_during_a_terminal_child_is_no_event_unless_asked() {
    let source = "fn main[proc, stdio, args, signals, log]() -> int in 0..255:
  script = args.list().get(0) ?: \"exit 99\"
  mark = args.list().get(1) ?: \"exit 99\"
  p <= proc.start(\"/bin/sh\", args: [\"-c\", script], terminal: true)
  if p is IoError: return 1
  q <= proc.start(\"/bin/sh\", args: [\"-c\", mark])
  if q is IoError: return 2
  marked <= q.wait()
  if marked is IoError: return 2
  code <= p.wait()
  if code is IoError: return 1
  print(f'after ${code}')
  sig <= signals.next(timeout_ms: 500)
  print(if sig is str: \"signal \" + sig else: \"no signal\")
  signals.stop()
  if code >= 0 and code <= 255: code else: 1
";
    let (dir, program) = native("unasked", source);
    let (marked, release) = (dir.join("marked"), dir.join("release"));
    let script = format!("while [ ! -e '{}' ]; do sleep 0.05; done; exit 5", release.display());
    let mark = format!(": > '{}'", marked.display());
    let out = run_acting(Command::new(&program), &[&script, &mark], move |pid| {
        await_file(&marked);
        kill("-INT", &pid.to_string());
        std::thread::sleep(Duration::from_millis(300));
        std::fs::write(release, b"").unwrap();
    });
    assert_eq!(text(&out.stdout), "after 5\nno signal\n", "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(out.status.code(), Some(5), "{:?}", out.status);
}

/// Linux: the same for SIGQUIT once `signals.capture("quit")` has run,
/// whether it ran before the terminal child started or while it lives.
#[cfg(target_os = "linux")]
#[test]
fn a_sigquit_sent_to_the_program_during_a_terminal_child_is_an_event_once_captured() {
    for when in ["quit", "late"] {
        let out = forwarded("forward-quit", when, "-QUIT");
        assert_eq!(text(&out.stdout), "signal quit\nafter 130\n", "{when}: {}", text(&out.stderr));
        assert_eq!(out.status.code(), Some(130), "{when}: {:?}", out.status);
    }
}

/// The held-reap program (tested natively on Linux): it asks for SIGINT
/// (`signals.capture("int")`), captures SIGQUIT when its third argument is
/// `quit`, runs `/bin/sh -c <its first
/// argument>` on its terminal and waits for it, prints its status, then
/// runs its second argument as an ordinary child and waits, then prints
/// the first event and stops its watch.
#[cfg(target_os = "linux")]
const HELD_REAP_SOURCE: &str = "fn main[proc, stdio, args, signals, log]() -> int in 0..255:
  signals.capture(\"int\")
  script = args.list().get(0) ?: \"exit 99\"
  hold = args.list().get(1) ?: \"exit 99\"
  quit = args.list().get(2) ?: \"\"
  if quit == \"quit\": signals.capture(\"quit\")
  p <= proc.start(\"/bin/sh\", args: [\"-c\", script], terminal: true)
  if p is IoError: return 1
  code <= p.wait()
  if code is IoError: return 1
  print(f'after ${code}')
  q <= proc.start(\"/bin/sh\", args: [\"-c\", hold])
  if q is IoError: return 2
  held <= q.wait()
  if held is IoError: return 2
  sig <= signals.next()
  print(\"signal \" + (sig ?: \"none\"))
  signals.stop()
  if code >= 0 and code <= 255: code else: 1
";

/// Linux: a SIGINT, or a captured SIGQUIT, sent to the program alone while
/// its terminal child lives stays an event even when the signal thread has
/// not taken it by the reap: the reap takes it and queues it, where it
/// drops a pending Ctrl-C (above). The thread is held from before the
/// signal until after the reap; then the queued event, not a later
/// SIGTERM, must be the first the program reads.
#[cfg(target_os = "linux")]
#[test]
fn a_sent_signal_still_pending_at_the_reap_is_an_event() {
    for (signal, quit, event) in [("-INT", "", "int"), ("-QUIT", "quit", "quit")] {
        let (dir, program) = native("held-reap", HELD_REAP_SOURCE);
        let (marker, go, holding, release) =
            (dir.join("ready"), dir.join("go"), dir.join("holding"), dir.join("release"));
        let script = format!(
            ": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done; exit 4",
            marker.display(),
            go.display()
        );
        let hold = format!(
            ": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done",
            holding.display(),
            release.display()
        );
        let out = run_acting(Command::new(&program), &[&script, &hold, quit], move |pid| {
            await_file(&marker);
            let held = signal_thread::Held::hold(pid);
            kill(signal, &pid.to_string());
            std::fs::write(&go, b"").unwrap();
            // The program has reaped the child.
            await_file(&holding);
            if let Some(held) = held {
                held.release();
            }
            kill("-TERM", &pid.to_string());
            std::fs::write(release, b"").unwrap();
        });
        assert_eq!(
            text(&out.stdout),
            format!("after 4\nsignal {event}\n"),
            "{signal}: {}",
            text(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(4), "{signal}: {:?}", out.status);
    }
}

/// Linux: a typed ^C, or a typed ^\ under `signals.capture("quit")`, on the
/// program's controlling terminal while it asked with
/// `signals.capture("int")`, still pending at the reap with the signal
/// thread held, is dropped there (`sortPending` keeps only a sent one):
/// after the reap and the release, a SIGTERM must be the first event the
/// program reads.
#[cfg(target_os = "linux")]
#[test]
fn a_typed_key_pending_at_the_reap_is_never_an_event_once_asked() {
    for (key, quit, status) in [(b"\x03", "", 130), (b"\x1c", "quit", 131)] {
        let (dir, program) = native("held-typed", HELD_REAP_SOURCE);
        let (marker, holding, release) = (dir.join("ready"), dir.join("holding"), dir.join("release"));
        let script = format!(": > '{}'; exec sleep 20", marker.display());
        let hold = format!(
            ": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done",
            holding.display(),
            release.display()
        );
        let out = run_on_pty(Command::new(&program), &[&script, &hold, quit], move |pid, master| {
            await_file(&marker);
            let held = signal_thread::Held::hold(pid);
            master.write_all(key).unwrap();
            // The program has reaped the child.
            await_file(&holding);
            if let Some(held) = held {
                held.release();
            }
            kill("-TERM", &pid.to_string());
            std::fs::write(release, b"").unwrap();
        });
        assert_eq!(
            text(&out.stdout),
            format!("after {status}\nsignal term\n"),
            "{quit}: {}",
            text(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(status), "{quit}: {:?}", out.status);
    }
}

/// Linux: a SIGINT and a captured SIGQUIT both sent while the terminal
/// child lives and both still pending at the reap, the signal thread held:
/// the reap sorts each into one event, INT's first (the reap queues one event per signal directly,
/// without writing either through the pipe, so INT can't crowd out
/// QUIT's).
#[cfg(target_os = "linux")]
#[test]
fn a_sent_sigint_and_sigquit_both_pending_at_the_reap_are_both_events() {
    let source = "fn main[proc, stdio, args, signals, log]() -> int in 0..255:
  signals.capture(\"int\")
  script = args.list().get(0) ?: \"exit 99\"
  hold = args.list().get(1) ?: \"exit 99\"
  signals.capture(\"quit\")
  p <= proc.start(\"/bin/sh\", args: [\"-c\", script], terminal: true)
  if p is IoError: return 1
  code <= p.wait()
  if code is IoError: return 1
  print(f'after ${code}')
  q <= proc.start(\"/bin/sh\", args: [\"-c\", hold])
  if q is IoError: return 2
  held <= q.wait()
  if held is IoError: return 2
  first <= signals.next()
  second <= signals.next()
  print(\"signals \" + (first ?: \"none\") + \" \" + (second ?: \"none\"))
  signals.stop()
  if code >= 0 and code <= 255: code else: 1
";
    let (dir, program) = native("held-both", source);
    let (marker, go, holding, release) =
        (dir.join("ready"), dir.join("go"), dir.join("holding"), dir.join("release"));
    let script =
        format!(": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done; exit 4", marker.display(), go.display());
    let hold =
        format!(": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done", holding.display(), release.display());
    let out = run_acting(Command::new(&program), &[&script, &hold], move |pid| {
        await_file(&marker);
        let held = signal_thread::Held::hold(pid);
        for _ in 0..50 {
            kill("-INT", &pid.to_string());
        }
        kill("-QUIT", &pid.to_string());
        std::fs::write(&go, b"").unwrap();
        // The program has reaped the child.
        await_file(&holding);
        if let Some(held) = held {
            held.release();
        }
        std::fs::write(release, b"").unwrap();
    });
    assert_eq!(text(&out.stdout), "after 4\nsignals int quit\n", "{}", text(&out.stderr));
    assert_eq!(out.status.code(), Some(4), "{:?}", out.status);
}

/// Linux: as above, with a task already waiting in `signals.next()` while
/// the main task reaps the child, the signal thread held throughout: the
/// reap that takes the pending SIGINT also completes that waiter, since
/// the held thread can't (the readiness pass that reaps tries every
/// pending request after its reap; runtime/streams.lsc, `readinessMain`).
/// The waiter gives up after 5 s and says so, and only then does the
/// program run the child that tells the test it may release the thread.
#[cfg(target_os = "linux")]
#[test]
fn a_sent_signal_pending_at_the_reap_wakes_a_task_already_waiting() {
    let source = "fn first[signals]() -> str:
  sig <= signals.next(timeout_ms: 5000)
  if sig is str: return sig
  if sig is TimedOutError: return \"timed out\"
  \"none\"

fn reaped[proc, stdio](script: str) -> int:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", script], terminal: true)
  if p is IoError: return -1
  code <= p.wait()
  if code is IoError: return -1
  code

fn main[proc, stdio, args, signals, task, log]() -> int in 0..255:
  signals.capture(\"int\")
  script = args.list().get(0) ?: \"exit 99\"
  hold = args.list().get(1) ?: \"exit 99\"
  waiter = task first()
  code <= reaped(script)
  print(f'after ${code}')
  got <= waiter
  print(\"signal \" + got)
  q <= proc.start(\"/bin/sh\", args: [\"-c\", hold])
  if q is IoError: return 2
  held <= q.wait()
  if held is IoError: return 2
  signals.stop()
  if code >= 0 and code <= 255: code else: 1
";
    let (dir, program) = native("held-wake", source);
    let (marker, go, holding, release) =
        (dir.join("ready"), dir.join("go"), dir.join("holding"), dir.join("release"));
    let script =
        format!(": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done; exit 4", marker.display(), go.display());
    let hold =
        format!(": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done", holding.display(), release.display());
    let out = run_acting(Command::new(&program), &[&script, &hold], move |pid| {
        await_file(&marker);
        let held = signal_thread::Held::hold(pid);
        kill("-INT", &pid.to_string());
        std::fs::write(&go, b"").unwrap();
        // The program has reaped the child and its waiter has answered.
        await_file(&holding);
        if let Some(held) = held {
            held.release();
        }
        std::fs::write(release, b"").unwrap();
    });
    assert_eq!(text(&out.stdout), "after 4\nsignal int\n", "{}", text(&out.stderr));
    assert_eq!(out.status.code(), Some(4), "{:?}", out.status);
}

/// Linux: a terminal child whose start fails also gives the actions back
/// (runtime/processes.lsc, on the starting task, not in a readiness pass):
/// a SIGINT sent before it and still pending there, the signal thread
/// held, becomes the event, and the task already waiting in
/// `signals.next()` gets it while the thread is still held. The test releases the thread only once the program has printed
/// the event, so a waiter left asleep times the run out.
#[cfg(target_os = "linux")]
#[test]
fn a_sent_signal_pending_at_a_failed_terminal_start_wakes_a_task_already_waiting() {
    let source = "fn first[signals]() -> str:
  sig <= signals.next()
  sig ?: \"none\"

fn marked[proc](mark: str) -> str:
  m <= proc.start(\"/bin/sh\", args: [\"-c\", mark])
  if m is IoError: return \"no mark\"
  w <= m.wait()
  if w is IoError: return \"no mark\"
  \"marked\"

fn tried[proc, stdio](missing: str) -> str:
  started <= proc.start(missing, args: [], terminal: true)
  if started is IoError: \"start failed\" else: \"started\"

fn main[proc, stdio, args, signals, task, log]() -> int in 0..255:
  signals.capture(\"int\")
  mark = args.list().get(0) ?: \"exit 99\"
  hold = args.list().get(1) ?: \"exit 99\"
  missing = args.list().get(2) ?: \"/nonexistent\"
  waiter = task first()
  m <= marked(mark)
  t <= tried(missing)
  print(t)
  got <= waiter
  print(m + \", signal \" + got)
  q <= proc.start(\"/bin/sh\", args: [\"-c\", hold])
  if q is IoError: return 2
  held <= q.wait()
  if held is IoError: return 2
  signals.stop()
  0
";
    let (dir, program) = native("failed-wake", source);
    let (marker, go, holding, release) =
        (dir.join("ready"), dir.join("go"), dir.join("holding"), dir.join("release"));
    let mark = format!(": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done", marker.display(), go.display());
    let hold =
        format!(": > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done", holding.display(), release.display());
    let missing = dir.join("missing").display().to_string();
    let out = run_acting(Command::new(&program), &[&mark, &hold, &missing], move |pid| {
        await_file(&marker);
        let held = signal_thread::Held::hold(pid);
        kill("-INT", &pid.to_string());
        std::fs::write(&go, b"").unwrap();
        // The start has failed and the waiter has answered.
        await_file(&holding);
        if let Some(held) = held {
            held.release();
        }
        std::fs::write(release, b"").unwrap();
    });
    assert_eq!(text(&out.stdout), "start failed\nmarked, signal int\n", "{}", text(&out.stderr));
    assert_eq!(out.status.code(), Some(0), "{:?}", out.status);
}

/// Linux: after `signals.stop()` during a terminal child, a SIGINT sent to
/// the program is ignored again until the reap, as without `signals`, even
/// though it asked with `signals.capture("int")`: the child exits with its
/// own code once released.
#[cfg(target_os = "linux")]
#[test]
fn a_sigint_sent_after_stop_during_a_terminal_child_is_ignored() {
    let source = "fn main[proc, stdio, args, signals, log]() -> int in 0..255:
  signals.capture(\"int\")
  script = args.list().get(0) ?: \"exit 99\"
  mark = args.list().get(1) ?: \"exit 99\"
  p <= proc.start(\"/bin/sh\", args: [\"-c\", script], terminal: true)
  if p is IoError: return 1
  signals.stop()
  q <= proc.start(\"/bin/sh\", args: [\"-c\", mark])
  if q is IoError: return 2
  marked <= q.wait()
  if marked is IoError: return 2
  code <= p.wait()
  if code is IoError: return 1
  print(f'after ${code}')
  if code >= 0 and code <= 255: code else: 1
";
    let (dir, program) = native("stopped", source);
    let (stopped, release) = (dir.join("stopped"), dir.join("release"));
    let script = format!("while [ ! -e '{}' ]; do sleep 0.05; done; exit 5", release.display());
    let mark = format!(": > '{}'", stopped.display());
    let out = run_acting(Command::new(&program), &[&script, &mark], move |pid| {
        await_file(&stopped);
        kill("-INT", &pid.to_string());
        // After the SIGINT has been sent and handled.
        std::thread::sleep(Duration::from_millis(500));
        std::fs::write(release, b"").unwrap();
    });
    assert_eq!(text(&out.stdout), "after 5\n", "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(out.status.code(), Some(5), "{:?}", out.status);
}

#[cfg(target_os = "linux")]
mod pty {
    use std::ffi::{c_char, c_int, c_ulong};

    unsafe extern "C" {
        pub fn posix_openpt(flags: c_int) -> c_int;
        pub fn grantpt(fd: c_int) -> c_int;
        pub fn unlockpt(fd: c_int) -> c_int;
        pub fn ptsname(fd: c_int) -> *const c_char;
        pub fn setsid() -> c_int;
        pub fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    }

    pub const O_RDWR: c_int = 2;
    pub const O_NOCTTY: c_int = 0o400;
    pub const TIOCSCTTY: c_ulong = 0x540E;
}

/// Linux: runs `cmd` with `scripts` as its arguments in a session of its
/// own whose controlling terminal is a fresh pty, on its stdin; stdout and
/// stderr are pipes. `act` gets the pid and the pty's master, where a
/// written ^C or ^\ is the kernel's SIGINT or SIGQUIT to the foreground
/// group, as a person's. Fails after 30 seconds, and then kills that whole
/// group.
#[cfg(target_os = "linux")]
fn run_on_pty(
    mut cmd: Command,
    scripts: &[&str],
    act: impl FnOnce(u32, &mut std::fs::File) + Send + 'static,
) -> Output {
    use std::os::fd::FromRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::process::CommandExt;
    // `ptsname` writes one static buffer.
    static NAMING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let fd = unsafe { pty::posix_openpt(pty::O_RDWR | pty::O_NOCTTY) };
    assert!(fd >= 0, "posix_openpt: {}", std::io::Error::last_os_error());
    let mut master = unsafe { std::fs::File::from_raw_fd(fd) };
    assert_eq!(unsafe { pty::grantpt(fd) }, 0, "grantpt");
    assert_eq!(unsafe { pty::unlockpt(fd) }, 0, "unlockpt");
    let name = {
        let _naming = NAMING.lock().unwrap();
        let name = unsafe { pty::ptsname(fd) };
        assert!(!name.is_null(), "ptsname");
        unsafe { std::ffi::CStr::from_ptr(name) }.to_str().unwrap().to_string()
    };
    let slave =
        std::fs::OpenOptions::new().read(true).write(true).custom_flags(pty::O_NOCTTY).open(&name).unwrap();
    cmd.args(scripts).stdin(Stdio::from(slave)).stdout(Stdio::piped()).stderr(Stdio::piped());
    at_defaults(&mut cmd);
    unsafe {
        cmd.pre_exec(|| {
            if pty::setsid() < 0 || pty::ioctl(0, pty::TIOCSCTTY, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let actor = std::thread::spawn(move || {
        act(pid, &mut master);
        master
    });
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    let out = match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").args(["-9", "--", &format!("-{pid}")]).status();
            panic!("took longer than 30 seconds");
        }
    };
    // The master stays open until the program has ended: its close would
    // hang up the session.
    drop(actor.join().unwrap());
    out
}

/// The typed-key program (tested natively on Linux): it asks for SIGINT
/// (`signals.capture("int")`, so the filter is in place), captures SIGQUIT
/// when its third argument is `quit`, runs `/bin/sh -c <its first
/// argument>` on its terminal, then its second argument as an ordinary
/// child, and waits for that; then, the terminal child still alive, it
/// looks for an event for up to 500 ms and prints what it found, sends
/// the child SIGHUP and prints its status.
#[cfg(target_os = "linux")]
const TYPED_SOURCE: &str = "fn main[proc, stdio, args, signals, log]() -> int in 0..255:
  signals.capture(\"int\")
  script = args.list().get(0) ?: \"exit 99\"
  hold = args.list().get(1) ?: \"exit 99\"
  quit = args.list().get(2) ?: \"\"
  if quit == \"quit\": signals.capture(\"quit\")
  p <= proc.start(\"/bin/sh\", args: [\"-c\", script], terminal: true)
  if p is IoError: return 1
  q <= proc.start(\"/bin/sh\", args: [\"-c\", hold])
  if q is IoError: return 2
  held <= q.wait()
  if held is IoError: return 2
  queued <= signals.next(timeout_ms: 500)
  if queued is IoError:
    print(\"none queued\")
  else:
    print(f'queued ${queued ?: \"stopped\"}')
  sent = proc.sendSignal(p, \"hup\")
  if sent is IoError: print(\"send: \" + sent.message)
  code <= p.wait()
  signals.stop()
  if code is IoError: return 1
  print(f'after ${code}')
  if code >= 0 and code <= 255: code else: 1
";

/// Linux: a real Ctrl-C, or Ctrl-\ under `signals.capture("quit")`, typed
/// on the program's controlling terminal while a terminal child lives, is
/// the child's alone and never a `signals.next()` event, though the
/// program takes the same signal from a process (above). The child traps
/// the key and stays alive while the program looks for an event, so the
/// reap cannot be what drops it; then SIGHUP ends the child (129).
#[cfg(target_os = "linux")]
#[test]
fn a_typed_ctrl_c_or_ctrl_backslash_during_a_terminal_child_is_the_childs_alone() {
    for (key, quit, label) in [(b"\x03", "", "^C"), (b"\x1c", "quit", "^\\")] {
        let (dir, program) = native("typed", TYPED_SOURCE);
        let (marker, trapped, typed) = (dir.join("ready"), dir.join("trapped"), dir.join("keyed"));
        let script = format!(
            "ulimit -c 0; trap \": > '{t}'\" INT QUIT; : > '{m}'; while :; do sleep 0.05; done",
            t = trapped.display(),
            m = marker.display()
        );
        // In the terminal's foreground group too, so it ignores the key.
        let hold = format!("trap '' INT QUIT; while [ ! -e '{}' ]; do sleep 0.05; done", typed.display());
        let out = run_on_pty(Command::new(&program), &[&script, &hold, quit], move |_, master| {
            await_file(&marker);
            master.write_all(key).unwrap();
            // The child has the key, and so had the program, at once.
            await_file(&trapped);
            std::fs::write(typed, b"").unwrap();
        });
        assert_eq!(text(&out.stdout), "none queued\nafter 129\n", "{label}: {}", text(&out.stderr));
        assert_eq!(out.status.code(), Some(129), "{label}: {:?}", out.status);
    }
}
