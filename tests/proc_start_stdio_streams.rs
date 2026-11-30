//! `proc.start(..., stdout: s, stderr: s)` for a Stream `s`, beside
//! `stdin: s`, and this program's own standard streams shared with
//! a child (docs/reference.md, "Processes", item 1.8). Asked for by a
//! gate tool's LightScript port: a try must
//! get the caller's own streams without `terminal: true`, which makes
//! this program ignore SIGINT while the child lives. On Linux, open(2)
//! of /dev/stdout reopens a pipe with a new open file description and
//! refuses a socket.
//!
//! 1. `stdin: stdio.input, stdout: stdio.output, stderr: stdio.error`:
//!    the child reads and writes this program's own descriptors, and this
//!    program goes on using them.
//! 2. Naming `stdio.output` changes no mode: here, with stdout a pipe of
//!    its own that nothing else made nonblocking, the child gets it
//!    blocking.
//! 3. Unlike `terminal:`, SIGINT is not ignored while the child lives.
//! 4. `stdout:` another child's `p.stdin` gives it away, as `stdin:` does;
//!    one Stream may be both `stdout:` and `stderr:`.
//! 5. The checker: a Stream needs no `fs.write`; a `String | Stream` is
//!    refused; `stdio.output` given to a child needs `stdio` whole, not
//!    its piece `stdio.output`, which only writes.
//! 6. macOS arm64 builds it; it is cross-built only here.
//! 7. Standard streams used before sharing stay nonblocking, for the
//!    child and for this program's later reads, also at two labels.
//! 8. `stdout:` and `stderr:` Streams through the `confine:`, `contain:`
//!    and `nice:` start exports.
//! 9. A later label refused after an earlier one reserved its Stream
//!    gives that Stream back.

#![cfg(unix)]

#[path = "support/child_stdin.rs"]
mod child_stdin;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::os::raw::c_int;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn signal(signal: c_int, handler: usize) -> usize;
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
        .join("proc_start_stdio_streams")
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

/// `source` as `dir/main`, a dev build, for `target` when one is given.
fn build(dir: &Path, source: &str, target: Option<&str>) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let mut args = vec!["build", "--dev"];
    if let Some(target) = target {
        args.extend(["--target", target]);
    }
    args.extend(["main.lsc", "-o", "main"]);
    let out = lsc(dir, &args);
    assert!(out.status.success(), "lsc build: {}\n{source}", text(&out.stderr));
    dir.join("main")
}

/// Runs the executable with piped input and output, resetting SIGHUP,
/// SIGINT, SIGQUIT, SIGPIPE and SIGTERM to their defaults; fails after 30
/// seconds. Its standard input gets `input`, then its end.
fn run(exe: &Path, input: &[u8]) -> Output {
    run_with(exe, input, false)
}

/// As `run`, but with `open` the standard input stays open after `input`,
/// with nothing more written, until the program exits: a read past
/// `input` waits rather than seeing the end.
fn run_with(exe: &Path, input: &[u8], open: bool) -> Output {
    let mut command = Command::new(exe);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    unsafe {
        command.pre_exec(|| {
            for number in [1, 2, 3, 13, 15] {
                signal(number, 0);
            }
            Ok(())
        });
    }
    let mut child = command.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    child_stdin::feed(&mut stdin, input);
    let kept = if open {
        Some(stdin)
    } else {
        drop(stdin);
        None
    };
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    let waited = receive.recv_timeout(Duration::from_secs(30));
    drop(kept);
    match waited {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 30 seconds");
        }
    }
}

/// The open file status flags (octal) of the first line of `stdout` that
/// starts with `label`, as `grep '^flags' /proc/<pid>/fdinfo/<fd>` prints
/// them after it.
#[cfg(target_os = "linux")]
fn flags_after(stdout: &str, label: &str) -> u32 {
    let line =
        stdout.lines().find(|l| l.starts_with(label)).unwrap_or_else(|| panic!("no {label}: {stdout}"));
    let octal = line.trim().rsplit(['\t', ' ', ':']).next().unwrap_or("");
    u32::from_str_radix(octal, 8).unwrap_or_else(|_| panic!("{stdout}"))
}

