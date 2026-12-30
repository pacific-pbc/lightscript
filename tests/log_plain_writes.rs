//! Plain log calls: the levels `log.info(x)` (and `log(x)`, the same),
//! `log.warn(x)` and `log.error(x)`, and a plain `log.debug(x)`, are
//! statements like `print(x)`, with no value and no wait. The old names
//! are compile errors since step B of the infallible-log-writes design, each
//! with what to write, and `lsc fix` writes the line plain (tests/secret.rs
//! and compiler/lsc/log_lines_fix.test.lsc test those).
//!
//! 1. Natively and on node (`--target node`) each level and `log.debug` go
//!    to their stream (info to stdout; warn, error and debug to stderr), a
//!    function that only logs is called with no `await`, and the Stream
//!    writes of bytes (`_ <= stdio.output.write(b)`) run beside them.
//! 2. Under `log.into`, plain calls reach the channels. A line that a full
//!    or closed channel can't take is lost, the program goes on, and at its
//!    end the exit status is 1, with one note on stderr that counts the
//!    lines lost and says why.
//! 3. A failed plain call makes the exit status nonzero, as every failed
//!    write of standard output does: 141 when the reader closes the pipe,
//!    1 with a note on a full disk (Linux's /dev/full). A closed stdout or
//!    stderr is /dev/null to the program, so its run ends 0.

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
/// the Stream writes of bytes beside them.
const WRITES: &str = r#"
fn note[log](n: int):
  log.info(f'info ${n}')
  log(f'log ${n}')
  log.warn("warn")
  log.error("error")
  log.debug([n, n])

fn written[stdio]() -> null | IoError:
  _ <= stdio.output.write("outBytes\n".bytes())
  _ <= stdio.error.write("errBytes\n".bytes())
  null

fn main[log, stdio]():
  note(1)
  _ <= written()
"#;

const WRITES_OUT: &str = "info 1\nlog 1\noutBytes\n";
const WRITES_ERR: &str = "warn\nerror\n[1, 1]\nerrBytes\n";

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
/// for it is lost, the program goes on, and it ends with status 1 and a
/// note.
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
const CAPTURED_ERR: &str = "log.into: 1 log line lost: channel full\n";

/// Lines lost to a full channel and to a closed one, counted by cause.
const LOST: &str = r#"
fn note[log](who: str):
  log.info("one " + who)
  log.info("two " + who)
  log.info("three " + who)
  log.error("err " + who)

fn main[log]():
  out = Channel<str>(capacity: 2)
  err = Channel<str>(capacity: 4)
  note[log.into(out, err)]("eve")
  now err.close()
  note[log.into(out, err)]("bob")
  log.info("went on")
"#;

const LOST_ERR: &str = "log.into: 4 log lines lost: channel full; 1 log line lost: channel closed\n";

/// `source` built natively and run, expecting it to fail: its stdout,
/// stderr and status.
fn ran_failing(name: &str, source: &str) -> (String, String, Option<i32>) {
    let run = Command::new(built(name, source)).output().unwrap();
    (text(&run.stdout), text(&run.stderr), run.status.code())
}

/// `source` run on node, its stdout, stderr and status.
fn ran_node_failing(name: &str, source: &str) -> (String, String, Option<i32>) {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let run = lsc(&dir, &["run", "--target", "node", "main.lsc"]);
    (text(&run.stdout), text(&run.stderr), run.status.code())
}

#[test]
fn a_line_log_into_cannot_send_fails_the_run_with_a_note() {
    let (out, err, code) = ran_failing("captured", CAPTURED);
    assert_eq!(out, CAPTURED_OUT);
    assert_eq!(err, CAPTURED_ERR);
    assert_eq!(code, Some(1));
    let (out, err, code) = ran_failing("lost", LOST);
    assert_eq!(out, "went on\n");
    assert_eq!(err, LOST_ERR);
    assert_eq!(code, Some(1));
}

