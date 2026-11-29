//! `proc.parentPid()`: the process id of this program's parent, getppid(2),
//! beside `proc.selfPid()` (docs/reference.md, "Processes"). Asked for by
//! a port of a shell tool to LightScript, which reads
//! /proc/self/stat on Linux and runs `ps` on macOS in its place.
//!
//! 1. Natively, and on node (plain and under `tests/golden_node.rs`'s
//!    poisoned prelude), a program started by a shell that does not exec
//!    it reads the shell's pid, under whole `proc` and under
//!    `proc.only(path)`, which narrows starting a program, not reading
//!    one's own ids.
//! 2. It reads the parent now, not at start: while the parent lives, the
//!    program reads it; once it has ended, its new parent, never the old
//!    pid. Natively and on node, plain and poisoned.
//! 3. It needs `proc`: a `main` without it does not compile.
//! 4. macOS arm64's route, getppid (39), builds; it is cross-built only
//!    here.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::raw::c_int;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, under this test binary's temporary
/// directory. It is never reused, so no test removes anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_parent_pid")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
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

unsafe extern "C" {
    fn kill(pid: c_int, signal: c_int) -> c_int;
}

/// A shell started in a process group of its own, which everything it
/// starts joins. While the shell is unreaped its pid, which is the group's
/// id, names no other process, so a kill of the group reaches only the
/// shell and what it started, never a stranger that took a reused pid.
/// Every path kills the group while the shell is unreaped, then reaps it:
/// dropped unreaped (after a failed assertion, a timeout, or at the end of
/// `check_reparent`), the guard does; `run()` does itself once the shell
/// has ended, before it reads the output, and sets `reaped`.
struct Group {
    child: Child,
    reaped: bool,
}

impl Group {
    fn start(mut command: Command) -> Self {
        command.process_group(0);
        Self { child: command.spawn().unwrap(), reaped: false }
    }

    /// Whether the shell has ended, without reaping it: waitid with
    /// WNOWAIT keeps it a zombie, so its pid stays reserved.
    fn ended(&mut self) -> bool {
        waited_pid(self.child.id()) != 0
    }
}

/// Linux's siginfo_t on 64-bit machines, 128 bytes, as tests/cpu_limit
/// declares it: the same type in waitid's one declaration across this
/// test crate, which `clashing_extern_declarations` holds to.
#[cfg(target_os = "linux")]
#[repr(C, align(8))]
#[derive(Default)]
struct SigInfo {
    signal: i32,
    error: i32,
    code: i32,
    padding: i32,
    pid: i32,
    rest: [i32; 27],
}

#[cfg(target_os = "linux")]
const _: () = assert!(std::mem::size_of::<SigInfo>() == 128);

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn waitid(idtype: i32, id: u32, info: *mut SigInfo, options: i32) -> i32;
}

/// The pid of `pid`'s exit, still unreaped, or 0 while it runs: waitid
/// with P_PID (1), WEXITED (4), WNOHANG (1) and WNOWAIT.
#[cfg(target_os = "linux")]
fn waited_pid(pid: u32) -> i32 {
    let mut info = SigInfo::default();
    let r = unsafe { waitid(1, pid, &mut info, 4 | 1 | 0x0100_0000) };
    if r == 0 { info.pid } else { 0 }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn waitid(idtype: i32, id: u32, info: *mut u8, options: i32) -> i32;
}

/// macOS's: the same call, its siginfo's si_pid at byte 12, WNOWAIT 0x20.
#[cfg(target_os = "macos")]
fn waited_pid(pid: u32) -> i32 {
    let mut info = [0u8; 128];
    let r = unsafe { waitid(1, pid, info.as_mut_ptr(), 4 | 1 | 0x20) };
    if r == 0 { i32::from_ne_bytes([info[12], info[13], info[14], info[15]]) } else { 0 }
}

impl Drop for Group {
    fn drop(&mut self) {
        if !self.reaped {
            unsafe {
                kill(-(self.child.id() as c_int), 9);
            }
            let _ = self.child.wait();
        }
    }
}

