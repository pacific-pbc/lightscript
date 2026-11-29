//! `proc.sendSignal(p, name)` (docs/m8-processes-sockets.md,
//! "Redirects, process groups and background children", item 4.9). It checks that the runtime has not
//! reaped the child and sends, in one critical section with the reaper, so
//! a signal never reaches a pid after its reap.
//!
//! 1. Natively, on Linux and macOS: a running child gets SIGHUP or SIGINT
//!    and ends by it; a reaped one gets `NotFoundError` and nothing; a
//!    narrowed `proc` gets `SandboxError` and sends nothing.
//! 2. On Linux, under strace, the race of `proc.sendSignal` with the reap put between
//!    the check and the send by the program's own order, not by timing: the
//!    program sees its child running (`p.tryWait()`, the check `lsc run`'s
//!    forwarding made), kills it and waits for its reap, marks the moment
//!    with `proc.alive(pid)` (a traced `kill(pid, 0)`), then sends. The
//!    control sends as `lsc run` did, through `/bin/kill <pid>` after the
//!    check, and its kill(2) reaches the reaped pid, which another process
//!    may hold by then; through `proc.sendSignal`, no kill(2) reaches it.
//!    The control sends signal 0, which delivers nothing, so the test
//!    itself never signals a process that took the pid; its SIGHUP would
//!    go the same way. The seam is the test program's own code, so no
//!    build of anything else has it. Where strace cannot trace, the test
//!    says so and passes; with `LSC_REQUIRE_STRACE=1` it fails instead, as
//!    tests/fs_write_ops.rs does.
//! 3. The checker: it needs `proc`, takes a `Process` and a String literal,
//!    "hup", "int", "quit", "usr1", "usr2", "stop" or "cont", and points
//!    "term" and "kill" at `p.kill()`; it does not wait, and its error
//!    cannot be dropped.
//! 4. On node, part 1's program prints what it prints natively, and the
//!    race's program sends nothing after the reap: node's runtime checks
//!    and sends on the thread that reaps
//!    (compiler/lsc2/carried/jsgen-runtime-proc.js, `$procSendSignal`).
//!    Node reaps every ended child before it runs their `exit`
//!    callbacks, so the batch program has two children end together and
//!    signals the second from the code after the first's wait: no task
//!    runs until the batch is delivered (`$sliceHold`,
//!    compiler/lsc2/carried/jsgen-runtime-tasks.js), so the send finds
//!    the second ended, natively and on node.
//! 5. "stop" pauses a running child and "cont" lets it go on;
//!    each of the other names reaches a child that traps it; a reaped
//!    child gets `NotFoundError`. Natively and on node, whose numbers come
//!    from node's own table on the host (`$procSendSignal`).
//!
//! Not tested: a kill(2) that fails. Its one case is EPERM, for a child
//! that changed its user (a set-user-ID program that is still running),
//! which a test can start only with root's help on the host. The runtime
//! gives that error as the system's (`osFailure`, after `sendSignalCall`
//! in runtime/processes.lsc's `processSendSignal`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/strace_tool.rs"]
mod strace_tool;

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn signal(signum: i32, handler: usize) -> usize;
    safe fn kill(pid: i32, signum: i32) -> i32;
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
        .join("proc_send_signal")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built with `lsc build --dev` into `dir`.
fn built(dir: &Path, source: &str) -> PathBuf {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    exe
}

