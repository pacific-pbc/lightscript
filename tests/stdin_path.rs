//! `fs.readTextStrict` and `fs.readBytes` of `/dev/stdin` and
//! `/proc/self/fd/0` give the bytes on a pipe and on a socket. On Linux the
//! last link's text there is `pipe:[N]` or `socket:[N]`, no path; the
//! runtime's `resolve` spliced it in as a name, as realpath(3) does, and
//! failed with "file I/O failed". Now `resolve` keeps the link, a pipe
//! opens through it, and a socket's descriptor is copied (open(2) refuses
//! a socket's link). Linux only: macOS's /dev/fd/N are devices, no links;
//! runtime/tests/stdin_devfd.test.lsc reads /dev/stdin and /dev/fd/0 with
//! a regular file at standard input, and /dev/stdin with a pipe, on both,
//! and writes and reads /dev/fd/1 with a regular file at standard output.
#![cfg(target_os = "linux")]

#[path = "support/child_stdin.rs"]
mod child_stdin;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

/// Reads its first argument with `fs.readTextStrict`, or with `fs.readBytes`
/// when the second is `bytes`, and prints what it got.
const READER: &str = "\
fn main[args, fs, log]():
  path = args.list().get(0) ?: \"/dev/stdin\"
  if (args.list().get(1) ?: \"\") == \"bytes\":
    b <= fs.readBytes(path)
    if b is IoError:
      _ <= log.out(\"bytes failed: \" + b.message)
      return
    _ <= log.out(\"bytes \" + b.length().text())
    return
  t <= fs.readTextStrict(path)
  if t is IoError:
    _ <= log.out(\"text failed: \" + t.message)
    return
  _ <= log.out(\"text [\" + t + \"]\")
";

/// Writes `written` to its first argument with `fs.writeText`.
const WRITER: &str = "\
fn main[args, fs, log]():
  path = args.list().get(0) ?: \"/dev/stdout\"
  w <= fs.writeText(path, \"written\")
  if w is IoError: _ <= log.err(\"write failed: \" + w.message)
";

/// This process's own folder. nextest runs each test in a process of its
/// own, so each has its own `OnceLock` and builds `reader` again; in one
/// shared folder, one build's `reader.ll` could go under another's clang.
fn scratch() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("stdin_path-{}", std::process::id()))
}

fn build(name: &str, source: &str) -> PathBuf {
    let dir = scratch();
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join(format!("{name}.lsc"));
    let exe = dir.join(name);
    std::fs::write(&src, source).unwrap();
    let built =
        Command::new(lsc_test_compiler::path()).arg("build").arg(&src).arg("-o").arg(&exe).output().unwrap();
    assert!(built.status.success(), "lsc build {name}: {}", String::from_utf8_lossy(&built.stderr));
    exe
}

fn reader() -> &'static Path {
    static EXE: OnceLock<PathBuf> = OnceLock::new();
    EXE.get_or_init(|| build("reader", READER))
}

fn writer() -> &'static Path {
    static EXE: OnceLock<PathBuf> = OnceLock::new();
    EXE.get_or_init(|| build("writer", WRITER))
}

fn stdout(output: &Output) -> String {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim_end().to_string()
}

/// The reader with `args`, `input` on a pipe at its stdin.
fn on_pipe(args: &[&str], input: &[u8]) -> String {
    let mut child =
        Command::new(reader()).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // A reader that refuses its path (`a_name_under_the_pipe_is_refused`)
    // exits without reading, and if it has exited before this write, the
    // write meets a closed pipe: EPIPE, which is no failure of the program
    // under test, whose output is what each test checks (9 flakes in
    // 24 h, all `Broken pipe` here).
    child_stdin::feed(&mut stdin, input);
    drop(stdin);
    stdout(&child.wait_with_output().unwrap())
}

/// The reader with `args`, `input` on a Unix socket at its stdin, whose
/// other end then shuts its writes.
fn on_socket(args: &[&str], input: &[u8]) -> String {
    let (mut ours, theirs) = UnixStream::pair().unwrap();
    let child = Command::new(reader())
        .args(args)
        .stdin(Stdio::from(OwnedFd::from(theirs)))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Input for the program under test, as on a pipe (`on_pipe`): a reader
    // that has exited or closed its end gives EPIPE here, which is no
    // failure of the program, whose output is what each test checks
    // (tests/support/child_stdin.rs).
    child_stdin::feed(&mut ours, input);
    ours.shutdown(Shutdown::Write).unwrap();
    stdout(&child.wait_with_output().unwrap())
}

#[test]
fn dev_stdin_on_a_pipe_reads_as_text_and_bytes() {
    assert_eq!(on_pipe(&["/dev/stdin"], b"{\"a\":1}\n"), "text [{\"a\":1}\n]");
    assert_eq!(on_pipe(&["/dev/stdin", "bytes"], b"{\"a\":1}\n"), "bytes 8");
}

#[test]
fn an_empty_pipe_reads_as_empty() {
    assert_eq!(on_pipe(&["/dev/stdin"], b""), "text []");
}

#[test]
fn proc_self_fd_0_on_a_pipe_reads() {
    assert_eq!(on_pipe(&["/proc/self/fd/0"], b"through proc"), "text [through proc]");
    assert_eq!(on_pipe(&["/dev/fd/0", "bytes"], b"through proc"), "bytes 12");
}

/// More than a pipe holds (64 KiB), so the event loop's FIFO read waits on
/// the writer more than once.
#[test]
fn a_long_pipe_reads_whole() {
    let input = "0123456789".repeat(20_000);
    assert_eq!(on_pipe(&["/dev/stdin", "bytes"], input.as_bytes()), "bytes 200000");
}

#[test]
fn dev_stdin_on_a_socket_reads_as_text_and_bytes() {
    assert_eq!(on_socket(&["/dev/stdin"], b"over a socket"), "text [over a socket]");
    assert_eq!(on_socket(&["/proc/self/fd/0", "bytes"], b"over a socket"), "bytes 13");
}

/// A name after the pipe's link is no path: the pipe is not a directory.
#[test]
fn a_name_under_the_pipe_is_refused() {
    assert_eq!(on_pipe(&["/dev/stdin/x"], b"x"), "text failed: file I/O failed");
}

#[test]
fn a_file_and_dev_null_at_stdin_read_as_before() {
    let file = scratch().join("input.txt");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "from a file").unwrap();
    let output =
        Command::new(reader()).arg("/dev/stdin").stdin(std::fs::File::open(&file).unwrap()).output().unwrap();
    assert_eq!(stdout(&output), "text [from a file]");
    let output = Command::new(reader()).arg("/dev/stdin").stdin(Stdio::null()).output().unwrap();
    assert_eq!(stdout(&output), "text []");
}

#[test]
fn dev_stdout_on_a_pipe_writes() {
    let mut child = Command::new(writer())
        .arg("/dev/stdout")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut text = String::new();
    child.stdout.take().unwrap().read_to_string(&mut text).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(text, "written", "{}", String::from_utf8_lossy(&output.stderr));
}

/// The reader with `args` and `held` at its descriptor 3; its stdin is
/// empty.
fn with_fd_3(args: &[&str], held: OwnedFd) -> String {
    unsafe extern "C" {
        fn dup2(old: i32, new: i32) -> i32;
        fn fcntl(fd: i32, command: i32, ...) -> i32;
    }
    let raw = held.as_raw_fd();
    let mut command = Command::new(reader());
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped());
    // SAFETY: dup2 and fcntl are async-signal-safe and touch no memory of
    // the parent. dup2 onto itself keeps FD_CLOEXEC, so F_SETFD clears it.
    unsafe {
        command.pre_exec(move || {
            if raw == 3 {
                fcntl(3, 2, 0);
            } else if dup2(raw, 3) != 3 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let output = command.output().unwrap();
    drop(held);
    stdout(&output)
}

/// Only descriptors 0, 1 and 2 open by number. A `proc`
/// child's pipe or a `net` connection has a /proc/self/fd number too, and
/// `fs` alone must not read it.
#[test]
fn a_pipe_or_a_socket_past_descriptor_2_is_refused() {
    let (pipe_read, mut pipe_write) = std::io::pipe().unwrap();
    pipe_write.write_all(b"held").unwrap();
    drop(pipe_write);
    let refused = "text failed: file I/O failed";
    assert_eq!(with_fd_3(&["/proc/self/fd/3"], OwnedFd::from(pipe_read)), refused);
    let (mut ours, theirs) = UnixStream::pair().unwrap();
    ours.write_all(b"held").unwrap();
    ours.shutdown(Shutdown::Write).unwrap();
    assert_eq!(with_fd_3(&["/dev/fd/3"], OwnedFd::from(theirs)), refused);
}
