//! `proc.start(..., pty: proc.Pty(rows: r, cols: c))`: the child runs in a
//! new session whose controlling terminal is a new pseudo-terminal, its
//! slave the child's descriptors 0, 1 and 2, and `p.pty` the master, one
//! Stream for both directions (a CLI's
//! pain point: a test or a supervisor that
//! has no terminal of its own needs one to press Ctrl-C at a child).
//!
//! 1. A child that doesn't trap SIGINT (`sh -c 'echo ready; exec sleep
//!    30'`) ends by SIGINT (130) once the program writes the terminal's
//!    INTR byte, `0x03`, to the master: the kernel's line discipline
//!    sends the signal to the foreground group, which is the child's
//!    (mutants: no TIOCSCTTY, so the byte sends no signal; no setsid, so
//!    TIOCSCTTY fails and the start does). The program, in another
//!    session, captures `"int"` and its `signals.next(timeout_ms: 500)`
//!    sees none. The master then reads to `null`, the end (Linux's read
//!    gives EIO there; mutant: EIO not read as the end).
//! 2. A child that traps SIGINT prints `got-int` and exits 7.
//! 3. `stty size` prints the size given, and after `p.resizePty` the new
//!    one (mutant: the resize not applied); `[ -t 0 ] && [ -t 1 ] && [ -t
//!    2 ]` holds; `p.stdin`, `p.stdout` and `p.stderr` are closed Streams
//!    (a write fails, a read is the end at once). Without `pty:`, `p.pty`
//!    is a closed Stream and `p.resizePty` an `UnsupportedError`; a size
//!    out of 1..65535 is an `InvalidError`.
//! 4. This change adds no pty grant to the OS sandbox. Under the
//!    sandbox (`proc.start(confine:)`, as `lsc run
//!    --os-sandbox` starts a program) with `proc` and `log`
//!    only, Landlock refuses the open of /dev/ptmx for writing, since
//!    nothing grants `fs.write`; grants that allow that open still
//!    refuse the terminal at TIOCGPTPEER's open, which Landlock checks as
//!    /dev/pts/<n> (measured on a PR build host, Linux 7.0, Landlock ABI 8):
//!    `pty:` fails at start with a `SandboxError` that says so, and strace
//!    shows the program created no child before it said so. The test then checks that a piped child cannot open the
//!    harness's own terminal, `/dev/pts/<m>` (mutant: a
//!    `/dev/pts` rule). Unconfined, the same program starts its pty child,
//!    and the piped child opens that terminal, so the checks can tell. Under
//!    grants of the whole filesystem (`fs,proc,log`) the same program starts
//!    its pty child, and its piped child, whose grants are whole too, opens
//!    that terminal.
//!
//! 4a. A `pty:` child itself under `confine:`, and under `contain:`
//!    (where this user can write a cgroup), gets its size and its
//!    Ctrl-C. Its own `confine:` never refuses its
//!    terminal: this program opens the terminal before the child exists.
//!
//! 4h. A `pty:` child confined with `proc` and `log` only, and no
//!    fallback (`best_effort: false`), gets its size and can open its own
//!    terminal again by the path `tty` gives (the stdio rules,
//!    runtime/sandbox.lsc `stdioRule`), but cannot open the harness's
//!    terminal; unconfined, the same child opens both, so the check can
//!    tell (mutant: a stdio rule that covers /dev/pts).
//!
//! 4b. `p?.pty` on a `Process | null` reads the terminal, not stderr;
//!    once `p.pty` is given to another child,
//!    `p.resizePty` is the given-stream `ClosedError`.
//!
//! 4c. A `resizePty` of a module's or a type's own takes its labels by
//!    its own parameters, and `p.resizePty` refuses them out of order.
//!
//! 4d. `p.killGroup(force: true)` ends a pty child that ignores TERM;
//!    closing `p.pty` hangs up the terminal (the child's SIGHUP, status
//!    129); `p.resizePty` once `p.pty` is closed is a `ClosedError`.
//!
//! 5. The checker: `pty:` takes a `proc.Pty`, and refuses `terminal:`,
//!    `stdin:`, `stdout:`, `stderr:`, `append:`, `session:`, `group:` and
//!    `detach:` beside it; a misnamed `pseudoTerminal:` says to write `pty:`; node
//!    refuses `pty:`, `p.pty` and `p.resizePty` by name.
//!
//! 4e. `proc?.start(..., pty: p)` in a function that holds `proc?` gets
//!    its terminal, a written `pty: null` there pipes, and `pty: 24` is
//!    a compile error on an optional call as on a plain one.
//!
//! 4f. A resize beside a start on another task that takes `p.pty` as
//!    `stdin:` and gives it back is sized or the given-stream
//!    `ClosedError`, never `UnsupportedError`.
//!
//! 4g. `p.groupSize()` counts a pty child's group (it leads one, as with
//!    `session: true`) and reads 0 once the group is gone.
//!
//! 6. macOS arm64 builds a program that uses them; tests 1 to 3, 4b, 4d,
//!    4e and 4g run on macOS too.
#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[allow(dead_code)]
#[path = "support/strace_tool.rs"]
mod strace_tool;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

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
        .join("proc_pty")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built with `lsc build --dev` (and `extra` flags) into `dir`.
fn built(dir: &Path, source: &str, extra: &[&str]) -> Result<PathBuf, String> {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let mut args = vec!["build", "--dev"];
    args.extend_from_slice(extra);
    args.extend_from_slice(&[src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    let out = lsc(&args);
    if out.status.success() { Ok(exe) } else { Err(text(&out.stderr)) }
}

/// `lsc check` of `source` in `dir`, with `extra` flags.
fn checked(dir: &Path, source: &str, extra: &[&str]) -> Output {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let mut args = vec!["check"];
    args.extend_from_slice(extra);
    args.push(src.to_str().unwrap());
    lsc(&args)
}

/// `command`'s output, with no standard input, or a failure after 60
/// seconds, which kills it first. Its pty children are in sessions of
/// their own; each test's child ends by itself or by its terminal's
/// hangup when the program ends.
fn bounded(mut command: Command) -> Output {
    let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(60)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").args(["-9", "--", &pid.to_string()]).status();
            panic!("took longer than 60 seconds");
        }
    }
}

/// The reading helpers every program here shares: `upTo` reads `s` until
/// what it read holds `want`, or the end, an error or 20 s without a
/// byte; `rest` reads to the end and says how it stopped.
const HELPERS: &str = r#"
fn upTo[proc](s: Stream, want: str) -> str:
  let all = ""
  while not all.contains(want):
    read <= s.read(max: 256, timeout_ms: 20000)
    if read is Bytes:
      now all = all + read.textLossy()
    else:
      return all
  all

