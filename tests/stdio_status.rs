//! The rule for every write (docs/reference.md, "Program shape", item 6; runtime/stdio-status.lsc):
//! the runtime records the first failed write of standard output or
//! standard error by any route, `print`, `log.out`, `log.err`, a Stream's
//! write, a Writer's call or its write at exit, and when `main` gives no
//! status of its own, the program exits 141 for a broken pipe (EPIPE),
//! with nothing written, or 1 for any other failure, after one note on
//! standard error. Each call still gets its error, and nothing stops the
//! program. A socket's broken pipe is no standard stream's.
//!
//! Each program runs natively and on node, and both must give the same
//! standard output, standard error and exit status. Not under
//! tests/golden_node.rs's poisoned prelude: it writes "" to node's own
//! `process.stdout`, whose EPIPE on a closed pipe, an error event with no
//! listener, ends the program before it starts (tests/stdio_log.rs).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

#[path = "support/socket_link.rs"]
mod socket_link;

use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// node's full path: each run clears the environment, `PATH` included.
fn node() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join("node"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| "node".into())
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

/// A fresh directory for one build, under this test binary's temporary
/// directory. It is never reused, so no test removes anything.
fn fresh(name: &str) -> PathBuf {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("stdio_status").join(format!("{name}-{}", unique()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source`, built natively and for node, as the two commands that run it,
/// each with its label. Neither build may warn.
fn build(name: &str, source: &str) -> Vec<(&'static str, Command)> {
    let dir = fresh(name);
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: native build warns: {}", text(&out.stderr));
    let script = dir.join(format!("{name}.mjs"));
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
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: node build warns: {}", text(&out.stderr));
    let mut on_node = Command::new(node());
    on_node.arg(&script);
    vec![("native", Command::new(&native)), ("node", on_node)]
}

/// Where a standard stream goes: a pipe the test reads, a pipe whose
/// reader is gone before the program starts, so that each write gets
/// EPIPE, or /dev/full, where each write gets ENOSPC.
#[derive(Clone, Copy, Debug)]
enum Sink {
    Read,
    Closed,
    Full,
}

impl Sink {
    fn stdio(self) -> Stdio {
        match self {
            Sink::Read => Stdio::piped(),
            Sink::Closed => {
                let (reader, writer) = std::io::pipe().unwrap();
                drop(reader);
                writer.into()
            }
            Sink::Full => std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap().into(),
        }
    }
}

/// /dev/full, which Linux has and macOS does not.
fn has_dev_full() -> bool {
    Path::new("/dev/full").exists()
}

/// Runs `cmd` with an empty environment, no standard input, and standard
/// output and error to `out` and `err`; at most 30 seconds.
fn run(mut cmd: Command, out: Sink, err: Sink) -> Output {
    cmd.env_clear().stdin(Stdio::null()).stdout(out.stdio()).stderr(err.stdio());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(output) => output,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 30 seconds");
        }
    }
}

/// Builds `source` and runs it natively and on node with standard output
/// to `out` and standard error to `err`. Both runs must give `stdout` and
/// `stderr`, where the test reads them, and `status`, with no signal.
fn expect(name: &str, source: &str, out: Sink, err: Sink, stdout: &str, stderr: &str, status: i32) {
    for (label, cmd) in build(name, source) {
        let output = run(cmd, out, err);
        let shown = format!("{name}, {label} (stdout {out:?}, stderr {err:?})");
        assert_eq!(output.status.signal(), None, "{shown}: {:?}", output.status);
        assert_eq!(output.status.code(), Some(status), "{shown}: stderr: {}", text(&output.stderr));
        assert_eq!(text(&output.stdout), stdout, "{shown}: standard output");
        assert_eq!(before_trace(&text(&output.stderr)), stderr, "{shown}: standard error");
    }
}

/// `stderr` up to the trace of an error from `main`, its first `  at`
/// line (L3.3), whose places name this test's own directory. The rest
/// must be trace lines only, so no note after the trace goes unseen.
/// tests/error_traces.rs and tests/node_error_traces.rs check traces.
fn before_trace(stderr: &str) -> &str {
    let Some(at) = stderr.find("\n  at ") else { return stderr };
    let place = |line: &str| line.starts_with("  at ") && line.ends_with(')');
    let more = |line: &str| line.starts_with("  ... ") && line.ends_with(" more");
    let trace = &stderr[at + 1..];
    assert!(trace.lines().all(|line| place(line) || more(line)), "standard error after the trace: {stderr}");
    &stderr[..=at]
}

/// Every route into a pipe whose reader has gone gives 141, the status a
/// shell shows for a program that SIGPIPE ended, with nothing written:
/// `print`, `log.out`, `log.err`, a Stream's write of standard output or
/// error, a Writer's call, and a Writer's write at exit. Each call that
/// returns an error returns it, and the program ignores it here.
#[test]
fn every_route_into_a_closed_pipe_gives_141() {
    if !node_available() {
        return;
    }
    let routes: [(&str, &str, Sink, Sink); 8] = [
        ("print", "fn main():\n  print(\"lost\")\n", Sink::Closed, Sink::Read),
        ("log-out", "fn main[log]():\n  _ <= log.out(\"lost\")\n", Sink::Closed, Sink::Read),
        ("log-err", "fn main[log]():\n  _ <= log.err(\"lost\")\n", Sink::Read, Sink::Closed),
        (
            "stream-output",
            "fn main[stdio]():\n  r <= stdio.output.write(\"lost\\n\".bytes())\n  if r is IoError: return\n",
            Sink::Closed,
            Sink::Read,
        ),
        (
            "stream-error",
            "fn main[stdio]():\n  r <= stdio.error.write(\"lost\\n\".bytes())\n  if r is IoError: return\n",
            Sink::Read,
            Sink::Closed,
        ),
        (
            "writer-call",
            "fn main[stdio]():\n  w = stdio.output.writer()\n  _ <= w.writeLine(\"lost\")\n  \
             r <= w.flush()\n  if r is IoError: return\n",
            Sink::Closed,
            Sink::Read,
        ),
        (
            "writer-exit",
            "fn main[stdio]():\n  w = stdio.output.writer()\n  _ <= w.writeLine(\"lost\")\n",
            Sink::Closed,
            Sink::Read,
        ),
        (
            "writer-exit-error",
            "fn main[stdio]():\n  w = stdio.error.writer()\n  _ <= w.writeLine(\"lost\")\n",
            Sink::Read,
            Sink::Closed,
        ),
    ];
    for (name, source, out, err) in routes {
        expect(name, source, out, err, "", "", 141);
    }
}

/// A failure other than a broken pipe, here /dev/full's ENOSPC, gives 1,
/// after one note on standard error that names the stream and the error,
/// once, however many writes failed. The Stream's write still returns
/// its `IoError`, and the program goes on past each failure. When
/// standard error fails itself, the status is 1 with no note.
#[test]
fn a_failure_other_than_a_broken_pipe_gives_1_after_one_note() {
    if !node_available() || !has_dev_full() {
        return;
    }
    let source = concat!(
        r#"
fn main[stdio, log]():
  print("lost")
  _ <= log.out("lost too")
  r <= stdio.output.write("and this\n".bytes())
  if r is IoError: _ <= log.err("the write: " + kindOf(r) + ": " + r.message)
  _ <= log.err("still running")
"#,
        kind_of!()
    );
    expect(
        "full-output",
        source,
        Sink::Full,
        Sink::Read,
        "",
        "the write: other: I/O failed: no space left on device (ENOSPC)\nstill running\n\
a write to standard output failed: IoError: I/O failed: no space left on device (ENOSPC)\n",
        1,
    );
    let source = r#"
fn main[log]():
  _ <= log.err("lost")
  _ <= log.out("still running")
"#;
    expect("full-error", source, Sink::Read, Sink::Full, "still running\n", "", 1);
}

/// A failure the program handles still makes the status nonzero: the
/// call returns its error, and the record keeps the failure as well.
#[test]
fn a_handled_failure_still_exits_nonzero() {
    if !node_available() {
        return;
    }
    let source = r#"
fn main[stdio, log]():
  r <= stdio.output.write("lost\n".bytes())
  if r is IoError: _ <= log.err("handled: " + r.message)
  _ <= log.err("still running")
"#;
    expect(
        "handled",
        source,
        Sink::Closed,
        Sink::Read,
        "",
        "handled: I/O failed: broken pipe (EPIPE)\nstill running\n",
        141,
    );
}

/// The first failure decides the status, when a write fails during the
/// run and another at exit: a broken pipe of standard output first, then
/// /dev/full's error for a Writer of standard error at exit, gives 141;
/// the other way round gives 1, with no note, as standard error failed.
#[test]
fn the_first_failure_wins_over_one_at_exit() {
    if !node_available() || !has_dev_full() {
        return;
    }
    let source = r#"
fn main[stdio]():
  print("lost during the run")
  w = stdio.error.writer()
  _ <= w.writeLine("lost at exit")
"#;
    expect("pipe-first", source, Sink::Closed, Sink::Full, "", "", 141);
    expect("full-first", source, Sink::Full, Sink::Closed, "", "", 1);
}

/// `main`'s own status wins: an `int` other than 0 is the status, and an
/// error is written and gives 1, as before, with no note. A `main` that
/// gives 0 gives no status of its own, so the record's stands.
#[test]
fn mains_status_or_error_wins() {
    if !node_available() {
        return;
    }
    let status = |n: u8| format!("fn main[log]() -> int in 0..255:\n  _ <= log.out(\"lost\")\n  {n}\n");
    expect("status-3", &status(3), Sink::Closed, Sink::Read, "", "", 3);
    expect("status-0", &status(0), Sink::Closed, Sink::Read, "", "", 141);
    let error = r#"
error struct Oops:
  message: str

fn main[log]() -> null | Oops:
  _ <= log.out("lost")
  Oops(message: "bad")
"#;
    expect("error", error, Sink::Closed, Sink::Read, "", "Oops: bad\n", 1);
    if has_dev_full() {
        expect("status-full", &status(3), Sink::Full, Sink::Read, "", "", 3);
    }
}

/// Each `log` call gives
/// the write's error, as a Stream's write names it, where it lost the line:
/// a closed pipe's broken pipe, or /dev/full's ENOSPC. No bytes write
/// nothing and give `null`. The record keeps the failure too, so the
/// status is as before. With the secrets design's switch on, standard
/// error is buffered by line: `log.errBytes` writes, and gets the write's
/// error, when its bytes end a line, so its bytes here end in a line feed
/// (a partial line's failure comes when it goes out).
#[test]
fn log_calls_give_the_writes_error() {
    if !node_available() {
        return;
    }
    let source = concat!(
        r#"
fn main[log]():
  r <= log.out("lost")
  if r is IoError: _ <= log.err("log.out: " + kindOf(r) + ": " + r.message)
  b <= log.outBytes("lost".bytes())
  if b is IoError: _ <= log.err("log.outBytes: " + kindOf(b) + ": " + b.message)
  e <= log.outBytes("".bytes())
  if e is null: _ <= log.err("no bytes: null")
"#,
        kind_of!()
    );
    expect(
        "log-out-closed",
        source,
        Sink::Closed,
        Sink::Read,
        "",
        "log.out: closed: I/O failed: broken pipe (EPIPE)\nlog.outBytes: closed: I/O failed: broken pipe (EPIPE)\nno bytes: null\n",
        141,
    );
    let source = concat!(
        r#"
fn main[log]():
  r <= log.err("lost")
  if r is IoError: _ <= log.out("log.err: " + kindOf(r) + ": " + r.message)
  d <= log.debug([1, 2])
  if d is IoError: _ <= log.out("log.debug: " + d.message)
  b <= log.errBytes("lost\n".bytes())
  if b is IoError: _ <= log.out("log.errBytes: " + b.message)
"#,
        kind_of!()
    );
    expect(
        "log-err-closed",
        source,
        Sink::Read,
        Sink::Closed,
        "log.err: closed: I/O failed: broken pipe (EPIPE)\nlog.debug: I/O failed: broken pipe (EPIPE)\nlog.errBytes: I/O failed: broken pipe (EPIPE)\n",
        "",
        141,
    );
    if has_dev_full() {
        let source = concat!(
            r#"
fn main[log]():
  r <= log.out("lost")
  if r is IoError: _ <= log.err("log.out: " + kindOf(r) + ": " + r.message)
"#,
            kind_of!()
        );
        expect(
            "log-out-full",
            source,
            Sink::Full,
            Sink::Read,
            "",
            "log.out: other: I/O failed: no space left on device (ENOSPC)\n\
a write to standard output failed: IoError: I/O failed: no space left on device (ENOSPC)\n",
            1,
        );
    }
}

/// A socket's broken pipe is the socket's: the write returns its error,
/// and the status stays 0. Here the server closes its end at once, and
/// the client writes after it has read the end.
#[test]
fn a_sockets_broken_pipe_leaves_the_status_alone() {
    if !node_available() {
        return;
    }
    // tests/support/socket_link.rs: a Mac CI host refuses /tmp.
    let path = socket_link::socket_path(&format!("lsc-stdio-status-{}.sock", unique()));
    let source = r#"
fn client[net, log](path: str) -> null | IoError:
  c <= net.unix(path)
  conn = c!
  data <= conn.read(max: 16, timeout_ms: 5000)
  if data is null: _ <= log.out("client: end")
  r <= conn.write("hello\n".bytes())
  if r is IoError: _ <= log.out("client: " + r.message)
  null

fn serve(l: Listener) -> null | IoError:
  c <= l.accept()
  conn = c!
  now conn.close()
  null

fn main[listen, net, log, task]() -> null | IoError:
  l <= listen.unix("PATH")
  server = l!
  [a, b] <= [task serve(server), task client("PATH")]
  a!
  b!
  null
"#
    .replace("PATH", &socket_link::lsc_literal(&path));
    for (label, cmd) in build("socket", &source) {
        let _ = std::fs::remove_file(&path);
        let output = run(cmd, Sink::Read, Sink::Read);
        assert_eq!(text(&output.stderr), "", "{label}");
        assert_eq!(
            text(&output.stdout),
            "client: end\nclient: I/O failed: broken pipe (EPIPE)\n",
            "{label}: standard output"
        );
        assert_eq!(output.status.code(), Some(0), "{label}: {:?}", output.status);
    }
    let _ = std::fs::remove_file(&path);
}