#[test]
fn a_line_log_into_cannot_send_fails_the_run_with_a_note_on_node() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: no node on PATH");
        return;
    }
    let (out, err, code) = ran_node_failing("captured-node", CAPTURED);
    assert_eq!(out, CAPTURED_OUT);
    assert_eq!(err, CAPTURED_ERR);
    assert_eq!(code, Some(1));
    let (out, err, code) = ran_node_failing("lost-node", LOST);
    assert_eq!(out, "went on\n");
    assert_eq!(err, LOST_ERR);
    assert_eq!(code, Some(1));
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

/// The help line "`log` here is this module's function" goes only on a
/// bare `log(...)` that a function of the caller's own module refuses: a
/// qualified `util.log(x)` of another module's `log` gets no such line.
#[test]
fn only_a_bare_call_of_the_modules_own_log_gets_the_log_info_help() {
    let help = "`log` here is this module's function; for an info line write `log.info(x)`";
    let own = fresh("own-log");
    std::fs::write(
        own.join("main.lsc"),
        "fn log(x: str) -> int:\n  x.length()\n\nfn main[log]():\n  n = log(1)\n  log.info(n)\n",
    )
    .unwrap();
    let out = lsc(&own, &["check", "main.lsc"]);
    assert!(text(&out.stderr).contains(help), "{}", text(&out.stderr));
    let qualified = fresh("qualified-log");
    std::fs::create_dir_all(qualified.join("util")).unwrap();
    std::fs::write(qualified.join("util/util.lsc"), "pub fn log(x: str) -> int:\n  x.length()\n").unwrap();
    std::fs::write(
        qualified.join("main.lsc"),
        "import util\n\nfn main[log]():\n  n = util.log(1)\n  log.info(n)\n",
    )
    .unwrap();
    let out = lsc(&qualified, &["check", "."]);
    assert!(!out.status.success(), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).contains(help), "{}", text(&out.stderr));
    // A `log` imported by name can't be called bare: the import itself is
    // refused, as a capability's name, so the line never reaches it.
    let imported = fresh("imported-log");
    std::fs::create_dir_all(imported.join("util")).unwrap();
    std::fs::write(imported.join("util/util.lsc"), "pub fn log(x: str) -> int:\n  x.length()\n").unwrap();
    std::fs::write(
        imported.join("main.lsc"),
        "import util.{log}\n\nfn main[log]():\n  n = log(1)\n  log.info(n)\n",
    )
    .unwrap();
    let out = lsc(&imported, &["check", "."]);
    assert!(!out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("`log` is a capability's name"), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).contains(help), "{}", text(&out.stderr));
}