/// The child reads this program's standard input and writes its standard
/// output and error; then this program writes both itself, through the
/// same Streams, so it kept them.
const SHARED: &str = r#"
fn main[proc, stdio, log]():
  p <= proc.start("/bin/sh", args: ["-c", "read -r line; echo \"child $line\"; echo \"child err\" >&2"], stdin: stdio.input, stdout: stdio.output, stderr: stdio.error)
  if p is IoError:
    print(f'start failed: ${p.message}')
    return
  code <= p.wait()
  if code is IoError: return
  print(f'code ${code}')
  rest <= stdio.input.read(max: 64)
  if rest is Bytes: print(f'mine read ${rest.textLossy().length()}')
  if rest is IoError: print(f'read failed: ${rest.message}')
  wrote <= stdio.output.write("mine\n".bytes())
  if wrote is IoError: print(f'write failed: ${wrote.message}')
  _ <= stdio.error.write("mine err\n".bytes())
"#;

#[test]
fn a_child_shares_this_program_s_standard_streams() {
    let dir = fresh("shared");
    let exe = build(&dir, SHARED, None);
    // The shell's `read` takes one line, a byte at a time from a pipe; this
    // program then reads the rest itself: it kept its standard input.
    let out = run(&exe, b"hello\nsecond\n");
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), "child hello\ncode 0\nmine read 7\nmine\n");
    assert_eq!(text(&out.stderr), "child err\nmine err\n");
}

/// The child prints its standard output's file status flags.
#[cfg(target_os = "linux")]
#[test]
fn a_shared_standard_stream_is_blocking_for_the_child() {
    let dir = fresh("blocking");
    let exe = build(
        &dir,
        r#"
fn main[proc, stdio, log]():
  p <= proc.start("/bin/sh", args: ["-c", "grep '^flags' /proc/$$/fdinfo/1"], stdout: stdio.output)
  if p is IoError:
    print(f'start failed: ${p.message}')
    return
  _ <= p.wait()
"#,
        None,
    );
    let out = run(&exe, b"");
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let stdout = text(&out.stdout);
    let octal = stdout.trim().rsplit(['\t', ' ', ':']).next().unwrap_or("");
    let flags = u32::from_str_radix(octal, 8).unwrap_or_else(|_| panic!("{stdout}"));
    assert_eq!(flags & 0o4000, 0, "the child's standard output is nonblocking: {stdout}");
}

/// With stdin and stdout on separate blocking pipes, closing the used
/// stdin leaves the unused stdout blocking: a child given `stdio.output`
/// afterwards still gets it blocking.
#[cfg(target_os = "linux")]
#[test]
fn closing_a_used_standard_stream_leaves_an_unused_one_blocking() {
    let dir = fresh("closed-other");
    let exe = build(
        &dir,
        r#"
fn main[proc, stdio, log]():
  out = stdio.output
  inp = stdio.input
  _ <= inp.read(max: 1)
  now inp.close()
  p <= proc.start("/bin/sh", args: ["-c", "grep '^flags' /proc/$$/fdinfo/1"], stdout: out)
  if p is IoError:
    print(f'start failed: ${p.message}')
    return
  _ <= p.wait()
"#,
        None,
    );
    let out = run(&exe, b"x");
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let stdout = text(&out.stdout);
    let octal = stdout.trim().rsplit(['\t', ' ', ':']).next().unwrap_or("");
    let flags = u32::from_str_radix(octal, 8).unwrap_or_else(|_| panic!("{stdout}"));
    assert_eq!(flags & 0o4000, 0, "the child's standard output is nonblocking: {stdout}");
}

