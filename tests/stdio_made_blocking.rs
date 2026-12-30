//! A standard stream whose open file description another holder made
//! blocking again never wedges the program. O_NONBLOCK lives on the
//! description, which every process on the same pipe or terminal shares:
//! the runtime sets it at a standard stream's first read or write
//! (runtime/streams.lsc, `stdioNonblocking`), and the shell or another
//! process on that pipe can clear it later. A read or write tries its
//! descriptor under the runtime's I/O lock, so a blocking read with
//! nothing to read, or a blocking write the pipe can't take whole, held
//! that lock, and every wait in the program, until the bytes moved. Each
//! read and write of a standard stream now makes the description
//! nonblocking again before it tries (`standardNonblocking`), as each
//! accept of an inherited listener does (tests/listen_inherited.rs,
//! `a_listener_another_holder_made_blocking_never_wedges_the_program`).
//!
//! 1. Standard input: the test keeps a copy of the pipe's read end
//!    (`readAttempt`'s check).
//! 2. Standard output: the test keeps a copy of the pipe's write end and
//!    does not drain it (`writeAttempt`'s check).
//!
//! Linux only: each test clears the flag through its own copy of the
//! pipe. macOS's named-FIFO read (`fifoFirstAttempt`) has the same check,
//! with no test here: CI runs these Rust suites on Linux alone (on
//! macOS it type-checks them, `cargo check --tests --target
//! aarch64-apple-darwin`, and runs runtime/tests' lsc test programs, none
//! of which can hold a copy of the program's descriptor from outside and
//! clear its flag), so a macOS case would never run.

#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

unsafe extern "C" {
    fn fcntl(fd: i32, command: i32, ...) -> i32;
}

/// O_NONBLOCK on Linux.
const NONBLOCK: i32 = 0o4000;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one run, never reused.
fn fresh(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("stdio_made_blocking")
        .join(format!("{name}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built as `main` in `dir`.
fn built(dir: &Path, source: &str) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "main.lsc", "-o", "main"])
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX", "off")
        .output()
        .unwrap();
    assert!(out.status.success(), "build: {}{}", text(&out.stdout), text(&out.stderr));
    dir.join("main")
}

/// The child, killed when the test ends early, so a wedged program never
/// outlives a failed test.
struct Killed(std::process::Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `stream`'s lines, one at a time, on a channel.
fn lines_of(stream: impl Read + Send + 'static) -> mpsc::Receiver<String> {
    let (send, lines) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            if send.send(line).is_err() {
                break;
            }
        }
    });
    lines
}

/// Lines from `lines` into `seen` until one is `want`; a panic that says
/// the program is wedged when none comes within 20 s.
fn until(lines: &mpsc::Receiver<String>, want: &str, seen: &mut Vec<String>) {
    let limit = Duration::from_secs(20);
    while !seen.iter().any(|l| l == want) {
        match lines.recv_timeout(limit) {
            Ok(line) => seen.push(line),
            Err(_) => panic!("no `{want}` within {limit:?}: the program is wedged; it wrote {seen:?}"),
        }
    }
}

/// Clears O_NONBLOCK on the description the test's own copy `fd` shares
/// with the program, after checking that the program set it.
fn clear_nonblocking(fd: i32) {
    // SAFETY: fcntl on a descriptor the test holds.
    let flags = unsafe { fcntl(fd, 3) };
    assert!(flags >= 0, "F_GETFL: {}", std::io::Error::last_os_error());
    assert_eq!(flags & NONBLOCK, NONBLOCK, "the program made the description nonblocking: {flags:o}");
    // SAFETY: as above.
    assert_eq!(unsafe { fcntl(fd, 4, flags & !NONBLOCK) }, 0, "F_SETFL: {}", std::io::Error::last_os_error());
}

/// Whether the description the test's own copy `fd` shares is nonblocking.
fn nonblocking(fd: i32) -> bool {
    // SAFETY: fcntl on a descriptor the test holds.
    let flags = unsafe { fcntl(fd, 3) };
    flags >= 0 && flags & NONBLOCK != 0
}

/// Waits until the file at `path` exists, for up to 20 s.
const WAIT_FOR: &str = r#"fn waitFor[fs, clock](path: str):
  let waited = 0
  while waited < 2000:
    there <= fs.exists(path)
    found = there catch false
    if found: break
    await clock.sleepMs(10)
    now waited = waited + 1
"#;

/// The read program reads its first bytes and says `ready`, then waits
/// until the file its argument names exists, then sleeps 100 ms in one
/// task (`tick`) while another waits in an untimed read that `within`
/// stops after 300 ms, then in a read timed at 200 ms, then reads once
/// more within 20 s.
const READ_PROGRAM: &str = r#"fn tick[clock, log]():
  await clock.sleepMs(100)
  log("tick")

fn readSome[stdio]() -> null | IoError:
  b <= stdio.input.read(max: 64)
  if b is IoError: return b
  null

fn main[stdio, fs, clock, task, log, args]() -> int in 0..255:
  go = args.list().get(0) ?: ""
  first <= stdio.input.read(max: 64)
  if first is IoError: return 1
  log("ready")
  await waitFor(go)
  t = task tick()
  late <= within(ms: 300, readSome())
  if late is TimedOutError:
    log("within timed out")
  else:
    log("within ended otherwise")
  timed <= stdio.input.read(max: 64, timeout_ms: 200)
  if timed is TimedOutError:
    log("read timed out")
  else:
    log("read ended otherwise")
  await t
  last <= stdio.input.read(max: 64, timeout_ms: 20000)
  if last is Bytes:
    log("read again")
    return 0
  1
"#;

