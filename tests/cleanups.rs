//! L3.5: `fs.removeOnExit(path)` and `p.stopOnExit()` register cleanups that
//! the runtime runs, newest first and each at most once, when main returns,
//! on an abort and on SIGHUP, SIGINT or SIGTERM, and never after SIGKILL
//! (docs/reference.md, "Cleanups"). Native Linux and arm64 macOS: each test
//! is written for both, with `running` and `ignored_here` asking
//! ps and perl, and `waits_in_poll` proc_pidfdinfo, where macOS has no /proc.
//! Our CI runs them on Linux, and compiles the macOS side on every run that
//! runs clippy; no CI runs them on a Mac yet.
#![cfg(unix)]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::process::{Child, Output, Stdio};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::time::{Duration, Instant};

/// A socket's path and a child, both cleaned up. The argument picks how the
/// program ends: "return", "grow" (the heap budget runs out), "repeat" (a
/// `repeat` past the longest String stops with its line) or "wait" (until a
/// signal). The socket is `s.sock` in the working directory, which
/// the tests make the scratch folder: a Unix socket's path holds at most 107
/// bytes, and the deleted merge queue's TMPDIR alone took 68 of them, so a folder's
/// whole path can be too long (seen on Nov 7). The child
/// sleeps 600 s, far past the 30 s `finish` gives the program and the 5 s
/// `ends` gives the child after it, so a child that ended in a test was
/// ended by the program's cleanup, not by itself (it once slept 30 s,
/// which a loaded host could outlast).
#[cfg(any(target_os = "linux", target_os = "macos"))]
const SOCKET_AND_CHILD: &str = r#"fn main[fs, proc, listen, args, log]() -> null | IoError:
  mode = args.list().get(0) ?: "return"
  path = "s.sock"
  l <= listen.unix(path)!
  c = fs.removeOnExit(path)!
  p <= proc.start("/bin/sleep", args: ["600"])!
  s = p.stopOnExit()
  print(f'${p.pid}')
  if mode == "grow":
    mut xs: List<str> = []
    let i = 0
    while i < 10000000:
      now xs.push(f'item number ${i} with some padding text')
      now i = i + 1
    print(xs.length())
  elif mode == "repeat":
    print("ab".repeat(1500000000).length())
  elif mode == "wait":
    conn <= l.accept()!
  null
"#;

/// A file whose cleanup is cancelled, twice.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const CANCELLED: &str = r#"fn main[fs, args, log]() -> null | IoError:
  dir = args.list().get(0) ?: "/tmp"
  path = dir + "/kept.txt"
  written <= fs.writeText(path, "x")!
  c = fs.removeOnExit(path)!
  now c.cancel()
  now c.cancel()
  null
"#;

/// Registrations under `fs.under(dir)`: one inside, one that leaves it with
/// "..", and one elsewhere.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const NARROWED: &str = concat!(
    r#"fn register[fs.write](path: str) -> Cleanup | IoError:
  fs.removeOnExit(path)

fn main[fs, args, log]() -> null | IoError:
  dir = args.list().get(0) ?: "/tmp"
  inside = dir + "/inside.txt"
  outside = dir + "-outside.txt"
  written <= fs.writeText(inside, "x")!
  kept <= fs.writeText(outside, "x")!
  a <= register[fs.under(dir)](inside)
  print(a is Cleanup)
  b <= register[fs.under(dir)](dir + "/../x.txt")
  if b is IoError: print(kindOf(b))
  c <= register[fs.under(dir)](outside)
  if c is IoError: print(kindOf(c))
  null
"#,
    kind_of!()
);

/// Two cleanups that fail: each path is a directory, which `fs.remove` does
/// not remove. With "three", main's status is 3.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const FAILING: &str = r#"fn main[fs, args, log]() -> int in 0..255:
  dir = args.list().get(0) ?: "/tmp"
  first = dir + "/first"
  second = dir + "/second"
  a <= fs.makeDirs(first)
  b <= fs.makeDirs(second)
  x = fs.removeOnExit(first)
  y = fs.removeOnExit(second)
  if args.list().get(1) == "three": return 3
  0