/// Standard streams this program used before sharing them keep the
/// nonblocking mode its handles record: the child gets descriptors 0, 1 and 2 nonblocking, with
/// `stdio.output` at both `stdout:` and `stderr:`, so the second label
/// shares the first's state; and afterwards this program's own read of
/// its still-open, empty standard input times out rather than blocking.
/// A start that made a shared stream blocking would fail both checks.
#[cfg(target_os = "linux")]
#[test]
fn a_used_standard_stream_stays_nonblocking_when_shared() {
    let dir = fresh("used-shared");
    let exe = build(
        &dir,
        r#"
fn main[proc, stdio, log]():
  first <= stdio.input.read(max: 1)
  if first is Bytes: print(f'first ${first.textLossy()}')
  wrote <= stdio.output.write("used\n".bytes())
  if wrote is IoError: print(f'write failed: ${wrote.message}')
  shown = "for fd in 0 1 2; do printf \"fd$fd \"; grep '^flags' /proc/$$/fdinfo/$fd; done"
  p <= proc.start("/bin/sh", args: ["-c", shown], stdin: stdio.input, stdout: stdio.output, stderr: stdio.output)
  if p is IoError:
    print(f'start failed: ${p.message}')
    return
  _ <= p.wait()
  later <= stdio.input.read(max: 1, timeout_ms: 300)
  if later is TimedOutError: print("later timed out")
  elif later is IoError: print(f'later failed: ${later.message}')
  elif later is Bytes: print(f'later read ${later.textLossy()}')
  else: print("later end")
"#,
        None,
    );
    let out = run_with(&exe, b"x", true);
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.starts_with("first x\nused\n"), "{stdout}");
    for fd in ["fd0", "fd1", "fd2"] {
        assert_ne!(flags_after(&stdout, fd) & 0o4000, 0, "the child's {fd} is blocking: {stdout}");
    }
    assert!(stdout.ends_with("later timed out\n"), "{stdout}");
}

/// A SIGINT sent to this program alone, while a child that shares its
/// streams lives, ends it, as it does with no child: unlike `terminal:`,
/// the streams alone ignore nothing.
#[test]
fn sharing_the_streams_ignores_no_sigint() {
    let dir = fresh("sigint");
    let exe = build(
        &dir,
        r#"
fn main[proc, stdio, log]():
  p <= proc.start("/bin/sh", args: ["-c", "echo started; sleep 3"], stdout: stdio.output, stderr: stdio.error)
  if p is IoError:
    print(f'start failed: ${p.message}')
    return
  _ <= p.wait()
  print("waited")
"#,
        None,
    );
    let mut command = Command::new(&exe);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    unsafe {
        command.pre_exec(|| {
            for number in [1, 2, 3, 13, 15] {
                signal(number, 0);
            }
            Ok(())
        });
    }
    let mut child = command.spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut first = [0u8; 8];
    std::io::Read::read_exact(&mut stdout, &mut first).unwrap();
    assert_eq!(&first, b"started\n");
    let sent = Command::new("kill").arg("-INT").arg(child.id().to_string()).status().unwrap();
    assert!(sent.success());
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "SIGINT did not end the program");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(status.signal(), Some(2), "{status:?}");
}

/// `stdout:` and `stderr:` another child's `p.stdin`. A start that fails
/// (a missing program) leaves the Stream this program's: it still writes
/// it. Then one Stream is given as both: `cat` reads the writer's lines,
/// then its end, and this program's `a.stdin` is closed, so a write of
/// it, and a start given it at `stdout:` or `stderr:`, fail with their
/// messages.
const GIVEN: &str = r#"
fn main[proc, log]():
  a <= proc.start("/bin/cat", args: [])
  if a is IoError: return
  missing <= proc.start("/no/such/program", args: [], stdout: a.stdin)
  if missing is IoError: print(missing.message)
  kept <= a.stdin.write("kept\n".bytes())
  print(kept is IoError)
  b <= proc.start("/bin/sh", args: ["-c", "echo out; echo err >&2"], stdout: a.stdin, stderr: a.stdin)
  if b is IoError:
    print(f'start failed: ${b.message}')
    return
  _ <= b.wait()
  late <= a.stdin.write("late\n".bytes())
  if late is IoError: print(late.message)
  again_out <= proc.start("/usr/bin/true", args: [], stdout: a.stdin)
  if again_out is IoError: print(again_out.message)
  again_err <= proc.start("/usr/bin/true", args: [], stderr: a.stdin)
  if again_err is IoError: print(again_err.message)
  let all = ""
  while true:
    read <= a.stdout.read(max: 64)
    if read is Bytes:
      now all = all + read.textLossy()
    else:
      break
  print(all)
  _ <= a.wait()
