//! Standard error, buffered writing, prompts and logging, stdlib S2-06
//! (docs/reference.md, "Capabilities", "Streams" and "Logging"; `lsc doc
//! streams`, `lsc doc logging`):
//!
//! 1. `stdio.error`, the Stream for fd 2, as `stdio.output` is fd 1's;
//! 2. `w = s.writer()` and `s.writer(buffer_bytes: n)`, a Stream's buffered Writer,
//!    whose held bytes the program's root writes after `main`, with exit
//!    status 141 for a broken pipe of standard output or error and 1 for any other
//!    failure there (by the naming rulings); the hidden module
//!    compiler/lsc2/carried/stream_writer.lsc implements it for both targets, and a write
//!    and a listing cost the same however large the buffer and however
//!    many Writers hold bytes;
//! 3. `line <= stdio.prompt(question)`;
//! 4. the `lsc/log` package (lib/log).
//!
//! Each program runs natively, on node, and on node under
//! `tests/golden_node.rs`'s poisoned prelude plus its `PROC_GATES`, as
//! tests/stream_reader.rs does; standard output, standard error and the
//! exit status must match byte for byte. Standard input, where a program
//! reads it, comes in pieces, with a pause before each.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

#[path = "support/socket_link.rs"]
mod socket_link;

use std::io::Write;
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

fn lsc_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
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