/// Runs `command` with SIGHUP and SIGINT at their default actions, as a
/// run under `nohup` or a background shell would not have them: the
/// runtime keeps a signal its program started with ignored, and so does
/// each child it starts, which would then outlive the signal this test
/// sends. It leads a process group of its own, so a run that takes more
/// than 30 seconds is stopped with all it started, and fails.
///
/// This thread alone reaps the leader, and only once its output is
/// drained: it waits for the leader's end with waitid's
/// WNOWAIT, which leaves it unreaped, then for the drains, under the same
/// 30 seconds, since a descendant that kept a pipe open would hold them.
/// It signals the group only while the leader is unreaped, so the
/// leader's pid, the group's id, is still its own then, a zombie at worst,
/// and no other group can have taken it. Threads only drain the output.
fn run(mut command: Command) -> Output {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.process_group(0);
    // SAFETY: signal(2) is async-signal-safe, and only it runs between
    // fork and exec.
    unsafe {
        command.pre_exec(|| {
            signal(1, 0);
            signal(2, 0);
            Ok(())
        });
    }
    let mut child = command.spawn().unwrap();
    let drain = |mut from: Box<dyn Read + Send>| {
        let (sent, got) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = from.read_to_end(&mut bytes);
            let _ = sent.send(bytes);
        });
        got
    };
    let stdout = drain(Box::new(child.stdout.take().unwrap()));
    let stderr = drain(Box::new(child.stderr.take().unwrap()));
    let deadline = Instant::now() + Duration::from_secs(30);
    // kill(2) on the group this run leads, whose leader is still unreaped:
    // the system call, never procps's kill program, which reads `-<pid>`
    // as pid -1.
    fn stop(child: &mut std::process::Child, why: &str) -> ! {
        kill(-(child.id() as i32), 9);
        let _ = child.wait();
        panic!("{why}");
    }
    while ended_pid(child.id()) == 0 {
        if Instant::now() >= deadline {
            stop(&mut child, "took longer than 30 seconds");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let drained = |got: &std::sync::mpsc::Receiver<Vec<u8>>| {
        got.recv_timeout(deadline.saturating_duration_since(Instant::now())).ok()
    };
    let (Some(out), Some(err)) = (drained(&stdout), drained(&stderr)) else {
        stop(
            &mut child,
            "its output was still open 30 seconds after it started: a process it started holds it",
        );
    };
    let status = child.wait().unwrap();
    Output { status, stdout: out, stderr: err }
}

/// Linux's siginfo_t on 64-bit machines, 128 bytes, as tests/cpu_limit
/// and tests/proc_parent_pid.rs declare it.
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
fn ended_pid(pid: u32) -> i32 {
    let mut info = SigInfo::default();
    // SAFETY: waitid writes at most a siginfo_t into `info`.
    let r = unsafe { waitid(1, pid, &mut info, 4 | 1 | 0x0100_0000) };
    if r == 0 { info.pid } else { 0 }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn waitid(idtype: i32, id: u32, info: *mut u8, options: i32) -> i32;
}

/// macOS's: the same call, its siginfo's si_pid at byte 12, WNOWAIT 0x20.
#[cfg(target_os = "macos")]
fn ended_pid(pid: u32) -> i32 {
    let mut info = [0u8; 128];
    // SAFETY: waitid writes at most a siginfo_t into `info`, 128 bytes.
    let r = unsafe { waitid(1, pid, info.as_mut_ptr(), 4 | 1 | 0x20) };
    if r == 0 { i32::from_ne_bytes([info[12], info[13], info[14], info[15]]) } else { 0 }
}

/// Part 1's program: a narrowed `proc` refused, a running child ended by
/// SIGHUP (129), the same child after its reap (`NotFoundError`), and a
/// second child ended by SIGINT (130). Each child sleeps 60 s, so a signal
/// that never comes fails the run at the harness's 30 s.
const NATIVE: &str = r#"
fn shown(r: null | IoError) -> str:
  if r is NotFoundError: return "notFound: " + r.message
  if r is SandboxError: return "sandbox: " + r.message
  if r is IoError: return "error: " + r.message
  "sent"

fn status(code: int | IoError) -> str:
  if code is IoError: return "wait: " + code.message
  code.text()

fn narrowed[proc](p: Process) -> null | IoError: proc.sendSignal(p, "hup")

fn main[proc, log]():
  a <= proc.start("/bin/sleep", args: ["60"])
  if a is IoError:
    print("start: " + a.message)
    return
  print(shown(narrowed[proc.only("/bin/true")](a)))
  print(shown(proc.sendSignal(a, "hup")))
  ended <= a.wait()
  print(status(ended))
  print(shown(proc.sendSignal(a, "hup")))
  b <= proc.start("/bin/sleep", args: ["60"])
  if b is IoError:
    print("start: " + b.message)
    return
  print(shown(proc.sendSignal(b, "int")))
  interrupted <= b.wait()
  print(status(interrupted))
"#;

/// What part 1's program prints, natively and on node.
const NATIVE_PRINTS: &str = "sandbox: permission denied\nsent\n129\nnotFound: not found\nsent\n130\n";

#[test]
fn send_signal_reaches_a_running_child_and_never_a_reaped_one() {
    let exe = built(&fresh("native"), NATIVE);
    let out = run(Command::new(&exe));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), NATIVE_PRINTS, "{}", text(&out.stderr));
}

