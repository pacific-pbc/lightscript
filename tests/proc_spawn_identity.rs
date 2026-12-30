//! Spawn-captured Process.identity, retained through exact-child wait.
//! No test here claims forced PID reuse; a different real child's identity
//! checks mismatch rejection, while the existing namespace suite owns reuse.
#![cfg(target_os = "linux")]

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/waitid.rs"]
#[allow(clippy::duplicate_mod)]
mod waitid;

use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn fresh() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let p = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "spawn-identity-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&p).unwrap();
    p.canonicalize().unwrap()
}

fn compile(dir: &Path, source: &str, hook: bool) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let exe = dir.join(if hook { "hooked" } else { "plain" });
    let mut c = Command::new(lsc_test_compiler::path());
    c.current_dir(dir)
        .args(["build", "main.lsc", "-o"])
        .arg(&exe)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX", "off");
    if hook {
        c.args(["--dev", "--test-clock-hook"]);
    }
    let o = c.output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    exe
}

fn ok(o: Output) -> String {
    assert!(
        o.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}

fn pidfs() -> bool {
    unsafe extern "C" {
        fn syscall(number: i64, ...) -> i64;
        fn fstatfs(fd: i32, data: *mut i64) -> i32;
    }
    // pidfd_open is 434 on both native Linux targets. This is a real
    // capability probe, not a kernel-release/backport inference.
    let fd = unsafe { syscall(434, std::process::id() as i32, 0_i32) };
    if fd < 0 {
        return false;
    }
    let file = unsafe { std::fs::File::from_raw_fd(fd as i32) };
    let mut stat = [0_i64; 32];
    unsafe { fstatfs(file.as_raw_fd(), stat.as_mut_ptr()) == 0 && stat[0] == 0x50494446 }
}

fn run(c: &mut Command) -> Output {
    finish(c.process_group(0).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap())
}

fn read_pipe<R: Read + Send + 'static>(pipe: Option<R>) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            pipe.read_to_end(&mut bytes).unwrap();
        }
        let _ = send.send(bytes);
    });
    recv
}

fn kill_fixture_group(child: &mut std::process::Child) {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    // Every fixture is started as a new, owned process group. Never signal
    // a numeric child reported by the program; clean this harness's group.
    unsafe {
        kill(-(child.id() as i32), 9);
    }
    let _ = child.kill();
    let _ = child.wait();
}

// Observe without reaping: the zombie leader reserves this owned group's
// numeric PGID until pipes close or group cleanup has finished.
fn exited_without_reaping(child: &std::process::Child) -> std::io::Result<bool> {
    waitid::exited_unreaped(child.id() as i32)
}