fn rest[proc](s: Stream) -> str:
  let all = ""
  while true:
    read <= s.read(max: 256, timeout_ms: 20000)
    if read is Bytes:
      now all = all + read.textLossy()
    elif read is IoError:
      return all + f'<error ${read.message}>'
    else:
      return all + "<end>"
  all
"#;

/// Starts `/bin/sh -c <its first argument>` on a 24 by 80 pty, reads the
/// master to `ready`, writes `0x03`, looks for a SIGINT of its own for
/// 500 ms, reads the master to its end and prints how that went and the
/// child's status.
const INTERRUPT: &str = r#"
fn main[proc, args, signals, log]() -> int in 0..255:
  signals.capture("int")
  script = args.list().get(0) ?: "exit 99"
  p <= proc.start("/bin/sh", args: ["-c", script], pty: proc.Pty(rows: 24, cols: 80))
  if p is IoError:
    print("start: " + p.message)
    return 1
  seen <= upTo(p.pty, "ready")
  print(f'ready ${seen.contains("ready")}')
  wrote <= p.pty.write(Bytes([0x03]))
  if wrote is IoError: print("write: " + wrote.message)
  queued <= signals.next(timeout_ms: 500)
  if queued is IoError:
    print("none queued")
  else:
    print(f'queued ${queued ?: "stopped"}')
  tail <= rest(p.pty)
  got = tail.contains("got-int")
  ended = tail.endsWith("<end>")
  print(f'got-int ${got}, ended ${ended}')
  if not ended: print("tail: " + tail)
  code <= p.wait()
  signals.stop()
  if code is IoError:
    print("wait: " + code.message)
    return 1
  print(f'status ${code}')
  0
"#;