"#;

#[test]
fn stdout_and_stderr_give_away_another_child_s_stream() {
    let dir = fresh("given");
    let exe = build(&dir, GIVEN, None);
    let out = run(&exe, b"");
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let stdout = text(&out.stdout);
    let expected_head = [
        "proc.start \"/no/such/program\": not found",
        "false",
        "the stream was given to a child process",
        "proc.start \"/usr/bin/true\": stdout: the stream is closed, or given to another child already",
        "proc.start \"/usr/bin/true\": stderr: the stream is closed, or given to another child already",
    ];
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(&lines[..expected_head.len().min(lines.len())], &expected_head[..], "{stdout}");
    let relayed: Vec<&str> = lines[expected_head.len()..].iter().copied().filter(|l| !l.is_empty()).collect();
    let mut sorted = relayed.clone();
    sorted.sort();
    assert_eq!(sorted, ["err", "kept", "out"], "{stdout}");
    assert_eq!(relayed.first().copied(), Some("kept"), "{stdout}");
}

/// A later label refused after an earlier label reserved its Stream gives
/// that Stream back: with `a.stdin` already
/// given to a child, `stdin: d.stdout, stdout: a.stdin` reserves
/// `d.stdout`, then fails at `stdout:` with the closed-or-given message
/// and starts nothing; `d.stdout` is this program's again, so its read
/// gets `d`'s line.
const REFUSED_LATER: &str = r#"
fn main[proc, log]():
  a <= proc.start("/bin/cat", args: [])
  if a is IoError: return
  first <= proc.start("/usr/bin/true", args: [], stdout: a.stdin)
  if first is IoError:
    print(f'first failed: ${first.message}')
    return
  _ <= first.wait()
  d <= proc.start("/bin/sh", args: ["-c", "echo from-d"])
  if d is IoError: return
  b <= proc.start("/usr/bin/true", args: [], stdin: d.stdout, stdout: a.stdin)
  if b is IoError: print(b.message)
  else: print("started")
  line <= d.stdout.read(max: 64)
  if line is Bytes: print(f'read ${line.textLossy().trim()}')
  elif line is IoError: print(f'read failed: ${line.message}')
  else: print("read end")
  _ <= d.wait()
  _ <= a.wait()
"#;

#[test]
fn a_refused_later_label_gives_back_an_earlier_reserved_stream() {
    let dir = fresh("refused-later");
    let exe = build(&dir, REFUSED_LATER, None);
    let out = run(&exe, b"");
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "proc.start \"/usr/bin/true\": stdout: the stream is closed, or given to another child already\nread from-d\n"
    );
}

/// `stdout:` and `stderr:` Streams through each start export that takes
/// the Stream flags in its group word: `confine:` (`lsc_process_start_confined`), `contain: false`
/// (`lsc_process_start_contained`) and `nice: 19`, which needs no
/// privilege (`lsc_process_start_settings`). Each gives a `cat`'s `p.stdin` as both;
/// the child's two lines reach the `cat` and come back, so the child got
/// that pipe at descriptors 1 and 2. An export that dropped the flags
/// would take the Stream for a path and fail or write elsewhere.
const EXPORTS: &str = r#"
fn relayed[proc, log](label: str, a: Process, b: Process | IoError) -> null:
  if b is IoError:
    print(f'${label} start failed: ${b.message}')
    return null
  _ <= b.wait()
  let all = ""
  while true:
    read <= a.stdout.read(max: 64)
    if read is Bytes:
      now all = all + read.textLossy()
    else:
      break
  _ <= a.wait()
  print(f'${label}: ${all.replace("\n", "|")}')
  null

