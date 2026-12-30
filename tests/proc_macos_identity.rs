//! macOS `Process.identity` and `proc.attach`, run on a
//! real Mac only: the identity is
//! `macos:<kern.bootsessionuuid>:<p_uniqueid>:<start s.µs>`, and each test
//! checks it against the kernel's own records, read here with libproc's
//! `proc_pidinfo` (flavor 17, PROC_PIDUNIQIDENTIFIERINFO) and the kern.proc
//! sysctl, never against the runtime's formatter. The pid-reuse case cycles the Mac's pid
//! space and runs only with `LSC_TEST_MAC_PID_REUSE=1`.
#![cfg(target_os = "macos")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn fresh() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let p = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "macos-identity-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&p).unwrap();
    p.canonicalize().unwrap()
}

fn compile(dir: &Path, source: &str) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let exe = dir.join("main");
    let o = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(["build", "main.lsc", "-o"])
        .arg(&exe)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX", "off")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    exe
}

/// A fixture's output once it exits, killing it past 30 s.
fn finish(mut child: Child) -> Output {
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = out.as_mut() {
            pipe.read_to_end(&mut bytes).unwrap();
        }
        bytes
    });
    let errors = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = err.as_mut() {
            pipe.read_to_end(&mut bytes).unwrap();
        }
        bytes
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("fixture exceeded 30 s");
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    Output { status, stdout: reader.join().unwrap(), stderr: errors.join().unwrap() }
}

fn ok(o: Output) -> String {
    assert!(
        o.status.success(),
        "status={:?} stdout={} stderr={}",
        o.status,
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}

fn spawn(exe: &Path, args: &[&str]) -> Child {
    Command::new(exe)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn boot() -> String {
    let o = Command::new("/usr/sbin/sysctl").args(["-n", "kern.bootsessionuuid"]).output().unwrap();
    assert!(o.status.success());
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// The kernel's `p_uniqueid` of `pid` (a zombie's too with `zombie`), by
/// libproc, or `None` where it has no such process.
fn unique_id(pid: u32, zombie: bool) -> Option<u64> {
    unsafe extern "C" {
        fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut u8, size: i32) -> i32;
    }
    let mut record = [0_u8; 56];
    let n = unsafe { proc_pidinfo(pid as i32, 17, zombie as u64, record.as_mut_ptr(), 56) };
    if n != 56 {
        return None;
    }
    Some(u64::from_ne_bytes(record[16..24].try_into().unwrap()))
}

/// The kernel's start time of `pid`, seconds and microseconds, from the
/// public sysctl kern.proc {CTL_KERN, KERN_PROC, KERN_PROC_PID, pid}
/// (`struct kinfo_proc`, 648 bytes, `kp_proc.p_starttime` at 0), or `None`
/// where it has no such process.
fn start_of(pid: u32) -> Option<(i64, i32)> {
    unsafe extern "C" {
        fn sysctl(
            name: *mut i32,
            count: u32,
            old: *mut u8,
            size: *mut usize,
            new: *mut u8,
            new_size: usize,
        ) -> i32;
    }
    let mut name = [1_i32, 14, 1, pid as i32];
    let mut record = [0_u8; 648];
    let mut size = record.len();
    let r = unsafe { sysctl(name.as_mut_ptr(), 4, record.as_mut_ptr(), &mut size, std::ptr::null_mut(), 0) };
    if r != 0 || size != 648 {
        return None;
    }
    let seconds = i64::from_ne_bytes(record[0..8].try_into().unwrap());
    let micros = i32::from_ne_bytes(record[8..12].try_into().unwrap());
    Some((seconds, micros))
}

/// The identity the kernel's own records give `pid` (a zombie's too with
/// `zombie`), formed here from libproc and the sysctl, not by the runtime.
fn kernel_identity(pid: u32, zombie: bool) -> Option<String> {
    let unique = unique_id(pid, zombie)?;
    let (seconds, micros) = start_of(pid)?;
    Some(format!("macos:{}:{unique}:{seconds}.{micros:06}", boot()))
}

/// The unique id an identity of this boot holds, failing on any other form:
/// `macos:<boot>:<unique id>:<seconds>.<6 digits>`.
fn unique_of(identity: &str) -> u64 {
    let prefix = format!("macos:{}:", boot());
    let rest = identity.strip_prefix(&prefix).unwrap_or_else(|| panic!("{identity} lacks {prefix}"));
    let (number, start) = rest.split_once(':').unwrap_or_else(|| panic!("{identity} has no start"));
    assert!(!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()), "{identity}");
    let (seconds, micros) = start.split_once('.').unwrap_or_else(|| panic!("{identity}'s start"));
    assert!(!seconds.is_empty() && seconds.bytes().all(|b| b.is_ascii_digit()), "{identity}");
    assert!(micros.len() == 6 && micros.bytes().all(|b| b.is_ascii_digit()), "{identity}");
    number.parse().unwrap()
}

/// Success criterion 1: a child already reaped when `p.identity` is first
/// read has its identity, the same after another `p.wait()`; a second
/// child, started later, has a larger unique id, as the kernel's fork count
/// gives, and both are larger than this harness's own.
#[test]
fn a_fast_childs_identity_is_captured_at_start_and_kept_after_wait() {
    let dir = fresh();
    let exe = compile(
        &dir,
        r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= proc.start("/bin/sh", args: ["-c", "exit 37"])!
  // No field read until the child is reaped.
  status <= p.wait()!
  if status != 37: return 1
  first = p.identity ?: return 2
  again <= p.wait()!
  if again != 37 or p.identity != first: return 3
  q <= proc.start("/usr/bin/true", args: [])!
  before = q.identity ?: return 4
  _ <= q.wait()!
  if q.identity != before: return 5
  if before == first: return 6
  _ <= stdio.output.write(f'${first}\n${before}\n'.bytes())!
  0
"#,
    );
    let own = unique_id(std::process::id(), false).expect("this harness's own record");
    let output = ok(finish(spawn(&exe, &[])));
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.len(), 2, "{output}");
    let first = unique_of(lines[0]);
    let second = unique_of(lines[1]);
    assert!(own < first && first < second, "harness {own}, first {first}, second {second}");
}

