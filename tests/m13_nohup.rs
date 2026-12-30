//! A signal that a program starts with ignored, as `nohup` starts it with
//! SIGHUP, stays ignored: `signals` takes no event for it,
//! `signals.stop()` leaves it ignored, and a child that `proc` starts keeps
//! it ignored. SIGPIPE still takes its default action in a child. A
//! SIGINT and SIGQUIT started ignored, as a shell starts a background job,
//! stay ignored in a `terminal:` child, through a `signals.stop()` while it
//! lives, and in the program after its reap. On Linux, a
//! realtime signal started ignored stays ignored in a child `proc.output`
//! starts. SIGCHLD is the exception: a program started with it
//! ignored puts it back to its default, so it can still wait for its
//! children.

#![cfg(unix)]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader, Write};
use std::os::raw::c_int;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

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
    /// Builds `source` and starts it, under `nohup` when `nohup` is true.
    fn start(name: &str, source: &str, nohup: bool) -> Self {
        Self::start_ignoring(name, source, nohup, &[])
    }

    /// `start`, with each signal of `ignored` ignored from the program's
    /// start, as a shell starts a background job with SIGINT and SIGQUIT
    /// ignored. The program's one argument is a folder of its own.
    fn start_ignoring(name: &str, source: &str, nohup: bool, ignored: &'static [c_int]) -> Self {
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m13-nohup");
        std::fs::create_dir_all(&directory).unwrap();
        let executable = build(&directory, name, source);
        let own = directory.join(format!("{name}-files"));
        let _ = std::fs::remove_dir_all(&own);
        std::fs::create_dir_all(&own).unwrap();
        let mut command = if nohup {
            let mut command = Command::new("nohup");
            command.arg(&executable);
            command
        } else {
            Command::new(&executable)
        };
        command.arg(&own);
        // SIGHUP, SIGINT, SIGQUIT and SIGTERM start at their defaults
        // whatever this test runs under (a suite started with `nohup`
        // ignores SIGHUP), then each of `ignored` is ignored; `nohup` then
        // ignores SIGHUP itself.
        unsafe {
            command.pre_exec(move || {
                for number in [1, 2, 3, 15] {
                    signal(number, 0);
                }
                for &number in ignored {
                    signal(number, 1);
                }
                Ok(())
            });
        }
        // Neither stream is a terminal, so `nohup` redirects nothing.
        let mut child =
            command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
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
        self.lines.recv_timeout(Duration::from_secs(10)).expect("program did not print a line")
    }

    fn input(&mut self) {
        self.child.stdin.as_mut().unwrap().write_all(b"x").unwrap();
    }

    /// `nohup` execs the program, so the child's id is the program's.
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
        let deadline = Instant::now() + Duration::from_secs(10);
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
fn a_signal_started_ignored_gives_no_event() {
    let mut program = Program::start(
        "events",
        r#"
fn main[signals, log]():
  print("ready")
  value <= signals.next()
  print(value ?: "stopped")
"#,
        true,
    );
    assert_eq!(program.line(), "ready");
    program.signal("HUP");
    std::thread::sleep(Duration::from_millis(200));
    program.signal("TERM");
    assert_eq!(program.line(), "term");
    program.finish();
}

#[test]
fn stop_leaves_a_signal_started_ignored_ignored() {
    let mut program = Program::start(
        "stopped",
        r#"
fn main[signals, stdio, log]():
  signals.stop()
  print("ready")
  _ <= stdio.input.read(max: 1)
  print("alive")
"#,
        true,
    );
    assert_eq!(program.line(), "ready");
    program.signal("HUP");
    std::thread::sleep(Duration::from_millis(200));
    program.input();
    assert_eq!(program.line(), "alive");
    program.finish();
}

/// Each child prints `alive` after it sends itself the signal. The program
/// prints each child's status and the bytes of its standard output: 0 and
/// 6 for one that survived, 128 + the signal and 0 for one it ended.
const CHILDREN: &str = r#"
fn main[proc, signals, log]():
  hup <= proc.output("/bin/sh", args: ["-c", "kill -HUP $$; echo alive"], timeout_ms: 10000)
  if hup is IoError:
    print("hup failed")
    return
  pipe <= proc.output("/bin/sh", args: ["-c", "kill -PIPE $$; echo alive"], timeout_ms: 10000)
  if pipe is IoError:
    print("pipe failed")
    return
  print(f'${hup.status} ${hup.stdout.length()} ${pipe.status} ${pipe.stdout.length()}')
  signals.stop()
"#;

#[test]
fn a_child_keeps_a_signal_started_ignored_but_not_sigpipe() {
    let mut program = Program::start("children-nohup", CHILDREN, true);
    assert_eq!(program.line(), "0 6 141 0");
    program.finish();
}

#[test]
fn a_child_takes_the_default_for_a_signal_the_program_captures() {
    let mut program = Program::start("children", CHILDREN, false);
    assert_eq!(program.line(), "129 0 141 0");
    program.finish();
}