fn shown(label: str) -> List<str>:
  ["-c", f'echo ${label} out; echo ${label} err >&2']

fn main[proc, log]():
  grants = proc.grantsOf(["fs", "proc", "env"], best_effort: true)
  if grants is IoError:
    print("grants: " + grants.message)
    return
  a <= proc.start("/bin/cat", args: [])
  if a is IoError: return
  b <= proc.start("/bin/sh", args: shown("confined"), stdout: a.stdin, stderr: a.stdin, confine: grants)
  await relayed("confined", a, b)
  c <= proc.start("/bin/cat", args: [])
  if c is IoError: return
  d <= proc.start("/bin/sh", args: shown("contained"), stdout: c.stdin, stderr: c.stdin, contain: false)
  await relayed("contained", c, d)
  e <= proc.start("/bin/cat", args: [])
  if e is IoError: return
  f <= proc.start("/bin/sh", args: shown("settings"), stdout: e.stdin, stderr: e.stdin, nice: 19)
  await relayed("settings", e, f)
"#;

#[cfg(target_os = "linux")]
#[test]
fn stream_redirects_reach_the_confined_contained_and_settings_starts() {
    let dir = fresh("exports");
    let exe = build(&dir, EXPORTS, None);
    let out = run(&exe, b"");
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "confined: confined out|confined err|\ncontained: contained out|contained err|\nsettings: settings out|settings err|\n"
    );
}

/// A read waiting on a child's stdout when a start takes that stream
/// ends at once with the given-away error, never a wait on the descriptor
/// the start makes blocking. Then two starts compete for
/// one stream from two tasks: one gets it, the other fails with the
/// closed-or-given error and starts nothing. Last, a start that fails
/// gives the stream back: the read that was waiting has failed, and the
/// next read gets the child's line.
const RACES: &str = r#"
fn reader[log](s: Stream) -> str:
  r <= s.read(max: 64)
  if r is IoError: return r.message
  "read"

fn give[proc](s: Stream) -> Process | IoError:
  p <= proc.start("/bin/cat", args: [], stdin: s, stdout: "/dev/null")
  p

fn main[proc, clock, task, log]():
  a <= proc.start("/bin/sh", args: ["-c", "sleep 2; echo late"])
  if a is IoError: return
  waiting = task reader(a.stdout)
  await clock.sleepMs(200)
  began = clock.monoMs()
  b <= proc.start("/bin/cat", args: [], stdin: a.stdout, stdout: "/dev/null")
  ended <= waiting
  took = clock.monoMs() - began
  print(ended)
  print(took < 1000)
  if b is Process: _ <= b.wait()
  c <= proc.start("/bin/sh", args: ["-c", "echo hi"])
  if c is IoError: return
  first = task give(c.stdout)
  second = task give(c.stdout)
  x <= first
  y <= second
  let started = 0
  for r in [x, y]:
    if r is Process:
      now started = started + 1
      _ <= r.wait()
    else:
      print(r.message)
  print(f'started ${started}')
  now a.kill(force: true)
  _ <= a.wait()
  d <= proc.start("/bin/sh", args: ["-c", "sleep 1; echo later"])
  if d is IoError: return
  held = task reader(d.stdout)
  await clock.sleepMs(200)
  missing <= proc.start("/no/such/program", args: [], stdin: d.stdout)
  if missing is IoError: print(missing.message)
  gone <= held
  print(gone)
  back <= d.stdout.read(max: 64)
  if back is Bytes: print(back.textLossy().length())
  _ <= d.wait()
"#;

