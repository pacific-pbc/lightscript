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
//! 3. The retry covers only the runtime's own exec, not a child's: a
//!    shell's `exec "$bin"` of a program a test had just written failed
//!    "Text file busy" in a CI that runs many tests at once. So a start's
//!    child closes what it does not keep before its execve
//!    (runtime/processes.lsc, `closeInheritedInChild`), and each write that
//!    leaves a program behind waits for the starts in flight
//!    (runtime/heap.lsc, `spawnDrain`): a shell run at once execs the
//!    program with no child holding the write's descriptor, on CPUs shared
//!    with busy shells.
#![cfg(target_os = "linux")]

#[path = "support/cpus.rs"]
mod cpus;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/key_value.rs"]
mod key_value;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const PROGRAM: &str = r##"
fn starter[proc, clock](stop_at: int) -> int:
  let n = 0
  while clock.monoMs() < stop_at:
    _ <= proc.output("/bin/true", args: [], timeout_ms: 20000)
    now n = n.add(1, saturate)
  n

// One write of a program by `arm`, then a shell's `exec` of it, which no
// retry covers: "" when it ran, else what failed. `source` is a program
// for the copy arm.
fn trial[fs, proc](path: str, arm: str, source: str) -> str:
  body = "#!/bin/sh\necho ok\n"
  let wrote: null | IoError = null
  if arm == "atomic":
    w <= fs.writeAtomic(path, body, mode: 0o755)
    now wrote = w
  elif arm == "text":
    w <= fs.writeText(path, body, mode: 0o755)
    now wrote = w
  elif arm == "rewrite":
    // A program written again with no options: its mode stays 0o755.
    w <= fs.writeText(path, body, mode: 0o755)
    if w is IoError:
      now wrote = w
    else:
      again <= fs.writeText(path, body)
      now wrote = again
  elif arm == "append":
    // A program's last line appended: its mode stays 0o755.
    w <= fs.writeText(path, "#!/bin/sh\n", mode: 0o755)
    if w is IoError:
      now wrote = w
    else:
      more <= fs.appendText(path, "echo ok\n")
      now wrote = more
  elif arm == "copy":
    c <= fs.copyFile(source, path)
    now wrote = c
  elif arm == "handle":
    // A program's last line written through a handle, then closed.
    w <= fs.writeAtomic(path, "#!/bin/sh\n", mode: 0o755)
    if w is IoError:
      now wrote = w
    else:
      h <= fs.open(path, write: true)
      if h is IoError:
        now wrote = h
      else:
        put <= h.writeAt(10, "echo ok\n".bytes())
        now h.close()
        now wrote = put
  elif arm == "handle-result":
    // The same, closed with its result waited for (`closeWaited`,
    // `closeResultWork`): a failed close counts as a failed write.
    w <= fs.writeAtomic(path, "#!/bin/sh\n", mode: 0o755)
    if w is IoError:
      now wrote = w
    else:
      h <= fs.open(path, write: true)
      if h is IoError:
        now wrote = h
      else:
        put <= h.writeAt(10, "echo ok\n".bytes())
        closed <= now h.close()
        if put is IoError:
          now wrote = put
        elif closed is IoError:
          now wrote = closed
  elif arm == "held":
    // The same, closed while another handle holds a lock on the file: the
    // lock table holds the close back (runtime/file-locks.lsc), and the
    // descriptor closes, draining, when the last lock goes
    // (runtime/files.lsc, `lockRun`).
    w <= fs.writeAtomic(path, "#!/bin/sh\n", mode: 0o755)
    if w is IoError:
      now wrote = w
    else:
      locker <= fs.open(path)
      if locker is IoError:
        now wrote = locker
      else:
        locked <= locker.lock(0, 1, shared: true)
        h <= fs.open(path, write: true)
        if locked is IoError:
          now wrote = locked
        elif h is IoError:
          now wrote = h
        else:
          put <= h.writeAt(10, "echo ok\n".bytes())
          now h.close()
          now wrote = put
        u <= locker.unlock(0, 1)
        now locker.close()
        if u is IoError: now wrote = u
  else:
    w <= fs.writeAtomic(path, body)
    if w is IoError:
      now wrote = w
    else:
      c <= fs.chmod(path, mode: 0o755)
      now wrote = c
  if wrote is IoError: return "write: " + wrote.message
  out <= proc.output("/bin/sh", args: ["-c", "exec \"$0\"", path], timeout_ms: 20000)
  if out is IoError: return "run: " + out.message
  if out.status != 0 or out.stdout.textLossy() != "ok\n":
    return "exit " + out.status.text() + ": " + out.stderr.textLossy().trim()
  ""

