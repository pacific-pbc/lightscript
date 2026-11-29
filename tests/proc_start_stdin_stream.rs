//! `proc.start(..., stdin: other.stdout)` (the proc library's start settings): `stdin:`
//! takes a path or a Stream. A Stream, such as another child's standard
//! output, becomes the new child's descriptor 0 itself, so the two
//! children are joined by the one pipe with no copy through this program,
//! as a shell's `a | b` is.
//!
//! 1. A pipeline: `printf` into `wc -l`, and 1 MiB from `head -c` into
//!    `wc -c`, each through the first child's pipe, read back from the
//!    second's output; the second child's descriptor 0 is that pipe,
//!    blocking (it reads to the end, as `wc` needs).
//! 2. Given away: this program's `first.stdout` then gives a
//!    `ClosedError`, "the stream was given to a child process", on read,
//!    write and `peer()`; a second start given it gives a `ClosedError`
//!    and starts nothing.
//! 3. A start that fails (a missing program) leaves the stream as it was:
//!    its `peer()` is a pipe's `UnsupportedError` again, and this program
//!    reads the first child's output itself (a read that was waiting as
//!    the start took it would have failed;
//!    tests/proc_start_stdio_streams.rs shows that).
//! 4. The checker: a Stream needs no `fs.read`, a path still does;
//!    `stdin:` of another type, or a `str | Stream`, is a compile error
//!    with help; node refuses `stdin:` by name, as before.
//! 5. The Stream is reserved for the start as one step: a read waiting on
//!    it fails at once with the given-away error, two starts racing for
//!    it start one child, and a start that fails gives it back.
//! 6. This program's own standard streams are shared with the child, not
//!    given (this drops an earlier refusal; its
//!    tests/proc_start_stdio_streams.rs tests the sharing).
//! 7. A start whose later redirect fails gives the Stream back, readable
//!    here; a `str | Stream` narrowed with `is` takes either form.
//! 8. A `close()` while a start holds the Stream wins: when that start
//!    fails, the Stream stays closed.
//! 9. A child given a Stream `stdin:` without `group:` leads no process
//!    group of its own: its `killGroup()` signals nothing (in item 1's
//!    program).
//!
//! Items 1 to 3 and 5 to 9 run on Linux and macOS; every program also
//! builds for arm64 macOS on any host (`the_pipeline_builds_for_macos`).
#![cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code, unused_imports))]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_start_stdin_stream")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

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

/// `program`, which fails after 60 seconds.
fn run(program: &Path) -> Output {
    run_in(program, None, None)
}

/// `program`, run in folder `dir` (else this test's own) with `input` on
/// its standard input (else none), in a process group of its own. After
/// 60 seconds the whole group, the program and every child it started,
/// gets SIGKILL and the test fails.
fn run_in(program: &Path, dir: Option<&Path>, input: Option<&[u8]>) -> Output {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new(program);
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    let stdin = if input.is_some() { Stdio::piped() } else { Stdio::null() };
    cmd.stdin(stdin).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
    let mut child = cmd.spawn().unwrap();
    if let Some(bytes) = input {
        use std::io::Write;
        let mut pipe = child.stdin.take().unwrap();
        pipe.write_all(bytes).unwrap();
    }
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(60)) {
        Ok(out) => out,
        Err(_) => {
            // The group this test made for it: its leader's pid, negated.
            let _ = Command::new("kill").args(["-9", "--", &format!("-{pid}")]).status();
            panic!("took longer than 60 seconds");
        }
    }
}

const PIPELINE: &str = r#"
fn drained[proc](p: Process) -> str:
  let all = ""
  while true:
    piece <= p.stdout.read(max: 65536)
    if piece:
      | is IoError: return "read: " + piece.message
      | is null: break
      | else: now all = all + piece.textLossy()
  _ <= p.wait()
  all.trim()

fn piped[proc](first: Process, second: str, args: List<str>) -> str:
  next <= proc.start(second, args: args, stdin: first.stdout)
  if next is IoError: return "start: " + next.message
  out <= drained(next)
  _ <= first.wait()
  out