#[test]
fn a_reserved_stream_fails_its_waiting_read_and_goes_to_one_start() {
    let dir = fresh("races");
    let exe = build(&dir, RACES, None);
    let out = run(&exe, b"");
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "the stream was given to a child process\ntrue\nproc.start \"/bin/cat\": stdin: the stream is closed, or given to another child already\nstarted 1\n\
         proc.start \"/no/such/program\": not found\nthe stream was given to a child process\n6\n"
    );
}

/// `lsc check --dev` of `source`: whether it passed, and its standard
/// error.
fn check(name: &str, source: &str) -> (bool, String) {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["check", "--dev", "main.lsc"]);
    (out.status.success(), text(&out.stderr))
}

#[test]
fn the_checker_holds_stdout_and_stderr_streams() {
    let ok = "fn main[proc, stdio, log]():\n  p <= proc.start(\"/bin/true\", args: [], stdout: stdio.output, stderr: stdio.error)\n  if p is IoError: print(p.message)\n";
    let (passed, stderr) = check("stream-no-fs", ok);
    assert!(passed, "a Stream needs no fs.write:\n{stderr}");
    let union = "fn pick(s: Stream, x: int) -> str | Stream:\n  if x > 0: s else: \"out.txt\"\n\nfn main[proc, stdio, fs, log]():\n  p <= proc.start(\"/bin/true\", args: [], stdout: pick(stdio.output, 1))\n  if p is IoError: print(p.message)\n";
    let (passed, stderr) = check("union", union);
    assert!(!passed, "{stderr}");
    assert!(stderr.contains("`stdout:` takes exactly a `str` or a `Stream`"), "{stderr}");
    let union_err = union.replace("stdout: pick(", "stderr: pick(");
    let (passed, stderr) = check("union-err", &union_err);
    assert!(!passed, "{stderr}");
    assert!(stderr.contains("`stderr:` takes exactly a `str` or a `Stream`"), "{stderr}");
    // A wrong type at either label gets that label's help.
    for label in ["stdout", "stderr"] {
        let wrong = format!(
            "fn main[proc, log]():\n  p <= proc.start(\"/bin/true\", args: [], {label}: 3)\n  if p is IoError: print(p.message)\n"
        );
        let (passed, stderr) = check(&format!("int-{label}"), &wrong);
        assert!(!passed, "{stderr}");
        assert!(stderr.contains(&format!("`{label}:` takes a path to write")), "{stderr}");
    }
    let no_stdio = "fn main[proc, log]():\n  p <= proc.start(\"/bin/true\", args: [], stdout: stdio.output)\n  if p is IoError: print(p.message)\n";
    let (passed, stderr) = check("no-stdio", no_stdio);
    assert!(!passed, "{stderr}");
    assert!(stderr.contains("`stdio.output` needs `stdio`; `main` does not hold it"), "{stderr}");
    let path = "fn main[proc, log]():\n  p <= proc.start(\"/bin/true\", args: [], stderr: \"err.txt\")\n  if p is IoError: print(p.message)\n";
    let (passed, stderr) = check("path", path);
    assert!(!passed, "a path still needs fs.write:\n{stderr}");
    assert!(stderr.contains("fs.write"), "{stderr}");
}

#[test]
fn shared_streams_build_for_macos() {
    let dir = fresh("macos");
    build(&dir, SHARED, Some("arm64-macos"));
}

/// The host's target, for lsc2's stage 1, whose bare form builds for
/// x86_64 Linux unless told: the tests' shared word for it
/// (tests/support/lsc2_build.rs, `HOST_TARGET`).
use shared_lsc2::HOST_TARGET;

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
use patched_runtime::{Change, patched_lsc};

/// A `close()` in the instant a start holds the Stream, forced: right
/// after the take, the start closes the reserved Stream itself, under the
/// lock, as another task's `now s.close()` would.
const CLOSE_DURING_TAKE: Change = Change {
    file: "processes.lsc",
    old: "      files.offset(index.mul(4, wrap)).store(int32, taken.to(int32, wrap))\n",
    new: "      files.offset(index.mul(4, wrap)).store(int32, taken.to(int32, wrap))\n      if held.offset(index.mul(4, wrap)).load(int32) >= 0:\n        lock(guard())\n        closeLocked(rt.data(redirect))\n        unlock(guard())\n",
};