/// In a module other than the root, a function of that module named
/// `log` takes a bare `log(x)` there too, so `lsc fix` writes a plain
/// `log.out(x)` as `log.info(x)`, which still writes the line.
#[test]
fn lsc_fix_writes_log_info_in_a_module_with_its_own_log() {
    let dir = fresh("module-own-log");
    std::fs::create_dir_all(dir.join("util")).unwrap();
    std::fs::write(dir.join("main.lsc"), "import util\n\nfn main[log]():\n  util.run()\n").unwrap();
    std::fs::write(
        dir.join("util/u.lsc"),
        "fn log(s: str) -> int:\n  s.length()\n\npub fn run[log]():\n  log.out(\"hi\")\n",
    )
    .unwrap();
    let out = lsc(&dir, &["fix", "."]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let fixed = std::fs::read_to_string(dir.join("util/u.lsc")).unwrap();
    assert!(fixed.contains("  log.info(\"hi\")\n"), "{fixed}");
    let run = lsc(&dir, &["run", "."]);
    assert_eq!(text(&run.stdout), "hi\n", "{}", text(&run.stderr));
}

/// A closed stdout or stderr is /dev/null to the program (the native
/// runtime opens it there at its start), so a plain call to it
/// loses nothing it could keep: the run goes to its end, the other stream
/// gets its line and the status is 0.
const BOTH: &str = r#"
fn main[log]():
  log.info("out")
  log.error("err")
"#;

#[test]
fn a_closed_stdout_or_stderr_is_dev_null_and_the_run_ends_0() {
    let program = built("closed", BOTH);
    let shell = |redirect: &str| {
        Command::new("sh").arg("-c").arg(format!("\"$0\" {redirect}")).arg(&program).output().unwrap()
    };
    let out_closed = shell(">&-");
    assert_eq!(out_closed.status.code(), Some(0), "{}", text(&out_closed.stderr));
    assert_eq!(text(&out_closed.stderr), "err\n");
    let err_closed = shell("2>&-");
    assert_eq!(err_closed.status.code(), Some(0), "{}", text(&err_closed.stdout));
    assert_eq!(text(&err_closed.stdout), "out\n");
}

/// A lossy capture whose `main` returns an error: `main`'s status stands
/// and no `log.into` note is written.
const LOSSY_MAIN_ERROR: &str = r#"
error struct Bad:
  why: str

fn note[log]():
  log.info("one")
  log.info("two")

fn main[log]() -> null | Bad:
  out = Channel<str>(capacity: 1)
  err = Channel<str>(capacity: 1)
  note[log.into(out, err)]()
  Bad(why: "no")
"#;

/// A capture that loses nothing ends 0 with nothing on stderr.
const LOSSLESS: &str = r#"
fn note[log]():
  log.info("one")

fn main[log]():
  out = Channel<str>(capacity: 4)
  err = Channel<str>(capacity: 4)
  note[log.into(out, err)]()
  log.info("done")
"#;

/// A lossy capture, then more plain lines than a pipe holds.
const LOSSY_THEN_MANY: &str = r#"
fn note[log]():
  log.info("one")
  log.info("two")

fn main[log]():
  out = Channel<str>(capacity: 1)
  err = Channel<str>(capacity: 1)
  note[log.into(out, err)]()
  for i in 0.until(200000):
    log.info(f'line ${i}')
"#;

/// Reads one line of `command`'s stdout, closes the pipe, and gives the
/// line, its stderr and its status.
fn first_line_then_close(mut command: Command) -> (String, String, Option<i32>) {
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut first = String::new();
    {
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        reader.read_line(&mut first).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    (first, text(&out.stderr), out.status.code())
}

#[test]
fn other_statuses_win_over_lines_log_into_lost() {
    let (out, err, code) = ran_failing("lossy-main-error", LOSSY_MAIN_ERROR);
    assert_eq!(out, "");
    assert_eq!(code, Some(1));
    assert!(err.starts_with("Bad"), "{err}");
    assert!(!err.contains("log.into"), "{err}");
    let (out, err, code) = ran_failing("lossless", LOSSLESS);
    assert_eq!((out.as_str(), err.as_str(), code), ("done\n", "", Some(0)));
    let (first, err, code) = first_line_then_close(Command::new(built("lossy-pipe", LOSSY_THEN_MANY)));
    assert_eq!(first, "line 0\n");
    assert_eq!(code, Some(141), "{err}");
    assert!(!err.contains("log.into"), "{err}");
}

#[test]
fn other_statuses_win_over_lines_log_into_lost_on_node() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: no node on PATH");
        return;
    }
    let (out, err, code) = ran_node_failing("lossy-main-error-node", LOSSY_MAIN_ERROR);
    assert_eq!(out, "");
    assert_eq!(code, Some(1));
    assert!(err.starts_with("Bad"), "{err}");
    assert!(!err.contains("log.into"), "{err}");
    let (out, err, code) = ran_node_failing("lossless-node", LOSSLESS);
    assert_eq!((out.as_str(), err.as_str(), code), ("done\n", "", Some(0)));
    let dir = fresh("lossy-pipe-node");
    std::fs::write(dir.join("main.lsc"), LOSSY_THEN_MANY).unwrap();
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let mut node = Command::new("node");
    node.arg(dir.join("main.mjs"));
    let (first, err, code) = first_line_then_close(node);
    assert_eq!(first, "line 0\n");
    assert_eq!(code, Some(141), "{err}");
    assert!(!err.contains("log.into"), "{err}");
}