/// Part 2's program. It prints a running child's pid and sends it SIGHUP,
/// so the trace shows that the tracer sees the runtime's sends; then the
/// pid of the child of the race, whether the check saw it running, and
/// whether it is alive after the reap (the traced mark); then how the send
/// went. With the argument `bin-kill` it sends through `/bin/kill`, as
/// `lsc run` did, but signal 0, which delivers nothing to whoever holds
/// the pid now, and only where `proc.alive` found no process there.
const RACE: &str = r#"
fn shown(r: null | IoError) -> str:
  if r is NotFoundError: return "notFound: " + r.message
  if r is IoError: return "error: " + r.message
  "sent"

fn main[args, proc, log]() -> int in 0..255:
  through_bin_kill = (args.list().get(0) ?: "") == "bin-kill"
  seen <= proc.start("/bin/sleep", args: ["60"])
  if seen is IoError:
    print("start: " + seen.message)
    return 1
  print(seen.pid)
  print(shown(proc.sendSignal(seen, "hup")))
  _ <= seen.wait()
  a <= proc.start("/bin/sleep", args: ["60"])
  if a is IoError:
    print("start: " + a.message)
    return 1
  pid = a.pid
  print(pid)
  checked <= a.tryWait()
  print(checked is null)
  now a.kill(force: true)
  _ <= a.wait()
  reused = proc.alive(pid)
  print(reused)
  if through_bin_kill:
    if reused: return 2
    _ <= proc.output("/bin/kill", args: ["-s", "0", pid.text()], timeout_ms: 5000)
    print("bin-kill")
    return 0
  print(shown(proc.sendSignal(a, "hup")))
  0
"#;

/// Part 4's batch: two children end together, and node reaps them in one
/// batch (libuv's waitpid for each, then each `exit` callback). The
/// program kills both, sleeps while both become zombies (an idle node
/// program blocks in its sleep, so node reaps neither yet), waits for the
/// first, and then signals the second: reaped by then, so the send must
/// find it ended, never signal its pid. It does so twice, waiting for the
/// first child started and then for the second, as libuv may run the
/// callbacks in either order.
const BATCH: &str = r#"
fn shown(r: null | IoError) -> str:
  if r is NotFoundError: return "notFound: " + r.message
  if r is IoError: return "error: " + r.message
  "sent"

fn round[clock, proc](wait_first: bool):
  a <= proc.start("/bin/sleep", args: ["60"])
  if a is IoError:
    print("start: " + a.message)
    return
  b <= proc.start("/bin/sleep", args: ["60"])
  if b is IoError:
    print("start: " + b.message)
    return
  now a.kill(force: true)
  now b.kill(force: true)
  await clock.sleepMs(300)
  if wait_first:
    _ <= a.wait()
    print(shown(proc.sendSignal(b, "hup")))
  else:
    _ <= b.wait()
    print(shown(proc.sendSignal(a, "hup")))

fn main[clock, proc]():
  await round(true)
  await round(false)
"#;

/// strace, where it can trace kill(2) here (tests/support/strace_tool.rs).
fn tracing_strace() -> Option<PathBuf> {
    strace_tool::usable(&["-f", "-qq", "-o", "/dev/null", "-e", "trace=kill"], "can trace here")
}

