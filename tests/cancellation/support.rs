//! Shared by tests/cancellation.rs and tests/node_cancellation.rs (S1-13):
//! building and running the programs in this directory.
#![allow(dead_code)]

use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How long a program may run. Each sleeps 20 s or more in a task it then
/// cancels, or past a `within` deadline, so a run that ends within this
/// limit shows that each stop was prompt.
pub const LIMIT: Duration = Duration::from_secs(15);

pub fn lsc(args: &[&str]) -> Output {
    Command::new(super::lsc_test_compiler::path()).args(args).output().unwrap()
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn unique() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    format!("{}-{stamp}-{n}", std::process::id())
}

/// A fresh directory for one test, under this test binary's temporary
/// directory.
pub fn fresh(name: &str) -> PathBuf {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cancellation").join(format!("{name}-{}", unique()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// tests/cancellation/`name`.lsc and its expected output.
pub fn program(name: &str) -> (String, String) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cancellation");
    let source = std::fs::read_to_string(dir.join(format!("{name}.lsc"))).unwrap();
    let expected = std::fs::read_to_string(dir.join(format!("{name}.out"))).unwrap();
    (source, expected)
}

/// Builds tests/cancellation/`name`.lsc natively (`--dev`, for `print`).
pub fn build(name: &str) -> (PathBuf, String) {
    let (source, expected) = program(name);
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let exe = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: native build warns: {}", text(&out.stderr));
    (exe, expected)
}

/// Runs `cmd`, failing after `limit`.
pub fn run(mut cmd: Command, limit: Duration) -> Output {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let start = Instant::now();
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(limit) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than {limit:?} ({:?})", start.elapsed());
        }
    }
}

/// Runs `cmd` with `first` on its standard input at once, and `later` 1 s
/// after, then the input's end, failing after `limit`.
pub fn run_fed(mut cmd: Command, first: &'static [u8], later: &'static [u8], limit: Duration) -> Output {
    use std::io::Write;
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let start = Instant::now();
    let mut child = cmd.spawn().unwrap();
    let pid = child.id();
    let mut input = child.stdin.take().unwrap();
    std::thread::spawn(move || {
        let _ = input.write_all(first);
        let _ = input.flush();
        std::thread::sleep(Duration::from_secs(1));
        let _ = input.write_all(later);
    });
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(limit) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than {limit:?} ({:?})", start.elapsed());
        }
    }
}

/// tests/cancellation/prompt.lsc's input: `ab` at once, then the rest of
/// its line and another line 1 s later.
pub const PROMPT_FIRST: &[u8] = b"ab";
pub const PROMPT_LATER: &[u8] = b"c\nnext\n";

/// The questions tests/cancellation/prompt.lsc's prompts write on standard
/// error, each of them, the stopped ones included.
pub const PROMPT_QUESTIONS: &str = "first? second? third? last? rest? end? ";

/// Runs `cmd exit` (tests/cancellation/writer_stop.lsc) with its standard
/// output piped into `(sleep 3; wc -l)`, failing after `limit`, and checks
/// that every line it accepted arrived: the program returns its sibling's
/// error, after `accepted N` on standard error, and the write at exit
/// writes what its Writer kept, so `wc` counts `N` lines, or `N + 1` when
/// the producer stopped at the end of a line it was not told of.
pub fn expect_every_accepted_line(mut cmd: Command, label: &str, limit: Duration) {
    cmd.arg("exit").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let start = Instant::now();
    let mut program = cmd.spawn().unwrap();
    let pid = program.id();
    let lines = program.stdout.take().unwrap();
    let counter = Command::new("/bin/sh")
        .args(["-c", "sleep 3; wc -l"])
        .stdin(Stdio::from(lines))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let program = program.wait_with_output().unwrap();
        let counted = counter.wait_with_output().unwrap();
        let _ = send.send((program, counted));
    });
    let (program, counted) = match receive.recv_timeout(limit) {
        Ok(both) => both,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("{label}: took longer than {limit:?} ({:?})", start.elapsed());
        }
    };
    let stderr = text(&program.stderr);
    assert_eq!(program.status.code(), Some(1), "{label}: {stderr}");
    let (first, rest) = stderr.split_once('\n').unwrap_or((&stderr, ""));
    assert!(rest.starts_with("InvalidError: check failed\n"), "{label}: {stderr}");
    let accepted: u64 = first
        .strip_prefix("accepted ")
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{label}: no count: {stderr}"));
    let arrived: u64 = text(&counted.stdout).trim().parse().unwrap();
    assert!(accepted > 0, "{label}: accepted no line");
    assert!(
        (accepted..=accepted + 1).contains(&arrived),
        "{label}: accepted {accepted} lines, and {arrived} arrived"
    );
}

/// Runs `exe` with `args` and checks its output against `expected`.
pub fn expect(exe: &PathBuf, args: &[&str], expected: &str) {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    let out = run(cmd, LIMIT);
    assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
}

/// A port no one listens on now.
pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// The directory that lists this process's open descriptors.
pub fn descriptor_dir() -> &'static str {
    if cfg!(target_os = "linux") { "/proc/self/fd" } else { "/dev/fd" }
}

/// A copy of tests/cancellation/bang_waits/ (`main.lsc` and its module
/// `errs`), for `lsc migrate --wait-on-error`, with `main.lsc`'s text and the
/// files it is held to: `main.lsc.fixed`, the fix's result; `before.out`,
/// the output before the fix, where each `!` stops its block's task; and
/// `after.out`, where it waits for it as with RC2.
pub fn bang_waits() -> (PathBuf, String, String, String, String) {
    let from = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cancellation/bang_waits");
    let dir = fresh("bang-waits");
    // A project of its own: `lsc migrate` looks for no record above it.
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join("errs")).unwrap();
    for file in ["main.lsc", "errs/errs.lsc"] {
        std::fs::copy(from.join(file), dir.join(file)).unwrap();
    }
    let read = |name: &str| std::fs::read_to_string(from.join(name)).unwrap();
    (dir, read("main.lsc"), read("main.lsc.fixed"), read("before.out"), read("after.out"))
}

/// The warnings `lsc migrate --wait-on-error` gives for the two `!`s it leaves
/// in bang_waits/main.lsc: one after `and` at `some`, one in an `elif`'s
/// condition at `elif`, each a line and a column.
pub fn bang_waits_warnings(some: (u32, u32), elif: (u32, u32)) -> String {
    let rest = "a task of its `tasks.all:` block may still be running here: to wait for it as RC2's `!` did, rewrite it by hand as a binding and `if v is E: return v`, or write the block as `tasks.settle:`";
    format!(
        "main.lsc:{}:{}: warning: lsc migrate --wait-on-error leaves this `!`: it runs only on some paths through its line; {rest}\n\
         main.lsc:{}:{}: warning: lsc migrate --wait-on-error leaves this `!`: it is in an `elif` condition, which runs only when the conditions before it fail; {rest}\n",
        some.0, some.1, elif.0, elif.1
    )
}