fn interrupt(name: &str, script: &str) -> (String, Duration) {
    let dir = fresh(name);
    let program = built(&dir, &format!("{HELPERS}{INTERRUPT}"), &[]).unwrap();
    let start = Instant::now();
    let mut command = Command::new(&program);
    command.arg(script);
    let out = bounded(command);
    let took = start.elapsed();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    (text(&out.stdout), took)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn ctrl_c_written_to_the_master_ends_a_child_that_does_not_trap_it() {
    let (said, took) = interrupt("plain", "echo ready; exec sleep 30");
    assert_eq!(said, "ready true\nnone queued\ngot-int false, ended true\nstatus 130\n");
    assert!(took < Duration::from_secs(20), "the child outlived its Ctrl-C: {took:?}");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn ctrl_c_written_to_the_master_reaches_a_child_that_traps_it() {
    let (said, took) =
        interrupt("trapped", "trap 'echo got-int; exit 7' INT; echo ready; while :; do sleep 0.1; done");
    assert_eq!(said, "ready true\nnone queued\ngot-int true, ended true\nstatus 7\n");
    assert!(took < Duration::from_secs(20), "{took:?}");
}

/// `stty size` before and after `p.resizePty(rows: 50, cols: 132)`, the
/// child's three descriptors checked as terminals, and the closed
/// standard Streams; then a child without `pty:`.
const SIZES: &str = r#"
fn main[proc, log]() -> int in 0..255:
  script = "stty size; [ -t 0 ] && [ -t 1 ] && [ -t 2 ] && echo all-tty; echo ready; read line; stty size; echo done"
  p <= proc.start("/bin/sh", args: ["-c", script], pty: proc.Pty(rows: 24, cols: 80))
  if p is IoError:
    print("start: " + p.message)
    return 1
  first <= upTo(p.pty, "ready")
  print(f'first 24x80 ${first.contains("24 80")}, all-tty ${first.contains("all-tty")}')
  resized = now p.resizePty(rows: 50, cols: 132)
  if resized is IoError: print("resize: " + resized.message)
  wrote <= p.pty.write("go\n".bytes())
  if wrote is IoError: print("write: " + wrote.message)
  second <= upTo(p.pty, "done")
  print(f'second 50x132 ${second.contains("50 132")}')
  bad = now p.resizePty(rows: 0, cols: 80)
  if bad is IoError: print(f'rows 0: invalid ${bad is InvalidError}')
  put <= p.stdin.write("x".bytes())
  print(f'stdin write fails ${put is IoError}')
  out <= p.stdout.read(max: 1)
  print(f'stdout read ends ${out is null}')
  err <= p.stderr.read(max: 1)
  print(f'stderr read ends ${err is null}')
  tail <= rest(p.pty)
  print(f'ended ${tail.endsWith("<end>")}')
  code <= p.wait()
  if code is IoError: return 1
  print(f'status ${code}')
  q <= proc.start("/usr/bin/env", args: ["true"])
  if q is IoError:
    print("start without pty: " + q.message)
    return 1
  none = now q.resizePty(rows: 24, cols: 80)
  if none is IoError: print(f'no pty: unsupported ${none is UnsupportedError}: ${none.message}')
  master <= q.pty.read(max: 1)
  print(f'no pty: p.pty read ends ${master is null}')
  _ <= q.wait()
  0
"#;

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn resize_pty_changes_the_size_and_the_standard_streams_are_closed() {
    let dir = fresh("sizes");
    let program = built(&dir, &format!("{HELPERS}{SIZES}"), &[]).unwrap();
    let out = bounded(Command::new(&program));
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "first 24x80 true, all-tty true\n\
         second 50x132 true\n\
         rows 0: invalid true\n\
         stdin write fails true\n\
         stdout read ends true\n\
         stderr read ends true\n\
         ended true\n\
         status 0\n\
         no pty: unsupported true: the child was started without `pty:`, so it has no terminal to resize\n\
         no pty: p.pty read ends true\n"
    );
}

#[cfg(target_os = "linux")]
mod pty {
    use std::ffi::{c_char, c_int};

    unsafe extern "C" {
        pub fn posix_openpt(flags: c_int) -> c_int;
        pub fn grantpt(fd: c_int) -> c_int;
        pub fn unlockpt(fd: c_int) -> c_int;
        pub fn ptsname(fd: c_int) -> *const c_char;
    }

    pub const O_RDWR: c_int = 2;
    pub const O_NOCTTY: c_int = 0o400;
    pub const O_CLOEXEC: c_int = 0o2000000;
}

/// A terminal the harness holds: its master, and its slave's path.
#[cfg(target_os = "linux")]
fn harness_terminal() -> (std::fs::File, String) {
    use std::os::fd::FromRawFd;
    let fd = unsafe { pty::posix_openpt(pty::O_RDWR | pty::O_NOCTTY | pty::O_CLOEXEC) };
    assert!(fd >= 0, "posix_openpt: {}", std::io::Error::last_os_error());
    let master = unsafe { std::fs::File::from_raw_fd(fd) };
    assert_eq!(unsafe { pty::grantpt(fd) }, 0, "grantpt");
    assert_eq!(unsafe { pty::unlockpt(fd) }, 0, "unlockpt");
    // `ptsname` writes one static buffer; this test is its only caller.
    let name = unsafe { pty::ptsname(fd) };
    assert!(!name.is_null(), "ptsname");
    let name = unsafe { std::ffi::CStr::from_ptr(name) }.to_str().unwrap().to_string();
    (master, name)
}

/// Its first argument an existing terminal's path: it tries `pty:`, then
/// has a piped child open that terminal for reading and writing, under
/// the same OS rules as itself (the launcher's: `proc` and `log` alone in
/// the refusal test, or `fs`, `proc` and `log` in the whole-filesystem
/// test).
const ISOLATION: &str = r#"
fn main[proc, args, log]():
  existing = args.list().get(0) ?: ""
  p <= proc.start("/bin/sh", args: ["-c", "echo started"], pty: proc.Pty(rows: 24, cols: 80))
  if p is IoError:
    sandbox = p is SandboxError
    print(f'pty: sandbox ${sandbox}: ${p.message}')
  else:
    print("pty: started")
    _ <= rest(p.pty)
    _ <= p.wait()
  // A subshell: a redirect that fails on `:`, a special built-in, would
  // end a POSIX shell before its `else`.
  script = f'if (true 3<>"${existing}") 2>/dev/null; then echo child: opened; else echo child: refused; fi'
  q <= proc.start("/bin/sh", args: ["-c", script])
  if q is IoError:
    print("child: " + q.message)
    return
  said <= rest(q.stdout)
  print(said)
  _ <= q.wait()
"#;

/// The launcher: starts its second argument, with the rest as arguments,
/// under the OS rules for its first, the capabilities comma-separated, as
/// tests/os_sandbox.rs's `LAUNCHER` does (without its warnings and
/// folders).
const LAUNCHER: &str = r#"
fn main[proc, args, env, stdio, log]() -> int in 0..255 | IoError:
  words = args.list()
  spec = words.get(0) ?: ""
  mut names: List<str> = []
  for name in spec.split(","):
    if name != "": now names.push(name)
  grants = proc.grantsOf(names, best_effort: false)!
  program = words.get(1) ?: ""
  rest = words.slice(2, words.length()) ?: []
  started <= proc.start(program, args: rest, inherit: true, terminal: true, confine: grants)
  child = started!
  code <= child.wait()
  status = code!
  if status >= 0 and status <= 255: return status
  1
"#;

/// Whether this kernel has the Landlock and seccomp the sandbox needs.
#[cfg(target_os = "linux")]
fn sandbox_here(dir: &Path) -> bool {
    let probe = "fn main[proc, log]() -> null | IoError:\n  grants = proc.grantsOf([\"fs\"], best_effort: true)!\n  for warning in proc.sandboxWarnings(grants):\n    _ <= log.out(warning)\n  null\n";
    let probe_dir = dir.join("probe");
    std::fs::create_dir_all(&probe_dir).unwrap();
    let probe = built(&probe_dir, probe, &[]).unwrap();
    let out = Command::new(&probe).output().unwrap();
    let missing: Vec<String> =
        text(&out.stdout).lines().filter(|w| !w.contains("(EXDEV)")).map(str::to_string).collect();
    if !missing.is_empty() {
        eprintln!("skipped: no sandbox here: {missing:?}");
        return false;
    }
    true
}

/// The calls every thread and child made from the moment `program` was
/// executed, in the order strace saw them, from `strace -f`'s one file at
/// `path`, each without its leading pid. One file, not `-ff`'s one per
/// thread: the refusal's line is printed by whichever thread ran the
/// start's task.
#[cfg(target_os = "linux")]
fn trace_of(path: &Path, program: &Path) -> Vec<String> {
    let wanted = format!("execve(\"{}\"", program.display());
    let calls = std::fs::read_to_string(path).unwrap();
    let lines: Vec<String> = calls
        .lines()
        .map(|l| l.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start().to_string())
        .collect();
    let start = lines
        .iter()
        .position(|l| l.starts_with(&wanted))
        .unwrap_or_else(|| panic!("no trace ran {}:\n{calls}", program.display()));
    lines[start..].to_vec()
}

/// Whether a traced line makes a process (a fork, a vfork, or a clone or
/// clone3 without CLONE_THREAD, which makes a thread).
fn makes_a_process(line: &str) -> bool {
    let call = ["fork(", "vfork(", "clone(", "clone3("].iter().any(|c| line.starts_with(c));
    call && !line.contains("CLONE_THREAD")
}

/// `ISOLATION` and `LAUNCHER`, each built in a folder of its own in
/// `dir`: the program, then the launcher.
#[cfg(target_os = "linux")]
fn isolation_and_launcher(dir: &Path) -> (PathBuf, PathBuf) {
    let isolation_dir = dir.join("isolation");
    std::fs::create_dir_all(&isolation_dir).unwrap();
    let program = built(&isolation_dir, &format!("{HELPERS}{ISOLATION}"), &[]).unwrap();
    let launcher_dir = dir.join("launcher");
    std::fs::create_dir_all(&launcher_dir).unwrap();
    let launcher = built(&launcher_dir, LAUNCHER, &[]).unwrap();
    (program, launcher)
}

#[cfg(target_os = "linux")]
#[test]
fn under_the_os_sandbox_pty_fails_before_any_child_and_no_existing_terminal_opens() {
    let dir = fresh("sandbox");
    if !sandbox_here(&dir) {
        return;
    }
    let (_master, existing) = harness_terminal();
    let (program, launcher) = isolation_and_launcher(&dir);

    // Unconfined, each step works, so the confined refusals below are
    // the sandbox's.
    let mut free = Command::new(&program);
    free.arg(&existing);
    let out = bounded(free);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), "pty: started\nchild: opened\n<end>\n");

    let mut confined = Command::new(&launcher);
    confined.args(["proc,log", program.to_str().unwrap(), &existing]);
    let out = bounded(confined);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "pty: sandbox true: proc.start \"/bin/sh\": pty: the new terminal was refused (the OS sandbox grants no terminal; else a policy of this host)\n\
         child: refused\n<end>\n"
    );

    // No child before the refusal: the program's own trace makes no
    // process before it writes the refusal's line.
    let Some(strace) = strace_tool::usable(&["-f", "-qq"], "to see that a refused pty: makes no child")
    else {
        eprintln!("skipped the trace: no strace");
        return;
    };
    let traces = dir.join("traces");
    std::fs::create_dir_all(&traces).unwrap();
    let mut traced = Command::new(strace);
    traced
        .args(["-f", "-qq", "-s", "200", "-e", "trace=process,write", "-o"])
        .arg(traces.join("t"))
        .arg(&launcher)
        .args(["proc,log", program.to_str().unwrap(), &existing]);
    let out = bounded(traced);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let calls = trace_of(&traces.join("t"), &program);
    let refusal = calls
        .iter()
        .position(|l| l.contains("pty: the new terminal was refused"))
        .unwrap_or_else(|| panic!("the refusal's write:\n{}", calls.join("\n")));
    let early: Vec<&String> = calls.iter().take(refusal).filter(|l| makes_a_process(l)).collect();
    assert!(early.is_empty(), "a process before the refusal: {early:?}");
    let later = calls.iter().skip(refusal).filter(|l| makes_a_process(l)).count();
    assert!(later >= 1, "the trace saw no process at all, not even the piped child:\n{}", calls.join("\n"));
}

