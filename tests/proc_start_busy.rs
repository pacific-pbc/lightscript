//! A start whose file is busy (ETXTBSY), and the descriptors a child gets.
//!
//! 1. A file another process holds open for writing can't be executed
//!    (Linux's ETXTBSY). Every descriptor the runtime opens is
//!    close-on-exec, but a child that another task's start cloned while a
//!    file was open for writing holds a copy until its own execve, so an
//!    exec of a file this program just wrote can meet ETXTBSY for that
//!    long (a CI test that starts a just-written shim, Nov 24 and 25 2026). `proc.start`
//!    tries such an exec again, about half a second in all
//!    (runtime/processes.lsc, `busyTries`). Here a holder process keeps
//!    the script open for writing for 0.1 s: the start runs it once the
//!    holder lets go, a `tied:` start too. A holder that keeps it for 5 s still gives the
//!    ETXTBSY error, after that half second. Linux only: macOS runs a file
//!    open for writing.
//! 2. A child gets descriptors 0 to 2 and nothing the program holds: with
//!    a file open for writing in the program, `ls /proc/self/fd` in a
//!    child lists 0, 1, 2 and its own directory's 3. Linux only, for
//!    /proc.
#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const PROGRAM: &str = r#"
fn main[fs, proc, args]():
  dir = args.list().get(0) ?: ""
  mode = args.list().get(1) ?: ""
  if mode == "fds":
    held <= fs.open(dir + "/held", write: true, create: true)
    if held is IoError:
      print("open: " + held.message)
      return
    listed <= proc.output("/bin/ls", args: ["/proc/self/fd"], timeout_ms: 20000)
    if listed:
      | is IoError: print("ls: " + listed.message)
      | else: print(listed.stdout.textLossy().trim())
    now held.close()
    return
  if mode == "tied":
    started <= proc.start(dir + "/run.sh", args: [], tied: true)
    if started is IoError:
      print("tied: " + started.message)
      return
    waited <= started.wait()
    if waited is IoError: print("tied wait: " + waited.message)
    else: print("tied: waited")
    return
  out <= proc.output(dir + "/run.sh", args: [], timeout_ms: 20000)
  if out:
    | is IoError: print("run: " + out.message)
    | else: print("run: " + out.stdout.textLossy().trim())
"#;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_start_busy")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `PROGRAM` built into `dir`.
fn build(dir: &Path) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), PROGRAM).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(["build", "--dev", "main.lsc", "-o", "main"])
        .output()
        .unwrap();
    assert!(out.status.success(), "lsc build: {}", text(&out.stderr));
    dir.join("main")
}

fn run(exe: &Path, dir: &Path, mode: &str) -> Output {
    let out = Command::new(exe).arg(dir).arg(mode).stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "{mode}: {out:?}");
    out
}

/// A shell that opens `dir/run.sh` for appending, makes `dir/opened`,
/// then keeps the script open for `hold` seconds as `sleep` itself, so a
/// kill ends the holder.
fn holder(dir: &Path, hold: &str) -> std::process::Child {
    let child = Command::new("/bin/sh")
        .current_dir(dir)
        .args(["-c", &format!("exec 3>>run.sh; : > opened; exec sleep {hold}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !dir.join("opened").exists() {
        assert!(start.elapsed() < Duration::from_secs(30), "the holder never opened the script");
        std::thread::sleep(Duration::from_millis(5));
    }
    child
}

fn script(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::remove_file(dir.join("opened"));
    std::fs::write(dir.join("run.sh"), "#!/bin/sh\necho ran\n: > \"$(dirname \"$0\")/ran\"\n").unwrap();
    std::fs::set_permissions(dir.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_start_waits_out_a_short_etxtbsy() {
    let dir = fresh("short");
    let exe = build(&dir);
    script(&dir);
    let mut hold = holder(&dir, "0.1");
    let out = run(&exe, &dir, "run");
    hold.wait().unwrap();
    assert_eq!(text(&out.stdout), "run: ran\n", "{}", text(&out.stderr));
}

/// The same for a `tied:` start, which the tie thread makes: each try
/// is one request to it.
#[test]
fn a_tied_start_waits_out_a_short_etxtbsy() {
    let dir = fresh("tied");
    let exe = build(&dir);
    script(&dir);
    let mut hold = holder(&dir, "0.1");
    let out = run(&exe, &dir, "tied");
    hold.wait().unwrap();
    assert_eq!(text(&out.stdout), "tied: waited\n", "{}", text(&out.stderr));
    assert!(dir.join("ran").exists(), "the tied start never ran the script");
}

#[test]
fn a_file_kept_open_for_writing_is_still_etxtbsy() {
    let dir = fresh("long");
    let exe = build(&dir);
    script(&dir);
    let mut hold = holder(&dir, "5");
    let start = Instant::now();
    let out = run(&exe, &dir, "run");
    let took = start.elapsed();
    let _ = hold.kill();
    let _ = hold.wait();
    let stdout = text(&out.stdout);
    assert!(stdout.starts_with("run: ") && stdout.contains("text file busy (ETXTBSY)"), "{stdout}");
    assert!(took >= Duration::from_millis(400), "gave up after {took:?}, before its tries");
}

#[test]
fn a_child_gets_only_its_standard_descriptors() {
    let dir = fresh("fds");
    let exe = build(&dir);
    let out = run(&exe, &dir, "fds");
    assert_eq!(text(&out.stdout), "0\n1\n2\n3\n", "{}", text(&out.stderr));
}
