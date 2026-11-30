//! Plain log calls: the levels `log.info(x)`, `log.warn(x)` and
//! `log.error(x)`, and a plain `log.debug(x)`, are statements like
//! `print(x)`, with no value and no wait. The old names keep their wait
//! until they move to the levels.
//!
//! 1. Natively and on node (`--target node`) each level and `log.debug` go
//!    to their stream (info to stdout; warn, error and debug to stderr), a
//!    function that only logs is called with no `await`, and the waited
//!    forms (`_ <= log.out(x)`, `log.out(x).await`, `await log.err(x)!`,
//!    the byte writes) still run beside them.
//! 2. Under `log.into`, plain calls reach the channels, and a line that a
//!    full channel can't take is dropped: the program goes on.
//! 3. A failed plain call makes the exit status nonzero, as every failed
//!    write of standard output does: 141 when the reader closes the pipe,
//!    1 with a note on a full disk (Linux's /dev/full).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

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
        .join("log_plain_writes")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `lsc` in `dir`, with a cache of its own and no fix of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX", "off")
        .output()
        .unwrap()
}

/// `source` built natively: the program's path.
fn built(name: &str, source: &str) -> PathBuf {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    dir.join("main")
}

/// `source` built natively and run: its stdout and stderr.
fn ran(name: &str, source: &str) -> (String, String) {
    let run = Command::new(built(name, source)).output().unwrap();
    assert!(run.status.success(), "run: {}{}", text(&run.stdout), text(&run.stderr));
    (text(&run.stdout), text(&run.stderr))
}

/// `source` run on node (`lsc run --target node`): its stdout and stderr.
fn ran_node(name: &str, source: &str) -> (String, String) {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let run = lsc(&dir, &["run", "--target", "node", "main.lsc"]);
    assert!(run.status.success(), "node run: {}{}", text(&run.stdout), text(&run.stderr));
    (text(&run.stdout), text(&run.stderr))
}

/// Each plain call, a function that only logs called with no `await`, and
/// the waited forms beside them.
const WRITES: &str = r#"
fn note[log](n: int):
  log.info(f'info ${n}')
  log.warn("warn")
  log.error("error")
  log.debug([n, n])

fn waited[log]() -> null | IoError:
  _ <= log.out("dropped")
  if log.out("awaited").await is IoError: return null
  await log.err("passed")!
  _ <= log.outBytes("outBytes\n".bytes())
  _ <= log.errBytes("errBytes\n".bytes())
  null

fn main[log]():
  note(1)
  _ <= waited()
"#;

const WRITES_OUT: &str = "info 1\ndropped\nawaited\noutBytes\n";
const WRITES_ERR: &str = "warn\nerror\n[1, 1]\npassed\nerrBytes\n";

#[test]
fn each_write_goes_to_its_stream() {
    let (out, err) = ran("writes", WRITES);
    assert_eq!(out, WRITES_OUT);
    assert_eq!(err, WRITES_ERR);
}

#[test]
fn each_write_goes_to_its_stream_on_node() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: no node on PATH");
        return;
    }
    let (out, err) = ran_node("writes-node", WRITES);
    assert_eq!(out, WRITES_OUT);
    assert_eq!(err, WRITES_ERR);
}

/// Plain calls under `log.into`: `out` holds two lines, so the third line
/// for it is dropped and the program goes on.
const CAPTURED: &str = r#"
fn note[log](who: str):
  log.info("one " + who)
  log.info("two " + who)
  log.info("three " + who)
  log.error("err " + who)

fn drain[log](label: str, ch: Channel<str>):
  while true:
    got <= ch.tryReceive()
    if got is str: log.info(label + got) else: break

fn main[log]():
  out = Channel<str>(capacity: 2)
  err = Channel<str>(capacity: 4)
  note[log.into(out, err)]("eve")
  log.info("went on")
  await drain("out: ", out)
  await drain("err: ", err)
"#;

const CAPTURED_OUT: &str = "went on\nout: one eve\nout: two eve\nerr: err eve\n";

#[test]
fn plain_calls_reach_log_into_and_a_full_channel_drops_the_line() {
    let (out, err) = ran("captured", CAPTURED);
    assert_eq!(out, CAPTURED_OUT);
    assert_eq!(err, "");
}

#[test]
fn plain_calls_reach_log_into_and_a_full_channel_drops_the_line_on_node() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: no node on PATH");
        return;
    }
    let (out, err) = ran_node("captured-node", CAPTURED);
    assert_eq!(out, CAPTURED_OUT);
    assert_eq!(err, "");
}

/// Many plain lines, more than a pipe holds.
const MANY: &str = r#"
fn main[log]():
  for i in 0.until(200000):
    log.info(f'line ${i}')
"#;

#[test]
fn a_reader_that_closes_the_pipe_makes_the_status_141() {
    let program = built("many-pipe", MANY);
    let mut child = Command::new(&program).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut first = String::new();
    {
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        reader.read_line(&mut first).unwrap();
    }
    let status = child.wait().unwrap();
    assert_eq!(first, "line 0\n");
    assert_eq!(status.code(), Some(141), "{status:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_makes_the_status_1_with_a_note() {
    let program = built("many-full", MANY);
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let run = Command::new(&program).stdout(full).output().unwrap();
    assert_eq!(run.status.code(), Some(1), "{}", text(&run.stderr));
    assert!(text(&run.stderr).contains("a write to standard output failed"), "{}", text(&run.stderr));
}