/// `exe` (with `mode`) under strace, tracing each kill(2) of it and its
/// children into `log`: its standard output's lines and the trace's lines.
fn traced(strace: &Path, exe: &Path, mode: &str, log: &Path) -> (Vec<String>, Vec<String>) {
    let mut command = Command::new(strace);
    command.args(["-f", "-qq", "-e", "trace=kill", "-o"]).arg(log).arg(exe).arg(mode);
    let out = run(command);
    assert!(out.status.success(), "{mode}: {:?}: {}", out.status, text(&out.stderr));
    let lines = text(&out.stdout).lines().map(str::to_string).collect();
    let trace = std::fs::read_to_string(log).unwrap().lines().map(str::to_string).collect();
    (lines, trace)
}

/// The trace's kill(2) calls at `pid`, any signal, after the mark: the
/// first `kill(<pid>, 0)`, the program's `proc.alive(pid)` after the reap.
/// strace names every other signal, so `kill(<pid>, 0` (or `SIG_0`, as
/// some versions print it) is the mark alone, whole or cut at
/// `<unfinished ...>`.
fn kills_after_the_reap(trace: &[String], pid: &str) -> Vec<String> {
    let marks = [format!("kill({pid}, 0"), format!("kill({pid}, SIG_0")];
    let at = trace
        .iter()
        .position(|l| marks.iter().any(|m| l.contains(m)))
        .unwrap_or_else(|| panic!("no kill({pid}, 0) in {trace:#?}"));
    let call = format!("kill({pid}, ");
    trace[at + 1..].iter().filter(|l| l.contains(&call)).cloned().collect()
}

/// Whether the trace shows a SIGHUP sent to `pid`, so the tracer saw the
/// runtime's own sends. strace may split the call in two lines,
/// `kill(<pid>, SIGHUP <unfinished ...>` and `<... kill resumed>) = 0`, so
/// only the call's head is matched.
fn traced_a_hup(trace: &[String], pid: &str) -> bool {
    let hup = format!("kill({pid}, SIGHUP");
    trace.iter().any(|l| l.contains(&hup))
}

#[test]
fn no_signal_reaches_a_pid_after_its_reap() {
    let Some(strace) = tracing_strace() else {
        eprintln!("strace cannot trace here, so the reap between the check and the send is not traced");
        return;
    };
    let dir = fresh("race");
    let exe = built(&dir, RACE);

    // The control: /bin/kill after the check and the reap sends to the
    // reaped pid (signal 0 here, which delivers nothing; `lsc run`'s SIGHUP
    // went the same way). So the test fails for a send that ignores the
    // reap.
    let (lines, trace) = traced(&strace, &exe, "bin-kill", &dir.join("bin-kill.trace"));
    let [seen, sent, pid, checked, alive, how] = &lines[..] else { panic!("bin-kill printed {lines:#?}") };
    assert_eq!(
        (sent.as_str(), checked.as_str(), alive.as_str(), how.as_str()),
        ("sent", "true", "false", "bin-kill")
    );
    assert!(traced_a_hup(&trace, seen), "{trace:#?}");
    let late = kills_after_the_reap(&trace, pid);
    assert_eq!(late.len(), 1, "/bin/kill's send after the reap: {trace:#?}");

    // The fix: `proc.sendSignal` sends nothing after the reap.
    let (lines, trace) = traced(&strace, &exe, "send", &dir.join("send.trace"));
    let [seen, sent, pid, checked, alive, how] = &lines[..] else { panic!("send printed {lines:#?}") };
    assert_eq!(
        (sent.as_str(), checked.as_str(), alive.as_str(), how.as_str()),
        ("sent", "true", "false", "notFound: not found")
    );
    assert!(traced_a_hup(&trace, seen), "{trace:#?}");
    let late = kills_after_the_reap(&trace, pid);
    assert!(late.is_empty(), "a kill(2) reached the reaped pid {pid}: {late:#?}");
}