/// The docs' "grants of the whole filesystem allow it"
/// (docs/reference.md, "Processes", item 1.11.4). Under `fs`, `proc` and
/// `log`, with no fallback, the program's `pty:` starts its child, and
/// its piped child, whose grants are whole too, opens the harness's
/// terminal: `fs` leaves file access whole but for lsc's own folder,
/// which /dev/ptmx and /dev/pts are not in.
#[cfg(target_os = "linux")]
#[test]
fn under_the_os_sandbox_whole_filesystem_grants_allow_pty() {
    let dir = fresh("whole");
    if !sandbox_here(&dir) {
        return;
    }
    let (_master, existing) = harness_terminal();
    let (program, launcher) = isolation_and_launcher(&dir);
    let mut whole = Command::new(&launcher);
    whole.args(["fs,proc,log", program.to_str().unwrap(), existing.as_str()]);
    let out = bounded(whole);
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), "pty: started\nchild: opened\n<end>\n");
}

#[test]
fn the_checker_takes_a_pty_and_refuses_the_labels_it_replaces() {
    let dir = fresh("checker");
    let start = |labels: &str| {
        format!(
            "fn main[proc, stdio]():\n  p <= proc.start(\"/bin/true\", args: [], {labels})\n  if p is Process: _ <= p.wait()\n"
        )
    };
    let wrong = checked(&dir, &start("pty: 24"), &[]);
    assert!(!wrong.status.success(), "pty: 24 compiled");
    assert!(text(&wrong.stderr).contains("`pty:` takes a `proc.Pty`"), "{}", text(&wrong.stderr));

    for other in [
        "terminal: true",
        "stdin: \"/dev/null\"",
        "stdout: \"out.txt\"",
        "stderr: \"err.txt\"",
        "append: true",
        "session: true",
        "group: true",
        "detach: true",
    ] {
        let label = other.split(':').next().unwrap();
        let refused = checked(&dir, &start(&format!("pty: proc.Pty(rows: 24, cols: 80), {other}")), &[]);
        let said = text(&refused.stderr);
        assert!(!refused.status.success(), "pty: with {other} compiled");
        assert!(
            said.contains(&format!("`proc.start` with `pty:` cannot also take `{label}:`")),
            "{other}: {said}"
        );
    }

    let taken = checked(&dir, &start("pty: proc.Pty(rows: 24, cols: 80), nice: 5, tied: true"), &[]);
    assert!(taken.status.success(), "{}", text(&taken.stderr));
    let omitted = checked(&dir, &start("pty: null, terminal: true"), &[]);
    assert!(omitted.status.success(), "pty: null refused terminal: {}", text(&omitted.stderr));

    let misnamed = checked(&dir, &start("pseudoTerminal: proc.Pty(rows: 24, cols: 80)"), &[]);
    let said = text(&misnamed.stderr);
    assert!(!misnamed.status.success(), "pseudoTerminal: compiled");
    assert!(said.contains("write `pty: proc.Pty(rows: 24, cols: 80)`"), "{said}");

    let range = checked(&dir, &start("pty: proc.Pty(rows: 0, cols: 80)"), &[]);
    assert!(!range.status.success(), "rows: 0 compiled");

    let node = checked(&dir, &start("pty: proc.Pty(rows: 24, cols: 80)"), &["--target", "node"]);
    let said = text(&node.stderr);
    assert!(!node.status.success(), "node took pty:");
    assert!(said.contains("`pty:` is native only"), "{said}");
    assert!(said.contains("node has no pseudo-terminal without a native module"), "{said}");

    let resize = checked(
        &dir,
        "fn main[proc]():\n  p <= proc.start(\"/bin/true\", args: [])\n  if p is Process:\n    r = now p.resizePty(rows: 24, cols: 80)\n    if r is IoError: return\n    _ <= p.wait()\n",
        &["--target", "node"],
    );
    let said = text(&resize.stderr);
    assert!(!resize.status.success(), "node took p.resizePty");
    assert!(said.contains("`p.resizePty` is native only"), "{said}");

    // `p.pty` too, by name, never "not yet".
    let field = checked(
        &dir,
        "fn main[proc]():\n  p <= proc.start(\"/bin/true\", args: [])\n  if p is Process:\n    s = p.pty\n    _ <= s.read(max: 1)\n    _ <= p.wait()\n",
        &["--target", "node"],
    );
    let said = text(&field.stderr);
    assert!(!field.status.success(), "node took p.pty");
    assert!(said.contains("`p.pty` is native only"), "{said}");
    assert!(!said.contains("not yet"), "{said}");

    let plain = checked(&dir, &start("pty: null"), &["--target", "node"]);
    assert!(plain.status.success(), "node refused pty: null: {}", text(&plain.stderr));
}