/// The test keeps its own copy of the read end of the program's standard
/// input, and clears O_NONBLOCK through it after the program's first read
/// set it. A sleep in another task still ends, `within` stops an untimed
/// read, a timed read times out, the description is nonblocking again,
/// and the next bytes are read. Before the fix, the read blocked under the
/// I/O lock and this test failed after 20 s with no `within timed out`.
#[test]
fn a_stdin_another_holder_made_blocking_never_wedges_the_program() {
    let dir = fresh("read");
    let binary = built(&dir, &format!("{READ_PROGRAM}\n{WAIT_FOR}"));
    let go = dir.join("go");
    let (reader, mut writer) = std::io::pipe().unwrap();
    // The same open file description as the program's descriptor 0.
    let kept = reader.try_clone().unwrap();
    let fd = kept.as_raw_fd();
    let mut child = Killed(
        Command::new(&binary)
            .arg(&go)
            .stdin(Stdio::from(reader))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let lines = lines_of(child.0.stdout.take().unwrap());
    let mut seen = Vec::new();
    writer.write_all(b"one\n").unwrap();
    until(&lines, "ready", &mut seen);
    clear_nonblocking(fd);
    std::fs::write(&go, "").unwrap();
    until(&lines, "tick", &mut seen);
    until(&lines, "within timed out", &mut seen);
    until(&lines, "read timed out", &mut seen);
    assert!(nonblocking(fd), "the read made the description nonblocking again");
    writer.write_all(b"two\n").unwrap();
    until(&lines, "read again", &mut seen);
    let status = child.0.wait().unwrap();
    let mut stderr = String::new();
    child.0.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    seen.extend(lines.try_iter());
    assert!(status.success(), "{status}: {seen:?} {stderr}");
    // `tick` comes 100 ms into a 300 ms `within`, so its place is not
    // asserted; the others come in the order the test waited for them.
    seen.sort();
    assert_eq!(seen, ["read again", "read timed out", "ready", "tick", "within timed out"], "{stderr}");
}

/// The write program writes `first` to standard output and says `ready`
/// on standard error, where all its own lines go, then waits until the
/// file its argument names exists, then sleeps 100 ms in one task
/// (`tick`) while another makes one untimed 256 KiB write, more than the
/// pipe's free room, inside a 300 ms `within`, then writes `last` within
/// 20 s.
const WRITE_PROGRAM: &str = r#"fn tick[clock, log]():
  await clock.sleepMs(100)
  log.error("tick")

fn writeMuch[stdio]() -> null | IoError:
  await stdio.output.write("z".repeat(262144).bytes())!
  null

fn main[stdio, fs, clock, task, log, args]() -> int in 0..255:
  go = args.list().get(0) ?: ""
  first <= stdio.output.write("first\n".bytes())
  if first is IoError: return 1
  log.error("ready")
  await waitFor(go)
  t = task tick()
  late <= within(ms: 300, writeMuch())
  if late is TimedOutError:
    log.error("within timed out")
  else:
    log.error("within ended otherwise")
  await t
  last <= stdio.output.write("\nlast\n".bytes(), timeout_ms: 20000)
  if last is IoError:
    log.error(f'last error ${last.message}')
    return 1
  log.error("wrote last")
  0
"#;

/// The test keeps its own copy of the write end of the program's standard
/// output and does not read the pipe, then clears O_NONBLOCK through its
/// copy after the program's first write set it. A write larger than the
/// pipe's free room then fills it and waits, off the I/O lock: a sleep in
/// another task still ends, `within` stops the write, and the description
/// is nonblocking again. Once the test drains the pipe, the next write
/// goes out. Without `writeAttempt`'s check (`standardNonblocking`, for a
/// pipe), write(2) blocked under the I/O lock with the pipe full, and this
/// test failed after 20 s with no `within timed out`; that run is recorded
/// in this change's PR description.
#[test]
fn a_stdout_another_holder_made_blocking_never_wedges_the_program() {
    let dir = fresh("write");
    let binary = built(&dir, &format!("{WRITE_PROGRAM}\n{WAIT_FOR}"));
    let go = dir.join("go");
    let (reader, writer) = std::io::pipe().unwrap();
    // The same open file description as the program's descriptor 1.
    let kept = writer.try_clone().unwrap();
    let fd = kept.as_raw_fd();
    let mut child = Killed(
        Command::new(&binary)
            .arg(&go)
            .stdin(Stdio::null())
            .stdout(Stdio::from(writer))
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let lines = lines_of(child.0.stderr.take().unwrap());
    let mut seen = Vec::new();
    until(&lines, "ready", &mut seen);
    clear_nonblocking(fd);
    std::fs::write(&go, "").unwrap();
    until(&lines, "tick", &mut seen);
    until(&lines, "within timed out", &mut seen);
    assert!(nonblocking(fd), "the write made the description nonblocking again");
    // The drain: the test's copy closes, so the read ends when the
    // program's descriptor does, at its exit.
    drop(kept);
    let drained = std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut reader = reader;
        reader.read_to_end(&mut out).unwrap();
        out
    });
    until(&lines, "wrote last", &mut seen);
    let status = child.0.wait().unwrap();
    let out = drained.join().unwrap();
    seen.extend(lines.try_iter());
    assert!(status.success(), "{status}: {seen:?}");
    assert!(out.starts_with(b"first\n"), "{:?}", text(&out[..out.len().min(32)]));
    assert!(out.ends_with(b"\nlast\n"), "{:?}", text(&out[out.len().saturating_sub(32)..]));
    seen.sort();
    assert_eq!(seen, ["ready", "tick", "within timed out", "wrote last"]);
}