fn main[proc]():
  lines <= proc.start("/bin/sh", args: ["-c", "printf 'a\\nb\\nc\\n'"])
  if lines is Process:
    counted <= piped(lines, "/usr/bin/wc", ["-l"])
    print("lines " + counted)
    again <= lines.stdout.read(max: 10)
    if again:
      | is ClosedError: print("closed: " + again.message)
      | is IoError: print("other: " + again.message)
      | else: print("read something")
    wrote <= lines.stdout.write("x".bytes())
    if wrote:
      | is ClosedError: print("write closed: " + wrote.message)
      | is IoError: print("write other: " + wrote.message)
      | else: print("wrote")
    peered = lines.stdout.peer()
    if peered:
      | is ClosedError: print("peer closed: " + peered.message)
      | is IoError: print("peer other: " + peered.message)
      | else: print("peer ids")
    twice <= proc.start("/usr/bin/wc", args: ["-l"], stdin: lines.stdout)
    if twice:
      | is ClosedError: print("twice closed: " + twice.message)
      | is IoError: print("twice other: " + twice.message)
      | else: print("twice started")
  big <= proc.start("/usr/bin/head", args: ["-c", "1048576", "/dev/zero"])
  if big is Process:
    bytes <= piped(big, "/usr/bin/wc", ["-c"])
    print("bytes " + bytes)
  kept <= proc.start("/bin/sh", args: ["-c", "echo kept"])
  if kept is Process:
    missing <= proc.start("/nonexistent/program", args: [], stdin: kept.stdout)
    if missing is IoError: print("missing: " + missing.message)
    back = kept.stdout.peer()
    if back:
      | is UnsupportedError: print("peer back: unsupported")
      | is IoError: print("peer back other: " + back.message)
      | else: print("peer back ids")
    still <= drained(kept)
    print("still " + still)
  // A Stream `stdin:` without `group:` leads no process group of its
  // own, so `killGroup()` signals nothing: the child still copies the
  // line its producer is fed, then ends at the producer's end.
  source <= proc.start("/bin/cat", args: [])
  if source is Process:
    copier <= proc.start("/bin/cat", args: [], stdin: source.stdout)
    if copier is Process:
      now copier.killGroup()
      fed <= source.stdin.write("grouped\n".bytes())
      if fed is IoError: print("feed: " + fed.message)
      now source.stdin.close()
      copied <= drained(copier)
      print("no group " + copied)
      _ <= source.wait()
"#;

/// Items 1 to 3.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_childs_stdout_pipes_into_another_child() {
    let dir = fresh("pipeline");
    let exe = built(&dir, PIPELINE, &[]).unwrap_or_else(|e| panic!("build: {e}"));
    let out = run(&exe);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "lines 3\n\
         closed: the stream was given to a child process\n\
         write closed: the stream was given to a child process\n\
         peer closed: the stream was given to a child process\n\
         twice closed: proc.start \"/usr/bin/wc\": stdin: the stream is closed, or given to another child already\n\
         bytes 1048576\n\
         missing: proc.start \"/nonexistent/program\": not found\n\
         peer back: unsupported\n\
         still kept\n\
         no group grouped\n",
        "{}",
        text(&out.stderr)
    );
}

/// Item 5, with no timing
/// assumption: the producers of the waiting-read step and the give-back
/// step are `cat`s that write only what this program writes to them, so
/// no data reaches those streams before the test wants it; the two-task
/// race's producer writes at once, which that race does not depend on.
/// A read of a stream a start then takes ends with the given-away
/// error, whether it was waiting when the start took it (`failGiven`)
/// or came after; were the descriptor made blocking under it, it would
/// never end, and `run`'s 60 seconds would fail the test. Two starts
/// compete for one stream from two tasks: one gets it, the other fails
/// with the closed-or-given error and starts nothing. Last, a start
/// that fails gives the stream back nonblocking: a read with a deadline
/// times out, and once the producer is fed, the next read gets its
/// line.
const RACES: &str = r#"
fn reader(s: Stream) -> str:
  r <= s.read(max: 64)
  if r is IoError: return r.message
  "read"

fn give[proc](s: Stream) -> Process | IoError:
  p <= proc.start("/bin/cat", args: [], stdin: s, stdout: "/dev/null")
  p

fn main[proc, task]():
  a <= proc.start("/bin/cat", args: [])
  if a is IoError: return
  waiting = task reader(a.stdout)
  b <= proc.start("/bin/cat", args: [], stdin: a.stdout, stdout: "/dev/null")
  ended <= waiting
  print(ended)
  now a.stdin.close()
  if b is Process: _ <= b.wait()
  _ <= a.wait()
  c <= proc.start("/bin/sh", args: ["-c", "echo hi"])
  if c is IoError: return
  first = task give(c.stdout)
  second = task give(c.stdout)
  x <= first
  y <= second
  let started = 0
  for r in [x, y]:
    if r is Process:
      now started = started.add(1, saturate)
      _ <= r.wait()
    else:
      print(r.message)
  print(f'started ${started}')
  d <= proc.start("/bin/cat", args: [])
  if d is IoError: return
  missing <= proc.start("/no/such/program", args: [], stdin: d.stdout)
  if missing is IoError: print(missing.message)
  // Given back nonblocking: a read with a deadline, before the producer
  // has anything, times out rather than block.
  early <= d.stdout.read(max: 64, timeout_ms: 100)
  if early is TimedOutError: print("timed out")
  fed <= d.stdin.write("later\n".bytes())
  if fed is IoError: print("write: " + fed.message)
  back <= d.stdout.read(max: 64)
  if back is Bytes: print(back.textLossy().length())
  now d.stdin.close()
  _ <= d.wait()