/// `p?.pty` on a `Process | null`, then `p.pty`
/// given to another child as its `stdin:` and `p.resizePty` after it.
const OPTIONAL_GIVEN: &str = r#"
fn main[proc, log]() -> int in 0..255:
  p <= proc.start("/bin/sh", args: ["-c", "echo ready-opt; exec sleep 30"], pty: proc.Pty(rows: 24, cols: 80))
  if p is IoError:
    print("start: " + p.message)
    return 1
  let maybe: Process | null = p
  master = maybe?.pty
  if master is Stream:
    seen <= upTo(master, "ready-opt")
    print(f'p?.pty reads the terminal ${seen.contains("ready-opt")}')
  else:
    print("p?.pty null")
  q <= proc.start("/bin/cat", args: [], stdin: p.pty)
  if q is IoError:
    print("give: " + q.message)
    return 1
  given = now p.resizePty(rows: 30, cols: 90)
  if given is IoError: print(f'given: closed ${given is ClosedError}: ${given.message}')
  now q.kill(force: true)
  _ <= q.wait()
  now p.kill(force: true)
  _ <= p.wait()
  0
"#;

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn optional_pty_reads_the_terminal_and_a_given_master_resizes_as_given() {
    let dir = fresh("optional");
    let program = built(&dir, &format!("{HELPERS}{OPTIONAL_GIVEN}"), &[]).unwrap();
    let out = bounded(Command::new(&program));
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "p?.pty reads the terminal true\n\
         given: closed true: the stream was given to a child process\n"
    );
}

/// `now s.closeWrite()` on what is no socket, native: a child's pty
/// master has no write half to close (the no-write-half `ClosedError`),
/// and once the master, or a child's pipe, is given to another child
/// (`stdin:`), it is the given-stream `ClosedError`.
const CLOSE_WRITE: &str = r#"
fn shown(r: null | IoError) -> str:
  if r:
    | is null: "null"
    | is ClosedError: "ClosedError: " + r.message
    | else: "IoError: " + r.message

fn main[proc, log]() -> int in 0..255:
  p <= proc.start("/bin/sh", args: ["-c", "echo ready-cw; exec sleep 30"], pty: proc.Pty(rows: 24, cols: 80))
  if p is IoError:
    print("start: " + p.message)
    return 1
  seen <= upTo(p.pty, "ready-cw")
  print(f'ready ${seen.contains("ready-cw")}')
  m = now p.pty.closeWrite()
  print("pty closeWrite: " + shown(m))
  q <= proc.start("/bin/cat", args: [], stdin: p.pty)
  if q is IoError:
    print("give: " + q.message)
    return 1
  g = now p.pty.closeWrite()
  print("given pty closeWrite: " + shown(g))
  c <= proc.start("/bin/cat", args: [])
  if c is IoError:
    print("cat: " + c.message)
    return 1
  r <= proc.start("/bin/cat", args: [], stdin: c.stdout)
  if r is IoError:
    print("give pipe: " + r.message)
    return 1
  h = now c.stdout.closeWrite()
  print("given pipe closeWrite: " + shown(h))
  now c.kill(force: true)
  _ <= c.wait()
  now r.kill(force: true)
  _ <= r.wait()
  now q.kill(force: true)
  _ <= q.wait()
  now p.kill(force: true)
  _ <= p.wait()
  0
"#;

#[test]
fn close_write_on_a_pty_master_and_on_a_given_stream_is_a_closed_error() {
    let dir = fresh("close-write");
    let program = built(&dir, &format!("{HELPERS}{CLOSE_WRITE}"), &[]).unwrap();
    let out = bounded(Command::new(&program));
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "ready true\n\
         pty closeWrite: ClosedError: the stream has no write half to close: it is no socket\n\
         given pty closeWrite: ClosedError: the stream was given to a child process\n\
         given pipe closeWrite: ClosedError: the stream was given to a child process\n"
    );
}

/// A `pty:` child under `confine:` or `contain:` (`LABEL`), with `GRANTS`
/// before it: its size, and its Ctrl-C.
const UNDER: &str = r#"
fn main[proc, log]() -> int in 0..255:
GRANTS
  p <= proc.start("/bin/sh", args: ["-c", "stty size; echo ready; exec sleep 30"], pty: proc.Pty(rows: 33, cols: 99), LABEL)
  if p is IoError:
    print("start: " + p.message)
    return 1
  seen <= upTo(p.pty, "ready")
  print(f'size ${seen.contains("33 99")}')
  wrote <= p.pty.write(Bytes([0x03]))
  if wrote is IoError: print("write: " + wrote.message)
  tail <= rest(p.pty)
  print(f'ended ${tail.endsWith("<end>")}')
  code <= p.wait()
  if code is IoError:
    print("wait: " + code.message)
    return 1
  print(f'status ${code}')
  0
"#;

const CONFINE_GRANTS: &str = "  grants = proc.grantsOf([\"fs\", \"proc\"], best_effort: true)\n  if grants is IoError:\n    print(\"grants: \" + grants.message)\n    return 1";

fn under(name: &str, grants: &str, label: &str) -> Output {
    let dir = fresh(name);
    let source = UNDER.replace("GRANTS", grants).replace("LABEL", label);
    let program = built(&dir, &format!("{HELPERS}{source}"), &[]).unwrap();
    bounded(Command::new(&program))
}

#[cfg(target_os = "linux")]
#[test]
fn a_confined_pty_child_gets_its_size_and_its_ctrl_c() {
    let out = under("confined", CONFINE_GRANTS, "confine: grants");
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), "size true\nended true\nstatus 130\n");
}

#[cfg(target_os = "linux")]
#[test]
fn a_contained_pty_child_gets_its_size_and_its_ctrl_c() {
    let out = under("contained", "  _ = 0", "contain: true");
    let said = text(&out.stdout);
    if said.starts_with("start: ") && said.contains("contain:") {
        let required = std::env::var_os("LSC_REQUIRE_CGROUP").is_some_and(|v| v == "1");
        assert!(!required, "contain: refused, and LSC_REQUIRE_CGROUP=1 is set: {said}");
        eprintln!("passes without running: {said}contain: needs a cgroup v2 this user can write");
        return;
    }
    assert!(out.status.success(), "{:?}: {}{}", out.status, said, text(&out.stderr));
    assert_eq!(said, "size true\nended true\nstatus 130\n");
}

/// A `pty:` child under narrow grants, `proc` and `log` only,
/// with no fallback (`best_effort: false`), or, with `free` as the first
/// argument, under none. The child prints its size, then tries to open
/// two terminals for reading and writing: its own, by the path `tty`
/// gives, and the harness's, the second argument. Each open runs in a
/// subshell, as `ISOLATION`'s does: a redirect that fails on a special
/// built-in would end the shell.
const NARROW: &str = r#"
fn verdict(said: str, name: str) -> str:
  if said.contains(name + ": opened"): return "opened"
  if said.contains(name + ": refused"): return "refused"
  "missing"