#[test]
fn send_signal_needs_proc_a_process_and_a_literal_name() {
    refused(
        "no-proc",
        "fn f(p: Process) -> null | IoError: proc.sendSignal(p, \"hup\")\nfn main(): pass\n",
        "`proc.sendSignal` needs `proc`",
    );
    // A `Process`'s send needs `proc` itself, never the `proc.signal` leaf
    // that a `proc.Handle`'s takes:
    // the message names `proc` and not `proc.signal`.
    let (leaf_passed, stderr) = checked(
        "signal-leaf-only",
        "fn f[proc.signal](p: Process) -> null | IoError: proc.sendSignal(p, \"hup\")\nfn main(): pass\n",
    );
    assert!(!leaf_passed, "{stderr}");
    assert!(stderr.contains("`proc.sendSignal` needs `proc`"), "{stderr}");
    assert!(!stderr.contains("needs `proc.signal`"), "{stderr}");
    refused(
        "no-name",
        "fn f[proc](p: Process) -> null | IoError: proc.sendSignal(p)\nfn main(): pass\n",
        "`proc.sendSignal` takes 2 arguments, found 1",
    );
    refused(
        "not-a-process",
        "fn f[proc]() -> null | IoError: proc.sendSignal(1, \"hup\")\nfn main(): pass\n",
        "Process",
    );
    refused(
        "dynamic",
        "fn f[proc](p: Process, name: str) -> null | IoError: proc.sendSignal(p, name)\nfn main(): pass\n",
        "`proc.sendSignal` takes the signal's name as a string literal",
    );
    refused(
        "term",
        "fn f[proc](p: Process) -> null | IoError: proc.sendSignal(p, \"term\")\nfn main(): pass\n",
        "`now p.kill()` sends SIGTERM",
    );
    refused(
        "kill",
        "fn f[proc](p: Process) -> null | IoError: proc.sendSignal(p, \"kill\")\nfn main(): pass\n",
        "`now p.kill(force: true)` sends SIGKILL",
    );
    refused(
        "segv",
        "fn f[proc](p: Process) -> null | IoError: proc.sendSignal(p, \"segv\")\nfn main(): pass\n",
        "`proc.sendSignal` has no signal \"segv\"",
    );
    refused(
        "waited",
        "fn f[proc](p: Process) -> null | IoError:\n  r <= proc.sendSignal(p, \"hup\")\n  r\nfn main(): pass\n",
        "nothing to wait for",
    );
    refused(
        "dropped",
        "fn f[proc](p: Process):\n  proc.sendSignal(p, \"hup\")\nfn main(): pass\n",
        "is dropped",
    );
    passed("hup", "fn f[proc](p: Process) -> null | IoError: proc.sendSignal(p, \"hup\")\nfn main(): pass\n");
    // The names `childSignalNames` added.
    for name in ["quit", "usr1", "usr2", "stop", "cont"] {
        passed(
            name,
            &format!(
                "fn f[proc](p: Process) -> null | IoError: proc.sendSignal(p, \"{name}\")\nfn main(): pass\n"
            ),
        );
    }
    passed(
        "int",
        "fn f[proc](p: Process) -> int in 0..255:\n  if proc.sendSignal(p, \"int\") is IoError: return 1\n  0\nfn main(): pass\n",
    );
}

/// Whether `node` runs here. On CI it must: a missing `node` fails rather
/// than skips, as in tests/node_proc.rs.
fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// `source` built with `lsc build --dev --target node --main` into `dir`.
fn built_for_node(dir: &Path, source: &str) -> PathBuf {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let script = dir.join("main.mjs");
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
    script
}