/// Success criterion 2: `proc.attach(p)` and `proc.attach(p.pid, identity:
/// p.identity)` join the live child; its identity is the kernel's record of
/// it and stays its own across an exec; `h.wait` returns at its exit and
/// `p.wait()` still owns its status; after the reap, every form is
/// `NotFoundError`.
#[test]
fn a_live_child_joins_by_identity_across_an_exec_and_ends_exactly() {
    let dir = fresh();
    let exe = compile(
        &dir,
        r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= proc.start("/bin/sh", args: ["-c", "read x; exec /bin/sh -c 'echo execd; read y; exit 19'"])!
  _ = p.stopOnExit()
  id = p.identity ?: return 1
  h <= proc.attach(p)!
  if h.identity != id or h.pid != p.pid: return 2
  info <= proc.info(h)!
  if info.pid != p.pid: return 3
  _ <= stdio.output.write(f'${p.pid} ${id}\n'.bytes())!
  _ <= stdio.prompt("")!
  _ <= p.stdin.write("go\n".bytes())!
  reader = p.stdout.reader()
  line <= reader.readLine()!
  if line != "execd": return 4
  joined <= proc.attach(p.pid, identity: id)!
  if joined.identity != id or joined.pid != p.pid: return 5
  running <= joined.wait(timeout_ms: 0)
  if running is not TimedOutError: return 6
  _ <= p.stdin.write("end\n".bytes())!
  ended <= joined.wait(timeout_ms: 10000)
  if ended is IoError: return 7
  first <= h.wait(timeout_ms: 10000)
  if first is IoError: return 8
  status <= p.wait()!
  if status != 19 or p.identity != id: return 9
  gone <= proc.info(joined)
  if gone is not NotFoundError: return 10
  again <= proc.attach(p.pid, identity: id)
  if again is not NotFoundError: return 11
  reaped <= proc.attach(p)
  if reaped is not NotFoundError: return 12
  _ <= stdio.output.write("joined\n".bytes())!
  0
"#,
    );
    let mut child = spawn(&exe, &[]);
    let stdout = child.stdout.take().unwrap();
    let mut out = BufReader::new(stdout);
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    let (pid, identity) = line.trim().split_once(' ').unwrap_or_else(|| panic!("first line {line:?}"));
    let pid: u32 = pid.parse().unwrap();
    unique_of(identity);
    assert_eq!(Some(identity.to_string()), kernel_identity(pid, false), "the kernel's records of pid {pid}");
    child.stdin.take().unwrap().write_all(b"continue\n").unwrap();
    let mut rest = String::new();
    out.read_to_string(&mut rest).unwrap();
    let result = finish(child);
    assert!(
        result.status.success(),
        "{:?} {rest} {}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(rest, "joined\n");
}

/// Success criterion 3: a well-formed identity of another live process, of
/// another boot, of a unique id no process has had, or of Linux is
/// `NotFoundError` at the child's pid; a malformed one `InvalidError`; a
/// handle whose identity a program changed is `InvalidError`; the child's
/// own identity still joins it.
#[test]
fn an_identity_of_another_process_boot_or_form_is_rejected() {
    let dir = fresh();
    let exe = compile(
        &dir,
        r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= proc.start("/bin/sh", args: ["-c", "read x"])!
  _ = p.stopOnExit()
  other <= proc.start("/bin/sh", args: ["-c", "read x"])!
  _ = other.stopOnExit()
  id = p.identity ?: return 1
  foreign = other.identity ?: return 2
  parts = id.split(":")
  boot = parts.get(1) ?: return 3
  unique = parts.get(2) ?: return 3
  start = parts.get(3) ?: return 3
  r1 <= proc.attach(p.pid, identity: foreign)
  if r1 is not NotFoundError: return 4
  r2 <= proc.attach(p.pid, identity: f'macos:00000000-0000-0000-0000-000000000000:${unique}:${start}')
  if r2 is not NotFoundError: return 5
  r3 <= proc.attach(p.pid, identity: f'macos:${boot}:18446744073709551615:${start}')
  if r3 is not NotFoundError: return 6
  r4 <= proc.attach(p.pid, identity: "linux:0b5d1f6e-2c3a-4f7e-9d8c-1a2b3c4d5e6f:" + unique)
  if r4 is not NotFoundError: return 7
  // The same boot and unique id with another start: a match needs both.
  r6 <= proc.attach(p.pid, identity: f'macos:${boot}:${unique}:1.000000')
  if r6 is not NotFoundError: return 11
  for bad in [
    "macos:xyz:1:1.000000"
    f'macos:${boot}:'
    f'macos:${boot}:12x:${start}'
    f'macos:${boot}:123456789012345678901:${start}'
    f'macos:${boot}'
    f'macos:${boot}:${unique}'
    f'macos:${boot}:${unique}:1.5'
    f'macos:${boot}:${unique}:1.0000000'
    f'macos:${boot}:${unique}:.000000'
    f'macos:${boot}:${unique}:${start}:1'
  ]:
    r5 <= proc.attach(p.pid, identity: bad)
    if r5 is not InvalidError: return 8
  h <= proc.attach(p.pid, identity: id)!
  forged = proc.Handle(...h, identity: foreign)
  checked <= proc.info(forged)
  if checked is not InvalidError: return 9
  info <= proc.info(h)!
  if info.pid != p.pid: return 10
  now other.kill(force: true)
  _ <= other.wait()!
  now p.kill(force: true)
  _ <= p.wait()!
  _ <= stdio.output.write("rejected\n".bytes())!
  0
"#,
    );
    assert_eq!(ok(finish(spawn(&exe, &[]))), "rejected\n");
}

/// Success criterion 4: `identity: null` is the wildcard, as on Linux, not
/// a refusal: it holds the process live at the pid and gives that
/// process's identity, here the child's own `p.identity`, which the
/// kernel's record confirms; once the child is reaped the same call is
/// `NotFoundError`, or, had the pid been taken already, holds a new
/// process whose identity is never the old one. `proc.attach(pid)` with no
/// `identity:` doesn't compile for macOS.
#[test]
fn a_null_identity_holds_the_live_process_and_an_omitted_one_does_not_compile() {
    let dir = fresh();
    let exe = compile(
        &dir,
        r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= proc.start("/bin/sh", args: ["-c", "read x"])!
  _ = p.stopOnExit()
  id = p.identity ?: return 1
  h <= proc.attach(p.pid, identity: null)!
  if h.pid != p.pid: return 2
  held = h.identity ?: return 3
  if held != id: return 4
  _ <= stdio.output.write(f'${p.pid} ${held}\n'.bytes())!
  _ <= stdio.prompt("")!
  now p.kill(force: true)
  _ <= p.wait()!
  ended <= h.wait(timeout_ms: 0)
  if ended is IoError: return 5
  after <= proc.attach(p.pid, identity: null)
  if after is NotFoundError:
    _ <= stdio.output.write("after=notFound\n".bytes())!
  elif after is IoError:
    return 6
  elif after.identity == id:
    return 7
  else:
    _ <= stdio.output.write("after=another\n".bytes())!
  0
"#,
    );
    let mut child = spawn(&exe, &[]);
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    let (pid, identity) = line.trim().split_once(' ').unwrap_or_else(|| panic!("first line {line:?}"));
    let pid: u32 = pid.parse().unwrap();
    unique_of(identity);
    assert_eq!(Some(identity.to_string()), kernel_identity(pid, false), "the kernel's records of pid {pid}");
    child.stdin.take().unwrap().write_all(b"go\n").unwrap();
    let mut rest = String::new();
    out.read_to_string(&mut rest).unwrap();
    let result = finish(child);
    assert!(
        result.status.success(),
        "{:?} {rest} {}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(rest == "after=notFound\n" || rest == "after=another\n", "{rest:?}");
    if rest == "after=another\n" {
        eprintln!("pid {pid} was taken before the second attach; the not-found half did not run");
    }

    let omitted = fresh();
    std::fs::write(
        omitted.join("main.lsc"),
        "fn main[proc.read]() -> int in 0..255:\n  h <= proc.attach(42)\n  if h is IoError: return 0\n  1\n",
    )
    .unwrap();
    let o = Command::new(lsc_test_compiler::path())
        .current_dir(&omitted)
        .args(["build", "main.lsc", "-o", "main"])
        .env("XDG_CACHE_HOME", omitted.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX", "off")
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success(), "an omitted identity built: {errors}");
    assert!(
        errors.contains("write `proc.attach(pid, identity: null)` for a process this program did not start"),
        "{errors}"
    );
}

/// Success criterion 5: the forms macOS can't hold soundly are
/// `UnsupportedError`, each saying why: `proc.attach(s)`, and a send
/// through a handle, with or without `group: true`.
#[test]
fn the_unsupported_forms_say_so() {
    let dir = fresh();
    let exe = compile(
        &dir,
        r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  peer <= proc.attach(stdio.input)
  if peer is not UnsupportedError: return 1
  p <= proc.start("/bin/sh", args: ["-c", "read x"], group: true)!
  _ = p.stopOnExit()
  h <= proc.attach(p)!
  sent = proc.sendSignal(h, "term")
  if sent is not UnsupportedError: return 2
  grouped = proc.sendSignal(h, "term", group: true)
  if grouped is not UnsupportedError: return 3
  _ <= stdio.output.write(f'${peer.message}\n${sent.message}\n${grouped.message}\n'.bytes())!
  info <= proc.info(h)!
  if info.pid != p.pid: return 4
  now p.kill(force: true)
  _ <= p.wait()!
  0
"#,
    );
    // Standard input is a connected Unix stream socket, whose other end
    // this harness holds: the very case Linux holds by SO_PEERPIDFD.
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    let child = Command::new(&exe)
        .stdin(Stdio::from(std::os::fd::OwnedFd::from(theirs)))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let output = ok(finish(child));
    drop(ours);
    assert_eq!(
        output,
        "proc.attach(s) is not supported on macOS: it gives no handle that pins the peer\n\
         macOS can't signal a process bound to its identity yet\n\
         macOS can't signal a process bound to its identity yet\n"
    );
}

/// An own child that has exited and is still its parent's zombie (a
/// waited group leader, which stays unreaped while its Process is held)
/// attaches as a handle already ended: its identity is `p.identity`, its
/// wait returns at once, and a read through it is `NotFoundError`.
#[test]
fn an_own_zombie_attaches_as_an_ended_handle() {
    let dir = fresh();
    let exe = compile(
        &dir,
        r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= proc.start("/bin/sh", args: ["-c", "exit 5"], group: true)!
  status <= p.wait()!
  if status != 5: return 1
  h <= proc.attach(p)!
  if h.identity != p.identity or h.identity is null: return 2
  w <= h.wait(timeout_ms: 0)
  if w is IoError: return 3
  i <= proc.info(h)
  if i is not NotFoundError: return 4
  _ <= stdio.output.write(f'${p.pid}\n'.bytes())!
  0
"#,
    );
    let output = ok(finish(spawn(&exe, &[])));
    assert!(output.trim().parse::<u32>().is_ok(), "{output}");
}

/// Success criterion 3's reuse half, opt-in (`LSC_TEST_MAC_PID_REUSE=1`):
/// a child ends and is reaped, this harness starts processes until one
/// takes its pid, and the old identity at that pid is `NotFoundError`,
/// while the pid attaches as the new process, with the kernel's record of
/// it. It starts up to about 100,000 processes.
#[test]
fn a_reused_pid_never_matches_its_old_identity() {
    if std::env::var_os("LSC_TEST_MAC_PID_REUSE").is_none_or(|v| v != "1") {
        eprintln!("skipped: set LSC_TEST_MAC_PID_REUSE=1 to cycle the pid space");
        return;
    }
    let dir = fresh();
    let first = compile(
        &dir,
        r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= proc.start("/usr/bin/true", args: [])!
  _ <= p.wait()!
  id = p.identity ?: return 1
  _ <= stdio.output.write(f'${p.pid} ${id}\n'.bytes())!
  0
"#,
    );
    let later = fresh();
    let second = compile(
        &later,
        r#"
fn main[proc, stdio, args]() -> int in 0..255 | IoError:
  pid = int.parse(args.list().get(0) ?: "") catch 0
  old = args.list().get(1) ?: ""
  stale <= proc.attach(pid, identity: old)
  if stale is not NotFoundError: return 1
  held <= proc.attach(pid, identity: null)!
  if held.identity == old: return 2
  _ <= stdio.output.write(((held.identity ?: "none") + "\n").bytes())!
  0
"#,
    );
    let line = ok(finish(spawn(&first, &[])));
    let (pid, old) = line.trim().split_once(' ').unwrap();
    let target: u32 = pid.parse().unwrap();
    let start = Instant::now();
    let mut tries = 0_u64;
    let mut holder = loop {
        assert!(start.elapsed() < Duration::from_secs(1800), "pid {target} not reused after {tries} starts");
        let mut c = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        tries += 1;
        if c.id() == target {
            break c;
        }
        let _ = c.kill();
        let _ = c.wait();
    };
    eprintln!("pid {target} reused after {tries} starts, {:?}", start.elapsed());
    let output = finish(spawn(&second, &[pid, old]));
    let new_id = kernel_identity(target, false);
    let _ = holder.kill();
    let _ = holder.wait();
    let text = ok(output);
    assert_ne!(text.trim(), old);
    unique_of(text.trim());
    assert_eq!(Some(text.trim().to_string()), new_id);
}

/// `source` built into `dir` with `--dev` and, when `hooked`, the
/// test-only `--test-clock-hook`, under which the runtime's test hooks
/// read their variables; a plain `--dev` build never reads them.
fn compile_dev(dir: &Path, source: &str, hooked: bool) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let exe = dir.join("main");
    let mut args = vec!["build", "--dev"];
    if hooked {
        args.push("--test-clock-hook");
    }
    let o = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(&args)
        .args(["main.lsc", "-o"])
        .arg(&exe)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX", "off")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    exe
}

fn run_with(exe: &Path, name: &str, value: &str) -> String {
    let child = Command::new(exe)
        .env(name, value)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    ok(finish(child))
}

/// `proc.attach(pid, identity:)` tries again while the watched process
/// has exited by the time its identity is read, at most 16 times, then
/// gives `OtherIoError` ("kept naming a new process"), never
/// `NotFoundError` and never a spin without end. No host can make the
/// kernel churn a pid that fast, so LSC_TEST_ATTACH_CHURN, in a
/// `--test-clock-hook` build only, makes every try see an exit pending; a
/// plain build ignores it and holds the live child.
#[test]
fn an_attach_whose_pid_churns_gives_up_with_other_io_error() {
    let dir = fresh();
    let source = r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= proc.start("/bin/sh", args: ["-c", "read x"])!
  _ = p.stopOnExit()
  id = p.identity
  if id is null: return 1
  h <= proc.attach(p.pid, identity: id)
  let word = "held"
  if h is OtherIoError:
    now word = "other: " + h.message
  elif h is IoError:
    now word = "error: " + h.message
  now p.kill(force: true)
  _ <= p.wait()!
  _ <= stdio.output.write((word + "\n").bytes())!
  0
"#;
    let hooked = compile_dev(&dir.join("hooked"), source, true);
    let plain = compile_dev(&dir.join("plain"), source, false);
    let churned = run_with(&hooked, "LSC_TEST_ATTACH_CHURN", "1");
    assert!(
        churned.starts_with("other: ") && churned.contains("kept naming a new process at each try"),
        "{churned}"
    );
    assert_eq!(run_with(&plain, "LSC_TEST_ATTACH_CHURN", "1"), "held\n");
}

/// `proc.attach(p)` of a child whose `p.identity` is null (its capture at
/// start failed) takes the identity it reads under the reaper's lock, the
/// child's own: a later `proc.attach(pid, identity:)` with it joins the
/// same child. LSC_TEST_ATTACH_REAP=7, in a `--test-clock-hook` build
/// only, makes the capture give no identity, as on Linux; a plain build
/// ignores it and captures as usual.
#[test]
fn a_child_with_no_captured_identity_attaches_by_one_read_under_the_lock() {
    let dir = fresh();
    let source = r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= proc.start("/bin/sh", args: ["-c", "read x"])!
  _ = p.stopOnExit()
  captured = p.identity ?: "null"
  h <= proc.attach(p)!
  held = h.identity ?: "null"
  again <= proc.attach(p.pid, identity: h.identity)
  let joined = "refused"
  if again is not IoError:
    if again.identity == h.identity: now joined = "joined"
  now p.kill(force: true)
  _ <= p.wait()!
  _ <= stdio.output.write(f'${captured}\n${held}\n${joined}\n'.bytes())!
  0
"#;
    let hooked = compile_dev(&dir.join("hooked"), source, true);
    let plain = compile_dev(&dir.join("plain"), source, false);
    let out = run_with(&hooked, "LSC_TEST_ATTACH_REAP", "7");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "{out}");
    assert_eq!(lines[0], "null", "{out}");
    unique_of(lines[1]);
    assert_eq!(lines[2], "joined", "{out}");
    let out = run_with(&plain, "LSC_TEST_ATTACH_REAP", "7");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "{out}");
    unique_of(lines[0]);
    assert_eq!(lines[1], lines[0], "{out}");
    assert_eq!(lines[2], "joined", "{out}");
}