"#;

/// Item 5.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_reserved_stream_fails_its_waiting_read_and_goes_to_one_start() {
    let dir = fresh("races");
    let exe = built(&dir, RACES, &[]).unwrap_or_else(|e| panic!("build: {e}"));
    let out = run(&exe);
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "the stream was given to a child process\n\
         proc.start \"/bin/cat\": stdin: the stream is closed, or given to another child already\n\
         started 1\n\
         proc.start \"/no/such/program\": not found\n\
         timed out\n\
         6\n",
        "{}",
        text(&out.stderr)
    );
}

/// Item 7: a start whose later redirect fails (a
/// `stdout:` path in a missing folder) gives the `stdin:` Stream back, and
/// this program reads the first child's output itself; and a
/// `String | Stream` narrowed with `is` takes either form.
const GIVE_BACK: &str = r#"
fn count[proc](p: Process | IoError) -> str:
  if p is IoError: return "start: " + p.message
  let all = ""
  while true:
    piece <= p.stdout.read(max: 65536)
    if piece:
      | is IoError: return "read: " + piece.message
      | is null: break
      | else: now all = all + piece.textLossy()
  _ <= p.wait()
  all.trim()

fn fed[proc, fs.read](input: str | Stream) -> str:
  if input is Stream:
    p <= proc.start("/usr/bin/wc", args: ["-c"], stdin: input)
    rp <= count(p)
    return rp
  elif input is str:
    q <= proc.start("/usr/bin/wc", args: ["-c"], stdin: input)
    rq <= count(q)
    return rq
  "neither"

fn main[proc, fs.read, fs.write]():
  a <= proc.start("/bin/sh", args: ["-c", "echo back"])
  if a is IoError: return
  b <= proc.start("/bin/cat", args: [], stdin: a.stdout, stdout: "/no/such/folder/out.txt")
  if b is IoError: print("refused")
  r <= a.stdout.read(max: 64)
  if r is Bytes: print("read " + r.textLossy().trim())
  _ <= a.wait()
  c <= proc.start("/bin/sh", args: ["-c", "printf abc"])
  if c is Process:
    n <= fed(c.stdout)
    print("stream " + n)
    _ <= c.wait()
  m <= fed("/dev/null")
  print("path " + m)
"#;

/// Item 7.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_failed_redirect_gives_the_stream_back_and_a_narrowed_union_takes_either() {
    let dir = fresh("give-back");
    let exe = built(&dir, GIVE_BACK, &[]).unwrap_or_else(|e| panic!("build: {e}"));
    let out = run(&exe);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), "refused\nread back\nstream 3\npath 0\n", "{}", text(&out.stderr));
}

/// Item 8: a `close()` while a start holds the Stream
/// wins over the start's give-back. The start's `stdout:` is a FIFO with
/// no reader, whose open waits, so the start holds the Stream there. The
/// producer is a `cat` this program never feeds, so a read of its stream
/// can only time out (not taken yet) or give the given-away error (taken):
/// the program reads with a short deadline until it sees that error, then
/// closes the Stream and starts a reader of the FIFO, which lets the start
/// go on to fail, by a `stderr:` path in a missing folder, then by a
/// missing program. Each time the Stream stays closed, as a Stream closed
/// with no start reads, and a later start cannot take it. A start that
/// never takes the Stream within 10 s prints "never taken", which fails
/// the test, or leaves the FIFO's reader waiting, which `run_in`'s 60 s
/// limit fails.
const CLOSE_DURING_HOLD: &str = r#"
fn give[proc, fs.write](s: Stream, program: str, fifo: str, err: str) -> str:
  p <= proc.start(program, args: [], stdin: s, stdout: fifo, stderr: err)
  if p is IoError: return "start failed"
  _ <= p.wait()
  "started"

fn held[proc, fs.write, task](fifo: str, program: str, err: str) -> null:
  a <= proc.start("/bin/cat", args: [])
  if a is IoError: return null
  t = task give(a.stdout, program, fifo, err)
  let taken = ""
  let tries = 0
  while taken == "" and tries < 200:
    r <= a.stdout.read(max: 64, timeout_ms: 50)
    // An unfed `cat` gives only a timeout or, once taken, the given-away
    // error; any other error (a waiting read that `failGiven` did not
    // end) is printed, which fails the test.
    if r:
      | is ClosedError: now taken = r.message
      | is TimedOutError: pass
      | is IoError: print("other: " + r.message)
      | else: pass
    now tries = tries.add(1, saturate)
  if taken == "": print("never taken") else: print("held: " + taken)
  now a.stdout.close()
  reader <= proc.start("/bin/sh", args: ["-c", "cat \"$0\" > /dev/null", fifo])
  ended <= t
  print(ended)
  after <= a.stdout.read(max: 64)
  if after is IoError: print("after: " + after.message)
  if after is Bytes: print("after: read " + after.textLossy().trim())
  again <= proc.start("/bin/cat", args: [], stdin: a.stdout)
  if again is IoError: print("again: " + again.message)
  if reader is Process: _ <= reader.wait()
  now a.stdin.close()
  _ <= a.wait()
  null