fn finish(mut child: std::process::Child) -> Output {
    let out = read_pipe(child.stdout.take());
    let err = read_pipe(child.stderr.take());
    let start = std::time::Instant::now();
    loop {
        match exited_without_reaping(&child) {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => {
                kill_fixture_group(&mut child);
                panic!("waitid failed: {e}");
            }
        }
        if start.elapsed() > std::time::Duration::from_secs(15) {
            kill_fixture_group(&mut child);
            panic!("runtime fixture exceeded 15s");
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let stdout = match out.recv_timeout(std::time::Duration::from_secs(2)) {
        Ok(bytes) => bytes,
        Err(e) => {
            kill_fixture_group(&mut child);
            panic!("fixture stdout stayed open: {e}");
        }
    };
    let stderr = match err.recv_timeout(std::time::Duration::from_secs(2)) {
        Ok(bytes) => bytes,
        Err(e) => {
            kill_fixture_group(&mut child);
            panic!("fixture stderr stayed open: {e}");
        }
    };
    let status = child.wait().unwrap();
    Output { status, stdout, stderr }
}

#[test]
fn first_read_after_exact_wait_retains_the_fast_childs_identity() {
    let dir = fresh();
    let exe = compile(
        &dir,
        r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= proc.start("/bin/sh", args: ["-c", "exit 37"])!
  // No field read, and no attach, until the ordinary child is reaped.
  status <= p.wait()!
  if status != 37: return 1
  first = p.identity
  again = p.identity
  if first != again: return 2
  alias = p
  if alias.identity != first or p?.identity != first: return 3
  optional: Process | null = p
  if optional?.identity != first: return 4
  absent: Process | null = null
  if absent?.identity is not null: return 5
  _ <= stdio.output.write(((first ?: "unsupported") + "\n").bytes())!
  // Repeated wait retains ownership of the original child's status.
  repeated <= p.wait()!
  if repeated != 37: return 6
  0
"#,
        false,
    );
    let output = ok(run(&mut Command::new(exe)));
    let identity = output.trim();
    let supported = pidfs();
    eprintln!("actual pidfd fstatfs PIDFS_MAGIC capability: {supported}");
    if !supported {
        assert_eq!(identity, "unsupported");
        return;
    }
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    let prefix = format!("linux:{}:", boot.trim());
    let inode: u64 = identity.strip_prefix(&prefix).expect("lossless Linux identity").parse().unwrap();
    assert_ne!(inode, 0);
}

// A failed kernel assertion must not leave this live fixture or its
// descendants running. Once handed to finish, its bounded cleanup owns it.
struct LiveFixture(Option<std::process::Child>);
impl LiveFixture {
    fn take(mut self) -> std::process::Child {
        self.0.take().unwrap()
    }
}
impl std::ops::Deref for LiveFixture {
    type Target = std::process::Child;
    fn deref(&self) -> &Self::Target {
        self.0.as_ref().unwrap()
    }
}
impl std::ops::DerefMut for LiveFixture {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_mut().unwrap()
    }
}
impl Drop for LiveFixture {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            kill_fixture_group(child);
        }
    }
}

#[test]
fn live_join_checks_the_kernel_inode_and_rejects_foreign_or_invalid_identity() {
    let dir = fresh();
    let exe = compile(
        &dir,
        r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= proc.start("/bin/sh", args: ["-c", "read x; exit 19"])!
  _ = p.stopOnExit()
  id = p.identity
  if id is null:
    _ <= stdio.output.write("unsupported\n".bytes())!
    return 0
  h <= proc.attach(p)!
  if h.identity != id: return 1
  info <= proc.info(h)!
  if info.pid != p.pid: return 2
  // Locate the independently fstat'ed inode via the kernel's fdinfo:
  // the Rust harness also sees the real pidfd's inode below in strace-free
  // /proc output, not a formatter mirror.
  other <= proc.start("/bin/sh", args: ["-c", "read x"])!
  _ = other.stopOnExit()
  foreign = other.identity ?: return 3
  if foreign == id: return 4
  mismatch <= proc.attach(p.pid, identity: foreign)
  if mismatch is not NotFoundError: return 5
  invalid <= proc.attach(p.pid, identity: "not-a-process-identity")
  if invalid is not InvalidError: return 6
  forged = proc.Handle(...h, identity: foreign)
  checked <= proc.info(forged)
  if checked is not InvalidError: return 7
  _ <= stdio.output.write(f'${p.pid} ${id}\n'.bytes())!
  _ <= stdio.prompt("")!
  _ <= p.stdin.write("end\n".bytes())!
  now other.kill(force: true)
  _ <= other.wait()!
  status <= p.wait()!
  if status != 19 or p.identity != id: return 8
  _ <= stdio.output.write("joined\n".bytes())!
  0
"#,
        false,
    );
    let mut child = LiveFixture(Some(
        Command::new(exe)
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    ));
    let stdout = child.stdout.take().unwrap();
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = BufReader::new(stdout);
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        send.send((line, out)).unwrap();
    });
    let (line, mut out) = match recv.recv_timeout(std::time::Duration::from_secs(15)) {
        Ok(value) => value,
        Err(e) => {
            // LiveFixture's Drop cleans the still-unreaped owned group once.
            panic!("live fixture first line: {e}");
        }
    };
    if !pidfs() {
        assert_eq!(line.trim(), "unsupported");
        assert!(finish(child.take()).status.success());
        return;
    }
    let (pid, identity) = line.trim().split_once(' ').expect("child pid identity");
    let inode: u64 = identity.rsplit(':').next().unwrap().parse().unwrap();
    // Follow the program's actual pidfd via /proc, and stat its kernel
    // inode independently of the runtime's decimal formatter.
    let mut matched = false;
    for entry in std::fs::read_dir(format!("/proc/{}/fd", child.id())).unwrap() {
        let path = entry.unwrap().path();
        let info = std::fs::read_to_string(format!(
            "/proc/{}/fdinfo/{}",
            child.id(),
            path.file_name().unwrap().to_string_lossy()
        ))
        .unwrap_or_default();
        if info.lines().any(|l| l.strip_prefix("Pid:").is_some_and(|n| n.trim() == pid)) {
            assert_eq!(std::fs::metadata(path).unwrap().ino(), inode);
            matched = true;
        }
    }
    assert!(matched, "no real pidfd for {pid}");
    child.stdin.take().unwrap().write_all(b"continue\n").unwrap();
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut rest = String::new();
        out.read_to_string(&mut rest).unwrap();
        send.send(rest).unwrap();
    });
    let result = finish(child.take());
    let rest =
        recv.recv_timeout(std::time::Duration::from_secs(5)).expect("live fixture stdout did not close");
    assert!(result.status.success(), "{rest} {}", String::from_utf8_lossy(&result.stderr));
    assert_eq!(rest, "joined\n");
}