/// A fresh directory for one test, under this test binary's temporary
/// directory. It is never reused, so no test removes anything.
fn fresh(name: &str) -> PathBuf {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("stdio_log").join(format!("{name}-{}", unique()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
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
    let gates = golden_const("PROC_GATES");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{gates}\n{after}")).unwrap();
    out
}

struct Built {
    native: PathBuf,
    node: PathBuf,
    poisoned: PathBuf,
}

impl Built {
    /// The three commands that run the program: native, node, and node
    /// poisoned, each with its label.
    fn commands(&self) -> Vec<(&'static str, Command)> {
        let mut node_plain = Command::new(node());
        node_plain.arg(&self.node);
        let mut node_poisoned = Command::new(node());
        node_poisoned.arg(&self.poisoned);
        vec![("native", Command::new(&self.native)), ("node", node_plain), ("poisoned", node_poisoned)]
    }
}

/// Builds `source` natively and for node. Neither build may warn: the
/// hidden module checks with no warning, and each would point into this
/// program's file.
fn build(name: &str, source: &str) -> Built {
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    // Built from its folder, so that a trace's places name `{name}.lsc`.
    let file = format!("{name}.lsc");
    let out = lsc_in(&dir, &["build", "--dev", &file, "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: native build warns: {}", text(&out.stderr));
    let node = dir.join(format!("{name}.mjs"));
    let out =
        lsc_in(&dir, &["build", "--dev", "--target", "node", "--main", &file, "-o", node.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: node build warns: {}", text(&out.stderr));
    let poisoned = poisoned(&node);
    Built { native, node, poisoned }
}

/// Standard input in pieces: each piece is written after its pause, and
/// standard input closes after the last.
type Feed<'a> = &'a [(u64, &'a [u8])];

/// Waits for `child` at most 30 seconds.
fn finish(child: std::process::Child) -> Output {
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 30 seconds");
        }
    }
}

/// Runs `cmd` with an empty environment and `feed` as standard input.
fn run(mut cmd: Command, feed: Feed) -> Output {
    cmd.env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    let pieces: Vec<(u64, Vec<u8>)> = feed.iter().map(|(pause, bytes)| (*pause, bytes.to_vec())).collect();
    let writer = std::thread::spawn(move || {
        for (pause, bytes) in pieces {
            std::thread::sleep(Duration::from_millis(pause));
            // A program that has stopped reading may have closed its end.
            if input.write_all(&bytes).and_then(|()| input.flush()).is_err() {
                return;
            }
        }
    });
    let out = finish(child);
    writer.join().unwrap();
    out
}

fn assert_same(label: &str, out: &Output, native: &Output) {
    assert_eq!(
        text(&out.stdout),
        text(&native.stdout),
        "{label}: standard output (stderr: {})",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stderr), text(&native.stderr), "{label}: standard error");
    assert_eq!(out.status.code(), native.status.code(), "{label}: exit status");
    assert_eq!(out.status.signal(), native.status.signal(), "{label}: signal");
}

/// Runs `b` natively, on node and on node poisoned, each with `feed`;
/// every run must match native's. Returns native's output.
fn same(b: &Built, feed: Feed) -> Output {
    let mut runs = b.commands().into_iter();
    let (_, native) = runs.next().unwrap();
    let native = run(native, feed);
    for (label, cmd) in runs {
        assert_same(label, &run(cmd, feed), &native);
    }
    native
}

/// Runs a program with `feed` on every target, and checks its standard
/// output, standard error and exit status.
fn expect(name: &str, source: &str, feed: Feed, stdout: &str, stderr: &str, status: i32) {
    if !node_available() {
        return;
    }
    let native = same(&build(name, source), feed);
    assert_eq!(text(&native.stdout), stdout, "{name}: standard output (stderr: {})", text(&native.stderr));
    assert_eq!(text(&native.stderr), stderr, "{name}: standard error");
    assert_eq!(native.status.code(), Some(status), "{name}: exit status");
}

/// `stdio.error` is fd 2's Stream: a write reaches standard error beside
/// `log.err`'s lines; a pipe is no terminal; once closed, a write of it is
/// an error, and `log.err` writes nothing, on both targets.
#[test]
fn stdio_error_is_standard_errors_stream() {
    let source = concat!(
        r#"
fn show(r: null | IoError) -> str:
  if r is IoError: kindOf(r) else: "ok"

fn main[stdio, log]():
  e = stdio.error
  r <= e.write("through the Stream\n".bytes())
  _ <= log.out("write: " + show(r))
  _ <= log.out(e.isTerminal())
  _ <= log.err("through log.err")
  w = stdio.error.writer()
  _ <= w.writeLine("through a Writer")
  f <= w.flush()
  _ <= log.out("flush: " + show(f))
  now e.close()
  _ <= log.err("lost: standard error is closed")
  again <= stdio.error.write("lost too\n".bytes())
  _ <= log.out("after close: " + show(again))
"#,
        kind_of!()
    );
    expect(
        "stderr",
        source,
        &[],
        "write: ok\nfalse\nflush: ok\nafter close: other\n",
        "through the Stream\nthrough log.err\nthrough a Writer\n",
        0,
    );
}

/// A Writer holds bytes until they do not fit, a flush, or the end of
/// `main`: `log.out`, which writes at once, comes ahead of them. Bytes
/// longer than the whole buffer go straight to the Stream, after those
/// held.
#[test]
fn a_writer_holds_bytes_until_they_do_not_fit_or_it_is_flushed() {
    let source = r#"
fn main[stdio, log]() -> null | IoError:
  w = stdio.output.writer(buffer_bytes: 16)
  await w.writeLine("one")!
  _ <= log.out("direct 1")
  await w.writeLine("two")!
  await w.writeLine("three-ish")!
  _ <= log.out("direct 2")
  await w.writeLine("a line longer than sixteen bytes")!
  _ <= log.out("direct 3")
  await w.writeText("tail")!
  await w.write(" bytes".bytes())!
  r <= w.flush()
  r!
  _ <= log.out("")
  await w.writeLine("at exit")!
  _ <= log.out("direct 4")
  z = stdio.output.writer(buffer_bytes: 0)
  await z.writeText("size 0 ")!
  _ <= log.out("writes at once")
  null
"#;
    expect(
        "buffered",
        source,
        &[],
        "direct 1\none\ntwo\ndirect 2\nthree-ish\na line longer than sixteen bytes\ndirect 3\ntail bytes\n\
direct 4\nsize 0 writes at once\nat exit\n",
        "",
        0,
    );
}

/// At exit, each Writer that holds bytes writes them in the order it
/// started to hold them, after its last flush; a flushed Writer that
/// holds none writes nothing. They are written before `main`'s error.
#[test]
fn the_exit_writes_what_each_writer_holds_before_mains_error() {
    let source = r#"
error struct Oops:
  message: str

fn main[stdio, log]() -> null | Oops:
  first = stdio.output.writer()
  second = stdio.output.writer()
  held = stdio.error.writer()
  empty = stdio.output.writer()
  _ <= first.writeLine("first, flushed")
  _ <= second.writeLine("second")
  r <= first.flush()
  _ <= first.writeLine("first again")
  _ <= empty.writeLine("")
  e <= empty.flush()
  _ <= held.writeLine("held on stderr")
  _ <= log.out("direct")
  Oops(message: "failed")
"#;
    expect(
        "order",
        source,
        &[],
        "first, flushed\n\ndirect\nsecond\nfirst again\n",
        "held on stderr\nOops: failed\n  at main (order.lsc:18)\n",
        1,
    );
}

/// S1-13 with S2-06: `main` that stops at a wait (it waited for the value
/// of a task that was cancelled) fails as `CancelledError`, and the bytes its
/// Writers hold are still written first: the stop is over once `main` has
/// ended, so the exit's writes are not given up. It held them only in the
/// Writer: before the fix, both targets wrote none.
#[test]
fn a_main_that_stops_still_writes_what_its_writers_hold() {
    let source = r#"
fn sleeper[clock](ms: int in 0..100000) -> int:
  await clock.sleepMs(ms)
  ms

fn waiter(h: Task<int>) -> int:
  x <= h
  x

fn main[clock, task, stdio, log]() -> null | IoError:
  w = stdio.output.writer(buffer_bytes: 1048576)
  let i = 0
  while i < 1000:
    await w.writeLine(f'line ${i}')!
    now i = i + 1
  err = stdio.error.writer()
  await err.writeLine("held on stderr")!
  inner = task sleeper(20000)
  wt = task waiter(inner)
  await clock.sleepMs(10)
  r <= inner.cancel()
  x <= wt
  _ <= log.out(f'not reached: ${x}')
  null
"#;
    let lines: String = (0..1000).map(|i| format!("line {i}\n")).collect();
    expect("stopped", source, &[], &lines, "held on stderr\nCancelledError: cancelled\n", 1);
}

/// A Writer is a handle: a copy, a function's argument, writes the same
/// buffer, and the type `Writer` names it in a signature.
#[test]
fn a_writer_is_a_handle() {
    let source = r#"
fn emit(w: Writer, n: int in 0..10) -> null | IoError:
  let i = 0
  while i < n:
    await w.writeLine(f'line ${i}')!
    now i = i + 1
  null

fn main[stdio, log]() -> null | IoError:
  w = stdio.output.writer()
  copy = w
  await emit(w, 2)!
  await copy.writeLine("from the copy")!
  r <= w.flush()
  r!
  _ <= log.out("flushed")
  null
"#;
    expect("handle", source, &[], "line 0\nline 1\nfrom the copy\nflushed\n", "", 0);
}

/// A failed write of the Stream drops what the Writer holds, and every
/// later call gives the same error; the Writer holds nothing at exit, so
/// the exit status stays 0.
#[test]
fn a_failure_is_the_writers_last_word() {
    let source = concat!(
        r#"
fn show(r: null | IoError) -> str:
  if r is IoError: kindOf(r) + ": " + r.message else: "ok"

fn main[stdio, log]():
  s = stdio.error
  w = s.writer(buffer_bytes: 8)
  first <= w.writeText("held")
  now s.close()
  second <= w.writeText("over eight bytes")
  third <= w.flush()
  fourth <= w.writeLine("x")
  _ <= log.out(show(first))
  _ <= log.out(second is IoError)
  _ <= log.out(show(third) == show(second))
  _ <= log.out(show(fourth) == show(second))
"#,
        kind_of!()
    );
    expect("sticky", source, &[], "ok\ntrue\ntrue\ntrue\n", "", 0);
}

/// A failure of the exit's writes, other than a broken pipe of standard
/// output or error, writes the error on standard error, marked as the
/// exit's and with the topic to read, and makes the status 1, or leaves a
/// nonzero status that `main` gave.
#[test]
fn a_failed_write_at_exit_makes_the_status_nonzero() {
    let source = |status: u8| {
        format!(
            "fn main[stdio]() -> int in 0..255:\n  s = stdio.output\n  w = s.writer()\n  _ <= w.writeLine(\"lost\")\n  now s.close()\n  {status}\n"
        )
    };
    if !node_available() {
        return;
    }
    for (status, want) in [(0, 1), (3, 3)] {
        let out = same(&build(&format!("failed{status}"), &source(status)), &[]);
        assert_eq!(text(&out.stdout), "", "status {status}");
        let stderr = text(&out.stderr);
        assert!(
            stderr.starts_with("a Writer's held bytes at exit: ")
                && stderr.lines().next().is_some_and(|line| line.contains("Error: "))
                && !stderr.contains("\n  kind: ")
                && stderr.ends_with("`r <= w.flush()`; `lsc doc streams`\n"),
            "status {status}: {stderr}"
        );
        assert_eq!(out.status.code(), Some(want), "status {status}: {stderr}");
    }
}

/// A broken pipe at exit, as `program | head -1` gives once `head` has
/// gone, makes the status 141, the status a shell shows for a program
/// that SIGPIPE ended, with nothing on standard error.
#[test]
fn a_broken_pipe_at_exit_gives_141() {
    if !node_available() {
        return;
    }
    let source = r#"
fn main[stdio]():
  w = stdio.output.writer()
  _ <= w.writeLine("nobody reads this")
  // Waits for standard input to end, after the reader of standard output
  // has gone.
  _ <= stdio.prompt("")
"#;
    let b = build("epipe", source);
    // Not poisoned: the poisoned prelude writes "" to node's own
    // `process.stdout` (tests/golden_node.rs), and that write's EPIPE on the
    // closed pipe, an error event with no listener, ends the program as a
    // runtime error before the exit's writes.
    for (label, mut cmd) in b.commands().into_iter().filter(|(label, _)| *label != "poisoned") {
        cmd.env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        // The reader goes first, then standard input ends.
        drop(child.stdout.take());
        drop(child.stdin.take());
        let out = finish(child);
        assert_eq!(out.status.code(), Some(141), "{label}: {:?} (stderr: {})", out.status, text(&out.stderr));
        assert_eq!(text(&out.stderr), "", "{label}");
    }
}

/// The same for standard error: a Writer of `stdio.error` whose reader has
/// gone before the exit's writes gives 141, with nothing on standard
/// output (stdio-log review, minor 3: `standardStream`'s fd 2 half).
#[test]
fn a_broken_pipe_of_standard_error_at_exit_gives_141() {
    if !node_available() {
        return;
    }
    let source = r#"
fn main[stdio]():
  w = stdio.error.writer()
  _ <= w.writeLine("nobody reads this")
  // Waits for standard input to end, after the reader of standard error
  // has gone.
  _ <= stdio.prompt("")
"#;
    let b = build("epipe-stderr", source);
    // Not poisoned, as above.
    for (label, mut cmd) in b.commands().into_iter().filter(|(label, _)| *label != "poisoned") {
        cmd.env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        drop(child.stderr.take());
        drop(child.stdin.take());
        let out = finish(child);
        assert_eq!(out.status.code(), Some(141), "{label}: {:?} (stdout: {})", out.status, text(&out.stdout));
        assert_eq!(text(&out.stdout), "", "{label}");
    }
}

/// A Writer that holds bytes keeps its Stream open until the exit's
/// writes: a socket's peer sees no byte and no end, however long it waits.
/// A broken pipe there of a Stream other than standard output or error is
/// an error like any other, on standard error with status 1, not a quiet
/// 141: here the server gave up and closed its end first.
#[test]
fn a_writer_keeps_a_dropped_socket_open_until_the_exit() {
    // tests/support/socket_link.rs: a Mac CI host refuses /tmp.
    let path = socket_link::socket_path(&format!("lsc-stdio-log-{}.sock", unique()));
    let source = concat!(
        r#"
fn client[net](path: str) -> null | IoError:
  c <= net.unix(path)
  conn = c!
  w = conn.writer()
  await w.writeLine("hello")!
  null

fn serve[log](l: Listener) -> null | IoError:
  c <= l.accept()
  conn = c!
  data <= conn.read(max: 4096, timeout_ms: 300)
  if data is IoError: _ <= log.out("server: " + kindOf(data))
  if data is null: _ <= log.out("server: end")
  if data is Bytes: _ <= log.out("server: " + data.length().text() + " bytes")
  now conn.close()
  null

fn main[listen, net, log, task]() -> null | IoError:
  l <= listen.unix("PATH")
  server = l!
  [a, b] <= [task serve(server), task client("PATH")]
  a!
  b!
  _ <= log.out("main done")
  null
"#,
        kind_of!()
    )
    .replace("PATH", &socket_link::lsc_literal(&path));
    expect(
        "socket",
        &source,
        &[],
        "server: timedOut\nmain done\n",
        "a Writer's held bytes at exit: ClosedError: I/O failed: broken pipe (EPIPE)\n  \
help: flush a Writer before `main` returns or its Stream closes: `r <= w.flush()`; `lsc doc streams`\n",
        1,
    );
    let _ = std::fs::remove_file(&path);
}

/// A Writer's buffer grows as bytes come: 20,000 Writers, each holding one
/// short line until the exit, fit a 64 MiB heap, where a whole 64 KiB
/// buffer each would need 1.25 GiB. Each line is written at exit, in the
/// order the Writers were listed.
#[test]
fn a_writer_holds_a_buffer_the_size_of_its_bytes() {
    if !node_available() {
        return;
    }
    let source = r#"
fn emit[stdio](s: str) -> null | IoError:
  w = stdio.output.writer()
  await w.writeLine(s)!
  null

fn main[stdio, log]() -> null | IoError:
  let i = 0
  while i < 20000:
    await emit(i.text())!
    now i = i + 1
  _ <= log.err("loop done")
  null
"#;
    let want: String = (0..20000).map(|i| format!("{i}\n")).collect();
    let b = build("forgotten", source);
    let budget = b.native.with_file_name("forgotten-budget");
    let src = b.native.with_file_name("forgotten.lsc");
    let out =
        lsc(&["build", "--dev", "--memory", "64_mib", src.to_str().unwrap(), "-o", budget.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let mut runs = b.commands();
    runs.push(("native, 64 MiB", Command::new(&budget)));
    for (label, cmd) in runs {
        let out = run(cmd, &[]);
        assert_eq!(text(&out.stderr), "loop done\n", "{label}");
        assert!(out.status.success(), "{label}: {:?}", out.status);
        assert!(text(&out.stdout) == want, "{label}: standard output is not the 20000 lines in order");
    }
}

/// Each call takes the Writer's bytes out of its cell and changes them in
/// place: 200,000 lines through a 16 MiB Writer, which holds them all,
/// take about as long as through a 4 KiB one, which writes every 4 KiB.
/// When each call copied every byte held, the 16 MiB run took 8 times as
/// long on macOS, and 100 times on Linux. Each target compares itself.
#[test]
fn a_write_costs_the_same_at_any_size() {
    if !node_available() {
        return;
    }
    let source = r#"
fn fill[stdio, clock](size: int in 0..16777216) -> int | IoError:
  w = stdio.output.writer(buffer_bytes: size)
  t0 = clock.monoNs()
  let i = 0
  while i < 200000:
    await w.writeLine("a line of text")!
    now i = i + 1
  r <= w.flush()
  r!
  clock.monoNs() - t0

fn main[stdio, log, clock]() -> null | IoError:
  small <= fill(4096)!
  big <= fill(16777216)!
  if big > small.mul(4, saturate).add(250000000, saturate):
    _ <= log.err(f'slow: 16 MiB took ${big / 1000000} ms, 4 KiB ${small / 1000000} ms')
  else:
    _ <= log.err("ok")
  null
"#;
    let b = build("sizes", source);
    for (label, cmd) in b.commands() {
        let out = run(cmd, &[]);
        assert_eq!(text(&out.stderr), "ok\n", "{label}");
        assert!(out.status.success(), "{label}: {:?}", out.status);
        assert_eq!(out.stdout.len(), 2 * 200000 * 15, "{label}");
    }
}

/// The registry of Writers that hold bytes is a list linked through
/// channels: listing a Writer and taking it out cost the same with 8,000
/// listed as with 500. When it was a Map in a channel, native copied the
/// Map at each change, and node at each send and return.
#[test]
fn listing_a_writer_costs_the_same_however_many_are_listed() {
    if !node_available() {
        return;
    }
    let source = r#"
fn rounds[stdio, clock](n: int in 1..100000) -> int | IoError:
  mut ws: List<Writer> = []
  let i = 0
  while i < n:
    now ws.push(stdio.output.writer(buffer_bytes: 64))
    now i = i + 1
  t0 = clock.monoNs()
  let round = 0
  while round < 5:
    for w in ws:
      await w.writeText("x")!
    for w in ws:
      r <= w.flush()
      r!
    now round = round + 1
  spent = clock.monoNs() - t0
  spent / (n * 5)

fn main[stdio, log, clock]() -> null | IoError:
  few <= rounds(500)!
  many <= rounds(8000)!
  if many > few.mul(3, saturate).add(20000, saturate):
    _ <= log.err(f'slow: ${many} ns a listing with 8000 Writers, ${few} ns with 500')
  else:
    _ <= log.err("ok")
  null
"#;
    let b = build("listing", source);
    for (label, cmd) in b.commands() {
        let out = run(cmd, &[]);
        assert_eq!(text(&out.stderr), "ok\n", "{label}");
        assert!(out.status.success(), "{label}: {:?}", out.status);
        assert_eq!(out.stdout.len(), (500 + 8000) * 5, "{label}");
    }
}

/// Two tasks that write one Writer take turns: each call's bytes stay
/// whole, and each task's lines keep their order.
#[test]
fn two_tasks_writes_stay_whole() {
    if !node_available() {
        return;
    }
    let source = r#"
fn emit(w: Writer, name: str) -> null | IoError:
  let i = 0
  while i < 300:
    await w.writeLine(name + " line " + i.text() + " of three hundred")!
    now i = i + 1
  null

fn main[stdio, task]() -> null | IoError:
  w = stdio.output.writer(buffer_bytes: 64)
  a = task emit(w, "a")
  b = task emit(w, "b")
  ra <= a
  rb <= b
  ra!
  rb!
  null
"#;
    let b = build("tasks", source);
    for (label, cmd) in b.commands() {
        let out = run(cmd, &[]);
        assert!(out.status.success(), "{label}: {}", text(&out.stderr));
        let stdout = text(&out.stdout);
        for name in ["a", "b"] {
            let lines: Vec<&str> = stdout.lines().filter(|l| l.starts_with(&format!("{name} "))).collect();
            let want: Vec<String> = (0..300).map(|i| format!("{name} line {i} of three hundred")).collect();
            assert_eq!(lines, want, "{label}: task {name}");
        }
        assert_eq!(stdout.lines().count(), 600, "{label}: {stdout}");
    }
}

/// `stdio.prompt` writes its question on standard error and gives each
/// line of standard input without its `\n` or `\r\n`, a last line with no
/// line end too, then `End`. A line that is not UTF-8 is `invalidData`;
/// one over 16384 bytes, `\r` aside, is `tooLarge`, and the next prompt
/// reads the line after it.
#[test]
fn a_prompt_reads_a_line() {
    let source = concat!(
        r#"
fn main[stdio, log]():
  while true:
    line <= stdio.prompt("? ")
    if line is End:
      _ <= log.out("End")
      return
    if line is IoError:
      _ <= log.out("IoError " + kindOf(line) + ": " + line.message)
    else:
      _ <= log.out(if line.length() > 40: f'${line.length()} bytes' else: f'[${line}]')
"#,
        kind_of!()
    );
    let full = [vec![b'x'; 16384], b"\n".to_vec()].concat();
    let full_crlf = [vec![b'y'; 16384], b"\r\n".to_vec()].concat();
    let over = [vec![b'z'; 16385], b"\n".to_vec()].concat();
    let feed: Feed = &[
        (0, b"alice\r\nbob\n"),
        (40, b"\nca"),
        (40, b"rol\n\xff\xfe\n"),
        (40, &full),
        (0, &full_crlf),
        (0, &over),
        (40, b"after\nno line end\r"),
    ];
    expect(
        "prompt",
        source,
        feed,
        "[alice]\n[bob]\n[]\n[carol]\nIoError invalidData: invalid UTF-8 at byte 0\n16384 bytes\n16384 bytes\n\
IoError tooLarge: a line is over 16384 bytes\n[after]\n[no line end]\nEnd\n",
        &"? ".repeat(11),
        0,
    );
}

/// A prompt takes no byte after its line: what reads standard input next
/// starts at the next line. An empty question writes nothing.
#[test]
fn a_prompt_leaves_the_rest_of_standard_input() {
    let source = r#"
fn main[stdio, log]() -> null | IoError:
  first <= stdio.prompt("")
  if first is str: _ <= log.out("first: " + first)
  r = stdio.input.reader()
  rest <= r.readText()
  _ <= log.out("rest: " + rest!)
  null
"#;
    expect("rest", source, &[(0, b"one\ntwo\nthree\n")], "first: one\nrest: two\nthree\n\n", "", 0);
}

/// `lsc/log`, imported by a script with no manifest: levels, fields, text
/// and JSON lines on standard error, the same on every target.
#[test]
fn a_script_logs_through_lsc_log() {
    let source = r#"
import lsc/log as logger

fn main[log]() -> null | logger.LogError:
  l = logger.new().level("debug")!.with([logger.field("service", "api")])
  await l.debug("starting")
  await l.with([logger.field("port", 8080), logger.field("tls", false)]).info("listening")
  quiet = l.level("warn")!
  await quiet.info("not written")
  await quiet.warn("slow request")
  await l.jsonLines().error("disk \"full\"\n")
  _ <= log.out(quiet.enabled("info"))
  _ <= log.out(l.line("info", "a=b")!)
  null
"#;
    expect(
        "logging",
        source,
        &[],
        "false\nlevel=info msg=\"a=b\" service=api\n",
        "level=debug msg=starting service=api\nlevel=info msg=listening service=api port=8080 tls=false\n\
level=warn msg=\"slow request\" service=api\n{\"level\":\"error\",\"msg\":\"disk \\\"full\\\"\\n\",\"service\":\"api\"}\n",
        0,
    );
}

/// lib/log/tests: the package's own cases, as a package with a manifest
/// that depends on lib/log, natively and on node, plain and poisoned.
#[test]
fn the_log_packages_own_tests_pass_on_every_target() {
    let dir = fresh("log-package");
    let library = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/log");
    let json = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/json");
    // A package hash covers nested test files, so the test package is
    // copied out of its library and locked there (tests/l8_time.rs).
    let manifest = include_str!("../lib/log/tests/package.lsc")
        .replace("path: \"../../json\"", &format!("path: \"{}\"", json.display()))
        .replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(dir.join("package.lsc"), manifest).unwrap();
    std::fs::write(dir.join("main.lsc"), include_str!("../lib/log/tests/main.lsc")).unwrap();
    let locked = lsc_in(&dir, &["pkg", "lock", "."]);
    assert!(locked.status.success(), "{}", text(&locked.stderr));
    let native = lsc_in(&dir, &["run", "--dev", "."]);
    assert!(native.status.success(), "{}", text(&native.stderr));
    assert_eq!(text(&native.stdout), "log cases passed\n");
    assert_eq!(
        text(&native.stderr),
        "level=info msg=written run=1\nlevel=warn msg=written run=1\n{\"level\":\"error\",\"msg\":\"written\",\"run\":1}\n"
    );
    if !node_available() {
        return;
    }
    let script = dir.join("program.mjs");
    let built =
        lsc_in(&dir, &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    for script in [script.clone(), poisoned(&script)] {
        let out = Command::new(node()).arg(&script).current_dir(&dir).output().unwrap();
        assert_same(&script.display().to_string(), &out, &native);
    }
}

/// Each misuse names what to write instead, with no hidden name.
#[test]
fn misuse_says_what_to_write() {
    let dir = fresh("errors");
    let head = "fn main[stdio, log]() -> null | IoError:\n";
    let writer = format!("{head}  w = stdio.output.writer()\n");
    let cases: Vec<(String, &str)> = vec![
        (format!("{head}  e = stdio.stderr\n  null\n"), "standard error's Stream is `stdio.error`"),
        (
            format!("{head}  e = stdio.error()\n  null\n"),
            "`stdio.error` is a Stream, a field: write it with no `()`",
        ),
        (
            format!("{head}  x <= stdio.readline(\"q\")\n  null\n"),
            "`line <= stdio.prompt(question)` writes the question",
        ),
        (
            format!("{head}  x <= stdio.prompt(\"a\", \"b\")\n  null\n"),
            "write `line <= stdio.prompt(\"Name? \")`",
        ),
        (
            format!("{head}  x = stdio.prompt(\"q\")\n  null\n"),
            "`stdio.prompt` waits for I/O; write `x <= stdio.prompt(...)`",
        ),
        ("fn main():\n  x <= stdio.prompt(\"q\")\n".to_string(), "needs `stdio`"),
        (
            format!("{head}  w = stdio.output.writer(1, 2)\n  null\n"),
            "write `w = s.writer()` for a 64 KiB buffer, or `w = s.writer(buffer_bytes: 4096)`",
        ),
        (
            format!("{head}  w = stdio.output.writer(buffer_bytes: 99999999)\n  null\n"),
            "`buffer_bytes:` is the buffer's size in bytes, from 0",
        ),
        (
            format!("{head}  w = stdio.output.writer(bytes: 5)\n  null\n"),
            "where the receiver is a Stream, its `writer` takes `buffer_bytes:`",
        ),
        (
            format!("{head}  w <= stdio.output.writer()\n  null\n"),
            "nothing to wait for: `writer` makes a Writer and does not do I/O; write `w = stdio.output.writer()`",
        ),
        (
            format!("{writer}  now w.close()\n  null\n"),
            "a Writer has no `close`: write what it holds with `r <= w.flush()`",
        ),
        (
            format!("{writer}  await w.println(\"x\")\n  null\n"),
            "`writeLine(text)` writes the text and a line feed",
        ),
        (format!("{writer}  await w.writeString(\"x\")\n  null\n"), "`writeText(text)` writes the text"),
        (
            format!("{writer}  await w.foo()\n  null\n"),
            "a Writer has `write(bytes)`, `writeText(text)`, `writeLine(text)` and `flush()`",
        ),
        (
            format!("{writer}  w.writeLine(\"x\")\n  null\n"),
            "a Writer's `writeLine` waits for I/O; write `await w.writeLine(text)`",
        ),
        (
            format!("{writer}  r = w.flush()\n  null\n"),
            "a Writer's `flush` waits for I/O; write `r <= w.flush()`",
        ),
        (
            format!("{writer}  await w.write(\"text\")\n  null\n"),
            "for text, write `w.writeText(s)`, or `w.writeLine(s)` for a line",
        ),
        (format!("{writer}  await w.writeLine(5)\n  null\n"), "for bytes, write `w.write(b)`"),
        (
            format!("{writer}  await w.writeLine()\n  null\n"),
            "a Writer's `writeLine` takes the text, one `str`, found 0",
        ),
        (format!("{writer}  await w.flush(1)\n  null\n"), "a Writer's `flush` takes no arguments, found 1"),
        (format!("{writer}  x = w.stream\n  null\n"), "a Writer is a handle with no fields"),
        (format!("{writer}  x: int = w\n  null\n"), "expected `int`, found `Writer`"),
        (
            format!(
                "{writer}  w2 = Writer(stream: stdio.output, cell: Channel<int>(capacity: 1), size: 1)\n  null\n"
            ),
            "a Writer comes from a Stream's `writer()`, not a literal",
        ),
        (
            "fn writer(s: Stream) -> int:\n  1\n\nfn main[stdio]():\n  x = stdio.output.writer()\n"
                .to_string(),
            "`.writer()` is `Stream`'s built-in method `writer`, not your function `writer`, which takes this receiver too",
        ),
        ("import lsc/log\n\nfn main(): pass\n".to_string(), "write `import lsc/log as logger`"),
        // A Writer's methods, or other languages' names, on the Stream.
        (
            format!("{head}  await stdio.output.writeLine(\"x\")!\n  null\n"),
            "`w = s.writer()` makes a buffered Writer of the Stream",
        ),
        (
            format!("{head}  r <= stdio.output.flush()\n  null\n"),
            "`w = s.writer()` makes a buffered Writer of the Stream",
        ),
        (
            format!("{head}  w = stdio.output.bufferedWriter()\n  null\n"),
            "`w = s.writer()` makes a buffered Writer of the Stream",
        ),
    ];
    for (index, (source, expected)) in cases.iter().enumerate() {
        let path = dir.join(format!("case{index}.lsc"));
        std::fs::write(&path, source).unwrap();
        let out = lsc(&["check", "--dev", path.to_str().unwrap()]);
        assert!(!out.status.success(), "case {index} compiled:\n{source}");
        let stderr = text(&out.stderr);
        assert!(stderr.contains(expected), "case {index}: expected `{expected}` in:\n{stderr}");
        assert!(!stderr.contains("lsc-builtin"), "case {index} shows a hidden name:\n{stderr}");
    }
    // A Writer's and a prompt's own errors name `lsc doc streams`, as does
    // a Writer's method called on the Stream.
    for (index, body) in
        ["  w.writeLine(\"x\")\n", "  await stdio.output.writeLine(\"x\")!\n"].iter().enumerate()
    {
        let path = dir.join(format!("topic{index}.lsc"));
        std::fs::write(&path, format!("{writer}{body}  null\n")).unwrap();
        let out = lsc(&["check", "--dev", path.to_str().unwrap()]);
        assert!(text(&out.stderr).contains("`lsc doc streams`"), "{}", text(&out.stderr));
    }
}

/// `lsc doc streams` names each new method, and `lsc doc logging` the
/// package's calls.
#[test]
fn lsc_doc_names_each_call() {
    let out = lsc(&["doc", "streams"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let doc = text(&out.stdout);
    for name in [
        "s.writer()",
        "w.write(bytes)",
        "w.writeText(text)",
        "w.writeLine(text)",
        "w.flush()",
        "stdio.prompt(question)",
        "141",
    ] {
        assert!(doc.contains(name), "`lsc doc streams` does not name {name}");
    }
    let out = lsc(&["doc", "logging"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let doc = text(&out.stdout);
    for name in [
        "import lsc/log as logger",
        "logger.new()",
        ".level(name)",
        ".jsonLines()",
        ".with(fields)",
        "logger.field(key, value)",
        "l.line(level, m)",
        "l.enabled(level)",
    ] {
        assert!(doc.contains(name), "`lsc doc logging` does not name {name}");
    }
    let out = lsc(&["doc", "capabilities"]);
    assert!(
        text(&out.stdout).contains("`stdio.error`"),
        "`lsc doc capabilities` does not name `stdio.error`"
    );
}