fn main[proc, fs, task]():
  made <= fs.makeFifo("fifo")
  if made is IoError:
    print("fifo: " + made.message)
    return
  plain <= proc.start("/bin/sh", args: ["-c", "echo x"])
  if plain is Process:
    now plain.stdout.close()
    closed <= plain.stdout.read(max: 64)
    if closed is IoError: print("closed: " + closed.message)
    _ <= plain.wait()
  await held("fifo", "/bin/cat", "/no/such/folder/err.txt")
  await held("fifo", "/no/such/program", "/dev/null")
"#;

/// Item 8.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_close_while_a_start_holds_the_stream_wins() {
    let dir = fresh("close-hold");
    let exe = built(&dir, CLOSE_DURING_HOLD, &[]).unwrap_or_else(|e| panic!("build: {e}"));
    let out = run_in(&exe, Some(&dir), None);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let stdout = text(&out.stdout);
    let closed =
        stdout.lines().next().unwrap_or("").strip_prefix("closed: ").unwrap_or_else(|| panic!("{stdout}"));
    let held = "held: the stream was given to a child process";
    let again =
        "again: proc.start \"/bin/cat\": stdin: the stream is closed, or given to another child already";
    let once = format!("{held}\nstart failed\nafter: {closed}\n{again}\n");
    assert_eq!(stdout, format!("closed: {closed}\n{once}{once}"), "{}", text(&out.stderr));
}

fn checked(name: &str, source: &str) -> (bool, String) {
    let dir = fresh(name);
    let src = dir.join("check.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    (out.status.success(), text(&out.stderr))
}

fn refused(name: &str, source: &str, expected: &str) {
    let (passed, stderr) = checked(name, source);
    assert!(!passed && stderr.contains(expected), "{source}\nexpected {expected:?}, got:\n{stderr}");
}

fn passed(name: &str, source: &str) {
    let (passed, stderr) = checked(name, source);
    assert!(passed, "{source}\n{stderr}");
}

/// Item 4.
#[test]
fn the_checker_holds_a_stream_stdin() {
    let with = |caps: &str, param: &str, value: &str| {
        format!(
            "fn f[{caps}](x: {param}) -> null | IoError:\n  p <= proc.start(\"/bin/cat\", args: [], stdin: {value})\n  _ <= p!.wait()\n  null\nfn main(): pass\n"
        )
    };
    passed("stream", &with("proc", "Process", "x.stdout"));
    passed("stream-local", &with("proc", "Stream", "x"));
    passed("path", &with("proc, fs.read", "str", "x"));
    refused("path-no-fs", &with("proc", "str", "x"), "`proc.start` with `stdin:` needs `fs.read`");
    refused("int", &with("proc", "int", "x"), "`stdin:` takes a path to read");
    passed(
        "narrowed",
        "fn f[proc, fs.read](x: str | Stream) -> null | IoError:\n  if x is Stream:\n    p <= proc.start(\"/bin/cat\", args: [], stdin: x)\n    _ <= p!.wait()\n  null\nfn main(): pass\n",
    );
    refused(
        "either",
        &with("proc, fs.read", "str | Stream", "x"),
        "`stdin:` takes exactly a `str` or a `Stream`",
    );
}

/// Item 4, node: `stdin:` stays a compile error there.
#[test]
fn node_refuses_a_stream_stdin() {
    let dir = fresh("node");
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        "fn main[proc]() -> null | IoError:\n  a <= proc.start(\"/bin/echo\", args: [\"x\"])\n  b <= proc.start(\"/bin/cat\", args: [], stdin: a!.stdout)\n  _ <= b!.wait()\n  null\n",
    )
    .unwrap();
    let script = dir.join("main.mjs");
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
    assert!(!out.status.success() && text(&out.stderr).contains("`stdin:`"), "{}", text(&out.stderr));
}

/// macOS takes the same runtime path; the program builds for arm64 macOS.
#[test]
fn the_pipeline_builds_for_macos() {
    for (name, source) in [
        ("mac", PIPELINE),
        ("mac-races", RACES),
        ("mac-give-back", GIVE_BACK),
        ("mac-close-hold", CLOSE_DURING_HOLD),
    ] {
        let dir = fresh(name);
        built(&dir, source, &["--target", "arm64-macos"]).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}
