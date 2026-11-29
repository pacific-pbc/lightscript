//! A Stream's buffered Reader, stdlib S1-16 (docs/reference.md, "Streams";
//! `lsc doc streams`): `r = s.reader()`, then `readLine`, `lines`,
//! `readUntil`, `readAll` and `readText`, each with `max_bytes:` and a
//! `timeout_ms:` deadline for the whole call. The hidden module
//! `compiler/lsc2/carried/stream_reader.lsc` implements it for both targets.
//!
//! Each program runs natively, on node, and on node under
//! `tests/golden_node.rs`'s poisoned prelude plus its `PROC_GATES`, as
//! tests/proc_output.rs does; standard output, standard error and the exit
//! status must match byte for byte. Standard input, where a program reads
//! it, comes in pieces, with a pause before each, so that a line or a
//! delimiter spans reads. Where a result depends on when a piece comes,
//! the piece waits in the pipe before the program starts, or comes once
//! the program has written a line that says where it is (`When`), never
//! at a time counted from the start: under load, node's start alone takes
//! seconds (a build host, Nov 3).

mod cpu_limit;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/socket_link.rs"]
mod socket_link;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

use std::io::{Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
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

/// A fresh directory for one test, under this test binary's temporary
/// directory. It is never reused, so no test removes anything.
fn fresh(name: &str) -> PathBuf {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("stream_reader").join(format!("{name}-{}", unique()));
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

fn build(name: &str, source: &str) -> Built {
    build_with(name, source, &[])
}

/// `build`, with `native` before the source of the native build, as in
/// `--memory 8_mib`.
fn build_with(name: &str, source: &str, native_args: &[&str]) -> Built {
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let mut args = vec!["build", "--dev"];
    args.extend_from_slice(native_args);
    args.extend_from_slice(&[src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    let out = lsc(&args);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    // The hidden module checks with no warning: each would point into this
    // program's file.
    assert!(!text(&out.stderr).contains("warning"), "{name}: native build warns: {}", text(&out.stderr));
    let node = dir.join(format!("{name}.mjs"));
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        node.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: node build warns: {}", text(&out.stderr));
    let poisoned = poisoned(&node);
    Built { native, node, poisoned }
}

/// Standard input in pieces: each piece is written after its pause, and
/// standard input closes after the last. A pause only splits the reads:
/// what such a program prints does not depend on how long it is.
type Feed<'a> = &'a [(u64, &'a [u8])];

/// When a piece of standard input is written, for a program whose result
/// depends on it.
#[derive(Clone, Copy, Debug)]
enum When<'a> {
    /// Before the program starts: the piece waits in the pipe.
    Before,
    /// This many milliseconds after the piece before, or after the start.
    /// Sleeps only run long, so this bounds the gap from below.
    Pause(u64),
    /// Once the program's standard output holds this text, which it
    /// writes when it has got to where the piece may come.
    Seen(&'a str),
}

/// Standard input as pieces, each with when it is written; it closes
/// after the last.
type Script<'a> = &'a [(When<'a>, &'a [u8])];

fn script<'a>(feed: Feed<'a>) -> Vec<(When<'static>, &'a [u8])> {
    feed.iter().map(|&(pause, bytes)| (When::Pause(pause), bytes)).collect()
}

/// Standard output so far, and whether it has ended, for a writer that
/// waits for a `When::Seen` text.
type Seen = Arc<(Mutex<(Vec<u8>, bool)>, Condvar)>;

/// Waits until standard output holds `text`; false if it ended first.
fn wait_for(seen: &Seen, text: &str) -> bool {
    let (lock, changed) = &**seen;
    let mut state = lock.lock().unwrap();
    loop {
        if state.0.windows(text.len()).any(|w| w == text.as_bytes()) {
            return true;
        }
        if state.1 {
            return false;
        }
        state = changed.wait(state).unwrap();
    }
}

/// Runs `cmd` with an empty environment and `feed` as standard input
/// (`run_script`).
fn run(cmd: Command, feed: Feed) -> Output {
    run_script(cmd, &script(feed)).0
}

/// Runs `cmd` with an empty environment and `script` as standard input,
/// and fails after 30 seconds of a quiet box's time
/// (tests/cpu_limit/'s `Backstop`). Returns the output and the time the
/// run took on that clock.
fn run_script(mut cmd: Command, script: Script) -> (Output, Duration) {
    let (stdin, mut input) = std::io::pipe().unwrap();
    let mut before = 0;
    for (when, bytes) in script {
        if matches!(when, When::Before) {
            // No one reads yet: what waits must fit the pipe's buffer.
            before += bytes.len();
            assert!(before <= 4096, "{before} bytes before the start");
            input.write_all(bytes).unwrap();
        }
    }
    cmd.env_clear().stdin(stdin).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    // `cmd` holds a copy of the read end: without it, a write after the
    // program has ended fails rather than waits.
    drop(cmd);
    let seen: Seen = Arc::new((Mutex::new((Vec::new(), false)), Condvar::new()));
    let stdout = {
        let seen = seen.clone();
        let mut pipe = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            loop {
                let n = pipe.read(&mut buffer).unwrap_or(0);
                let (lock, changed) = &*seen;
                let mut state = lock.lock().unwrap();
                if n == 0 {
                    state.1 = true;
                } else {
                    state.0.extend_from_slice(&buffer[..n]);
                }
                changed.notify_all();
                if n == 0 {
                    return;
                }
            }
        })
    };
    let stderr = {
        let mut pipe = child.stderr.take().unwrap();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            pipe.read_to_end(&mut bytes).ok();
            bytes
        })
    };
    // The pieces after the start, each with its pause or the text it
    // waits for, owned by the writer's thread.
    let pieces: Vec<(u64, Option<String>, Vec<u8>)> = script
        .iter()
        .filter_map(|(when, bytes)| match *when {
            When::Before => None,
            When::Pause(ms) => Some((ms, None, bytes.to_vec())),
            When::Seen(text) => Some((0, Some(text.to_string()), bytes.to_vec())),
        })
        .collect();
    let writer = {
        let seen = seen.clone();
        std::thread::spawn(move || {
            for (pause, wanted, bytes) in pieces {
                std::thread::sleep(Duration::from_millis(pause));
                if let Some(wanted) = wanted
                    && !wait_for(&seen, &wanted)
                {
                    return;
                }
                // A program that has stopped reading may have closed its end.
                if input.write_all(&bytes).and_then(|()| input.flush()).is_err() {
                    return;
                }
            }
        })
    };
    let mut clock = cpu_limit::Backstop::reading_every(Duration::from_secs(30), Duration::from_millis(10));
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if clock.passed() {
            child.kill().ok();
            child.wait().ok();
            let (lock, _) = &*seen;
            let so_far = text(&lock.lock().unwrap().0);
            panic!("{} (standard output so far: {so_far:?})", clock.report());
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    clock.passed();
    stdout.join().unwrap();
    writer.join().unwrap();
    let out = std::mem::take(&mut seen.0.lock().unwrap().0);
    (Output { status, stdout: out, stderr: stderr.join().unwrap() }, clock.counted())
}

fn assert_same(label: &str, out: &Output, native: &Output) {
    assert_eq!(
        text(&out.stdout),
        text(&native.stdout),
        "{label}: standard output (stderr: {})",
        text(&out.stderr)
    );
    assert_eq!(out.stderr, native.stderr, "{label}: standard error bytes");
    assert_eq!(out.status.code(), native.status.code(), "{label}: exit status");
    assert_eq!(out.status.signal(), native.status.signal(), "{label}: signal");
}

/// Runs `b` natively, on node and on node poisoned, each with `args` and
/// `feed`; every run must match native's. Returns native's output.
fn same(b: &Built, args: &[&str], feed: Feed) -> Output {
    same_script(b, args, &script(feed))
}

/// `same`, with `script` as standard input.
fn same_script(b: &Built, args: &[&str], script: Script) -> Output {
    let mut cmd = Command::new(&b.native);
    cmd.args(args);
    let native = run_script(cmd, script).0;
    for (label, js) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let mut cmd = Command::new(node());
        cmd.arg(js).args(args);
        assert_same(label, &run_script(cmd, script).0, &native);
    }
    native
}

/// Runs a program with `feed` on every target, and checks its output.
fn expect(name: &str, source: &str, feed: Feed, expected: &str) {
    expect_script(name, source, &script(feed), expected);
}

/// `expect`, with `script` as standard input.
fn expect_script(name: &str, source: &str, script: Script, expected: &str) {
    if !node_available() {
        return;
    }
    let native = same_script(&build(name, source), &[], script);
    assert_eq!(text(&native.stdout), expected, "{name} (stderr: {})", text(&native.stderr));
    assert!(native.status.success(), "{name}: {:?} (stderr: {})", native.status, text(&native.stderr));
}

/// `readLine` ends a line at `\n` and drops a `\r` before it; the last line
/// may have no line end, and `End` follows it. `readUntil` takes a byte or
/// `Bytes`, which a read may split, and drops the delimiter. `readText` and
/// `readAll` take the rest; after the end, `readAll` is empty.
#[test]
fn reads_lines_pieces_and_the_rest() {
    let source = r#"
fn main[stdio, log]() -> null | IoError | Utf8Error:
  r = stdio.input.reader()
  a <= r.readLine()
  print(a)
  b <= r.readLine()
  print(b)
  c <= r.readUntil(44)
  print(c)
  d <= r.readUntil("--".bytes())
  if d is Bytes: print(d.text()!)
  e <= r.readLine()
  print(e)
  f <= r.readText()
  print(f!.length())
  print(f!)
  g <= r.readLine()
  print(g)
  h <= r.readAll()
  print(h!.length())
  i <= r.readUntil(10)
  print(i)
  null
"#;
    let feed: Feed =
        &[(0, b"one\r\n"), (40, b"\n"), (40, b"x,y-z-"), (40, b"-tail\n"), (40, b"last\nno newline")];
    expect("pieces", source, feed, "one\n\nBytes(78)\ny-z\ntail\n15\nlast\nno newline\nEnd\n0\nEnd\n");
}

/// `lines()` gives each line to a `for` loop, a last one with no line end
/// too, and ends at `End`. `readLine` reads on where it stopped, and a
/// Reader of a Stream that has ended gives `End` again.
#[test]
fn lines_feed_a_loop() {
    let source = r#"
fn main[stdio, log]():
  r = stdio.input.reader()
  first <= r.readLine()
  print(first)
  let count = 0
  for line in r.lines():
    if line is str:
      print(f'[${line}]')
      now count = count.add(1, saturate)
  print(count)
  again <= r.readLine()
  print(again)
  for line in r.lines():
    print("never")
"#;
    let feed: Feed = &[(0, b"head\nalpha\r\nbe"), (40, b"ta\n\n"), (40, b"gamma")];
    expect("lines", source, feed, "head\n[alpha]\n[beta]\n[]\n[gamma]\n4\nEnd\n");
}

/// `max_bytes:` caps a line or a piece: a longer one is `tooLarge`, and the
/// next call reads the one after it, however much of the long one came
/// first. A `\r` before the `\n` does not count. In `lines()`, the error is
/// the last item. `readAll` and `readText` take a cap of their own.
#[test]
fn a_line_over_the_cap_is_too_large_and_skipped() {
    let source = concat!(
        r#"
fn show(label: str, x: str | Bytes | End | IoError):
  if x is IoError: print(f'${label}: ${kindOf(x)}: ${x.message}')
  elif x is str: print(f'${label}: ${x}')
  elif x is Bytes: print(f'${label}: ${x.length()} bytes')
  else: print(f'${label}: not a line')

fn main[stdio]():
  r = stdio.input.reader()
  a <= r.readLine(max_bytes: 4)
  show("exact", a)
  b <= r.readLine(max_bytes: 4)
  show("over", b)
  c <= r.readLine(max_bytes: 4)
  show("after", c)
  d <= r.readLine(max_bytes: 8)
  show("long", d)
  e <= r.readLine(max_bytes: 8)
  show("next", e)
  f <= r.readUntil(0, max_bytes: 3)
  show("piece", f)
  g <= r.readUntil(0, max_bytes: 3)
  show("piece after", g)
  for line in r.lines(max_bytes: 5):
    show("loop", line)
  h <= r.readLine()
  show("on", h)
  i <= r.readAll(max_bytes: 3)
  show("all", i)
"#,
        kind_of!()
    );
    let long = vec![b'a'; 3000];
    let feed: Feed = &[
        (0, b"abcd\r\nabcde\nok\n"),
        (40, &long),
        (40, &long),
        (40, b"\nnext\n"),
        (40, b"abcd\x00ab\x00"),
        (40, b"one\ntoolong\n"),
        (40, b"two\nrest of it"),
    ];
    expect(
        "caps",
        source,
        feed,
        "exact: abcd\n\
over: tooLarge: a line is over 4 bytes\n\
after: ok\n\
long: tooLarge: a line is over 8 bytes\n\
next: next\n\
piece: tooLarge: a piece is over 3 bytes\n\
piece after: 2 bytes\n\
loop: one\n\
loop: tooLarge: a line is over 5 bytes\n\
on: two\n\
all: tooLarge: the rest of the stream is over 3 bytes\n",
    );
}

/// `timeout_ms:` bounds the whole call: bytes that trickle in, each read in
/// time, do not hold it past its deadline. What a call that times out read
/// stays for the next call. `timeout_ms: 0` takes a line already read, and
/// waits for none. The trickle starts once the program says it reads, and
/// lasts 1.6 s; the last line comes once the poll has printed.
#[test]
fn the_deadline_covers_the_whole_call() {
    let source = concat!(
        r#"
fn main[stdio, clock, log]():
  r = stdio.input.reader()
  print("reading")
  start = clock.monoNs()
  a <= r.readLine(timeout_ms: 400)
  took = clock.monoNs().sub(start, saturate) / 1000000
  if a is IoError: print(f'trickle: ${kindOf(a)}: ${a.message}')
  print(took >= 350 and took < 1300)
  b <= r.readLine()
  if b is str: print(f'kept: ${b.length()} ${b}')
  c <= r.readLine()
  print(c)
  d <= r.readLine(timeout_ms: 0)
  print(d)
  e <= r.readLine(timeout_ms: 0)
  if e is IoError: print(f'poll: ${kindOf(e)}')
  f <= r.readLine(timeout_ms: 5000)
  print(f)
  g <= r.readLine(timeout_ms: 5000)
  print(g)
"#,
        kind_of!()
    );
    let mut feed: Vec<(When, &[u8])> = vec![(When::Seen("reading\n"), b"x")];
    for _ in 0..15 {
        feed.push((When::Pause(100), b"x"));
    }
    // One write, so `two` comes with `one`, and `d`'s poll finds it read.
    feed.push((When::Pause(100), b"\none\ntwo\n"));
    feed.push((When::Seen("poll: timedOut\n"), b"three\n"));
    expect_script(
        "deadline",
        source,
        &feed,
        "reading\ntrickle: timedOut: timed out\ntrue\nkept: 16 xxxxxxxxxxxxxxxx\none\ntwo\npoll: timedOut\nthree\nEnd\n",
    );
}

/// A call whose deadline passes just after a read that brought bytes, as
/// `timeout_ms: 0` does when part of a line has come, keeps those bytes:
/// the next call gives the whole line. `ab` waits in the pipe before the
/// program starts, and the rest of the line comes once the poll has
/// printed (a build host, Nov 3: with `ab` at the start and the rest 600 ms later,
/// node's start under load took past both, and the poll read it all).
#[test]
fn a_poll_keeps_the_part_of_a_line_it_read() {
    let source = concat!(
        r#"
fn main[stdio, log]():
  r = stdio.input.reader()
  a <= r.readLine(timeout_ms: 0)
  if a is IoError: print(f'poll: ${kindOf(a)}')
  b <= r.readLine()
  print(b)
  c <= r.readLine()
  print(c)
"#,
        kind_of!()
    );
    expect_script(
        "poll",
        source,
        &[(When::Before, b"ab"), (When::Seen("poll: timedOut\n"), b"c\n")],
        "poll: timedOut\nabc\nEnd\n",
    );
}

/// A line that is not UTF-8 is an `InvalidDataError`, as
/// `fs.readTextStrict` gives for a file, never a `Utf8Error`, and the next call
/// reads the next line; `readText` is strict too. The message counts the
/// valid bytes before the bad one, from the line's or the text's start.
/// `readLineLossy`, `readTextLossy` and `b.textLossy()` on what
/// `readUntil` gives put U+FFFD in place of each bad sequence, however the
/// reads split a character.
#[test]
fn text_is_strict_utf8_unless_lossy() {
    let source = concat!(
        r#"
fn main[stdio, log]():
  r = stdio.input.reader()
  a <= r.readLine()
  if a is IoError: print(f'bad line: ${kindOf(a)}: ${a.message}: ${a.path ?: "no path"}')
  b <= r.readLine()
  print(b)
  c <= r.readUntil(10)
  if c is Bytes: print(c.textLossy())
  d <= r.readLineLossy()
  print(d)
  e <= r.readLine()
  print(e)
  f <= r.readText()
  if f is IoError: print(f'bad text: ${kindOf(f)}: ${f.message}')
"#,
        kind_of!()
    );
    let feed: Feed = &[
        (0, b"ok\xff\n"),
        (40, b"fine\n\xe2\x82"),
        (40, b"\xac and \xff\n"),
        (40, b"lossy \xe2\x82"),
        (40, b"\xac \xfe\n\xe2\x82\xac\n"),
        (40, b"hello\xc3"),
    ];
    expect(
        "utf8",
        source,
        feed,
        "bad line: invalidData: invalid UTF-8 at byte 2: no path\nfine\n\u{20ac} and \u{fffd}\nlossy \u{20ac} \u{fffd}\n\u{20ac}\nbad text: invalidData: invalid UTF-8 at byte 5\n",
    );
    let lossy = concat!(
        r#"
fn main[stdio, log]():
  r = stdio.input.reader()
  a <= r.readLineLossy(max_bytes: 3)
  if a is IoError: print(kindOf(a))
  b <= r.readTextLossy(max_bytes: 100)
  print(b)
  c <= r.readLineLossy()
  print(c)
"#,
        kind_of!()
    );
    expect(
        "lossy",
        lossy,
        &[(0, b"toolong\nhello \xc3"), (40, b"\xa9 and \xc3")],
        "tooLarge\nhello \u{e9} and \u{fffd}\nEnd\n",
    );
}

/// A Reader is a handle: a copy, a function's argument or a task's, reads
/// the same bytes, and tasks that read one at once take turns, so each line
/// goes to one of them, whole.
#[test]
fn copies_share_and_tasks_take_turns() {
    let source = r#"
fn drain(r: Reader) -> (int, int):
  let count = 0
  let sum = 0
  while true:
    line <= r.readLine()
    if line is not str: break
    n = int.parse(line)
    if n is int:
      now count = count.add(1, saturate)
      now sum = sum.add(n, saturate)
  (count, sum)

fn main[stdio, task, log]():
  r = stdio.input.reader()
  copy = r
  first <= copy.readLine()
  print(first)
  a = task drain(r)
  b = task drain(copy)
  ra <= a
  rb <= b
  (ca, sa) = ra
  (cb, sb) = rb
  print(ca.add(cb, saturate))
  print(sa.add(sb, saturate))
"#;
    let mut all = String::from("header\n");
    for i in 1..=300 {
        all.push_str(&format!("{i}\n"));
    }
    let bytes = all.into_bytes();
    let (one, two) = bytes.split_at(bytes.len() / 2);
    expect("tasks", source, &[(0, one), (30, two)], "header\n300\n45150\n");
}

/// A Reader over a child's standard output and standard error, and over a
/// Unix socket, in both directions: a server task reads lines from its
/// client, and the client reads the server's replies.
#[test]
fn reads_a_child_and_a_socket() {
    if !node_available() {
        return;
    }
    let source = r#"
fn serve(l: Listener) -> int | IoError:
  c <= l.accept()
  conn = c!
  r = conn.reader()
  let served = 0
  for line in r.lines(timeout_ms: 10000):
    text = line!
    await conn.write(f'got ${text}\r\n'.bytes())!
    now served = served.add(1, saturate)
  now conn.close()
  served

fn main[proc, listen, net, args, task, log]() -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", "printf 'a\\nb\\n'; printf 'e1\\ne2' >&2"])
  child = started!
  out = child.stdout.reader()
  err = child.stderr.reader()
  for line in out.lines():
    print(f'out: ${line!}')
  rest <= err.readText()
  print(f'err: ${rest!.length()} bytes')
  code <= child.wait()
  print(code!)
  path = args.list().get(0) ?: "missing"
  bound <= listen.unix(path)
  l = bound!
  h = task serve(l)
  talked <= talk(path)
  served <= h
  print(served)
  now l.close()
  talked

fn talk[net](path: str) -> null | IoError:
  dialed <= net.unix(path)
  s = dialed!
  replies = s.reader()
  for word in ["one", "two"]:
    await s.write(word.bytes())!
    await s.write("\n".bytes())!
    reply <= replies.readLine(timeout_ms: 10000)
    print(reply)
  now s.close()
  null
"#;
    let b = build("socket", source);
    // In the system's temporary folder where the path fits `sun_path`,
    // else /tmp (tests/support/socket_link.rs; a Mac CI host refuses /tmp).
    let mut index = 0;
    let mut path = || {
        index += 1;
        socket_link::socket_path(&format!("lsc-stream-reader-{}-{index}.sock", unique()))
    };
    let native = run(
        {
            let mut cmd = Command::new(&b.native);
            cmd.arg(path());
            cmd
        },
        &[],
    );
    assert_eq!(
        text(&native.stdout),
        "out: a\nout: b\nerr: 5 bytes\n0\ngot one\ngot two\n2\n",
        "stderr: {}",
        text(&native.stderr)
    );
    for script in [&b.node, &b.poisoned] {
        let mut cmd = Command::new(node());
        cmd.arg(script).arg(path());
        assert_same(&script.display().to_string(), &run(cmd, &[]), &native);
    }
}

/// A chat driver (`chatDrive`, in an app's clip/cli/entry/chat.lsc) polls standard input
/// with `input.read(max: 4096, timeout_ms: 25)`, keeps the bytes in a
/// `pending` buffer, finds each `\n` byte by byte, caps a line at 1 MiB,
/// decodes it as UTF-8 and sends each line that is not blank, doing its
/// other work between polls. This is that loop with a Reader: the same
/// polls, with no buffer, splitter or cap of its own.
#[test]
fn a_hand_rolled_line_splitter_becomes_a_reader() {
    let source = r#"
fn failure(code: str, message: str) -> str:
  f'${code}: ${message}'

fn chatDrive[log](input: Stream | null) -> str:
  let eof = input is null
  let polls = 0
  let sent = 0
  lines = if input is Stream: input.reader() else: null
  while not eof:
    now polls = polls.add(1, saturate)
    if lines is Reader:
      line <= lines.readLine(max_bytes: 1048576, timeout_ms: 25)
      if line is End:
        now eof = true
      elif line is IoError:
        if line is TooLargeError: return failure("chat_input", "Input line exceeds 1 MiB.")
        if line is InvalidDataError: return failure("chat_input", "Input line is not valid UTF-8.")
        if line is not TimedOutError: return failure("chat_input", line.message)
      elif line.trim() != "":
        print(f'send: ${line}')
        now sent = sent.add(1, saturate)
  print(polls > sent.add(1, saturate))
  f'done: ${sent} sent'

fn main[stdio, log]():
  print(chatDrive(stdio.input).await)
"#;
    let big = vec![b'z'; 1024 * 1024 + 10];
    expect(
        "chat",
        source,
        &[
            (0, b"hello\n"),
            (150, b"  \nwor"),
            (150, b"ld\r\n"),
            (150, "caf\u{e9}\n".as_bytes()),
            (150, b"last"),
        ],
        "send: hello\nsend: world\nsend: caf\u{e9}\nsend: last\ntrue\ndone: 4 sent\n",
    );
    expect(
        "chat-long",
        source,
        &[(0, b"first\n"), (100, &big), (100, b"\n")],
        "send: first\nchat_input: Input line exceeds 1 MiB.\n",
    );
    expect(
        "chat-bad",
        source,
        &[(0, b"first\n\xc3\x28\n")],
        "send: first\nchat_input: Input line is not valid UTF-8.\n",
    );
}

/// A cap or deadline below 0, and an empty delimiter, are `invalid`, and
/// the call reads nothing: the next call reads on, also when what it reads
/// next, an empty line here, came with an earlier read. In `lines()`, the
/// error is the first item.
#[test]
fn a_cap_or_deadline_below_zero_reads_nothing() {
    let source = concat!(
        r#"
fn kind(x: str | Bytes | End | IoError) -> str:
  if x is IoError: return f'${kindOf(x)}: ${x.message}'
  if x is str: return f'[${x}]'
  "read"

fn main[stdio, log]():
  r = stdio.input.reader()
  let cap = 0
  now cap = cap - 1
  a <= r.readLine(max_bytes: cap)
  print(kind(a))
  b <= r.readLine(timeout_ms: cap)
  print(kind(b))
  c <= r.readUntil("".bytes())
  print(kind(c))
  d <= r.readAll(max_bytes: cap)
  print(kind(d))
  e <= r.readLine()
  print(kind(e))
  f <= r.readLine(max_bytes: cap)
  print(kind(f))
  g <= r.readUntil(10, timeout_ms: cap)
  print(kind(g))
  for line in r.lines(timeout_ms: cap):
    print(f'loop: ${kind(line)}')
  h <= r.readLine()
  print(kind(h))
  i <= r.readLine()
  print(kind(i))
"#,
        kind_of!()
    );
    expect(
        "invalid",
        source,
        &[(0, b"line\n\nb\n")],
        "invalid: max_bytes is below 0\n\
invalid: timeout_ms is below 0\n\
invalid: the delimiter is empty\n\
invalid: max_bytes is below 0\n\
[line]\n\
invalid: max_bytes is below 0\n\
invalid: timeout_ms is below 0\n\
loop: invalid: timeout_ms is below 0\n\
[]\n\
[b]\n",
    );
}

/// What each misuse says, and what to write instead. No message names the
/// hidden module.
#[test]
fn misuse_says_what_to_write() {
    let dir = fresh("errors");
    let head = "fn main[stdio]():\n  r = stdio.input.reader()\n";
    let cases: Vec<(String, &str)> = vec![
        (format!("{head}  line = r.readLine()\n"), "a Reader's `readLine` waits for I/O; write `line <= r.readLine()`"),
        (format!("{head}  x = r.readUntil(0, max_bytes: 9)\n"), "a Reader's `readUntil` waits for I/O"),
        (format!("{head}  x <= r.lines()\n"), "nothing to wait for: a Reader's `lines` does not do I/O itself"),
        ("fn main[stdio]():\n  r <= stdio.input.reader()\n".to_string(), "write `r = stdio.input.reader()`"),
        ("fn main[stdio]():\n  r = stdio.input.reader(4096)\n".to_string(), "`reader` makes a Reader and takes no arguments"),
        (format!("{head}  x <= r.readLine(5)\n"), "takes only the labels `max_bytes:` and `timeout_ms:`, found 1 unlabeled argument"),
        (format!("{head}  x <= r.readUntil()\n"), "takes a delimiter, then only the labels"),
        (format!("{head}  x <= r.readLine(timeout: 5)\n"), "unexpected argument label `timeout`: write `timeout_ms:`"),
        (format!("{head}  x <= r.readLine(max: 5)\n"), "unexpected argument label `max`: write `max_bytes:`"),
        (format!("{head}  x <= r.readUntil(delimiter: 0)\n"), "`readUntil` takes its delimiter first, without a label"),
        (format!("{head}  x <= r.readLine(max_bytes: 5, 9)\n"), "`readLine` takes only the labels `max_bytes:` and `timeout_ms:`"),
        (format!("{head}  x <= r.readLine(5, 9)\n"), "takes only the labels `max_bytes:` and `timeout_ms:`, found 2 unlabeled arguments"),
        (format!("{head}  x <= r.readUntil(0, timeout_ms: \"9\", max_bytes: 1)\n"), "`timeout_ms:` takes an `int`"),
        (format!("{head}  x <= r.readLine(max_bytes: 5, max_bytes: 9)\n"), "`max_bytes:` is given twice"),
        (format!("{head}  x <= r.readUntil(max_bytes: 5, 0)\n"), "`readUntil` takes its labels last, after the delimiter"),
        (format!("{head}  x <= r.readLine(1, max_bytes: 5)\n"), "`readLine` takes no argument before its labels, found 1"),
        (format!("{head}  x <= r.readUntil(\",\")\n"), "the delimiter is one byte, as in `10` or `0`, or `Bytes`"),
        (format!("{head}  x <= r.readLine(max_bytes: \"9\")\n"), "`max_bytes:` takes an `int`"),
        (format!("{head}  x <= r.readline()\n"), "`readLine()` reads a line: `line <= r.readLine()`"),
        (format!("{head}  x <= r.readTextLossy(5)\n"), "a Reader's `readTextLossy` takes only the labels"),
        (format!("{head}  x = r.readLineLossy(timeout_ms: 5)\n"), "a Reader's `readLineLossy` waits for I/O"),
        (format!("{head}  x <= r.readlossy()\n"), "`readTextLossy()` reads every byte to the end, with U+FFFD"),
        (format!("{head}  x <= r.read(max: 5)\n"), "for chunks, read the Stream itself"),
        (format!("{head}  x = r.stream\n"), "a Reader is a handle with no fields"),
        (format!("{head}  it = r.lines()\n  x = it.done\n"), "a Reader's `lines()` gives an iterator with no fields"),
        (format!("{head}  r2 = Reader(stream: stdio.input, cell: Channel<int>(capacity: 1))\n"), "a Reader comes from a Stream's `reader()`, not a literal"),
        (format!("{head}  x = r.take(\"\".bytes(), 1, null, 1)\n"), "unknown method `take` for `Reader`"),
        (format!("{head}  x: int = r\n"), "expected `int`, found `Reader`"),
        (format!("{head}  t = clock.monoNs()\n"), "`clock.monoNs` needs `clock`; `main` does not hold it"),
        (
            "fn main[stdio]() -> null | IoError:\n  r = stdio.input.reader()\n  while line <:= r.readLine():\n    pass\n  null\n".to_string(),
            "loop over a Reader's lines with `for line in r.lines():`",
        ),
        ("fn main[stdio]():\n  x <= stdio.input.readLine()\n".to_string(), "`r = s.reader()` makes a buffered Reader of the Stream"),
        // The built-in method wins over a program's own `reader` that takes
        // the Stream (by design); one that does not take it is no matter.
        (
            "fn reader(s: Stream) -> int:\n  1\n\nfn main[stdio]():\n  r = stdio.input.reader()\n".to_string(),
            "`.reader()` is `Stream`'s built-in method `reader`, not your function `reader`",
        ),
        // A Reader's labels on a method that is not a Reader's, with a
        // Reader in the program and without one.
        (
            format!("struct Log:\n  text: str\n\n  fn readLine(self) -> str:\n    self.text\n\n{head}  x = Log(text: \"a\").readLine(max_bytes: 3)\n"),
            "`readLine` takes no labels here: `max_bytes:` and `timeout_ms:` are the labels of a Reader's methods",
        ),
        (
            "struct Log:\n  text: str\n\n  fn lines(self) -> str:\n    self.text\n\nfn main():\n  x = Log(text: \"a\").lines(timeout_ms: 3)\n".to_string(),
            "`lines` takes no labels here: `max_bytes:` and `timeout_ms:` are the labels of a Reader's methods",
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
    // `:=` on another value that ends with `End` gets no Reader's help.
    let path = dir.join("walrus.lsc");
    std::fs::write(
        &path,
        "fn f(i: int) -> int | End:\n  if i > 2: return End\n  i\n\nfn main():\n  while v := f(0):\n    pass\n",
    )
    .unwrap();
    let out = lsc(&["check", "--dev", path.to_str().unwrap()]);
    let stderr = text(&out.stderr);
    assert!(stderr.contains("bind the value, then test `if v is End: break`"), "{stderr}");
    assert!(!stderr.contains("Reader"), "{stderr}");
    // A Reader's own errors name `lsc doc streams`.
    let path = dir.join("topic.lsc");
    std::fs::write(&path, format!("{head}  line = r.readLine()\n")).unwrap();
    let out = lsc(&["check", "--dev", path.to_str().unwrap()]);
    assert!(text(&out.stderr).contains("`lsc doc streams`"), "{}", text(&out.stderr));
}

/// A program's own methods named as a Reader's mean what they did on its
/// own types, with or without labels. Its own type cannot be named
/// `Reader`, a built-in name: `lsc fix` names it `MyReader`.
#[test]
fn a_program_s_own_reader_and_methods_stay_its_own() {
    let source = r#"
struct MyReader:
  n: int

  fn readAll(self) -> int:
    self.n

  fn lines(self) -> List<int>:
    [self.n, self.n]

struct Log:
  text: str

  fn readLine(self) -> str:
    self.text

fn main[stdio, log]():
  mine = MyReader(n: 3)
  print(mine.readAll())
  print(mine.lines().length())
  print(Log(text: "kept").readLine())
  r = stdio.input.reader()
  line <= r.readLine()
  print(line)
"#;
    expect("own", source, &[(0, b"from stdin\n")], "3\n2\nkept\nfrom stdin\n");
    // A program that never makes a Reader links no hidden module.
    let dir = fresh("unlinked");
    let path = dir.join("main.lsc");
    std::fs::write(&path, "fn main():\n  x = Reader(n: 1)\n").unwrap();
    let out = lsc(&["check", "--dev", path.to_str().unwrap()]);
    assert!(text(&out.stderr).contains("unknown struct `Reader`"), "{}", text(&out.stderr));
    // A program's own interface cannot take the name `Reader`.
    let own = dir.join("own.lsc");
    let source = "interface Reader:\n  fn size(self) -> int\n\nstruct Box impl Reader:\n  n: int\n\n  fn size(self) -> int:\n    self.n\n\n  fn reader(self, k: int) -> int:\n    self.n.add(k, saturate)\n\nfn total(r: Reader) -> int:\n  r.size()\n\nfn main[log]():\n  b = Box(n: 2)\n  _ <= log.out(total(b as Reader).text())\n  _ <= log.out(b.reader(1).text())\n";
    std::fs::write(&own, source).unwrap();
    let out = lsc(&["check", "--dev", own.to_str().unwrap()]);
    assert!(
        text(&out.stderr).contains("`Reader` is a built-in name, so your `interface Reader` cannot take it"),
        "{}",
        text(&out.stderr)
    );
    // Nor does one whose own interface `lsc fix` renamed, or whose `reader`
    // method takes an argument: its node build holds none of the module.
    let out = lsc(&["fix", own.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&own).unwrap(), source.replace("Reader", "MyReader"));
    let js = dir.join("own.mjs");
    let out =
        lsc(&["build", "--target", "node", "--main", own.to_str().unwrap(), "-o", js.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let built = std::fs::read_to_string(&js).unwrap();
    assert!(!built.contains("lsc_hbuiltin_mstream"), "the node build links the Reader module");
}

/// The topic `lsc doc streams` is the reference's "Streams".
#[test]
fn lsc_doc_streams_names_each_method() {
    let out = lsc(&["doc", "streams"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let doc = text(&out.stdout);
    for name in [
        "s.reader()",
        "r.readLine()",
        "r.readUntil(d)",
        "r.readAll()",
        "r.readText()",
        "r.lines()",
        "r.readLineLossy()",
        "r.readTextLossy()",
        "TooLargeError",
        "TimedOutError",
    ] {
        assert!(doc.contains(name), "`lsc doc streams` does not name {name}");
    }
}

/// The labels come in either order, and their values run in the order
/// they are written, as a struct literal's fields do.
#[test]
fn labels_come_in_either_order_and_run_as_written() {
    let source = concat!(
        r#"
fn noted(what: str, n: int) -> int:
  print(what)
  n

fn main[stdio, log]():
  r = stdio.input.reader()
  a <= r.readLine(timeout_ms: noted("deadline", 5000), max_bytes: noted("cap", 2))
  if a is IoError: print(f'first: ${kindOf(a)}')
  b <= r.readUntil(44, max_bytes: noted("cap", 9), timeout_ms: noted("deadline", 5000))
  print(b)
  for line in r.lines(timeout_ms: noted("deadline", 5000), max_bytes: noted("cap", 9)):
    print(line)
"#,
        kind_of!()
    );
    expect(
        "order",
        source,
        &[(0, b"toolong\nx,yz\nlast")],
        "deadline\ncap\nfirst: tooLarge\ncap\ndeadline\nBytes(78)\ndeadline\ncap\nyz\nlast\n",
    );
}

/// `readUntil` and `readLine` in turn over 100,000 `key=value` lines, as a
/// header or config parser reads them: each call searches only the bytes
/// it gives, so the whole read takes about as long as one delimiter's
/// would. When a change of delimiter split the buffered bytes again, this
/// took 100 seconds natively and more than 120 on node. The 20 s are a
/// quiet box's (`run_script`), as tests/proc_output.rs times its runs.
#[test]
fn mixed_delimiters_read_each_byte_about_once() {
    if !node_available() {
        return;
    }
    let source = r#"
fn main[stdio, log]() -> null | IoError:
  r = stdio.input.reader()
  let n = 0
  let sum = 0
  while true:
    key <= r.readUntil(61)
    if key is End: break
    value <= r.readLine()
    if value is End: break
    now n = n.add(1, saturate)
    now sum = sum.add(key!.length(), saturate).add(value!.length(), saturate)
  print(f'${n} ${sum}')
  null
"#;
    let b = build("mixed", source);
    let mut input = Vec::new();
    for i in 0..100_000 {
        input.extend_from_slice(format!("key{i:06}=value{i:06}\n").as_bytes());
    }
    let feed: Feed = &[(0, &input)];
    for (label, mut cmd) in [
        ("native", Command::new(&b.native)),
        ("node", {
            let mut cmd = Command::new(node());
            cmd.arg(&b.node);
            cmd
        }),
    ] {
        let started = std::time::Instant::now();
        let (out, took) = run_script(std::mem::replace(&mut cmd, Command::new("true")), &script(feed));
        assert_eq!(text(&out.stdout), "100000 2000000\n", "{label} (stderr: {})", text(&out.stderr));
        assert!(
            took < Duration::from_secs(20),
            "{label} took {took:?} of a quiet box's time ({:?} by the clock)",
            started.elapsed()
        );
    }
}

/// While the Reader drops a line over its cap, it holds no more of it than
/// one read: a 64 MiB line with no newline reads in a native build whose
/// heap is 8 MB. So does a `readAll` over its cap, which drops the rest of
/// the Stream: the next `readAll` is empty.
#[test]
fn a_long_line_is_dropped_as_it_comes() {
    if !node_available() {
        return;
    }
    let source = concat!(
        r#"
fn main[stdio, log]():
  r = stdio.input.reader()
  a <= r.readLine(max_bytes: 4096)
  if a is IoError: print(f'long: ${kindOf(a)}')
  b <= r.readLine()
  print(b)
  c <= r.readAll(max_bytes: 1000)
  if c is IoError: print(f'all: ${kindOf(c)}')
  d <= r.readAll()
  if d is Bytes: print(f'after: ${d.length()}')
  e <= r.readLine()
  print(e)
"#,
        kind_of!()
    );
    let b = build_with("memory", source, &["--memory", "8_mib"]);
    let long = vec![b'a'; 64 << 20];
    let rest = vec![b'z'; 20 << 20];
    let feed: Feed = &[(0, &long), (0, b"\nok\n"), (0, &rest)];
    let native = same(&b, &[], feed);
    assert_eq!(
        text(&native.stdout),
        "long: tooLarge\nok\nall: tooLarge\nafter: 0\nEnd\n",
        "stderr: {}",
        text(&native.stderr)
    );
}

/// A piece over the cap that came whole with an earlier read is refused
/// too, as is the one after it, and the next call reads on.
#[test]
fn each_buffered_piece_over_the_cap_is_refused() {
    let source = concat!(
        r#"
fn show(x: Bytes | str | End | IoError):
  if x is IoError: print(kindOf(x))
  elif x is Bytes: print(x.text() ?: "?")
  else: print(x)

fn main[stdio]():
  r = stdio.input.reader()
  for i in [1, 2, 3]:
    x <= r.readUntil(0, max_bytes: 3)
    show(x)
  for i in [1, 2, 3]:
    y <= r.readLine(max_bytes: 3)
    show(y)
"#,
        kind_of!()
    );
    expect(
        "buffered",
        source,
        &[(0, b"abcdef\x00ghijkl\x00ok\x00toolong1\ntoolong2\nyes\n")],
        "tooLarge\ntooLarge\nok\ntooLarge\ntooLarge\nyes\n",
    );
}

/// `lines(timeout_ms: t)` gives the whole loop one deadline: lines that
/// keep coming, each in time, do not hold it past it. Its last item is
/// `timedOut`, and the lines it did not read stay for the next call. The
/// first line waits in the pipe before the program starts; the others
/// come 100 ms apart from when the program says it reads, for 2.8 s.
#[test]
fn a_loop_s_deadline_covers_the_whole_loop() {
    let source = concat!(
        r#"
fn main[stdio, clock, log]():
  r = stdio.input.reader()
  print("reading")
  start = clock.monoNs()
  let n = 0
  let last = ""
  for line in r.lines(timeout_ms: 700):
    if line is str: now n = n.add(1, saturate)
    if line is IoError: now last = kindOf(line)
  took = clock.monoNs().sub(start, saturate) / 1000000
  print(last)
  print(n > 0 and n < 25)
  print(took >= 650 and took < 2500)
  let total = n
  for line in r.lines():
    now total = total.add(1, saturate)
  print(total)
"#,
        kind_of!()
    );
    let mut feed: Vec<(When, &[u8])> = vec![(When::Before, b"line\n"), (When::Seen("reading\n"), b"line\n")];
    for _ in 0..28 {
        feed.push((When::Pause(100), b"line\n"));
    }
    expect_script("loop-deadline", source, &feed, "reading\ntimedOut\ntrue\ntrue\n30\n");
}

/// While another task reads a Reader, a call with a deadline waits for its
/// turn, however long that read takes (a channel's receive takes no
/// deadline yet, S1-12): with its deadline gone by then, it reads once and
/// gives `timedOut`. Its deadline counts from the call, not from its turn:
/// a call that gets its turn 100 ms before its deadline waits only those
/// 100 ms. Each line comes a set time after the program says that a call
/// waits: the other task's 900 ms after (so the first call waits for its
/// turn at least that long), and the line after it 800 ms later, before a
/// deadline counted from the turn would end. Whether the other task has
/// taken its turn is the Reader's own state, which no program can see:
/// `main` waits until that task has started, then gives it 100 ms to
/// reach its read.
#[test]
fn a_deadline_counts_from_the_call_and_waits_for_a_turn() {
    let source = concat!(
        r#"
fn first(r: Reader, started: Channel<int>) -> str:
  _ <= started.send(1)
  line <= r.readLine()
  if line is str: return line
  "none"

fn main[stdio, clock, task, log]():
  r = stdio.input.reader()
  started = Channel<int>(capacity: 1)
  h = task first(r, started)
  await started.receive()
  await clock.sleepMs(100)
  start = clock.monoNs()
  print("second waits")
  b <= r.readLine(timeout_ms: 200)
  took = clock.monoNs().sub(start, saturate) / 1000000
  a <= h
  print(a)
  if b is IoError: print(f'second: ${kindOf(b)}')
  print(took >= 500)
  g = task first(r, started)
  await started.receive()
  await clock.sleepMs(100)
  print("third waits")
  c <= r.readLine(timeout_ms: 1000)
  d <= g
  print(d)
  if c is IoError: print(f'third: ${kindOf(c)}')
  e <= r.readLine()
  print(e)
"#,
        kind_of!()
    );
    expect_script(
        "contention",
        source,
        &[
            (When::Seen("second waits\n"), b""),
            (When::Pause(900), b"one\n"),
            (When::Seen("third waits\n"), b""),
            (When::Pause(900), b"two\n"),
            (When::Pause(800), b"three\n"),
        ],
        "second waits\none\nsecond: timedOut\ntrue\nthird waits\ntwo\nthird: timedOut\nthree\n",
    );
}

/// At the Stream's end, bytes after the last delimiter are no piece:
/// `readUntil` gives `ClosedError` and keeps them, as often as
/// it is called, and `readAll` gives them. A last line with no line end is
/// a line.
#[test]
fn a_piece_cut_off_by_the_end_is_an_error() {
    let source = concat!(
        r#"
fn main[stdio, log]():
  r = stdio.input.reader()
  a <= r.readUntil("\r\n\r\n".bytes())
  if a is Bytes: print(a.length())
  b <= r.readUntil("\r\n\r\n".bytes())
  if b is IoError: print(f'${kindOf(b)}: ${b.message}')
  c <= r.readUntil(0)
  if c is IoError: print(kindOf(c))
  d <= r.readAll()
  if d is Bytes: print(d.text() ?: "?")
  e <= r.readUntil(0)
  print(e)
"#,
        kind_of!()
    );
    expect(
        "cut",
        source,
        &[(0, b"GET / HTTP/1.1\r\nHost: a\r\n\r\nX-Half: "), (40, b"b\r\n")],
        "23\nclosed: the stream ended before the delimiter\nclosed\nX-Half: b\r\n\nEnd\n",
    );
}