/// The close's mark taken out: a failed start then gives the closed
/// Stream back, open again (the bug it fixed).
const NO_CLOSE_MARK: Change = Change {
    file: "streams.lsc",
    old: "  if fd < 0 and handle.offset(4).load(int32) == given():\n    handle.offset(32).store(uint64, 1)\n    return\n",
    new: "",
};

/// The marked close's own release taken out: the Stream stays closed, but
/// its held descriptor leaks.
const NO_HELD_CLOSE: Change = Change {
    file: "processes.lsc",
    old: "    handle.offset(32).store(uint64, 0)\n    handle.offset(4).store(int32, kind)\n    unlock(guard())\n    systemClose(held)\n    return\n",
    new: "    handle.offset(32).store(uint64, 0)\n    handle.offset(4).store(int32, kind)\n    unlock(guard())\n    return\n",
};

/// A start of a missing program given a child's stdout, which the forced
/// close shuts while the start holds it: the start fails, and the Stream
/// stays closed, and this program holds fewer descriptors after than
/// before (the held one released). The child lives through both counts:
/// it ignores SIGPIPE, so its `echo` into a pipe whose reader the start
/// closed fails without ending it, and then it sleeps until killed; so
/// its own descriptors, such as its pidfd, stay as they were and only the
/// Stream's can change the count.
const CLOSED_DURING_TAKE: &str = r#"
fn main[proc, fs, log]():
  a <= proc.start("/bin/sh", args: ["-c", "trap '' PIPE; echo hi; exec sleep 60"])
  if a is IoError: return
  before <= fs.list("/proc/self/fd")
  missing <= proc.start("/no/such/program", args: [], stdin: a.stdout)
  if missing is IoError: print(missing.message)
  read <= a.stdout.read(max: 64)
  if read is IoError: print(f'read: ${read.message}')
  if read is Bytes: print(f'read ${read.length()} bytes')
  if read is null: print("read: end")
  after <= fs.list("/proc/self/fd")
  if before is List<str> and after is List<str>: print(f'released ${after.length() < before.length()}')
  now a.kill(force: true)
  _ <= a.wait()
"#;

fn closed_during_take(name: &str, changes: &[&Change]) -> String {
    let dir = fresh(name);
    let compiler = patched_lsc(&dir, changes);
    std::fs::write(dir.join("main.lsc"), CLOSED_DURING_TAKE).unwrap();
    let built = Command::new(&compiler)
        .args(["--dev", "--target", HOST_TARGET, "main.lsc", "-o", "main"])
        .current_dir(&dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let out = run(&dir.join("main"), b"");
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    text(&out.stdout)
}

/// A close while a start holds the Stream stands when the
/// start then fails: the Stream reads as closed, not given back open, and
/// its held descriptor is released. Each half of that is told apart from
/// its bug: without the close's mark the Stream comes back open, and
/// without the marked close's release the descriptor stays.
#[cfg(target_os = "linux")]
#[test]
fn a_close_during_a_failed_start_s_take_stands() {
    let out = closed_during_take("closed-take", &[&CLOSE_DURING_TAKE]);
    assert_eq!(
        out, "proc.start \"/no/such/program\": not found\nread: I/O failed\nreleased true\n",
        "the closed Stream came back"
    );
    let old = closed_during_take("closed-take-old", &[&CLOSE_DURING_TAKE, &NO_CLOSE_MARK]);
    assert_ne!(old, out, "without the close's mark the test does not tell the bug apart");
    let leak = closed_during_take("closed-take-leak", &[&CLOSE_DURING_TAKE, &NO_HELD_CLOSE]);
    assert_eq!(
        leak, "proc.start \"/no/such/program\": not found\nread: I/O failed\nreleased false\n",
        "without the marked close's release the test does not see the leak"
    );
}