fn told[proc](started: Process | IoError) -> int in 0..255:
  if started is IoError:
    print("start: " + started.message)
    return 1
  said <= upTo(started.pty, "checked")
  print(f'size ${said.contains("33 99")}, own ${verdict(said, "own")}, other ${verdict(said, "other")}')
  tail <= rest(started.pty)
  print(f'ended ${tail.endsWith("<end>")}')
  code <= started.wait()
  if code is IoError:
    print("wait: " + code.message)
    return 1
  print(f'status ${code}')
  0

fn main[proc, args, log]() -> int in 0..255:
  words = args.list()
  mode = words.get(0) ?: ""
  existing = words.get(1) ?: ""
  script = "stty size; own=$(tty); if (true 3<>\"$own\") 2>/dev/null; then echo own: opened; else echo own: refused; fi; if (true 3<>\"$1\") 2>/dev/null; then echo other: opened; else echo other: refused; fi; echo checked"
  shell = ["-c", script, "sh", existing]
  if mode == "free":
    free <= proc.start("/bin/sh", args: shell, pty: proc.Pty(rows: 33, cols: 99))
    freed <= told(free)
    return freed
  grants = proc.grantsOf(["proc", "log"], best_effort: false)
  if grants is IoError:
    print("grants: " + grants.message)
    return 1
  confined <= proc.start("/bin/sh", args: shell, pty: proc.Pty(rows: 33, cols: 99), confine: grants)
  result <= told(confined)
  result
"#;

/// What a narrowly confined `pty:` child can reach. The
/// child's own `confine:` never refuses its terminal, which this program
/// opens before the child exists; the stdio rules let the child open that
/// terminal again by its path; and no rule reaches another terminal.
/// Unconfined, the same child opens both terminals, so the refusal is the
/// sandbox's (mutant: a stdio rule on /dev/pts as a whole, which
/// `under_the_os_sandbox_*`, whose children have no terminal, misses).
#[cfg(target_os = "linux")]
#[test]
fn a_narrowly_confined_pty_child_opens_its_own_terminal_and_no_other() {
    let dir = fresh("narrow");
    if !sandbox_here(&dir) {
        return;
    }
    let (_master, existing) = harness_terminal();
    let program = built(&dir, &format!("{HELPERS}{NARROW}"), &[]).unwrap();

    let mut free = Command::new(&program);
    free.args(["free", existing.as_str()]);
    let out = bounded(free);
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), "size true, own opened, other opened\nended true\nstatus 0\n");

    let mut confined = Command::new(&program);
    confined.args(["confined", existing.as_str()]);
    let out = bounded(confined);
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), "size true, own opened, other refused\nended true\nstatus 0\n");
}

/// `p.killGroup(force: true)` ends a pty child that
/// ignores TERM (its group is the Process's); closing `p.pty` hangs up
/// the terminal, so a child that sleeps gets SIGHUP (status 129) at
/// once; and `p.resizePty` once `p.pty` is closed is a `ClosedError`.
/// Each wait has a 10 s timeout, after which the child is killed, so a
/// missed signal shows as `timed out`, not as a hang.
const HANGUP_AND_GROUP: &str = r#"
fn ended[proc](p: Process) -> str:
  code <= p.wait(timeout_ms: 10000)
  if code is IoError:
    now p.kill(force: true)
    _ <= p.wait()
    return code.message
  f'status ${code}'

fn main[proc, log]() -> int in 0..255:
  g <= proc.start("/bin/sh", args: ["-c", "trap '' TERM; echo ready; exec sleep 30"], pty: proc.Pty(rows: 24, cols: 80))
  if g is IoError:
    print("start: " + g.message)
    return 1
  seen <= upTo(g.pty, "ready")
  print(f'group ready ${seen.contains("ready")}')
  now g.killGroup(force: true)
  grouped <= ended(g)
  print("killGroup: " + grouped)
  h <= proc.start("/bin/sh", args: ["-c", "echo ready; exec sleep 30"], pty: proc.Pty(rows: 24, cols: 80))
  if h is IoError:
    print("start: " + h.message)
    return 1
  seen2 <= upTo(h.pty, "ready")
  print(f'hangup ready ${seen2.contains("ready")}')
  now h.pty.close()
  resized = now h.resizePty(rows: 30, cols: 90)
  if resized is IoError: print(f'resize after close: closed ${resized is ClosedError}')
  hung <= ended(h)
  print("close p.pty: " + hung)
  0
"#;

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn kill_group_reaches_a_pty_child_and_closing_the_master_hangs_it_up() {
    let dir = fresh("hangup");
    let program = built(&dir, &format!("{HELPERS}{HANGUP_AND_GROUP}"), &[]).unwrap();
    let start = Instant::now();
    let out = bounded(Command::new(&program));
    let took = start.elapsed();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "group ready true\nkillGroup: status 137\nhangup ready true\n\
         resize after close: closed true\nclose p.pty: status 129\n"
    );
    assert!(took < Duration::from_secs(20), "{took:?}");
}

/// `proc?.start(..., pty: p)`, an optional call in a
/// function that holds `proc?`, gets its terminal where `proc` is present
/// and starts nothing where it is absent; a written `pty: null` there is a
/// piped child.
const OPTIONAL_CAPABILITY: &str = r#"
fn startOn[proc?, log](label: str) -> int in 0..255:
  p <= proc?.start("/bin/sh", args: ["-c", "stty size; echo ready"], pty: proc.Pty(rows: 21, cols: 70))
  if p is IoError:
    print(label + ": start: " + p.message)
    return 1
  if p is null:
    print(label + ": absent")
    return 0
  q <= proc?.start("/bin/sh", args: ["-c", "echo piped"], pty: null)
  if q is IoError:
    print(label + ": null start: " + q.message)
    return 1
  if q is null: return 1
  if proc != null:
    seen <= upTo(p.pty, "ready")
    print(f'${label}: size ${seen.contains("21 70")}')
    _ <= p.wait()
    out <= rest(q.stdout)
    print(f'${label}: null pty pipes ${out.contains("piped")}')
    _ <= q.wait()
  0

fn main[proc, log]() -> int in 0..255:
  first <= startOn("present")
  second <= startOn[log]("absent")
  if first != 0: return first
  second