"#;

fn lsc() -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command.env("LSC_DIAGNOSTICS_LOG", "off").env("LSC_RUN_CACHE", "off").env_remove("LSC_RUN_CACHE_LOG");
    command
}

/// A directory of the test's own, under TMPDIR. Its path can be long, so a
/// program's socket goes in it by a relative path (`SOCKET_AND_CHILD`).
fn scratch(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("lsc-cleanups-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The built program at `directory/main`, with `--memory` when given.
fn build(directory: &Path, source: &str, memory: Option<&str>) -> Result<PathBuf, String> {
    let file = directory.join("main.lsc");
    std::fs::write(&file, source).unwrap();
    let executable = directory.join("main");
    let mut command = lsc();
    command.args(["build", "--dev"]);
    if let Some(memory) = memory {
        command.args(["--memory", memory]);
    }
    let built = command.arg(&file).arg("-o").arg(&executable).output().unwrap();
    if built.status.success() {
        Ok(executable)
    } else {
        Err(String::from_utf8_lossy(&built.stderr).into_owned())
    }
}

/// Whether `pid` runs and is not a zombie.
#[cfg(target_os = "linux")]
fn running(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .map(|stat| stat.rsplit_once(") ").is_some_and(|(_, rest)| !rest.starts_with('Z')))
        .unwrap_or(false)
}

/// macOS has no /proc: ps's state, empty for no such process and `Z...`
/// for a zombie.
#[cfg(target_os = "macos")]
fn running(pid: u32) -> bool {
    let out = Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
    let state = String::from_utf8_lossy(&out.stdout);
    let state = state.trim();
    // ps exits 1, printing nothing, for no such process; anything else is
    // the test's failure, not an answer.
    if !out.status.success() {
        assert!(
            state.is_empty() && out.status.code() == Some(1),
            "ps -p {pid}: {:?} {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        return false;
    }
    !state.is_empty() && !state.starts_with('Z')
}

/// Waits up to 5 s, from the program's end, for `pid` to end: a child that
/// ends in that time was ended by the program (`SOCKET_AND_CHILD`'s child
/// sleeps 600 s). Its parent, or init once the program
/// has ended, reaps it.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn ends(pid: u32) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while running(pid) {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn stop_child(pid: u32) {
    let _ = Command::new("kill").arg("-KILL").arg(pid.to_string()).stderr(Stdio::null()).status();
}

/// Starts the program and reads its first line, the child's pid.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn start(
    executable: &Path,
    mode: &str,
    directory: &Path,
) -> (Child, u32, BufReader<std::process::ChildStdout>) {
    let mut child = Command::new(executable)
        .arg(mode)
        .current_dir(directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let pid = line.trim().parse().unwrap_or_else(|_| panic!("no pid: {line:?}"));
    (child, pid, stdout)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn finish(mut child: Child) -> Output {
    let deadline = Instant::now() + Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("the program did not end");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().unwrap()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn cleanups_run_when_main_returns() {
    let directory = scratch("return");
    let executable = build(&directory, SOCKET_AND_CHILD, None).unwrap();
    let (child, pid, _) = start(&executable, "return", &directory);
    let output = finish(child);
    assert!(output.status.success(), "{:?} {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert!(!directory.join("s.sock").exists(), "the socket's path is still there");
    let ended = ends(pid);
    stop_child(pid);
    assert!(ended, "the child still runs");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn cleanups_run_after_the_heap_budget_line_before_sigkill() {
    use std::os::unix::process::ExitStatusExt;
    let directory = scratch("grow");
    let executable = build(&directory, SOCKET_AND_CHILD, Some("4_mib")).unwrap();
    let (child, pid, _) = start(&executable, "grow", &directory);
    let output = finish(child);
    assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
    // L3.4: the line names the place, in `main`, whichever of the loop's
    // allocations ran out (docs/reference.md, `mem`, item 8).
    let stderr = String::from_utf8_lossy(&output.stderr);
    // The file from the program's folder.
    let place = "lsc: out of memory: the heap budget (4 MiB) ran out in main (main.lsc:".to_string();
    assert!(
        stderr.starts_with(&place)
            && stderr.ends_with("); build with a larger --memory\n")
            && stderr.lines().count() == 1,
        "{stderr}"
    );
    assert!(!directory.join("s.sock").exists(), "the socket's path is still there");
    let ended = ends(pid);
    stop_child(pid);
    assert!(ended, "the child still runs");
}

/// A stop with a line of its own, `s.repeat(n)` past the longest
/// String, runs the cleanups after its line and before SIGKILL, as the
/// Rust lsc's `lsc.stop_line` does through `lsc.must`, and writes no heap
/// line after it. lsc2's stop was a bare SIGKILL.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn cleanups_run_after_a_stop_line_before_sigkill() {
    use std::os::unix::process::ExitStatusExt;
    let directory = scratch("repeat");
    let executable = build(&directory, SOCKET_AND_CHILD, None).unwrap();
    let (child, pid, _) = start(&executable, "repeat", &directory);
    let output = finish(child);
    assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "lsc: String.repeat: the result would be longer than 2147483647 bytes\n"
    );
    assert!(!directory.join("s.sock").exists(), "the socket's path is still there");
    let ended = ends(pid);
    stop_child(pid);
    assert!(ended, "the child still runs");
}

/// A `repeat` past the longest String, by a count from the arguments, so
/// the stop is the program's first write.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const REPEATED: &str = r#"fn main[args]():
  n = int.parse(args.list().get(0) ?: "0") catch 0
  print("ab".repeat(n).length())
"#;

/// A stop's own line (lsc2's `stopWithLine`) reaches a standard error
/// that is a full nonblocking socket, which nobody reads until the program
/// has found it full: the write that finds no room (EAGAIN) waits for room
/// and writes the line whole, where it lost the line before. The bytes that
/// filled it come first, then the line, then SIGKILL.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_stop_line_waits_for_room_on_a_full_nonblocking_stderr() {
    use std::io::{Read, Write};
    use std::os::unix::process::ExitStatusExt;
    let directory = scratch("repeat-full");
    let executable = build(&directory, REPEATED, None).unwrap();
    let (reader, writer) = stderr_ends("nonblocking socket");
    let mut filler = std::fs::File::from(writer.try_clone().unwrap());
    let mut filled = 0;
    loop {
        match filler.write(&[b'x'; 4096]) {
            Ok(n) => filled += n,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(error) => panic!("filling stderr: {error}"),
        }
    }
    drop(filler);
    let mut child = Command::new(&executable)
        .arg("1500000000")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(writer))
        .spawn()
        .unwrap();
    // Nothing reads standard error until the program has found it full and
    // waits for room in poll: a
    // fixed sleep could end first on a loaded host, and the test would pass
    // without reaching EAGAIN.
    waits_in_poll(child.id());
    let mut all = Vec::new();
    std::os::unix::net::UnixStream::from(reader).read_to_end(&mut all).unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.signal(), Some(9), "{status:?}");
    let line = b"lsc: String.repeat: the result would be longer than 2147483647 bytes\n";
    assert!(all.len() >= filled, "read {} of the {filled} bytes that filled it", all.len());
    assert!(all[..filled].iter().all(|&byte| byte == b'x'), "the filling bytes changed");
    assert_eq!(String::from_utf8_lossy(&all[filled..]), String::from_utf8_lossy(line));
}

/// Until a thread of process `pid` sleeps in poll, as a stop line's write
/// does once it finds no room: its /proc syscall line names poll or ppoll
/// (x86_64 7 and 271, aarch64 73), or its wchan a poll function. Panics
/// after 60 s with what each thread showed, since a program that never
/// waits never reached EAGAIN.
#[cfg(target_os = "linux")]
fn waits_in_poll(pid: u32) {
    let polls: &[&str] = if cfg!(target_arch = "aarch64") { &["73"] } else { &["7", "271"] };
    let started = std::time::Instant::now();
    loop {
        let mut seen = Vec::new();
        for task in std::fs::read_dir(format!("/proc/{pid}/task")).into_iter().flatten().flatten() {
            let path = task.path();
            let syscall = std::fs::read_to_string(path.join("syscall")).unwrap_or_default();
            let wchan = std::fs::read_to_string(path.join("wchan")).unwrap_or_default();
            let number = syscall.split_whitespace().next().unwrap_or("").to_string();
            if polls.contains(&number.as_str()) || wchan.contains("poll") {
                return;
            }
            seen.push(format!("{}: syscall {number:?} wchan {wchan:?}", path.display()));
        }
        assert!(started.elapsed() < Duration::from_secs(60), "pid {pid} never waited in poll: {seen:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Until process `pid` waits for room on its standard error, as a stop
/// line's write does once it finds no room: macOS has no /proc, so this
/// reads the child's fd 2 by proc_pidfdinfo's PROC_PIDFDSOCKETINFO (3), and
/// waits for its send buffer's SB_KNOTE (0x40) or SB_SEL (0x8), which XNU
/// sets only when a poll for room is on it (the write's poll(2), which XNU
/// runs as a kevent). The flags are struct socket_fdinfo's
/// soi_snd.sbi_flags, 16 bits at byte 252: 24 of proc_fileinfo, 208 of
/// socket_info to soi_snd, 20 into sockbuf_info (sys/proc_info.h). Before
/// it shows, only SB_UNIX (0x100) does (on
/// a macOS CI host, Nov 27 2026). Panics when proc_pidfdinfo fails first (the
/// program ended, or the call was refused; its error says which), or after
/// 60 s, since a program that never waits never reached EAGAIN.
#[cfg(target_os = "macos")]
fn waits_in_poll(pid: u32) {
    unsafe extern "C" {
        fn proc_pidfdinfo(pid: i32, fd: i32, flavor: i32, buffer: *mut u8, size: i32) -> i32;
    }
    // SB_KNOTE (0x40) or SB_SEL (0x8): a poll for room is on the buffer.
    const WAITING: u16 = 0x48;
    let started = Instant::now();
    loop {
        let mut info = [0u8; 1024];
        // SAFETY: `info` is writable for its whole length, which is passed.
        let got = unsafe { proc_pidfdinfo(pid as i32, 2, 3, info.as_mut_ptr(), info.len() as i32) };
        let flags = if got >= 254 { u16::from_ne_bytes([info[252], info[253]]) } else { 0 };
        if flags & WAITING != 0 {
            return;
        }
        // proc_pidfdinfo failed: the program ended (a zombie keeps no
        // files) without ever waiting for room, or the call was refused;
        // the error says which.
        if got == 0 {
            let error = std::io::Error::last_os_error();
            panic!(
                "pid {pid}: proc_pidfdinfo failed ({error}) before it waited for room on its \
                 standard error: it ended (ESRCH or EBADF) or the call was refused"
            );
        }
        if started.elapsed() >= Duration::from_secs(60) {
            // SB_KNOTE and SB_SEL are the kernel's own: a later macOS may
            // mark the wait otherwise, so the failure names the version.
            let version = Command::new("/usr/bin/sw_vers").arg("-productVersion").output();
            let version = version.map_or_else(
                |error| format!("unknown ({error})"),
                |out| String::from_utf8_lossy(&out.stdout).trim().to_string(),
            );
            panic!(
                "pid {pid} never waited for room on its standard error within 60 s: proc_pidfdinfo gave \
                 {got}, its send buffer's flags {flags:#x}, with none of the bits \
                 {WAITING:#x} the wait sets, on macOS {version}"
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Whether this test process ignores `number`, which a program it starts
/// inherits: a run under `nohup` ignores SIGHUP, and a background job of a
/// shell without job control SIGINT.
#[cfg(target_os = "linux")]
fn ignored_here(number: i32) -> bool {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let mask = status.lines().find_map(|line| line.strip_prefix("SigIgn:")).unwrap().trim();
    u64::from_str_radix(mask, 16).unwrap() & (1 << (number - 1)) != 0
}

/// macOS has no /proc: a child inherits this process's ignored signals, and
/// perl's %SIG reads `IGNORE` for one ignored at its start.
#[cfg(target_os = "macos")]
fn ignored_here(number: i32) -> bool {
    let name = match number {
        1 => "HUP",
        2 => "INT",
        15 => "TERM",
        _ => panic!("no name for signal {number}"),
    };
    let out = Command::new("/usr/bin/perl")
        .args(["-e", &format!("print(($SIG{{{name}}} // '') eq 'IGNORE' ? 1 : 0)")])
        .output()
        .unwrap();
    assert!(out.status.success(), "perl: {:?} {}", out.status, String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout) == "1"
}

/// SIGTERM, SIGINT and SIGHUP each run the list, then end the program by
/// that signal, as with nothing caught. One that this test process ignores
/// is left out: the program inherits it ignored, and keeps it so
/// (`an_inherited_ignored_signal_stays_ignored`).
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn cleanups_run_on_a_signal_that_then_ends_the_program() {
    use std::os::unix::process::ExitStatusExt;
    for (name, number) in [("TERM", 15), ("INT", 2), ("HUP", 1)] {
        if ignored_here(number) {
            continue;
        }
        let directory = scratch(&format!("signal-{name}"));
        let executable = build(&directory, SOCKET_AND_CHILD, None).unwrap();
        let (child, pid, _) = start(&executable, "wait", &directory);
        assert!(
            Command::new("kill")
                .arg(format!("-{name}"))
                .arg(child.id().to_string())
                .status()
                .unwrap()
                .success()
        );
        let output = finish(child);
        assert_eq!(output.status.signal(), Some(number), "{name}: {:?}", output.status);
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{name}");
        assert!(!directory.join("s.sock").exists(), "{name}: the socket's path is still there");
        let ended = ends(pid);
        stop_child(pid);
        assert!(ended, "{name}: the child still runs");
    }
}

/// A signal already pending when the program starts, as one that comes
/// before the cleanup thread is ready: perl blocks it, sends it to itself
/// and execs the program, which inherits it blocked and pending. The program
/// still runs its list and ends by it, with no wait for another signal. On
/// macOS such a signal stays on the main thread, which blocks it, unless
/// `cleanupsInit` hands it over.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_signal_pending_at_the_start_still_ends_the_program() {
    use std::os::unix::process::ExitStatusExt;
    for (name, number) in [("TERM", 15), ("INT", 2), ("HUP", 1)] {
        if ignored_here(number) {
            continue;
        }
        let directory = scratch(&format!("pending-{name}"));
        let executable = build(&directory, SOCKET_AND_CHILD, None).unwrap();
        let script = format!(
            "use POSIX; my $s = POSIX::SigSet->new(POSIX::SIG{name}()); \
             sigprocmask(POSIX::SIG_BLOCK(), $s) or die \"sigprocmask: $!\"; \
             kill \"{name}\", $$; exec @ARGV or die \"exec: $!\""
        );
        let child = Command::new("perl")
            .arg("-e")
            .arg(&script)
            .arg(&executable)
            .arg("wait")
            .current_dir(&directory)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let output = finish(child);
        assert_eq!(
            output.status.signal(),
            Some(number),
            "{name}: {:?} {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{name}");
    }
}

/// A signal the program inherited ignored stays ignored: under `nohup`,
/// SIGHUP neither ends the program nor runs its cleanups; SIGTERM still
/// does both.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn an_inherited_ignored_signal_stays_ignored() {
    use std::os::unix::process::ExitStatusExt;
    let directory = scratch("nohup");
    let executable = build(&directory, SOCKET_AND_CHILD, None).unwrap();
    let mut child = Command::new("nohup")
        .arg(&executable)
        .arg("wait")
        .current_dir(&directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let pid: u32 = line.trim().parse().unwrap_or_else(|_| panic!("no pid: {line:?}"));
    assert!(Command::new("kill").arg("-HUP").arg(child.id().to_string()).status().unwrap().success());
    std::thread::sleep(Duration::from_millis(500));
    assert!(child.try_wait().unwrap().is_none(), "SIGHUP ended a program that ignores it");
    assert!(directory.join("s.sock").exists(), "a cleanup ran on an ignored SIGHUP");
    assert!(Command::new("kill").arg("-TERM").arg(child.id().to_string()).status().unwrap().success());
    let output = finish(child);
    assert_eq!(output.status.signal(), Some(15), "{:?}", output.status);
    assert!(!directory.join("s.sock").exists(), "the socket's path is still there");
    let ended = ends(pid);
    stop_child(pid);
    assert!(ended, "the child still runs");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn no_cleanup_runs_after_sigkill() {
    use std::os::unix::process::ExitStatusExt;
    let directory = scratch("sigkill");
    let executable = build(&directory, SOCKET_AND_CHILD, None).unwrap();
    let (mut child, pid, _) = start(&executable, "wait", &directory);
    child.kill().unwrap();
    let output = finish(child);
    assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
    let still = running(pid);
    stop_child(pid);
    assert!(directory.join("s.sock").exists(), "a cleanup ran after SIGKILL");
    assert!(still, "the child was stopped after SIGKILL");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_cancelled_cleanup_never_runs() {
    let directory = scratch("cancel");
    let executable = build(&directory, CANCELLED, None).unwrap();
    let output = Command::new(executable).arg(&directory).output().unwrap();
    assert!(output.status.success(), "{:?} {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert!(directory.join("kept.txt").exists(), "a cancelled cleanup ran");
}

/// Under `fs.under(dir)`, a path outside `dir` is refused at registration
/// with the narrowing's error, as `fs.remove` refuses it; one inside is
/// removed at the exit.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_narrowed_fs_refuses_a_path_outside_it() {
    let directory = scratch("narrowed");
    let executable = build(&directory, NARROWED, None).unwrap();
    let output = Command::new(executable).arg(&directory).output().unwrap();
    assert!(output.status.success(), "{:?} {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "true\nsandbox\nsandbox\n");
    assert!(!directory.join("inside.txt").exists(), "the cleanup inside the narrowing did not run");
    let outside = PathBuf::from(format!("{}-outside.txt", directory.display()));
    assert!(outside.exists(), "a refused cleanup ran");
    std::fs::remove_file(outside).unwrap();
}

/// A failed cleanup writes one line each, newest first, and makes a status
/// of 0 into 1; a nonzero status stays.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_failed_cleanup_writes_a_line_and_makes_a_zero_status_one() {
    let directory = scratch("failing");
    let executable = build(&directory, FAILING, None).unwrap();
    let lines = format!(
        "lsc: cleanup failed: remove {0}/second: is a directory\nlsc: cleanup failed: remove {0}/first: is a directory\n",
        directory.display()
    );
    let output = Command::new(&executable).arg(&directory).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{:?}", output.status);
    assert_eq!(String::from_utf8_lossy(&output.stderr), lines);
    let output = Command::new(&executable).arg(&directory).arg("three").output().unwrap();
    assert_eq!(output.status.code(), Some(3), "{:?}", output.status);
    assert_eq!(String::from_utf8_lossy(&output.stderr), lines);
}

/// A cleanup that fails, then waits for a connection on `s.sock` in the
/// working directory, which the tests make the scratch folder (see
/// `SOCKET_AND_CHILD`).
#[cfg(any(target_os = "linux", target_os = "macos"))]
const FAILING_THEN_WAITING: &str = r#"fn main[fs, listen, args, log]() -> null | IoError:
  dir = args.list().get(0) ?: "/tmp"
  made <= fs.makeDirs(dir + "/sub")!
  c = fs.removeOnExit(dir + "/sub")!
  l <= listen.unix("s.sock")!
  print("ready")
  conn <= l.accept()!
  null
"#;

/// The two ends of what a test gives the program as stderr: a pipe, or a
/// connected pair of Unix stream sockets, the writer's open file blocking or,
/// for "nonblocking socket", already O_NONBLOCK (as the program then finds
/// it). The program writes to the second.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn stderr_ends(kind: &str) -> (std::os::fd::OwnedFd, std::os::fd::OwnedFd) {
    if kind == "socket" || kind == "nonblocking socket" {
        let (reader, writer) = std::os::unix::net::UnixStream::pair().unwrap();
        writer.set_nonblocking(kind == "nonblocking socket").unwrap();
        (reader.into(), writer.into())
    } else {
        let (reader, writer) = std::io::pipe().unwrap();
        (reader.into(), writer.into())
    }
}

/// A signal's run writes its failure line within a bound: with stderr a
/// full pipe, or a full socket, blocking or already nonblocking (the one
/// case where macOS writes to it), that nobody reads, SIGTERM still ends
/// the program by it.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_full_stderr_does_not_keep_a_signal_from_ending_the_program() {
    use std::io::Write;
    use std::os::unix::process::ExitStatusExt;
    for kind in ["pipe", "socket", "nonblocking socket"] {
        let directory = scratch(&format!("full-stderr-{}", kind.replace(' ', "-")));
        let executable = build(&directory, FAILING_THEN_WAITING, None).unwrap();
        let (reader, writer) = stderr_ends(kind);
        // A pipe holds 65,536 bytes by default, or as little as 8,192 when
        // the user's pipes are over their soft limit, and a socket what its
        // buffers hold, so a thread fills it with whatever it takes. Its
        // last write blocks until the reader goes at the end, then fails,
        // and the thread ends; on a nonblocking socket it fails at once
        // with WouldBlock once the buffers are full.
        let mut filler = std::fs::File::from(writer.try_clone().unwrap());
        let written = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = written.clone();
        let filling = std::thread::spawn(move || {
            while filler.write_all(&[b'x'; 4096]).is_ok() {
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
        // Until the count stands still, or 10 s. A pipe of one page takes
        // one write before the next blocks.
        let mut last = usize::MAX;
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(200));
            let now = written.load(std::sync::atomic::Ordering::SeqCst);
            if now == last && now >= 1 {
                break;
            }
            last = now;
        }
        let mut child = Command::new(executable)
            .arg(&directory)
            .current_dir(&directory)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(writer))
            .spawn()
            .unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        assert_eq!(line, "ready\n", "{kind}");
        assert!(Command::new("kill").arg("-TERM").arg(child.id().to_string()).status().unwrap().success());
        let output = finish(child);
        drop(reader);
        filling.join().unwrap();
        assert_eq!(output.status.signal(), Some(15), "{kind}: {:?}", output.status);
    }
}

/// A `session: true` child whose shell started a grandchild, in the working
/// directory, which the test makes the scratch folder. It prints the child's
/// pid, whether the child leads a session of its own, and the grandchild's
/// pid, then returns, so the stop runs at the exit.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const SESSION_STOPPED: &str = r#"fn main[fs, proc, clock, log]() -> null | IoError:
  script = "/bin/sleep 600 & echo $! > grandchild.tmp; /bin/mv grandchild.tmp grandchild.pid; wait"
  p <= proc.start("/bin/sh", args: ["-c", script], session: true)!
  s = p.stopOnExit()
  sid = proc.sessionOf(p.pid)
  let own = false
  if sid is int: now own = sid == p.pid
  let tries = 0
  while tries < 1000:
    text <= fs.readTextStrict("grandchild.pid")
    if text is str:
      print(f'${p.pid} ${own} ${text.trim()}')
      return null
    await clock.sleepMs(10)
    now tries = tries + 1
  print("no grandchild")
  null
"#;

/// `p.stopOnExit()` on a `session: true` child signals the group it leads,
/// so a grandchild in that session ends with it: natively on Linux and on
/// macOS, where `session:` and cleanups once were refused.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_session_childs_stop_ends_its_group() {
    let directory = scratch("session");
    let executable = build(&directory, SESSION_STOPPED, None).unwrap();
    let output = Command::new(&executable).current_dir(&directory).stdin(Stdio::null()).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let words: Vec<&str> = stdout.split_whitespace().collect();
    let pids: Vec<u32> =
        [words.first(), words.get(2)].iter().filter_map(|w| w.and_then(|w| w.parse().ok())).collect();
    let ended: Vec<bool> = pids.iter().map(|pid| ends(*pid)).collect();
    for pid in &pids {
        stop_child(*pid);
    }
    assert!(output.status.success(), "{:?} {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(words.len(), 3, "{stdout:?}");
    assert_eq!(words[1], "true", "the child leads no session of its own: {stdout:?}");
    assert_eq!(pids.len(), 2, "{stdout:?}");
    assert!(ended.iter().all(|e| *e), "still running (child, grandchild): {ended:?}");
}

/// On a signal, a failed cleanup's line still reaches a stderr that has
/// room: a file, and a socket already nonblocking, on both systems; on Linux
/// a pipe, through an open file of the run's own, and a blocking socket, by
/// a send that never waits. On macOS a blocking pipe or socket loses the
/// line, since no check beforehand can promise its write won't wait
/// (docs/reference.md, "Cleanups", item 5).
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_signal_runs_line_reaches_a_pipe_a_socket_or_a_file() {
    use std::io::Read;
    use std::os::unix::process::ExitStatusExt;
    for kind in ["pipe", "socket", "nonblocking socket", "file"] {
        let directory = scratch(&format!("signal-line-{}", kind.replace(' ', "-")));
        let executable = build(&directory, FAILING_THEN_WAITING, None).unwrap();
        let log = directory.join("stderr.log");
        let (reader, stderr) = if kind == "file" {
            (None, Stdio::from(std::fs::File::create(&log).unwrap()))
        } else {
            let (reader, writer) = stderr_ends(kind);
            (Some(reader), Stdio::from(writer))
        };
        let mut child = Command::new(executable)
            .arg(&directory)
            .current_dir(&directory)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(stderr)
            .spawn()
            .unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        assert_eq!(line, "ready\n", "{kind}");
        assert!(Command::new("kill").arg("-TERM").arg(child.id().to_string()).status().unwrap().success());
        let output = finish(child);
        assert_eq!(output.status.signal(), Some(15), "{kind}: {:?}", output.status);
        let mut written = Vec::new();
        match reader {
            Some(reader) => {
                std::fs::File::from(reader).read_to_end(&mut written).unwrap();
            }
            None => written = std::fs::read(&log).unwrap(),
        }
        let expected = if (kind == "pipe" || kind == "socket") && cfg!(target_os = "macos") {
            String::new()
        } else {
            // With scrub-on-write on, a signal's
            // line names no path: that exit takes no lock, so the registered
            // set can't scan it (runtime/cleanups.lsc, `removeEntry`).
            "lsc: cleanup failed: remove: is a directory\n".to_string()
        };
        assert_eq!(String::from_utf8_lossy(&written), expected, "{kind}");
    }
}