/// A `terminal:` child, started while the program has `signals`, waits for
/// the program's `signals.stop()`, then sends itself SIGINT and SIGQUIT and
/// prints `alive` if neither ended it. The program prints the child's
/// status, then `ready`, then `alive` once it reads a byte: the test sends
/// it SIGINT and SIGQUIT in between where it started with them ignored.
const TERMINAL_CHILD: &str = r#"
fn main[proc, signals, stdio, fs, args, log]():
  go = (args.list().get(0) ?: ".") + "/go"
  script = "while [ ! -e \"$0\" ]; do sleep 0.01; done; kill -INT $$; kill -QUIT $$; echo alive"
  started <= proc.start("/bin/sh", args: ["-c", script, go], terminal: true)
  if started is IoError:
    print("start failed: " + started.message)
    return
  signals.stop()
  wrote <= fs.writeText(go, "")
  if wrote is IoError:
    print("go failed: " + wrote.message)
    return
  code <= started.wait()
  if code is IoError:
    print("wait failed: " + code.message)
    return
  print(f'child ${code}')
  print("ready")
  _ <= stdio.input.read(max: 1)
  print("alive")
"#;

/// Started with SIGINT and SIGQUIT ignored, the program's
/// `terminal:` child keeps both ignored (`childDefaults` reads the saved
/// actions, `terminalSaved`, while a terminal child lives), through a
/// `signals.stop()` while it lives (`signalStop` leaves a kept-ignored
/// SIGINT and SIGQUIT alone), and after its reap the program still ignores
/// both.
#[test]
fn a_terminal_child_keeps_sigint_and_sigquit_started_ignored() {
    let mut program = Program::start_ignoring("terminal-ignored", TERMINAL_CHILD, false, &[2, 3]);
    assert_eq!(program.line(), "alive");
    assert_eq!(program.line(), "child 0");
    assert_eq!(program.line(), "ready");
    program.signal("INT");
    program.signal("QUIT");
    std::thread::sleep(Duration::from_millis(200));
    program.input();
    assert_eq!(program.line(), "alive");
    program.finish();
}

/// The control for the test above: started at the defaults, the same
/// `terminal:` child takes SIGINT's default, 128 + 2.
#[test]
fn a_terminal_child_takes_sigint_default_otherwise() {
    let mut program = Program::start_ignoring("terminal-default", TERMINAL_CHILD, false, &[]);
    assert_eq!(program.line(), "child 130");
    assert_eq!(program.line(), "ready");
    program.input();
    assert_eq!(program.line(), "alive");
    program.finish();
}

/// A child that sends itself realtime signal 40, then prints `alive`: the
/// program prints its status and the bytes of its standard output.
#[cfg(target_os = "linux")]
const REALTIME_CHILD: &str = r#"
fn main[proc, log]():
  got <= proc.output("/bin/sh", args: ["-c", "kill -40 $$; echo alive"], timeout_ms: 10000)
  if got is IoError:
    print("realtime failed: " + got.message)
    return
  print(f'${got.status} ${got.stdout.length()}')
"#;

/// A realtime signal (Linux, 34 to 64) the program started
/// with ignored stays ignored in a child `proc.output` starts, as SIGHUP does
/// under `nohup`; at its default it ends the child, 128 + 40.
#[cfg(target_os = "linux")]
#[test]
fn a_child_keeps_a_realtime_signal_started_ignored() {
    let mut ignored = Program::start_ignoring("realtime-ignored", REALTIME_CHILD, false, &[40]);
    assert_eq!(ignored.line(), "0 6");
    ignored.finish();
    let mut default = Program::start_ignoring("realtime-default", REALTIME_CHILD, false, &[]);
    assert_eq!(default.line(), "168 0");
    default.finish();
}

/// A child that sleeps 1 s and exits 3: the program prints its status, or
/// the error, and whether the call took the child's whole second.
#[cfg(target_os = "linux")]
const SLEEPING_CHILD: &str = r#"
fn main[proc, clock, log]():
  start = clock.monoMs()
  got <= proc.output("/bin/sh", args: ["-c", "sleep 1; exit 3"], timeout_ms: 10000)
  waited = clock.monoMs() - start >= 1000
  if got is IoError:
    print(f'failed: ${got.message}, waited ${waited}')
    return
  print(f'${got.status}, waited ${waited}')
"#;

/// Started with SIGCHLD (17) ignored, as Linux keeps it across execve, the
/// program still gets its child's status: the runtime puts SIGCHLD back to
/// its default at start (runtime/tasks.lsc, `defaultChildSignal`). Left
/// ignored, the kernel would reap the child itself, so the wait would last
/// until the child ended and then fail (ECHILD), and `proc.output` would
/// give an error after the child's second. The same program started at the
/// defaults is the control.
#[cfg(target_os = "linux")]
#[test]
fn a_program_started_with_sigchld_ignored_still_gets_its_childs_status() {
    let mut ignored = Program::start_ignoring("sigchld-ignored", SLEEPING_CHILD, false, &[17]);
    assert_eq!(ignored.line(), "3, waited true");
    ignored.finish();
    let mut default = Program::start_ignoring("sigchld-default", SLEEPING_CHILD, false, &[]);
    assert_eq!(default.line(), "3, waited true");
    default.finish();
}