/// Part 4: on node, part 1's program prints what it prints natively, and
/// the race's program, with the reap between its check and its send,
/// gets `NotFoundError` from the send.
#[test]
fn send_signal_on_node_does_as_native_does() {
    if !node_available() {
        eprintln!("no `node` here, so the node target is not run");
        return;
    }
    let script = built_for_node(&fresh("node"), NATIVE);
    let out = run({
        let mut command = Command::new("node");
        command.arg(&script);
        command
    });
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), NATIVE_PRINTS, "{}", text(&out.stderr));

    let script = built_for_node(&fresh("node-race"), RACE);
    let out = run({
        let mut command = Command::new("node");
        command.arg(&script).arg("send");
        command
    });
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    let [_, sent, _, checked, alive, how] = &lines[..] else { panic!("node printed {lines:#?}") };
    assert_eq!(
        (sent.as_str(), checked.as_str(), alive.as_str(), how.as_str()),
        ("sent", "true", "false", "notFound: not found")
    );

    // The batch: before the runtime held its slices through a batch of
    // exits, the first child's `exit` callback ran the program on at once,
    // and its send reached the second child's reaped pid ("error: I/O
    // failed", ESRCH, where no process had taken the pid yet).
    let script = built_for_node(&fresh("node-batch"), BATCH);
    let out = run({
        let mut command = Command::new("node");
        command.arg(&script);
        command
    });
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), BATCH_PRINTS, "{}", text(&out.stderr));

    // The stop/cont program, its numbers from node's table on this host.
    let dir = fresh("node-stop-cont");
    let script = built_for_node(&dir, STOP_CONT);
    let traps = dir.join("traps.txt");
    let out = run({
        let mut command = Command::new("node");
        command.arg(&script).arg(&traps);
        command
    });
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), STOP_CONT_PRINTS, "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&traps).unwrap(), "ready\nHUP\nINT\nQUIT\nUSR1\nUSR2\n");
}

/// What the batch prints, natively and on node: each send finds its child
/// ended.
const BATCH_PRINTS: &str = "notFound: not found\nnotFound: not found\n";

/// The batch natively, where the reaper's lock already holds it.
#[test]
fn send_signal_after_a_batch_of_reaps_finds_the_child_ended() {
    let exe = built(&fresh("batch"), BATCH);
    let out = run(Command::new(&exe));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), BATCH_PRINTS, "{}", text(&out.stderr));
}