/// Runs `program` (and `args`) as the child of a shell that waits for it,
/// so the program's parent is the shell, whose pid this returns. After 30
/// seconds the shell's group, the program in it, is killed and the test
/// fails.
fn run(program: &Path, args: &[&Path]) -> (u32, Output) {
    let mut cmd = Command::new("/bin/sh");
    // `; exit $?` keeps the shell from exec'ing its last command.
    cmd.arg("-c").arg("\"$@\"; exit $?").arg("sh").arg(program).args(args);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut group = Group::start(cmd);
    let pid = group.child.id();
    let mut stdout = group.child.stdout.take().unwrap();
    let mut stderr = group.child.stderr.take().unwrap();
    let out = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut bytes);
        bytes
    });
    let err = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stderr, &mut bytes);
        bytes
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while !group.ended() {
        if std::time::Instant::now() >= deadline {
            // The group goes first, so the readers reach their end.
            drop(group);
            let shown = text(&err.join().unwrap_or_default());
            panic!("took longer than 30 seconds; its stderr:\n{shown}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    // The shell has ended, still unreaped: whatever it left in its group
    // goes now, so no leftover holds the pipes open, then the reap.
    unsafe {
        kill(-(group.child.id() as c_int), 9);
    }
    let status = group.child.wait().unwrap();
    group.reaped = true;
    (pid, Output { status, stdout: out.join().unwrap(), stderr: err.join().unwrap() })
}

/// The parent's pid, then the same read through a `proc.only` narrowing,
/// directly and one call deeper.
const PROGRAM: &str = r#"
fn parentOf[proc]() -> int: proc.parentPid()
fn nested[proc]() -> int: parentOf[proc.only("/bin/true")]()

fn main[proc, log]():
  print(proc.parentPid())
  print(parentOf[proc.only("/bin/sh")]())
  print(nested())
"#;

fn check_run(label: &str, pid: u32, out: &Output) {
    assert!(out.status.success(), "{label}: {:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), format!("{pid}\n{pid}\n{pid}\n"), "{label}: {}", text(&out.stderr));
}

#[test]
fn parent_pid_is_the_shell_s_natively() {
    let dir = fresh("native");
    let src = dir.join("parent.lsc");
    std::fs::write(&src, PROGRAM).unwrap();
    let exe = dir.join("parent");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let (pid, out) = run(&exe, &[]);
    check_run("native", pid, &out);
}

#[test]
fn parent_pid_is_the_shell_s_on_node() {
    if !node_available() {
        eprintln!("node is not installed; skipping");
        return;
    }
    let node = Command::new("/bin/sh").arg("-c").arg("command -v node").output().unwrap();
    let node = PathBuf::from(text(&node.stdout).trim());
    for poison in [false, true] {
        let label = if poison { "node, poisoned" } else { "node" };
        let dir = fresh(if poison { "poisoned" } else { "node" });
        let src = dir.join("parent.lsc");
        std::fs::write(&src, PROGRAM).unwrap();
        let script = dir.join("parent.mjs");
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            "node",
            "--main",
            src.to_str().unwrap(),
            "-o",
            script.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "node build: {}", text(&out.stderr));
        let script = if poison { poisoned(&script) } else { script };
        let (pid, out) = run(&node, &[&script]);
        check_run(label, pid, &out);
    }
}

/// The program reads its parent and writes it to `first`, waits until the
/// file `go` exists, then reads it again into `second`. Its parent, a
/// shell, waits until `first` is written and exits, so the first read
/// must name the shell and the second, after the shell is gone, some
/// other process (init, or a subreaper), never the shell: a parent read
/// once at start would give the shell twice.
const REPARENT: &str = r#"
fn main[proc, fs, clock, log]():
  first = proc.parentPid()
  _ <= fs.writeText("{dir}/first.part", f'${first}')
  _ <= fs.rename("{dir}/first.part", "{dir}/first")
  let waited = 0
  while waited < 20000:
    seen <= fs.info("{dir}/go")
    if seen is FileInfo: break
    await clock.sleepMs(10)
    now waited = waited + 10
  second = proc.parentPid()
  _ <= fs.writeText("{dir}/second.part", f'${second}')
  _ <= fs.rename("{dir}/second.part", "{dir}/second")
"#;

/// Starts `program` (and `args`) in the background from a shell that
/// waits for `dir/first`, then exits; checks the two reads against the
/// shell's pid. The shell leads a process group of its own (`Group`) and stays
/// unreaped until the end, so on any failure, an assertion's too, the
/// group, the program in it, is killed safely; each failure shows the
/// program's stderr.
fn check_reparent(label: &str, dir: &Path, program: &Path, args: &[&Path]) {
    // The shell waits for `first` through at most 2,000 sleeps of 10 ms;
    // this test gives the whole handshake, from the shell's start to its
    // end, at most 25 s by the clock, and on any failure kills the group
    // (`Group`). The program's stderr goes to a file.
    let log = dir.join("program.err");
    let script = format!(
        "\"$@\" </dev/null >/dev/null 2>'{log}' & i=0; \
         while [ ! -e '{dir}/first' ] && [ $i -lt 2000 ]; do sleep 0.01; i=$((i + 1)); done",
        log = log.display(),
        dir = dir.display()
    );
    let mut middle = Command::new("/bin/sh");
    middle.arg("-c").arg(script).arg("sh").arg(program).args(args);
    middle.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let deadline = std::time::Instant::now() + Duration::from_secs(25);
    let mut group = Group::start(middle);
    let middle_pid = group.child.id().to_string();
    let report = |why: &str| -> String {
        let err = std::fs::read_to_string(&log).unwrap_or_default();
        format!("{label}: {why}\nthe program's stderr:\n{err}")
    };
    // The shell hands the program on only as it exits, so `go` waits for
    // that.
    while !group.ended() {
        assert!(std::time::Instant::now() < deadline, "{}", report("the shell never ended within 25 s"));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(dir.join("first").exists(), "{}", report("the program never wrote its first read"));
    let wrote = std::fs::write(dir.join("go"), "");
    assert!(wrote.is_ok(), "{}", report(&format!("cannot write go: {wrote:?}")));
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !dir.join("second").exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "{}",
            report("the program never wrote its second read")
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let first =
        std::fs::read_to_string(dir.join("first")).unwrap_or_else(|e| panic!("{}", report(&e.to_string())));
    let second =
        std::fs::read_to_string(dir.join("second")).unwrap_or_else(|e| panic!("{}", report(&e.to_string())));
    assert_eq!(first, middle_pid, "{}", report("the first read names the shell, alive then"));
    assert_ne!(second, middle_pid, "{}", report("the second read still names the shell that ended"));
    let second: i64 =
        second.trim().parse().unwrap_or_else(|_| panic!("{}", report(&format!("second read: {second}"))));
    assert!(second >= 1, "{}", report(&format!("second read: {second}")));
}

#[test]
fn parent_pid_reads_the_new_parent_once_the_old_one_ends() {
    let dir = fresh("reparent");
    let src = dir.join("reparent.lsc");
    std::fs::write(&src, REPARENT.replace("{dir}", dir.to_str().unwrap())).unwrap();
    let exe = dir.join("reparent");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    check_reparent("native", &dir, &exe, &[]);
}

#[test]
fn parent_pid_reads_the_new_parent_once_the_old_one_ends_on_node() {
    if !node_available() {
        eprintln!("node is not installed; skipping");
        return;
    }
    let node = Command::new("/bin/sh").arg("-c").arg("command -v node").output().unwrap();
    let node = PathBuf::from(text(&node.stdout).trim());
    for poison in [false, true] {
        let label = if poison { "node, poisoned" } else { "node" };
        let dir = fresh(if poison { "reparent-poisoned" } else { "reparent-node" });
        let src = dir.join("reparent.lsc");
        std::fs::write(&src, REPARENT.replace("{dir}", dir.to_str().unwrap())).unwrap();
        let script = dir.join("reparent.mjs");
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            "node",
            "--main",
            src.to_str().unwrap(),
            "-o",
            script.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "node build: {}", text(&out.stderr));
        let script = if poison { poisoned(&script) } else { script };
        check_reparent(label, &dir, &node, &[&script]);
    }
}

/// `lsc check --dev` of one program: whether it passed, and its standard
/// error.
fn check(name: &str, source: &str) -> (bool, String) {
    let dir = fresh(name);
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    (out.status.success(), text(&out.stderr))
}

#[test]
fn parent_pid_needs_proc() {
    let (ok, stderr) = check("no-proc", "fn main[log]():\n  print(proc.parentPid())\n");
    assert!(!ok, "a main without `proc` compiled:\n{stderr}");
    assert!(stderr.contains("`proc.parentPid` needs `proc`"), "{stderr}");
}

#[test]
fn parent_pid_builds_for_macos() {
    let dir = fresh("macos");
    let src = dir.join("parent.lsc");
    std::fs::write(&src, PROGRAM).unwrap();
    let exe = dir.join("parent");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "arm64-macos",
        src.to_str().unwrap(),
        "-o",
        exe.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "macOS build: {}", text(&out.stderr));
}