#[test]
fn failed_exec_is_not_a_successful_process_and_wait_is_not_a_descendant_join() {
    let dir = fresh();
    let exe = compile(
        &dir,
        r#"
fn main[proc]() -> int in 0..255 | IoError:
  missing <= proc.start("/definitely-no-lsc-spawn-identity-executable", args: [])
  if missing is not NotFoundError: return 1
  p <= proc.start("/bin/sh", args: ["-c", "exec 3<&0; (printf 'ready\n'; read x; printf 'released\n') <&3 & exit 23"])!
  _ = p.stopOnExit()
  status <= p.wait()!
  if status != 23: return 2
  // The descendant must still be alive after exact-child wait: it is
  // blocked awaiting our message, and must answer only after that wait.
  reader = p.stdout.reader()
  ready <= reader.readLine()!
  if ready != "ready": return 3
  _ <= p.stdin.write("release\n".bytes())!
  released <= reader.readLine()!
  if released != "released": return 4
  ended <= reader.readLine()!
  if ended is not End: return 5
  0
"#,
        false,
    );
    ok(run(&mut Command::new(exe)));
}

#[test]
fn unavailable_or_failed_optional_capture_never_loses_a_successful_child() {
    let dir = fresh();
    let src = r#"
fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= proc.start("/bin/sh", args: ["-c", "exit 41"])!
  status <= p.wait()!
  if status != 41: return 1
  _ <= stdio.output.write(((p.identity ?: "unsupported") + "\n").bytes())!
  0
"#;
    let hooked = compile(&dir, src, true);
    for digit in ["7", "8"] {
        let output = ok(run(Command::new(&hooked).env("LSC_TEST_ATTACH_REAP", digit)));
        assert_eq!(output.trim(), "unsupported");
    }
    let plain = compile(&dir, src, false);
    let output = ok(run(Command::new(plain).env("LSC_TEST_ATTACH_REAP", "78")));
    assert_eq!(output.trim() == "unsupported", !pidfs(), "plain build honored a test hook");
}