/// `lsc check --dev` of `source` by the lsc under test, in a fresh
/// directory: whether it passed, and its standard error.
fn checked(name: &str, source: &str) -> (bool, String) {
    let dir = fresh(name);
    let src = dir.join("check.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    (out.status.success(), text(&out.stderr))
}

fn refused(name: &str, source: &str, expected: &str) {
    let (passed, stderr) = checked(name, source);
    assert!(!passed && stderr.contains(expected), "{source}\nexpected {expected}, got:\n{stderr}");
}

fn passed(name: &str, source: &str) {
    let (passed, stderr) = checked(name, source);
    assert!(passed, "{source}\n{stderr}");
}

/// The stop/cont program. A child `sh` traps HUP, INT, QUIT, USR1 and USR2,
/// writing each to the file named by the program's first argument. The
/// program pauses it with "stop" and sends "hup": a stopped process runs
/// no handler, so no HUP line comes (`held`) until "cont" lets it go on
/// (`went on`). ps(1) is not used, since a Mac CI host's sandbox refuses it.
/// Then "int", "quit", "usr1" and "usr2" each reach their trap, and
/// "stop" to a reaped child gets `NotFoundError`. Each wait for a line
/// polls with a bound of 10 s, so a loaded host only slows it; the one
/// fixed wait is the 500 ms in which no HUP line may come. No
/// `kill -STOP` is shelled out (an earlier test did, for want of
/// this).
const STOP_CONT: &str = r#"
fn shown(r: null | IoError) -> str:
  if r is NotFoundError: return "notFound: " + r.message
  if r is IoError: return "error: " + r.message
  "sent"

// Whether the trap file holds the line `line`, polling every 20 ms for
// at most `ms` milliseconds.
fn holds[clock, fs.read](path: str, line: str, ms: int in 0..60000) -> bool:
  let waited: int in 0..60020 = 0
  while true:
    text <= fs.readTextStrict(path)
    if text is str and text.split("\n").contains(line): return true
    if waited >= ms: return false
    await clock.sleepMs(20)
    now waited = waited + 20
  false

fn main[args, clock, fs.read, proc]() -> int in 0..255:
  path = args.list().get(0) ?: return 2
  trap = f'for s in HUP INT QUIT USR1 USR2; do trap "echo $s >> ${path}" $s; done; echo ready >> ${path}; while :; do sleep 0.05; done'
  t <= proc.start("/bin/sh", args: ["-c", trap])
  if t is IoError:
    print("start: " + t.message)
    return 1
  ready <= holds(path, "ready", 10000)
  if not ready:
    print("no ready line")
    return 1
  print(shown(proc.sendSignal(t, "stop")))
  print(shown(proc.sendSignal(t, "hup")))
  early <= holds(path, "HUP", 500)
  if early: print("ran while stopped")
  else: print("held")
  print(shown(proc.sendSignal(t, "cont")))
  late <= holds(path, "HUP", 10000)
  if late: print("went on")
  else: print("no HUP line")
  for name in ["int", "quit", "usr1", "usr2"]:
    if name == "int": print(shown(proc.sendSignal(t, "int")))
    if name == "quit": print(shown(proc.sendSignal(t, "quit")))
    if name == "usr1": print(shown(proc.sendSignal(t, "usr1")))
    if name == "usr2": print(shown(proc.sendSignal(t, "usr2")))
    trapped <= holds(path, name.upper(), 10000)
    if not trapped: print("no " + name.upper() + " line")
  now t.kill(force: true)
  _ <= t.wait()
  done <= proc.start("/bin/sleep", args: ["0"])
  if done is IoError:
    print("start: " + done.message)
    return 1
  _ <= done.wait()
  print(shown(proc.sendSignal(done, "stop")))
  0
"#;

/// What the stop/cont program prints, natively and on node.
const STOP_CONT_PRINTS: &str =
    "sent\nsent\nheld\nsent\nwent on\nsent\nsent\nsent\nsent\nnotFound: not found\n";

/// "stop" pauses a running child and "cont" lets it go on; each of
/// "hup", "int", "quit", "usr1" and "usr2" reaches a child that traps it;
/// a reaped child gets `NotFoundError` and nothing is sent. Natively, on
/// Linux and macOS, whose numbers for SIGUSR1, SIGUSR2, SIGSTOP and
/// SIGCONT differ (compiler/lsc2/lower_io.lsc, `childSignalNumber`).
#[test]
fn send_signal_stops_and_continues_a_child_and_reaches_each_trap() {
    let dir = fresh("stop-cont");
    let exe = built(&dir, STOP_CONT);
    let traps = dir.join("traps.txt");
    let out = run({
        let mut command = Command::new(&exe);
        command.arg(&traps);
        command
    });
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), STOP_CONT_PRINTS, "{}", text(&out.stderr));
    let trapped = std::fs::read_to_string(&traps).unwrap();
    if cfg!(target_os = "macos") {
        // Each trap once, in this order, except that HUP may repeat:
        // macOS's /bin/sh sometimes runs the HUP trap twice when a HUP
        // arrives while it is stopped and it is then continued ("ready HUP
        // HUP INT …"; 2 of 10 runs on a macOS CI host, Nov 23), though
        // `proc.sendSignal` sends one kill(2) and a pending signal is held
        // once. Any other repeat, or a missing or out-of-order line, still
        // fails.
        let mut lines: Vec<&str> = trapped.lines().collect();
        lines.dedup_by(|a, b| a == b && *a == "HUP");
        assert_eq!(lines, ["ready", "HUP", "INT", "QUIT", "USR1", "USR2"], "{trapped}");
    } else {
        // Linux's sh runs each trap once, so a second line here would be a
        // second send from us.
        assert_eq!(trapped, "ready\nHUP\nINT\nQUIT\nUSR1\nUSR2\n");
    }
}