"#;

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn an_optional_proc_start_takes_a_pty_and_refuses_an_int() {
    let dir = fresh("optional-capability");
    let program = built(&dir, &format!("{HELPERS}{OPTIONAL_CAPABILITY}"), &[]).unwrap();
    let out = bounded(Command::new(&program));
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), "present: size true\npresent: null pty pipes true\nabsent: absent\n");
    // An int is no `proc.Pty`, on an optional call as on a plain one.
    for call in ["proc?.start", "proc.start"] {
        let holds = if call == "proc?.start" { "proc?" } else { "proc" };
        let source = format!(
            "fn main[{holds}]():\n  p <= {call}(\"/bin/sh\", args: [\"-c\", \"true\"], pty: 24)\n  _ = p\n"
        );
        let checked = checked(&fresh("optional-int"), &source, &[]);
        let said = text(&checked.stderr);
        assert!(!checked.status.success(), "{call}(pty: 24) was taken: {said}");
        assert!(said.contains("pty") || said.contains("Pty"), "{call}(pty: 24): {said}");
    }
}

/// One task resizes `p.pty`
/// while another starts children that take it as `stdin:` and give it
/// back when their program is not found. Each resize either sizes the
/// terminal or is the given-stream `ClosedError`, never "started without
/// `pty:`" from a kind read midway. The window this closes is a few
/// instructions wide, so the test can pass by luck without the lock; it
/// pins the outcome, and the runtime's single hold of the lock is what
/// makes it certain.
const RESIZE_RACE: &str = r#"
fn resizer[proc](p: Process, rounds: int) -> str:
  let bad = ""
  let sized = 0
  let i = 0
  while i < rounds:
    r = now p.resizePty(rows: 24, cols: 80)
    if r is IoError:
      if not (r is ClosedError and r.message.contains("given to a child")): now bad = r.message
    else:
      now sized = sized + 1
    now i = i + 1
  if bad != "": return "bad: " + bad
  f'sized some ${sized > 0}'

fn giver[proc](p: Process, rounds: int) -> int:
  let refused = 0
  let i = 0
  while i < rounds:
    q <= proc.start("/nonexistent/lsc-pty-race", args: [], stdin: p.pty)
    if q is IoError: now refused = refused + 1
    now i = i + 1
  refused

fn main[proc, task, log]() -> int in 0..255:
  p <= proc.start("/bin/sh", args: ["-c", "echo ready; exec sleep 30"], pty: proc.Pty(rows: 24, cols: 80))
  if p is IoError:
    print("start: " + p.message)
    return 1
  seen <= upTo(p.pty, "ready")
  print(f'ready ${seen.contains("ready")}')
  a = task resizer(p, 20000)
  b = task giver(p, 400)
  said <= a
  refused <= b
  print(said)
  print(f'refused all ${refused == 400}')
  now p.kill(force: true)
  _ <= p.wait()
  0
"#;

#[cfg(target_os = "linux")]
#[test]
fn a_resize_beside_a_start_that_takes_the_master_is_sized_or_given() {
    let dir = fresh("resize-race");
    let program = built(&dir, &format!("{HELPERS}{RESIZE_RACE}"), &[]).unwrap();
    let out = bounded(Command::new(&program));
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), "ready true\nsized some true\nrefused all true\n");
}

/// The parser keeps `resizePty`'s labels as
/// written, so a module's function and a type's method of that name
/// take them by their own parameters (`cols:` first here), and
/// `p.resizePty` refuses them out of order.
#[test]
fn another_resize_pty_takes_its_own_labels() {
    let dir = fresh("module");
    std::fs::create_dir_all(dir.join("m")).unwrap();
    std::fs::write(dir.join("m").join("m.lsc"), "pub fn resizePty(cols: int, rows: int) -> int:\n  cols\n")
        .unwrap();
    let program =
        built(&dir, "import m\n\nfn main():\n  print(m.resizePty(rows: 24, cols: 80))\n", &[]).unwrap();
    let out = bounded(Command::new(&program));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), "80\n", "the module's resizePty got Process' order");

    let dir = fresh("method");
    let program = built(
        &dir,
        "struct Win:\n  n: int\n\n  fn resizePty(self, cols: int, rows: int) -> int:\n    if self.n > 0: return rows\n    cols\n\nfn main():\n  w = Win(n: 0)\n  print(w.resizePty(rows: 24, cols: 80))\n",
        &[],
    )
    .unwrap();
    let out = bounded(Command::new(&program));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), "80\n", "the type's resizePty got Process' order");

    let dir = fresh("order");
    let swapped = checked(
        &dir,
        "fn main[proc]() -> null | IoError:\n  s <= proc.start(\"/bin/true\", args: [], pty: proc.Pty(rows: 24, cols: 80))\n  p = s!\n  now p.resizePty(cols: 90, rows: 30)!\n  null\n",
        &[],
    );
    let said = text(&swapped.stderr);
    assert!(!swapped.status.success(), "p.resizePty(cols:, rows:) compiled");
    assert!(said.contains("`rows:` first, then `cols:`"), "{said}");
    let plain = checked(
        &dir,
        "fn main[proc]() -> null | IoError:\n  s <= proc.start(\"/bin/true\", args: [], pty: proc.Pty(rows: 24, cols: 80))\n  p = s!\n  now p.resizePty(rows: 30, cols: 90)!\n  now p.resizePty(30, 90)!\n  _ <= p.wait()\n  null\n",
        &[],
    );
    assert!(plain.status.success(), "{}", text(&plain.stderr));
}

#[test]
fn a_pty_program_builds_for_macos() {
    let dir = fresh("macos");
    built(&dir, &format!("{HELPERS}{SIZES}"), &["--target", "arm64-macos"]).unwrap();
    built(&dir, &format!("{HELPERS}{INTERRUPT}"), &["--target", "arm64-macos"]).unwrap();
}

/// `p.groupSize()` on a pty child: the
/// child leads a group the program holds, so it counts its running
/// member, then 0 once `killGroup(force: true)` has ended it and
/// `p.wait()` has returned, never `UnsupportedError`.
const GROUP_SIZE: &str = r#"
fn shown(size: int | IoError) -> str:
  if size is IoError: return "error " + size.message
  if size >= 1: return "at least 1"
  f'${size}'

fn main[proc, clock, log]() -> int in 0..255:
  p <= proc.start("/bin/sh", args: ["-c", "echo ready; exec sleep 30"], pty: proc.Pty(rows: 24, cols: 80))
  if p is IoError:
    print("start: " + p.message)
    return 1
  seen <= upTo(p.pty, "ready")
  print(f'ready ${seen.contains("ready")}')
  running <= p.groupSize()
  print("running: " + shown(running))
  now p.killGroup(force: true)
  code <= p.wait()
  if code is IoError: return 1
  print(f'status ${code}')
  let after = "never 0"
  let tries = 0
  while tries < 1000:
    size <= p.groupSize()
    now after = shown(size)
    if after == "0" or size is IoError: break
    await clock.sleepMs(10)
    now tries = tries + 1
  print("ended: " + after)
  0