#[test]
fn the_real_child_is_reaped_before_start_returns_and_uint64_is_lossless() {
    let dir = fresh();
    let exe = compile(
        &dir,
        r#"
fn saved[proc]() -> str | null | IoError:
  p <= proc.start("/bin/sleep", args: ["30"])!
  // Hook 9 has already killed/reaped this child before start returned.
  status <= p.wait()!
  if status != 137: return "wrong-status"
  id = p.identity
  values: List<str | null> = [p.identity, p.identity]
  if values[0] != id or values[1] != id: return "wrong-list"
  entries: Map<str, str | null> = Map("child": p.identity)
  if entries.get("child") != id: return "wrong-map"
  id

fn main[proc, stdio]() -> int in 0..255 | IoError:
  id <= saved()!
  // The Process and list have now been dropped; this String must survive.
  _ <= stdio.output.write(((id ?: "unsupported") + "\n").bytes())!
  0
"#,
        true,
    );
    let actual = ok(run(Command::new(&exe).env("LSC_TEST_ATTACH_REAP", "9")));
    assert_eq!(actual.trim() == "unsupported", !pidfs());
    let boundary = ok(run(Command::new(&exe).env("LSC_TEST_ATTACH_REAP", "09")));
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    assert_eq!(boundary.trim(), format!("linux:{}:18446744073709551615", boot.trim()));
}

#[test]
fn node_identity_is_explicitly_null_and_evaluates_its_receiver() {
    if !ci::node_available() {
        return;
    }
    let dir = fresh();
    let source = r#"
fn started[proc]() -> Process | IoError:
  p <= proc.start("/bin/true", args: [])!
  p

fn main[proc, stdio]() -> int in 0..255 | IoError:
  p <= started()!
  if p.identity is not null or p?.identity is not null: return 1
  optional: Process | null = p
  absent: Process | null = null
  if optional?.identity is not null or absent?.identity is not null: return 2
  status <= p.wait()!
  if status != 0: return 3
  _ <= stdio.output.write("node-null\n".bytes())!
  0
"#;
    let path = dir.join("node.lsc");
    std::fs::write(&path, source).unwrap();
    let script = dir.join("node.mjs");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--target", "node", "--main"])
        .arg(&path)
        .arg("-o")
        .arg(&script)
        .env("LSC_FIX", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    assert_eq!(ok(run(Command::new("node").arg(script))), "node-null\n");
}

#[test]
fn measure_spawn_and_batched_reaper_progress() {
    let dir = fresh();
    let exe = compile(
        &dir,
        r#"
fn main[proc]() -> int in 0..255 | IoError:
  for sequential in 0.until(200):
    p <= proc.start("/bin/true", args: [])!
    status <= p.wait()!
    if status != 0: return 1
  // Starts continue while previously published children exit/reap.
  for batch in 0.until(10):
    mut children: List<Process> = []
    for concurrent in 0.until(32):
      p <= proc.start("/bin/true", args: [])!
      now children.push(p)
    for p in children:
      status <= p.wait()!
      if status != 0: return 2
  0
"#,
        false,
    );
    let start = std::time::Instant::now();
    ok(run(&mut Command::new(exe)));
    eprintln!(
        "spawn/reaper candidate: 200 sequential + 320 batched exact-child starts/waits in {:?}; no baseline regression claim",
        start.elapsed()
    );
}

#[test]
fn macos_identity_and_optional_fields_cross_build() {
    let dir = fresh();
    let source = r#"
fn main[proc]() -> int in 0..255 | IoError:
  p <= proc.start("/usr/bin/true", args: [])!
  optional: Process | null = p
  absent: Process | null = null
  if p.identity is not null or optional?.identity is not null or absent?.identity is not null: return 1
  status <= p.wait()!
  if status != 0: return 2
  0
"#;
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let o = Command::new(lsc_test_compiler::path())
        .args(["build", "--target", "arm64-macos"])
        .arg(src)
        .arg("-o")
        .arg(dir.join("macos"))
        .env("LSC_FIX", "off")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}