fn race[fs, proc, clock, task](dir: str, arm: str, secs: int, starters: int):
  source = dir + "/source"
  made <= fs.writeAtomic(source, "#!/bin/sh\necho ok\n", mode: 0o755)
  if made is IoError:
    print("source: " + made.message)
    return
  stop_at = clock.monoMs().add(secs.mul(1000, saturate), saturate)
  mut started: List<Task<int>> = []
  let i = 0
  while i < starters:
    now started.push(task starter(stop_at))
    now i = i + 1
  let trials = 0
  let failed = 0
  let first = ""
  while clock.monoMs() < stop_at:
    path = dir + "/prog-" + trials.text()
    got <= trial(path, arm, source)
    if got != "":
      now failed = failed.add(1, saturate)
      if first == "": now first = got
    _ <= fs.remove(path)
    now trials = trials.add(1, saturate)
  let starts = 0
  for h in started:
    n <= h
    now starts = starts.add(n, saturate)
  print("trials=" + trials.text() + " failed=" + failed.text() + " starts=" + starts.text() + " first=" + first)

fn main[fs, proc, clock, task, args]():
  dir = args.list().get(0) ?: ""
  mode = args.list().get(1) ?: ""
  if mode == "race":
    arm = args.list().get(2) ?: "atomic"
    secs = int.parse(args.list().get(3) ?: "5") catch 5
    starters = int.parse(args.list().get(4) ?: "16") catch 16
    await race(dir, arm, secs, starters)
    return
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
"##;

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

/// CPUs the race runs on, with as many busy shells beside them, so a start's
/// child waits for a CPU between its clone and its exec, as on a loaded CI
/// host. Each arm runs 10 s: at that length every arm failed on a build host
/// with the runtime as it was before the drain (1 to 55 failed trials per arm
/// in each of two runs). `PROC_START_BUSY_SECS` changes it, for measuring.
const RACE_CPUS: usize = 4;
const RACE_SECS: &str = "10";
const RACE_STARTERS: &str = "16";

/// The arms of `a_program_written_beside_starts_is_never_busy`.
const RACE_ARMS: [&str; 9] =
    ["atomic", "text", "rewrite", "append", "copy", "handle", "handle-result", "held", "chmod"];

/// Busy shells pinned beside the race, killed and reaped when dropped, a
/// failed assertion's unwinding too.
struct Burners(Vec<std::process::Child>);

impl Burners {
    fn start(cpus: Option<&str>) -> Burners {
        let mut burners = Vec::new();
        if cpus.is_some() {
            for _ in 0..RACE_CPUS {
                let child = cpus::pinned(cpus, "/bin/sh")
                    .args(["-c", "while :; do :; done"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap();
                burners.push(child);
            }
        }
        Burners(burners)
    }
}

impl Drop for Burners {
    fn drop(&mut self) {
        for burner in &mut self.0 {
            let _ = burner.kill();
            let _ = burner.wait();
        }
    }
}

/// The number after `name=` in a race's line, or 0.
fn field(line: &str, name: &str) -> usize {
    key_value::key_value(line.split_whitespace(), name).and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// 3. A program written while other tasks start processes, then run at
///    once by a shell's `exec`, which no retry covers: no child still holds
///    the write's descriptor. One arm each for fs.writeAtomic and
///    fs.writeText with an executable `mode:`, fs.writeText with no options
///    over a program, fs.appendText to one, fs.copyFile of one, a write
///    handle's close on one, plain, with its result waited for
///    (`closed <= now h.close()`) and held back by another handle's lock
///    until that lock goes, and fs.writeAtomic then fs.chmod to an
///    executable mode. Every arm runs before any is judged, so a failure
///    names each arm's count; each must have no failed trial and at least
///    20 trials.
#[test]
fn a_program_written_beside_starts_is_never_busy() {
    let dir = fresh("race");
    let exe = build(&dir);
    let cpus = if cpus::have_taskset() { cpus::first_cpus(RACE_CPUS) } else { None };
    if cpus.is_none() {
        eprintln!("no taskset or CPU list: the race runs unpinned and without burners");
    }
    let secs = std::env::var("PROC_START_BUSY_SECS").unwrap_or_else(|_| RACE_SECS.to_string());
    let mut lines = Vec::new();
    let mut bad = Vec::new();
    for arm in RACE_ARMS {
        let work = dir.join(arm);
        std::fs::create_dir_all(&work).unwrap();
        let out = {
            let _burners = Burners::start(cpus.as_deref());
            cpus::pinned(cpus.as_deref(), exe.to_str().unwrap())
                .arg(&work)
                .args(["race", arm, secs.as_str(), RACE_STARTERS])
                .stdin(Stdio::null())
                .output()
                .unwrap()
        };
        let stdout = text(&out.stdout);
        let line = format!("{arm}: {}", stdout.trim());
        eprintln!("{line}");
        let trials = field(&stdout, "trials");
        if !out.status.success() || !stdout.contains(" failed=0 ") || trials < 20 {
            bad.push(format!(
                "{line} (exit {:?}, {} trials) {}",
                out.status.code(),
                trials,
                text(&out.stderr)
            ));
        }
        lines.push(line);
    }
    assert!(
        bad.is_empty(),
        "arms with a busy exec or too few trials:\n{}\nall arms:\n{}",
        bad.join("\n"),
        lines.join("\n")
    );
}

#[test]
fn a_child_gets_only_its_standard_descriptors() {
    let dir = fresh("fds");
    let exe = build(&dir);
    let out = run(&exe, &dir, "fds");
    assert_eq!(text(&out.stdout), "0\n1\n2\n3\n", "{}", text(&out.stderr));
}