"#;

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn group_size_counts_a_pty_childs_group() {
    let dir = fresh("group-size");
    // The PR hosts mount /proc with `hidepid=invisible` under the PR sandbox, where
    // `groupSize` refuses to count (tests/proc_group_size.rs test 5). On
    // Linux the test-hooked build reads the hidepid rule's texts from a
    // folder (LSC_TEST_HIDEPID_DIR) whose /proc hides nothing, so the count
    // runs on every host; the members are this user's own processes, which
    // the real scan still sees.
    let mut command;
    if cfg!(target_os = "linux") {
        let program = built(&dir, &format!("{HELPERS}{GROUP_SIZE}"), &["--test-clock-hook"]).unwrap();
        let folder = dir.join("shows-all");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("mountinfo"), "22 1 0:21 / /proc rw - proc proc rw\n").unwrap();
        std::fs::write(folder.join("status"), "Gid:\t1\t1\t1\t1\nGroups:\t\n").unwrap();
        std::fs::write(folder.join("gid_map"), "         0          0 4294967295\n").unwrap();
        command = Command::new(&program);
        command.env("LSC_TEST_HIDEPID_DIR", &folder);
    } else {
        let program = built(&dir, &format!("{HELPERS}{GROUP_SIZE}"), &[]).unwrap();
        command = Command::new(&program);
    }
    let out = bounded(command);
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), "ready true\nrunning: at least 1\nstatus 137\nended: 0\n");
}

/// `resizePty` is a built-in method that wins
/// over your own or an imported `resizePty(p: Process, ...)`, and the error
/// says to write the plain call, which `lsc fix` writes (`own-resize-pty`): no earlier lsc had the method, so every such call
/// reached yours.
#[test]
fn resize_pty_beside_your_own_function_says_so() {
    let call = "fn main[proc]() -> null | IoError:\n  s <= proc.start(\"/bin/true\", args: [], pty: proc.Pty(rows: 24, cols: 80))\n  p = s!\n  now p.resizePty(rows: 30, cols: 90)!\n  null\n";
    let yours = "write `resizePty(p, ...)`; `lsc fix` writes it so";
    let dir = fresh("own");
    let own = checked(
        &dir,
        &format!("fn resizePty(p: Process, rows: int, cols: int) -> null:\n  null\n\n{call}"),
        &["--dev"],
    );
    let said = text(&own.stderr);
    assert!(!own.status.success(), "p.resizePty() beside an own resizePty compiled:\n{said}");
    assert!(said.contains("is `Process`'s built-in method `resizePty`"), "{said}");
    assert!(said.contains(yours), "{said}");
    let dir = fresh("imported");
    std::fs::create_dir_all(dir.join("m")).unwrap();
    std::fs::write(
        dir.join("m").join("m.lsc"),
        "pub fn resizePty(p: Process, rows: int, cols: int) -> null:\n  null\n",
    )
    .unwrap();
    let imported = checked(&dir, &format!("import m.{{resizePty}}\n\n{call}"), &["--dev"]);
    let said = text(&imported.stderr);
    assert!(!imported.status.success(), "p.resizePty() beside an imported resizePty compiled:\n{said}");
    assert!(said.contains(yours), "{said}");
}

/// Beside the program's own or imported `resizePty` of a
/// `Process`, whatever its labels, their order or its defaults,
/// `p.resizePty(...)` is the error that says `lsc fix` writes the plain
/// call; `lsc fix`'s `own-resize-pty` writes it, and the program then
/// checks. Each program compiles on main, where the call reached the
/// program's function: it starts its child without `pty:`.
#[test]
fn lsc_fix_writes_the_plain_call_beside_your_own_resize_pty() {
    // A call that reached the program's own function was never a `now`
    // call: its first parameter can't be `mut` (a `Process` is no struct).
    let shapes: [(&str, &str, &str); 4] = [
        ("rows-cols", "rows: int, cols: int", "rows: 30, cols: 90"),
        ("other-labels", "height: int, width: int", "height: 30, width: 90"),
        ("reordered", "cols: int, rows: int", "rows: 30, cols: 90"),
        ("default", "rows: int, cols: int = 80", "rows: 30"),
    ];
    for (shape, params, args) in shapes {
        let call = format!(
            "fn main[proc]() -> null | IoError:\n  s <= proc.start(\"/bin/true\", args: [])\n  p = s!\n  p.resizePty({args})!\n  null\n"
        );
        let own_fn = format!("fn resizePty(p: Process, {params}) -> null | IoError:\n  null\n");
        let cases: [(&str, String, Option<String>); 2] = [
            ("own", format!("{own_fn}\n{call}"), None),
            ("imported", format!("import m.{{resizePty}}\n\n{call}"), Some(format!("pub {own_fn}"))),
        ];
        for (place, source, module) in cases {
            let name = format!("{shape}-{place}");
            let dir = fresh(&format!("fix-resize-{name}"));
            if let Some(m) = module {
                std::fs::create_dir_all(dir.join("m")).unwrap();
                std::fs::write(dir.join("m").join("m.lsc"), m).unwrap();
            }
            let src = dir.join("main.lsc");
            std::fs::write(&src, &source).unwrap();
            let before = lsc(&["check", "--dev", src.to_str().unwrap()]);
            let said = text(&before.stderr);
            assert!(!before.status.success(), "{name}: p.resizePty() beside your own compiled");
            assert!(said.contains("`lsc fix` writes it so"), "{name}: {said}");
            let fix = lsc(&["fix", src.to_str().unwrap()]);
            let said = format!("{}{}", text(&fix.stdout), text(&fix.stderr));
            assert!(fix.status.success(), "{name}: lsc fix failed:\n{said}");
            assert!(said.contains("own-resize-pty"), "{name}: {said}");
            let fixed = std::fs::read_to_string(&src).unwrap();
            assert!(fixed.contains(&format!("resizePty(p, {args})")), "{name}: {fixed}");
            assert!(!fixed.contains(".resizePty("), "{name}: {fixed}");
            let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
            assert!(
                out.status.success(),
                "{name}: the fixed program fails its check:\n{}",
                text(&out.stderr)
            );
        }
    }
}
