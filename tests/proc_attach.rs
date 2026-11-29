//! `proc.attach(pid, identity: i)` and `proc.attach(p)` give a
//! `proc.Handle`, a process held by its pidfd; `proc.info(h)` and
//! `proc.args(h)`, `proc.cwd(h)` and `proc.files(h)` read through it, `proc.sendSignal(h, name)` signals it
//! under the `proc.signal` leaf, and `h.wait(timeout_ms:)` waits for its
//! end (compiler/lsc2/carried/proc_grants.lsc and proc_read.lsc;
//! runtime/io.lsc, `procAttach`, `procOsHeld` and `procSignalHeld`).
//!
//! 1. Attach to a process this program did not start: its identity has the
//!    form linux:<boot id>:<pidfs inode>, the same identity attaches again,
//!    another identity is `NotFoundError` ("pid N is another process now"),
//!    an identity of another form or a pid outside 1 to 2^31-1 is
//!    `InvalidError`, and a pid that names no process is `NotFoundError`.
//! 2. `h.wait(timeout_ms: t)` times out while the process runs and gives
//!    `null` once `proc.sendSignal(h, "term")` ended it. The send is one
//!    pidfd_send_signal through the pidfd, never kill(pid), the identity's
//!    number is the pidfd's own inode, and the liveness read is the
//!    pidfd's fdinfo, never a signal 0 (strace, where there is one).
//! 3. `proc.attach(p)` of this program's own child under the reaper lock;
//!    once `p.wait()` reaped it, attach is `NotFoundError` ("the child has
//!    been reaped") and a read through the handle is `NotFoundError`. A
//!    handle's `held` stream is no child's standard input. A child that
//!    ends between the attach's check and its open is held off the reaper
//!    by the lock (a test-only hook, only under `--test-clock-hook`; a
//!    plain build ignores it). A child reaped later, after the lock is
//!    free, during a read through its handle or before a narrowed send's
//!    check of its user, is `NotFoundError` (the reaper-timing hooks, as
//!    that one). Once a reaped child's pid is another process's,
//!    `proc.attach(p)` is `NotFoundError` and that process lives (it needs
//!    user namespaces, as part 8's, and runs only with
//!    `LSC_REQUIRE_USERNS=1`).
//! 4. Narrowings: `proc.signal.user(name)` signals that user's processes
//!    alone, `proc.only(path)` signals none (`SandboxError`), and
//!    `proc.read.user(name)` bounds attach as it bounds `proc.info`.
//! 5. The checker: `proc.read` holds no `proc.signal`, `proc.signal`
//!    signals without `proc` but starts nothing, the signal's name is a
//!    literal of the seven, `proc.osAttach` is the hidden module's alone,
//!    a `Process`'s `proc.sendSignal` is unchanged, and `--target node`
//!    refuses `proc.attach`.
//! 6. Launch grants: `--grant proc.signal.user=<name>`.
//! 7. `lsc run --os-sandbox`: with Landlock active and no file
//!    system grant permitting the /proc reads attach needs, attach fails
//!    closed (`PermissionError`); `fs.read` can permit it.
//! 8. Another PID namespace's /proc is `UnsupportedError`, and a pid
//!    file from another PID namespace attaches to nothing: they need user
//!    namespaces, which the PR hosts and a CI host lack, so they run only with
//!    `LSC_REQUIRE_USERNS=1` and fail there if `unshare` cannot run.
//! 9. A /proc file of the program's own that is missing is an
//!    `OtherIoError` that says so, never a process that has ended (a
//!    test-only hook, as part 3's).
//!
//! macOS: attach is `UnsupportedError` there until its build; the
//! programs cross-build (`macos_builds`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/strace_tool.rs"]
mod strace_tool;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// A fresh directory for one test, never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_attach")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built into `dir`, with `grants` as `--grant`s.
fn built(dir: &Path, source: &str, grants: &[&str]) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let exe = dir.join("main");
    let mut args = vec!["build".to_string()];
    for grant in grants {
        args.push("--grant".to_string());
        args.push(grant.to_string());
    }
    args.extend(["main.lsc".to_string(), "-o".to_string(), exe.to_str().unwrap().to_string()]);
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = lsc(dir, &words);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    exe
}

/// The lines `exe`, run with `arguments`, prints, which must succeed.
fn lines_with(exe: &Path, arguments: &[&str]) -> Vec<String> {
    let out = Command::new(exe).args(arguments).output().unwrap();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    text(&out.stdout).lines().map(str::to_string).collect()
}

/// The value after `key=` on `lines`' line that starts with `key=`.
fn field<'a>(lines: &'a [String], key: &str) -> &'a str {
    let prefix = format!("{key}=");
    lines
        .iter()
        .find_map(|line| line.strip_prefix(prefix.as_str()))
        .unwrap_or_else(|| panic!("no {key}= in {lines:?}"))
}

/// `lsc` with `args` on `source` fails and says `want`.
fn refused(dir: &Path, args: &[&str], source: &str, want: &str) {
    // A function alone is checked as a program's: give it a `main`.
    let whole = if source.contains("fn main") {
        source.to_string()
    } else {
        format!("{source}\nfn main():\n  pass\n")
    };
    std::fs::write(dir.join("main.lsc"), whole).unwrap();
    let out = lsc(dir, args);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "lsc {args:?} passed:\n{}{stderr}", text(&out.stdout));
    assert!(stderr.contains(want), "lsc {args:?}:\n{stderr}\nwanted: {want}");
}

/// Whether this Linux predates pidfs (6.9), whose attach is
/// `UnsupportedError` ("6.9 or later"): the one case a test skips for.
fn no_pidfs() -> bool {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let mut parts = release.trim().split(|c: char| !c.is_ascii_digit());
    let major: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let minor: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    (major, minor) < (6, 9)
}

/// A `sleep` this test starts: a process the programs below did not.
fn sleeper() -> Child {
    Command::new("/bin/sleep").arg("60").spawn().unwrap()
}

/// `shown(e)` names an error's member.
const SHOWN: &str = "fn shown(e: IoError) -> str:
  if e is NotFoundError: return \"notFound\"
  if e is SandboxError: return \"sandbox\"
  if e is PermissionError: return \"permission\"
  if e is InvalidError: return \"invalid\"
  if e is UnsupportedError: return \"unsupported\"
  if e is TimedOutError: return \"timedOut\"
  \"error: \" + e.message
";

/// Parts 1 and 2: attach to the pid the first argument names; with a
/// second argument `signal`, wait, signal and wait again.
fn attach_source() -> String {
    format!(
        "{SHOWN}
fn main[proc.read, proc.signal, log, args]():
  words = args.list()
  pid = int.parse(words.get(0) ?: \"\") catch 1
  mode = words.get(1) ?: \"\"
  got <= proc.attach(pid, identity: null)
  if got is IoError:
    _ <= log.out(\"attach=\" + shown(got))
    _ <= log.out(\"message=\" + got.message)
    return
  let mut h = got
  _ <= log.out(\"attach=ok\")
  _ <= log.out(f'pid=${{h.pid}}')
  _ <= log.out(\"identity=\" + h.identity)
  again <= proc.attach(pid, identity: h.identity)
  _ <= log.out(\"again=\" + (if again is IoError: shown(again) else: \"ok\"))
  other <= proc.attach(pid, identity: \"linux:00000000-0000-0000-0000-000000000000:1\")
  if other is IoError:
    _ <= log.out(\"other=\" + shown(other))
    _ <= log.out(\"otherMessage=\" + other.message)
  bad <= proc.attach(pid, identity: \"nope\")
  _ <= log.out(\"bad=\" + (if bad is IoError: shown(bad) else: \"ok\"))
  info <= proc.info(h)
  _ <= log.out(\"info=\" + (if info is IoError: shown(info) else: f'${{info.pid}}'))
  if mode == \"signal\":
    early <= h.wait(timeout_ms: 300)
    _ <= log.out(\"early=\" + (if early is IoError: shown(early) else: \"ended\"))
    sent = proc.sendSignal(h, \"term\")
    _ <= log.out(\"signal=\" + (if sent is IoError: shown(sent) else: \"ok\"))
    late <= h.wait(timeout_ms: 20000)
    _ <= log.out(\"late=\" + (if late is IoError: shown(late) else: \"ended\"))
  now h.close()
"
    )
}

#[test]
fn attach_holds_a_process_by_its_identity() {
    let dir = fresh("attach");
    let exe = built(&dir, &attach_source(), &[]);
    let mut sleep = sleeper();
    let pid = sleep.id().to_string();
    let out = lines_with(&exe, &[&pid]);
    sleep.kill().unwrap();
    sleep.wait().unwrap();
    if cfg!(target_os = "macos") {
        assert_eq!(field(&out, "attach"), "unsupported", "{out:?}");
        return;
    }
    if no_pidfs() {
        assert!(field(&out, "message").contains("6.9 or later"), "{out:?}");
        eprintln!("skipped: this kernel has no pidfs (Linux 6.9 or later)");
        return;
    }
    assert_eq!(field(&out, "attach"), "ok", "{out:?}");
    assert_eq!(field(&out, "pid"), pid, "{out:?}");
    let identity = field(&out, "identity");
    let parts: Vec<&str> = identity.split(':').collect();
    assert_eq!(parts.len(), 3, "{identity}");
    assert_eq!(parts[0], "linux", "{identity}");
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    assert_eq!(parts[1], boot.trim(), "{identity}");
    assert!(parts[2].parse::<u64>().is_ok_and(|n| n > 0), "{identity}");
    assert_eq!(field(&out, "again"), "ok", "{out:?}");
    assert_eq!(field(&out, "other"), "notFound", "{out:?}");
    assert_eq!(
        field(&out, "otherMessage"),
        format!("not found: pid {pid} is another process now"),
        "{out:?}"
    );
    assert_eq!(field(&out, "bad"), "invalid", "{out:?}");
    assert_eq!(field(&out, "info"), pid, "{out:?}");
}

/// Attach to the pid the first argument names and
/// send "term" to its whole process group (`group: true`). With a second
/// argument `reaped`, first wait until the process has ended and been
/// reaped (`proc.info(h)` is `NotFoundError`), polling with a bound.
fn group_source() -> String {
    format!(
        "{SHOWN}
fn main[proc.read, proc.signal, clock, log, args]():
  words = args.list()
  pid = int.parse(words.get(0) ?: \"\") catch 1
  mode = words.get(1) ?: \"\"
  got <= proc.attach(pid, identity: null)
  if got is IoError:
    _ <= log.out(\"attach=\" + shown(got))
    _ <= log.out(\"message=\" + got.message)
    return
  let mut h = got
  _ <= log.out(\"attach=ok\")
  if mode == \"reaped\":
    ended <= h.wait(timeout_ms: 20000)
    _ <= log.out(\"ended=\" + (if ended is IoError: shown(ended) else: \"ok\"))
    let tries = 0
    let gone = false
    while not gone and tries < 500:
      info <= proc.info(h)
      if info is NotFoundError:
        now gone = true
      else:
        await clock.sleepMs(20)
        now tries = tries + 1
    _ <= log.out(\"reaped=\" + (if gone: \"yes\" else: \"no\"))
  sent = proc.sendSignal(h, \"term\", group: true)
  _ <= log.out(\"signal=\" + (if sent is IoError: shown(sent) else: \"ok\"))
  if sent is IoError: _ <= log.out(\"signalMessage=\" + sent.message)
  now h.close()
"
    )
}

/// Whether `pid` has ended: no /proc entry, or a zombie (`Z`).
fn ended_now(pid: &str) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => true,
        Ok(stat) => stat.rsplit(')').next().and_then(|rest| rest.trim().chars().next()) == Some('Z'),
    }
}

/// Whether `pid` ends (`ended_now`), polled every 20 ms for at most 10
/// seconds.
fn ends_within(pid: &str) -> bool {
    ends_within_ms(pid, 10000)
}

/// A leader of its own process group (`sh`, waiting on its stdin) and
/// one member of that group (a `sleep`), whose pid it prints.
fn group_with_member() -> (Child, String) {
    use std::io::BufRead;
    use std::os::unix::process::CommandExt;
    let mut leader = Command::new("/bin/sh")
        .args(["-c", "sleep 600 & echo $!; read x"])
        .process_group(0)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    std::io::BufReader::new(leader.stdout.take().unwrap()).read_line(&mut line).unwrap();
    (leader, line.trim().to_string())
}

/// The criteria:
/// - a handle on a process that does not lead its group is `InvalidError`
///   for `group: true`, and nothing is sent;
/// - a narrowed `proc.signal` (`proc.signal.user`, here this user's own
///   name) refuses `group: true` with `SandboxError`;
/// - once the leader has ended and been reaped, a send through a handle
///   attached while it lived still reaches the group's member: the kernel
///   follows the pinned `struct pid`, not a live task. The mutant that
///   gates the send on a live leader gives `NotFoundError` and fails here.
#[test]
fn a_group_send_reaches_members_after_the_leader_is_reaped() {
    use std::io::BufRead;
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("group");
    let exe = built(&dir, &group_source(), &[]);
    let me = text(&Command::new("id").arg("-un").output().unwrap().stdout).trim().to_string();
    let narrowed = built(
        &fresh("group-narrowed"),
        &group_source(),
        &["proc.read", &format!("proc.signal.user={me}"), "clock", "log", "args"],
    );
    let (mut leader, member) = group_with_member();
    let leader_pid = leader.id().to_string();
    let cleanup = |leader: &mut Child, member: &str| {
        let _ = Command::new("kill").args(["-KILL", member]).status();
        let _ = leader.kill();
        let _ = leader.wait();
    };
    let not_leader = lines_with(&exe, &[&member]);
    if no_pidfs() {
        cleanup(&mut leader, &member);
        eprintln!("skipped: this kernel has no pidfs (Linux 6.9 or later)");
        return;
    }
    assert_eq!(field(&not_leader, "attach"), "ok", "{not_leader:?}");
    assert_eq!(field(&not_leader, "signal"), "invalid", "{not_leader:?}");
    assert!(
        field(&not_leader, "signalMessage").contains("does not lead its process group"),
        "{not_leader:?}"
    );
    let refused = lines_with(&narrowed, &[&leader_pid]);
    assert_eq!(field(&refused, "signal"), "sandbox", "{refused:?}");
    assert!(!ends_within_ms(&member, 200), "a refused group send reached the member");

    let mut program = Command::new(&exe)
        .args([leader_pid.as_str(), "reaped"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = std::io::BufReader::new(program.stdout.take().unwrap());
    let mut lines: Vec<String> = Vec::new();
    loop {
        let mut line = String::new();
        if out.read_line(&mut line).unwrap() == 0 {
            break;
        }
        let line = line.trim().to_string();
        let attached = line.starts_with("attach=");
        lines.push(line);
        if attached {
            break;
        }
    }
    assert_eq!(field(&lines, "attach"), "ok", "{lines:?}");
    // The leader ends, and this test reaps it.
    drop(leader.stdin.take());
    leader.wait().unwrap();
    for line in out.lines() {
        lines.push(line.unwrap());
    }
    let status = program.wait().unwrap();
    assert!(status.success(), "{status:?}: {lines:?}");
    assert_eq!(field(&lines, "reaped"), "yes", "{lines:?}");
    assert_eq!(field(&lines, "signal"), "ok", "{lines:?}");
    let ended = ends_within(&member);
    if !ended {
        let _ = Command::new("kill").args(["-KILL", &member]).status();
    }
    assert!(ended, "the member {member} outlived a group send after its leader's reap");
}

/// Whether `pid` ends (`ended_now`: no /proc entry, or a zombie) within
/// `ms` milliseconds, polled every 20 ms.
fn ends_within_ms(pid: &str, ms: u64) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    loop {
        if ended_now(pid) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// `group:` takes a literal, labelled, and only on a
/// `proc.Handle`.
#[test]
fn group_needs_a_literal_label_on_a_handle() {
    let dir = fresh("group-checks");
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn poke[proc](p: Process) -> int:
  sent = proc.sendSignal(p, \"hup\", group: true)
  if sent is IoError: return 0
  1
",
        "`group:` signals a `proc.Handle`'s process group",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn poke[proc.signal](h: proc.Handle, g: bool) -> int:
  sent = proc.sendSignal(h, \"hup\", group: g)
  if sent is IoError: return 0
  1
",
        "a literal `true` or `false`",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn poke[proc.signal](h: proc.Handle) -> int:
  sent = proc.sendSignal(h, \"hup\", true)
  if sent is IoError: return 0
  1
",
        "takes `group:` with its label",
    );
    std::fs::write(
        dir.join("main.lsc"),
        "fn poke[proc.signal](h: proc.Handle) -> int:
  sent = proc.sendSignal(h, \"stop\", group: true)
  if sent is IoError: return 0
  1

fn main():
  pass
",
    )
    .unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}

/// Attach to the pid the first argument names and
/// send "stop" or "cont", as the second argument says, through the handle.
fn stop_cont_source() -> String {
    format!(
        "{SHOWN}
fn main[proc.read, proc.signal, log, args]():
  words = args.list()
  pid = int.parse(words.get(0) ?: \"\") catch 1
  mode = words.get(1) ?: \"\"
  got <= proc.attach(pid, identity: null)
  if got is IoError:
    _ <= log.out(\"attach=\" + shown(got))
    _ <= log.out(\"message=\" + got.message)
    return
  let mut h = got
  _ <= log.out(\"attach=ok\")
  let sent: null | IoError = null
  if mode == \"stop\": now sent = proc.sendSignal(h, \"stop\")
  if mode == \"cont\": now sent = proc.sendSignal(h, \"cont\")
  _ <= log.out(\"signal=\" + (if sent is IoError: shown(sent) else: \"ok\"))
  now h.close()
"
    )
}

/// The state letter of `pid` (field 3 of /proc/<pid>/stat) once it is
/// `want`, or the last one read after 10 seconds of polling every 20 ms.
fn state_once(pid: &str, want: char) -> char {
    let mut seen = '?';
    for _ in 0..500 {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        seen = stat.rsplit(')').next().and_then(|rest| rest.trim().chars().next()).unwrap_or('?');
        if seen == want {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    seen
}

/// "stop" through a handle pauses a process this
/// program did not start (`T` in /proc/<pid>/stat), and "cont" lets it go
/// on (`S`, back asleep). Each wait polls with a bound.
#[test]
fn stop_and_cont_through_a_handle_pause_and_resume_the_process() {
    let dir = fresh("stop-cont");
    let exe = built(&dir, &stop_cont_source(), &[]);
    let mut sleep = sleeper();
    let pid = sleep.id().to_string();
    let stopped = lines_with(&exe, &[&pid, "stop"]);
    let paused = if cfg!(target_os = "linux") { state_once(&pid, 'T') } else { '?' };
    let continued = lines_with(&exe, &[&pid, "cont"]);
    let resumed = if cfg!(target_os = "linux") { state_once(&pid, 'S') } else { '?' };
    sleep.kill().unwrap();
    sleep.wait().unwrap();
    if cfg!(target_os = "macos") {
        assert_eq!(field(&stopped, "attach"), "unsupported", "{stopped:?}");
        return;
    }
    if no_pidfs() {
        assert!(field(&stopped, "message").contains("6.9 or later"), "{stopped:?}");
        eprintln!("skipped: this kernel has no pidfs (Linux 6.9 or later)");
        return;
    }
    assert_eq!(field(&stopped, "signal"), "ok", "{stopped:?}");
    assert_eq!(paused, 'T', "after stop");
    assert_eq!(field(&continued, "signal"), "ok", "{continued:?}");
    assert_eq!(resumed, 'S', "after cont");
}

#[test]
fn attach_refuses_a_pid_out_of_range_and_one_with_no_process() {
    let dir = fresh("range");
    let exe = built(&dir, &attach_source(), &[]);
    for pid in ["0", "-1", "2147483648"] {
        let out = lines_with(&exe, &[pid]);
        assert_eq!(field(&out, "attach"), "invalid", "{pid}: {out:?}");
    }
    if cfg!(target_os = "macos") {
        return;
    }
    let mut gone = sleeper();
    let pid = gone.id().to_string();
    gone.kill().unwrap();
    gone.wait().unwrap();
    let out = lines_with(&exe, &[&pid]);
    let seen = field(&out, "attach");
    assert!(seen == "notFound" || seen == "ok", "{out:?}");
    if seen == "ok" {
        eprintln!("pid {pid} was reused before the attach; the dead-pid case did not run");
    }
}

#[test]
fn wait_times_out_then_ends_after_a_signal_through_the_handle() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("signal");
    let exe = built(&dir, &attach_source(), &[]);
    let mut sleep = sleeper();
    let pid = sleep.id().to_string();
    let out = lines_with(&exe, &[&pid, "signal"]);
    if no_pidfs() {
        sleep.kill().unwrap();
        sleep.wait().unwrap();
        eprintln!("skipped: {out:?}");
        return;
    }
    assert_eq!(field(&out, "early"), "timedOut", "{out:?}");
    assert_eq!(field(&out, "signal"), "ok", "{out:?}");
    assert_eq!(field(&out, "late"), "ended", "{out:?}");
    let status = sleep.wait().unwrap();
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(status.signal(), Some(15), "{status:?}");
}

/// Part 2's system calls: the signal goes by pidfd_send_signal, the
/// identity's number is the pidfd's inode, the namespace check reads
/// /proc/self/status, and liveness reads fdinfo, never a signal 0.
#[test]
fn the_signal_goes_through_the_pidfd_and_the_identity_is_its_inode() {
    let calls = "trace=pidfd_open,pidfd_send_signal,kill,%%stat,openat";
    let probe = ["-f", "-qq", "-o", "/dev/null", "-e", calls];
    let Some(strace) = strace_tool::usable(&probe, "to trace the pidfd calls") else {
        eprintln!("skipped: no usable strace");
        return;
    };
    let dir = fresh("strace");
    let exe = built(&dir, &attach_source(), &[]);
    let mut sleep = sleeper();
    let pid = sleep.id().to_string();
    let trace = dir.join("trace");
    let out = Command::new(&strace)
        .args(["-f", "-qq", "-v", "-e", calls])
        .arg("-o")
        .arg(&trace)
        .arg(&exe)
        .arg(&pid)
        .arg("signal")
        .output()
        .unwrap();
    let _ = sleep.kill();
    sleep.wait().unwrap();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    if no_pidfs() {
        eprintln!("skipped: {lines:?}");
        return;
    }
    let traced = std::fs::read_to_string(&trace).unwrap();
    let opened: Vec<i64> = traced
        .lines()
        .filter(|l| l.contains(&format!("pidfd_open({pid}, 0)")))
        .filter_map(|l| l.rsplit("= ").next()?.trim().parse().ok())
        .collect();
    assert!(!opened.is_empty(), "no pidfd_open of {pid}:\n{traced}");
    let sends: Vec<&str> = traced.lines().filter(|l| l.contains("pidfd_send_signal(")).collect();
    assert!(sends.iter().any(|l| l.contains("SIGTERM")), "no pidfd_send_signal SIGTERM:\n{traced}");
    assert!(sends.iter().all(|l| !l.contains(", 0, NULL")), "a liveness check by signal 0:\n{traced}");
    assert!(
        !traced.lines().any(|l| l.contains(&format!("kill({pid},"))),
        "a signal by pid, not by the pidfd:\n{traced}"
    );
    assert!(traced.contains("\"/proc/self/status\""), "no namespace check:\n{traced}");
    assert!(traced.contains("/fdinfo/"), "no fdinfo liveness read:\n{traced}");
    let identity = field(&lines, "identity");
    let number = identity.rsplit(':').next().unwrap();
    let inode_of = |l: &str| -> Option<String> {
        for key in ["st_ino=", "stx_ino="] {
            if let Some(at) = l.find(key) {
                let rest = &l[at + key.len()..];
                return Some(rest.chars().take_while(char::is_ascii_digit).collect());
            }
        }
        None
    };
    let inodes: Vec<String> = traced
        .lines()
        .filter(|l| opened.iter().any(|fd| l.contains(&format!("({fd}, ")) || l.contains(&format!("({fd},"))))
        .filter_map(inode_of)
        .collect();
    assert!(
        inodes.iter().any(|n| n == number),
        "identity {identity}, the pidfd's inodes {inodes:?}:\n{traced}"
    );
}

/// Part 3's program: its own child, attached under the reaper lock.
fn child_source() -> String {
    format!(
        "{SHOWN}
fn main[proc, log]():
  child <= proc.start(\"/bin/sleep\", args: [\"30\"])
  if child is IoError:
    _ <= log.out(\"start=\" + shown(child))
    return
  got <= proc.attach(child)
  if got is IoError:
    _ <= log.out(\"child=\" + shown(got))
    now child.kill(force: true)
    _ <= child.wait()
    return
  let mut h = got
  _ <= log.out(\"child=ok\")
  _ <= log.out(\"same=\" + (if h.pid == child.pid: \"yes\" else: \"no\"))
  info <= proc.info(h)
  _ <= log.out(\"info=\" + (if info is IoError: shown(info) else: \"ok\"))
  sent = proc.sendSignal(h, \"term\")
  _ <= log.out(\"signal=\" + (if sent is IoError: shown(sent) else: \"ok\"))
  ended <= h.wait(timeout_ms: 20000)
  _ <= log.out(\"ended=\" + (if ended is IoError: shown(ended) else: \"yes\"))
  _ <= child.wait()
  again <= proc.attach(child)
  if again is IoError:
    _ <= log.out(\"reaped=\" + shown(again))
    _ <= log.out(\"reapedMessage=\" + again.message)
  after <= proc.info(h)
  _ <= log.out(\"afterReap=\" + (if after is IoError: shown(after) else: \"ok\"))
  late = proc.sendSignal(h, \"term\")
  _ <= log.out(\"lateSignal=\" + (if late is IoError: shown(late) else: \"ok\"))
  now h.close()
"
    )
}

#[test]
fn attach_of_a_child_holds_it_until_it_is_reaped() {
    let dir = fresh("child");
    let exe = built(&dir, &child_source(), &[]);
    let out = lines_with(&exe, &[]);
    if cfg!(target_os = "macos") {
        assert_eq!(field(&out, "child"), "unsupported", "{out:?}");
        return;
    }
    if no_pidfs() {
        eprintln!("skipped: {out:?}");
        return;
    }
    assert_eq!(field(&out, "child"), "ok", "{out:?}");
    assert_eq!(field(&out, "same"), "yes", "{out:?}");
    assert_eq!(field(&out, "info"), "ok", "{out:?}");
    assert_eq!(field(&out, "signal"), "ok", "{out:?}");
    assert_eq!(field(&out, "ended"), "yes", "{out:?}");
    assert_eq!(field(&out, "reaped"), "notFound", "{out:?}");
    assert_eq!(field(&out, "reapedMessage"), "not found: the child has been reaped", "{out:?}");
    assert_eq!(field(&out, "afterReap"), "notFound", "{out:?}");
    assert_eq!(field(&out, "lateSignal"), "notFound", "{out:?}");
}

/// Part 3: a handle's held stream is no child's standard input.
const HELD_STDIN: &str = "fn main[proc, log]():
  child <= proc.start(\"/bin/sleep\", args: [\"30\"])
  if child is IoError: return
  got <= proc.attach(child)
  if got is UnsupportedError:
    _ <= log.out(\"stdin=unattached\")
  elif got is IoError:
    _ <= log.out(\"stdin=attach failed: \" + got.message)
  else:
    cat <= proc.start(\"/bin/cat\", args: [], stdin: got.held)
    _ <= log.out(\"stdin=\" + (if cat is IoError: \"refused\" else: \"started\"))
  now child.kill(force: true)
  _ <= child.wait()
";

#[test]
fn a_held_stream_is_no_childs_standard_input() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("stdin");
    let exe = built(&dir, HELD_STDIN, &[]);
    let out = lines_with(&exe, &[]);
    let seen = field(&out, "stdin");
    // "unattached" only where the kernel has no pidfs; any other attach
    // failure is this test's failure.
    if no_pidfs() {
        assert!(seen == "refused" || seen == "unattached", "{out:?}");
    } else {
        assert_eq!(seen, "refused", "{out:?}");
    }
}

/// Part 4's program: the narrowings of `proc.signal` and of attach.
fn narrowed_source() -> String {
    format!(
        "{SHOWN}
fn signalWith[proc.signal, log](label: str, h: proc.Handle):
  sent = proc.sendSignal(h, \"term\")
  _ <= log.out(label + \"=\" + (if sent is IoError: shown(sent) else: \"ok\"))

fn starter[proc, log](h: proc.Handle):
  await signalWith(\"only\", h)

fn attachWith[proc.read, log](label: str, pid: int):
  got <= proc.attach(pid, identity: null)
  _ <= log.out(label + \"=\" + (if got is IoError: shown(got) else: \"ok\"))

fn main[proc, env, log]():
  name = env.userName() ?: \"\"
  _ <= log.out(\"user=\" + name)
  child <= proc.start(\"/bin/sleep\", args: [\"30\"])
  if child is IoError: return
  got <= proc.attach(child.pid, identity: null)
  if got is IoError:
    _ <= log.out(\"attach=\" + shown(got))
    now child.kill(force: true)
    _ <= child.wait()
    return
  let mut h = got
  _ <= log.out(\"attach=ok\")
  await signalWith[proc.signal.user(\"lsc-no-such-user\"), log](\"nobody\", h)
  await starter[proc.only(\"/bin/true\"), log](h)
  await attachWith[proc.read.user(\"lsc-no-such-user\"), log](\"readNobody\", child.pid)
  if name != \"\":
    await attachWith[proc.read.user(name), log](\"readMine\", child.pid)
    await signalWith[proc.signal.user(name), log](\"mine\", h)
  await signalWith(\"whole\", h)
  _ <= child.wait()
  now h.close()
"
    )
}

#[test]
fn narrowings_bound_the_signal_and_the_attach() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("narrowed");
    let exe = built(&dir, &narrowed_source(), &[]);
    let out = lines_with(&exe, &[]);
    if no_pidfs() {
        eprintln!("skipped: {out:?}");
        return;
    }
    assert_eq!(field(&out, "attach"), "ok", "{out:?}");
    assert_eq!(field(&out, "nobody"), "sandbox", "{out:?}");
    assert_eq!(field(&out, "only"), "sandbox", "{out:?}");
    assert_eq!(field(&out, "readNobody"), "sandbox", "{out:?}");
    if field(&out, "user").is_empty() {
        eprintln!("skipped the named-user asserts: this account has no name");
        return;
    }
    assert_eq!(field(&out, "readMine"), "ok", "{out:?}");
    assert_eq!(field(&out, "mine"), "ok", "{out:?}");
    // The process ended at "mine". The background reaper may already have
    // reaped the child; the second send may succeed on the zombie or
    // return NotFoundError.
    let whole = field(&out, "whole");
    assert!(whole == "ok" || whole == "notFound", "{out:?}");
}

#[test]
fn the_checker_keeps_proc_signal_a_leaf_of_its_own() {
    let dir = fresh("checker");
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn poke[proc.read](h: proc.Handle) -> int:
  sent = proc.sendSignal(h, \"term\")
  if sent is IoError: return 0
  1
",
        "proc.signal",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn poke[proc.signal](h: proc.Handle) -> int:
  sent = proc.sendSignal(h, \"segv\")
  if sent is IoError: return 0
  1
",
        "`proc.sendSignal` has no signal \"segv\"",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn poke[proc.signal](h: proc.Handle, name: str) -> int:
  sent = proc.sendSignal(h, name)
  if sent is IoError: return 0
  1
",
        "takes the signal's name as a string literal",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn peek[proc.read]() -> int:
  s <= proc.osAttach(1)
  1
",
        "unknown capability operation `proc.osAttach`",
    );
    // A pid with no `identity:` links to the child form: its error names
    // `proc.attach` and says how to write the pid form.
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn peek[proc.read]() -> int:
  h <= proc.attach(42)
  if h is IoError: return 0
  1
",
        "write `proc.attach(pid, identity: null)` for a process this program did not start",
    );
    // The pid form names its identity: a positional `null` or identity
    // doesn't compile.
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn peek[proc.read]() -> int:
  h <= proc.attach(42, null)
  if h is IoError: return 0
  1
",
        "`proc.attach` takes the identity with the `identity:` label",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn peek[proc.read]() -> int:
  first <= proc.attach(42, identity: null)
  if first is IoError: return 0
  h <= proc.attach(42, first.identity)
  if h is IoError: return 0
  1
",
        "write `proc.attach(pid, identity: null)`",
    );
    // A reaper's grants: it may read the table and signal, but start
    // nothing.
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn main[proc.read, proc.signal]():
  p <= proc.start(\"/bin/true\", args: [])
",
        "`proc`",
    );
    // A `Process` keeps its own two signals.
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn poke[proc](p: Process) -> int:
  sent = proc.sendSignal(p, \"term\")
  1
",
        "`now p.kill()` sends SIGTERM",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn poke[proc.signal.color(\"x\")]() -> int:
  1
",
        "`proc.signal` has only the `user(name)` narrowing",
    );
    for (name, source) in [
        (
            "signal-alone",
            "fn poke[proc.signal](h: proc.Handle) -> int:
  sent = proc.sendSignal(h, \"usr2\")
  if sent is IoError: return 0
  1

fn main():
  pass
",
        ),
        (
            "proc-holds-signal",
            "fn poke[proc](h: proc.Handle) -> int:
  sent = proc.sendSignal(h, \"hup\")
  if sent is IoError: return 0
  1

fn main():
  pass
",
        ),
        (
            "reaper",
            "fn reap[proc.read, proc.signal](pid: int) -> int:
  h <= proc.attach(pid, identity: null)
  if h is IoError: return 0
  sent = proc.sendSignal(h, \"kill\")
  if sent is IoError: return 0
  1

fn main():
  pass
",
        ),
    ] {
        std::fs::write(dir.join("main.lsc"), source).unwrap();
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
    }
}

#[test]
fn node_refuses_attaching() {
    let dir = fresh("node");
    let source = "fn main[proc, log]():
  h <= proc.attach(1, identity: null)
  if h is IoError: _ <= log.out(h.message)
";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let js = dir.join("main.js");
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", js.to_str().unwrap()]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "node build of proc.attach passed");
    assert!(stderr.contains(":2:"), "{stderr}");
    assert!(stderr.contains("`proc.attach` is native only: node has no pidfd"), "{stderr}");
    assert!(
        stderr.contains("help: build for native Linux (macOS gives `UnsupportedError` for now)"),
        "{stderr}"
    );
}

/// Part 6: `main[proc.read, proc.signal]` under launch grants signals the
/// pid its argument names.
fn granted_source() -> String {
    format!(
        "{SHOWN}
fn main[proc.read, proc.signal, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 1
  h <= proc.attach(pid, identity: null)
  if h is IoError:
    _ <= log.out(\"signal=attach \" + shown(h))
    return
  sent = proc.sendSignal(h, \"term\")
  _ <= log.out(\"signal=\" + (if sent is IoError: shown(sent) else: \"ok\"))
"
    )
}

#[test]
fn a_launch_grant_narrows_mains_proc_signal() {
    if !cfg!(target_os = "linux") {
        return;
    }
    // Both builds first: the sleeper must outlive no build.
    let dir = fresh("granted");
    let exe =
        built(&dir, &granted_source(), &["proc.read", "proc.signal.user=lsc-no-such-user", "log", "args"]);
    let whole = built(&fresh("whole"), &granted_source(), &["proc.read", "proc.signal", "log", "args"]);
    let mut sleep = sleeper();
    let pid = sleep.id().to_string();
    let out = lines_with(&exe, &[&pid]);
    let seen = field(&out, "signal").to_string();
    if no_pidfs() {
        sleep.kill().unwrap();
        sleep.wait().unwrap();
        eprintln!("skipped: {out:?}");
        return;
    }
    assert_eq!(seen, "sandbox", "{out:?}");
    let out = lines_with(&whole, &[&pid]);
    assert_eq!(field(&out, "signal"), "ok", "{out:?}");
    let status = sleep.wait().unwrap();
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(status.signal(), Some(15), "{status:?}");
    refused(
        &fresh("grant-words"),
        &["check", "--grant", "proc.signal.user=", "main.lsc"],
        &granted_source(),
        "`proc.signal.user` needs a value",
    );
}

/// Part 7's program, and the same with `fs.read`, whose read of every
/// path beneath / permits attach's /proc reads.
const SANDBOXED_READ: &str = "fn main[proc.read, fs.read, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 1
  h <= proc.attach(pid, identity: null)
  if h is PermissionError: _ <= log.out(\"attach=refused\")
  elif h is UnsupportedError: _ <= log.out(\"attach=unsupported \" + h.message)
  elif h is IoError: _ <= log.out(\"attach=error: \" + h.message)
  else: _ <= log.out(\"attach=held\")
";

const SANDBOXED: &str = "fn main[proc.read, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 1
  h <= proc.attach(pid, identity: null)
  if h is PermissionError: _ <= log.out(\"attach=refused\")
  elif h is UnsupportedError: _ <= log.out(\"attach=unsupported \" + h.message)
  elif h is IoError: _ <= log.out(\"attach=error: \" + h.message)
  else: _ <= log.out(\"attach=held\")
";

#[test]
fn the_os_sandbox_keeps_attach_out_without_a_file_grant() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("sandbox");
    std::fs::write(dir.join("main.lsc"), SANDBOXED).unwrap();
    let me = std::process::id().to_string();
    let free = lsc(&dir, &["run", "main.lsc", "--", &me]);
    assert!(free.status.success(), "{}", text(&free.stderr));
    // Only a kernel without pidfs skips; any other refusal fails here.
    if no_pidfs() {
        eprintln!("skipped: {}", text(&free.stdout));
        return;
    }
    assert_eq!(text(&free.stdout), "attach=held\n", "{}", text(&free.stderr));
    let out = lsc(&dir, &["run", "--os-sandbox", "main.lsc", "--", &me]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    if text(&out.stderr).contains("no Landlock") {
        eprintln!("skipped: this kernel has no Landlock");
        return;
    }
    assert_eq!(text(&out.stdout), "attach=refused\n", "{}", text(&out.stderr));
    // With `fs.read`, Landlock gives the reads beneath /, /proc's too, and
    // the seccomp filter lets pidfd_open through, so attach's own steps
    // pass: never the `PermissionError` above. This test's process is
    // outside the sandbox, so where /proc is mounted with hidepid its
    // /proc/<pid>, which `proc.info`'s read opens, is hidden from the
    // sandboxed program, as for `proc.info` (`NotFoundError`; a PR build host).
    std::fs::write(dir.join("main.lsc"), SANDBOXED_READ).unwrap();
    let read = lsc(&dir, &["run", "--os-sandbox", "main.lsc", "--", &me]);
    assert!(read.status.success(), "{}{}", text(&read.stdout), text(&read.stderr));
    let got = text(&read.stdout);
    assert!(got == "attach=held\n" || got == "attach=error: not found\n", "{got:?}: {}", text(&read.stderr));
}

/// Part 8: under a PID namespace of its own whose /proc is still the
/// host's, attach refuses rather than read another namespace's pids.
#[test]
fn another_pid_namespaces_proc_is_refused() {
    if !cfg!(target_os = "linux") {
        return;
    }
    if std::env::var_os("LSC_REQUIRE_USERNS").is_none_or(|v| v != "1") {
        eprintln!(
            "skipped: needs user namespaces; PR hosts refuse them (LSC_REQUIRE_USERNS=1 runs it, off the PR hosts)"
        );
        return;
    }
    let dir = fresh("userns");
    let exe = built(&dir, &attach_source(), &[]);
    let out = Command::new("unshare")
        .args(["--user", "--map-root-user", "--pid", "--fork"])
        .arg(&exe)
        .arg("1")
        .output()
        .unwrap();
    assert!(out.status.success(), "unshare: {}{}", text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&lines, "attach"), "unsupported", "{lines:?}");
    assert_eq!(field(&lines, "message"), "/proc belongs to another PID namespace", "{lines:?}");
}

/// macOS's programs build for macOS arm64.
#[test]
fn macos_builds() {
    let programs = [
        ("attach", attach_source()),
        ("child", child_source()),
        ("narrowed", narrowed_source()),
        ("granted", granted_source()),
    ];
    for (name, source) in programs {
        let dir = fresh(&format!("macos-{name}"));
        std::fs::write(dir.join("main.lsc"), source).unwrap();
        let exe = dir.join(format!("{name}-macos"));
        let out = lsc(&dir, &["build", "--target", "arm64-macos", "main.lsc", "-o", exe.to_str().unwrap()]);
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
    }
}

/// Part 1's reads through a handle: the test reads args,
/// cwd, and files through a handle; only args is additionally tested
/// under `proc.inspect.user(name)`; a handle whose `pid` or `identity` a program changed is
/// `InvalidError`, never another process's facts; and a closed handle
/// reads nothing.
fn reads_source() -> String {
    format!(
        "{SHOWN}
fn inspectWith[proc.inspect, log](label: str, h: proc.Handle):
  got <= proc.args(h)
  _ <= log.out(label + \"=\" + (if got is IoError: shown(got) else: \"ok\"))

fn main[proc.read, proc.inspect, env, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 1
  other = int.parse(args.list().get(1) ?: \"\") catch 1
  got <= proc.attach(pid, identity: null)
  if got is IoError:
    _ <= log.out(\"attach=\" + shown(got))
    return
  let mut h = got
  _ <= log.out(\"attach=ok\")
  words <= proc.args(h)
  _ <= log.out(\"args=\" + (if words is IoError: shown(words) else: words.join(\" \")))
  folder <= proc.cwd(h)
  _ <= log.out(\"cwd=\" + (if folder is IoError: shown(folder) else: folder))
  open <= proc.files(h)
  _ <= log.out(\"files=\" + (if open is IoError: shown(open) else: (if open.length() > 0: \"some\" else: \"none\")))
  name = env.userName() ?: \"\"
  await inspectWith[proc.inspect.user(\"lsc-no-such-user\"), log](\"inspectNobody\", h)
  if name != \"\":
    await inspectWith[proc.inspect.user(name), log](\"inspectMine\", h)
  moved = proc.Handle(...h, pid: other)
  movedInfo <= proc.info(moved)
  _ <= log.out(\"movedInfo=\" + (if movedInfo is IoError: shown(movedInfo) else: f'${{movedInfo.pid}}'))
  movedArgs <= proc.args(moved)
  _ <= log.out(\"movedArgs=\" + (if movedArgs is IoError: shown(movedArgs) else: \"ok\"))
  renamed = proc.Handle(...h, identity: \"linux:00000000-0000-0000-0000-000000000000:1\")
  renamedInfo <= proc.info(renamed)
  _ <= log.out(\"renamedInfo=\" + (if renamedInfo is IoError: shown(renamedInfo) else: \"ok\"))
  renamedFiles <= proc.files(renamed)
  _ <= log.out(\"renamedFiles=\" + (if renamedFiles is IoError: shown(renamedFiles) else: \"ok\"))
  now h.close()
  closed <= proc.info(h)
  _ <= log.out(\"closed=\" + (if closed is IoError: \"error\" else: \"ok\"))
"
    )
}

#[test]
fn reads_through_a_handle_check_the_handles_own_fields() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("reads");
    let exe = built(&dir, &reads_source(), &[]);
    let mut sleep = sleeper();
    let mut other = sleeper();
    let pid = sleep.id().to_string();
    let other_pid = other.id().to_string();
    let out = lines_with(&exe, &[&pid, &other_pid]);
    sleep.kill().unwrap();
    sleep.wait().unwrap();
    other.kill().unwrap();
    other.wait().unwrap();
    if no_pidfs() {
        eprintln!("skipped: {out:?}");
        return;
    }
    assert_eq!(field(&out, "attach"), "ok", "{out:?}");
    assert_eq!(field(&out, "args"), "/bin/sleep 60", "{out:?}");
    let here = std::env::current_dir().unwrap().canonicalize().unwrap();
    assert_eq!(field(&out, "cwd"), here.to_str().unwrap(), "{out:?}");
    assert_eq!(field(&out, "files"), "some", "{out:?}");
    assert_eq!(field(&out, "inspectNobody"), "sandbox", "{out:?}");
    assert_eq!(field(&out, "movedInfo"), "invalid", "{out:?}");
    assert_eq!(field(&out, "movedArgs"), "invalid", "{out:?}");
    assert_eq!(field(&out, "renamedInfo"), "invalid", "{out:?}");
    assert_eq!(field(&out, "renamedFiles"), "invalid", "{out:?}");
    assert_eq!(field(&out, "closed"), "error", "{out:?}");
    if out.iter().any(|l| l.starts_with("inspectMine=")) {
        assert_eq!(field(&out, "inspectMine"), "ok", "{out:?}");
    }
}

#[test]
fn node_refuses_a_held_signal_and_attaching_a_child() {
    let dir = fresh("node-held");
    let source = "fn poke[proc.signal](h: proc.Handle) -> int:
  sent = proc.sendSignal(h, \"term\")
  if sent is IoError: return 0
  1

fn main[proc, proc.signal, log]():
  child <= proc.start(\"/bin/sleep\", args: [\"1\"])
  if child is IoError: return
  h <= proc.attach(child)
  if h is IoError: return
  _ <= log.out(f'${poke(h)}')
";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let js = dir.join("main.js");
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", js.to_str().unwrap()]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "node build of a held signal passed");
    let attach = stderr.contains("`proc.attach` is native only: node has no pidfd");
    let signal = stderr.contains("`proc.sendSignal` of a held process is native only: node has no pidfd");
    assert!(attach || signal, "{stderr}");
    // Each refusal alone, so neither hides the other.
    // The send alone, reached through a hand-built handle, with no
    // `proc.attach` anywhere.
    let only_signal = "fn poke[proc.signal](h: proc.Handle) -> int:
  sent = proc.sendSignal(h, \"term\")
  if sent is IoError: return 0
  1

fn main[proc, proc.signal, log]():
  child <= proc.start(\"/bin/sleep\", args: [\"1\"])
  if child is IoError: return
  h = proc.Handle(pid: child.pid, identity: \"x\", held: child.stdout)
  _ <= log.out(f'${poke(h)}')
";
    std::fs::write(dir.join("main.lsc"), only_signal).unwrap();
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", js.to_str().unwrap()]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "node build of a held signal alone passed");
    assert!(
        stderr.contains("`proc.sendSignal` of a held process is native only: node has no pidfd"),
        "{stderr}"
    );
    assert!(!stderr.contains("`proc.attach` is native only"), "{stderr}");
    let only_child = "fn main[proc, log]():
  child <= proc.start(\"/bin/sleep\", args: [\"1\"])
  if child is IoError: return
  h <= proc.attach(child)
  if h is IoError: _ <= log.out(h.message)
";
    std::fs::write(dir.join("main.lsc"), only_child).unwrap();
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", js.to_str().unwrap()]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "node build of proc.attach(p) passed");
    assert!(stderr.contains(":4:"), "{stderr}");
    assert!(stderr.contains("`proc.attach` is native only: node has no pidfd"), "{stderr}");
}

/// The stranger cases: the held process is killed and
/// reaped, and a stranger takes its pid (`ns_last_pid`, inside a user and
/// PID namespace of the test's own, whose /proc is its own). Reads through
/// the handle are then `NotFoundError`, never the stranger's facts; the
/// send is `NotFoundError` and the stranger lives; and an attach by the
/// old identity at the same pid is `NotFoundError`. That the stranger
/// starts in the old process's clock tick is the next test's. The second
/// argument is a sleeper (`sleep 1000`, so only the shell's kill ends it)
/// that the program holds before it says `barrier=ready`; the shell ends
/// it only after the reap and the stranger's start, so both come before
/// the reads and the send.
fn stranger_source() -> String {
    format!(
        "{SHOWN}
fn main[proc.read, proc.inspect, proc.signal, log, args]():
  words = args.list()
  pid = int.parse(words.get(0) ?: \"\") catch 1
  pause = int.parse(words.get(1) ?: \"\") catch 1
  got <= proc.attach(pid, identity: null)
  if got is IoError:
    _ <= log.out(\"attach=\" + shown(got))
    _ <= log.out(\"message=\" + got.message)
    return
  let mut h = got
  _ <= log.out(\"attach=ok\")
  timer <= proc.attach(pause, identity: null)
  if timer is IoError:
    _ <= log.out(\"timer=\" + shown(timer))
    return
  _ <= log.out(\"barrier=ready\")
  ended <= timer.wait(timeout_ms: 60000)
  _ <= log.out(\"paused=\" + (if ended is IoError: shown(ended) else: \"yes\"))
  info <= proc.info(h)
  _ <= log.out(\"info=\" + (if info is IoError: shown(info) else: info.name))
  words2 <= proc.args(h)
  _ <= log.out(\"args=\" + (if words2 is IoError: shown(words2) else: words2.join(\" \")))
  sent = proc.sendSignal(h, \"kill\")
  _ <= log.out(\"signal=\" + (if sent is IoError: shown(sent) else: \"ok\"))
  again <= proc.attach(pid, identity: h.identity)
  _ <= log.out(\"again=\" + (if again is IoError: shown(again) else: \"ok\"))
  now h.close()
"
    )
}

#[test]
fn a_stranger_at_a_reaped_pid_is_never_read_or_signalled() {
    if !cfg!(target_os = "linux") {
        return;
    }
    if std::env::var_os("LSC_REQUIRE_USERNS").is_none_or(|v| v != "1") {
        eprintln!(
            "skipped: needs user namespaces; PR hosts refuse them (LSC_REQUIRE_USERNS=1 runs it, off the PR hosts)"
        );
        return;
    }
    let dir = fresh("stranger");
    let exe = built(&dir, &stranger_source(), &[]);
    // In the namespace: the held `sleep 60` (A), the program, which says
    // `barrier=ready` once it holds the sleeper; then A killed and reaped,
    // a stranger `sleep 61` at A's pid, the sleeper ended only after that,
    // and a check that the stranger outlived the program.
    let script = r#"
exe="$1"
sleep 60 & a=$!
sleep 1000 & pause=$!
"$exe" "$a" "$pause" > out.txt 2>&1 & e=$!
n=0
until grep -q '^barrier=\|^message=\|^timer=' out.txt || [ "$n" -ge 600 ]; do sleep 0.1; n=$((n + 1)); done
kill -9 "$a"
wait "$a"
echo $((a - 1)) > /proc/sys/kernel/ns_last_pid
sleep 61 & s=$!
echo "stranger=$s"
echo "held=$a"
if kill -0 "$pause" 2>/dev/null; then echo pauseAlive=yes; else echo pauseAlive=no; fi
kill "$pause"
wait "$e"
if kill -0 "$s" 2>/dev/null; then echo strangerAlive=yes; else echo strangerAlive=no; fi
kill "$s"
cat out.txt
"#;
    let out = Command::new("unshare")
        .current_dir(&dir)
        .args(["--user", "--map-root-user", "--pid", "--fork", "--mount-proc", "/bin/sh", "-c", script, "sh"])
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "unshare: {}{}", text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&lines, "attach"), "ok", "{lines:?}");
    assert_eq!(field(&lines, "stranger"), field(&lines, "held"), "the stranger missed the pid: {lines:?}");
    assert_eq!(field(&lines, "barrier"), "ready", "{lines:?}");
    assert_eq!(
        field(&lines, "pauseAlive"),
        "yes",
        "the program went on before the stranger started: {lines:?}"
    );
    assert_eq!(field(&lines, "paused"), "yes", "{lines:?}");
    assert_eq!(field(&lines, "info"), "notFound", "{lines:?}");
    assert_eq!(field(&lines, "args"), "notFound", "{lines:?}");
    assert_eq!(field(&lines, "signal"), "notFound", "{lines:?}");
    assert_eq!(field(&lines, "again"), "notFound", "{lines:?}");
    assert_eq!(field(&lines, "strangerAlive"), "yes", "{lines:?}");
}

/// A group send never reaches a group
/// that took the old group's id. In a user and PID namespace of the
/// test's own, the held group leader A (`setsid sleep 60`, which leads a
/// group and a session of its own) is killed and reaped, so its group has
/// no member; a stranger then starts at A's pid (`ns_last_pid`) and leads
/// a group with the same id (`setsid`). `proc.sendSignal(h, "term", group:
/// true)` is then `NotFoundError` and the stranger lives: the kernel sends
/// to the group of the pid A's pidfd pins, which is empty. A mutant that
/// sends by number (`kill(-pgid)`) kills the stranger and fails here. The
/// program waits on a sleeper the shell ends only after the reap and the
/// stranger's start, as `stranger_source`'s does.
fn group_stranger_source() -> String {
    format!(
        "{SHOWN}
fn main[proc.read, proc.signal, log, args]():
  words = args.list()
  pid = int.parse(words.get(0) ?: \"\") catch 1
  pause = int.parse(words.get(1) ?: \"\") catch 1
  got <= proc.attach(pid, identity: null)
  if got is IoError:
    _ <= log.out(\"attach=\" + shown(got))
    _ <= log.out(\"message=\" + got.message)
    return
  let mut h = got
  _ <= log.out(\"attach=ok\")
  timer <= proc.attach(pause, identity: null)
  if timer is IoError:
    _ <= log.out(\"timer=\" + shown(timer))
    return
  _ <= log.out(\"barrier=ready\")
  ended <= timer.wait(timeout_ms: 60000)
  _ <= log.out(\"paused=\" + (if ended is IoError: shown(ended) else: \"yes\"))
  sent = proc.sendSignal(h, \"term\", group: true)
  _ <= log.out(\"signal=\" + (if sent is IoError: shown(sent) else: \"ok\"))
  now h.close()
"
    )
}

#[test]
fn a_group_send_never_reaches_a_group_that_took_the_id() {
    if !cfg!(target_os = "linux") {
        return;
    }
    if std::env::var_os("LSC_REQUIRE_USERNS").is_none_or(|v| v != "1") {
        eprintln!(
            "skipped: needs user namespaces; PR hosts refuse them (LSC_REQUIRE_USERNS=1 runs it, off the PR hosts)"
        );
        return;
    }
    let dir = fresh("group-stranger");
    let exe = built(&dir, &group_stranger_source(), &[]);
    let script = r#"
exe="$1"
setsid sleep 60 & a=$!
n=0
until [ "$(ps -o pgid= -p "$a" | tr -d ' ')" = "$a" ] || [ "$n" -ge 100 ]; do sleep 0.05; n=$((n + 1)); done
sleep 1000 & pause=$!
"$exe" "$a" "$pause" > out.txt 2>&1 & e=$!
n=0
until grep -q '^barrier=\|^message=\|^timer=' out.txt || [ "$n" -ge 600 ]; do sleep 0.1; n=$((n + 1)); done
echo "heldGroup=$(ps -o pgid= -p "$a" | tr -d ' ')"
kill -9 "$a"
wait "$a"
echo $((a - 1)) > /proc/sys/kernel/ns_last_pid
setsid sleep 61 & s=$!
n=0
until [ "$(ps -o pgid= -p "$s" | tr -d ' ')" = "$s" ] || [ "$n" -ge 100 ]; do sleep 0.05; n=$((n + 1)); done
echo "stranger=$s"
echo "held=$a"
echo "strangerGroup=$(ps -o pgid= -p "$s" | tr -d ' ')"
if kill -0 "$pause" 2>/dev/null; then echo pauseAlive=yes; else echo pauseAlive=no; fi
kill "$pause"
wait "$e"
if kill -0 "$s" 2>/dev/null; then echo strangerAlive=yes; else echo strangerAlive=no; fi
kill "$s"
cat out.txt
"#;
    let out = Command::new("unshare")
        .current_dir(&dir)
        .args(["--user", "--map-root-user", "--pid", "--fork", "--mount-proc", "/bin/sh", "-c", script, "sh"])
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "unshare: {}{}", text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&lines, "attach"), "ok", "{lines:?}");
    assert_eq!(field(&lines, "heldGroup"), field(&lines, "held"), "A led no group: {lines:?}");
    assert_eq!(field(&lines, "stranger"), field(&lines, "held"), "the stranger missed the pid: {lines:?}");
    assert_eq!(
        field(&lines, "strangerGroup"),
        field(&lines, "held"),
        "the stranger leads no group with the old id: {lines:?}"
    );
    assert_eq!(
        field(&lines, "pauseAlive"),
        "yes",
        "the program went on before the stranger started: {lines:?}"
    );
    assert_eq!(field(&lines, "paused"), "yes", "{lines:?}");
    assert_eq!(field(&lines, "signal"), "notFound", "{lines:?}");
    assert_eq!(field(&lines, "strangerAlive"), "yes", "{lines:?}");
}

/// Part 3's PID reuse through the child overload: the
/// program starts its own child, kills and reaps it, holds the sleeper
/// its argument names and says `barrier=ready`, and waits until the shell
/// has started a replacement at the child's pid and ended that sleeper;
/// `proc.attach(child)` is then `NotFoundError`, never a handle on the
/// replacement.
fn replaced_child_source() -> String {
    format!(
        "{SHOWN}
fn main[proc, log, args]():
  words = args.list()
  pause = int.parse(words.get(0) ?: \"\") catch 1
  child <= proc.start(\"/bin/sleep\", args: [\"30\"])
  if child is IoError:
    _ <= log.out(\"start=\" + shown(child))
    return
  _ <= log.out(f'childPid=${{child.pid}}')
  now child.kill(force: true)
  _ <= child.wait()
  _ <= log.out(\"reaped=yes\")
  timer <= proc.attach(pause, identity: null)
  if timer is IoError:
    _ <= log.out(\"timer=\" + shown(timer))
    return
  _ <= log.out(\"barrier=ready\")
  ended <= timer.wait(timeout_ms: 60000)
  _ <= log.out(\"paused=\" + (if ended is IoError: shown(ended) else: \"yes\"))
  got <= proc.attach(child)
  if got is IoError:
    _ <= log.out(\"child=\" + shown(got))
    _ <= log.out(\"childMessage=\" + got.message)
    return
  let mut h = got
  _ <= log.out(\"child=ok\")
  now h.close()
"
    )
}

#[test]
fn attach_of_a_reaped_child_refuses_the_process_at_its_pid() {
    if !cfg!(target_os = "linux") {
        return;
    }
    if std::env::var_os("LSC_REQUIRE_USERNS").is_none_or(|v| v != "1") {
        eprintln!(
            "skipped: needs user namespaces; PR hosts refuse them (LSC_REQUIRE_USERNS=1 runs it, off the PR hosts)"
        );
        return;
    }
    let dir = fresh("replaced");
    let exe = built(&dir, &replaced_child_source(), &[]);
    // In the namespace: the program, which starts and reaps its child
    // and says `barrier=ready`; then a replacement `sleep 61` at the
    // child's pid, the sleeper ended only after that, and a check that the
    // replacement outlived the program.
    let script = r#"
exe="$1"
sleep 1000 & pause=$!
"$exe" "$pause" > out.txt 2>&1 & e=$!
n=0
until grep -q '^barrier=\|^start=\|^timer=' out.txt || [ "$n" -ge 600 ]; do sleep 0.1; n=$((n + 1)); done
c=$(sed -n 's/^childPid=//p' out.txt)
echo $((c - 1)) > /proc/sys/kernel/ns_last_pid
sleep 61 & r=$!
echo "replacement=$r"
if kill -0 "$pause" 2>/dev/null; then echo pauseAlive=yes; else echo pauseAlive=no; fi
kill "$pause"
wait "$e"
if kill -0 "$r" 2>/dev/null; then echo replacementAlive=yes; else echo replacementAlive=no; fi
kill "$r"
cat out.txt
"#;
    let out = Command::new("unshare")
        .current_dir(&dir)
        .args(["--user", "--map-root-user", "--pid", "--fork", "--mount-proc", "/bin/sh", "-c", script, "sh"])
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "unshare: {}{}", text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&lines, "reaped"), "yes", "{lines:?}");
    assert_eq!(
        field(&lines, "replacement"),
        field(&lines, "childPid"),
        "the replacement missed the pid: {lines:?}"
    );
    assert_eq!(field(&lines, "barrier"), "ready", "{lines:?}");
    assert_eq!(
        field(&lines, "pauseAlive"),
        "yes",
        "the program went on before the replacement started: {lines:?}"
    );
    assert_eq!(field(&lines, "paused"), "yes", "{lines:?}");
    assert_eq!(field(&lines, "child"), "notFound", "{lines:?}");
    assert_eq!(field(&lines, "childMessage"), "not found: the child has been reaped", "{lines:?}");
    assert_eq!(field(&lines, "replacementAlive"), "yes", "{lines:?}");
}

/// A pid file's reader: attach to the pid and identity the two
/// arguments name.
fn pid_file_source() -> String {
    format!(
        "{SHOWN}
fn main[proc.read, log, args]():
  words = args.list()
  pid = int.parse(words.get(0) ?: \"\") catch 1
  got <= proc.attach(pid, identity: words.get(1) ?: \"\")
  if got is IoError:
    _ <= log.out(\"read=\" + shown(got))
    return
  _ <= log.out(\"read=ok\")
  let mut h = got
  now h.close()
"
    )
}

/// PID namespaces: a pid file (pid and identity)
/// written inside a PID namespace and read outside it, and one written
/// outside and read inside, where the same number names another live
/// process: inside, the inner sleep is placed at the outer sleep's
/// number through `ns_last_pid` before its pid file is written. Both sleeps live through both reads; the numbers are equal,
/// the identities differ, and each read is `NotFoundError`, since the
/// identity is the pidfs inode, one across namespaces. Every wait is
/// bounded, and `done` is written before anything can fail, so a failure
/// leaves no shell behind.
#[test]
fn a_pid_file_from_another_pid_namespace_attaches_to_nothing() {
    if !cfg!(target_os = "linux") {
        return;
    }
    if std::env::var_os("LSC_REQUIRE_USERNS").is_none_or(|v| v != "1") {
        eprintln!(
            "skipped: needs user namespaces; PR hosts refuse them (LSC_REQUIRE_USERNS=1 runs it, off the PR hosts)"
        );
        return;
    }
    let dir = fresh("pidfile");
    let writer = built(&fresh("pidfile-writer"), &attach_source(), &[]);
    let reader = built(&fresh("pidfile-reader"), &pid_file_source(), &[]);
    // Outside: the pid file of a sleep of this test's own.
    let mut outer = sleeper();
    let outside = lines_with(&writer, &[&outer.id().to_string()]);
    assert_eq!(field(&outside, "attach"), "ok", "{outside:?}");
    let outer_pid = field(&outside, "pid").to_string();
    let outer_identity = field(&outside, "identity").to_string();
    // Inside: the inner sleep at the outer one's number, its pid file,
    // then the outer pid file read; the inner sleep lives until `done`.
    let script = r#"
writer="$1"; reader="$2"; pid="$3"; identity="$4"
echo $((pid - 1)) > /proc/sys/kernel/ns_last_pid
sleep 60 & a=$!
echo "inner=$a"
"$writer" "$a" > inner.tmp 2>&1
mv inner.tmp inner.txt
"$reader" "$pid" "$identity" | sed 's/^read=/inward=/'
if kill -0 "$a" 2>/dev/null; then echo innerAlive=yes; else echo innerAlive=no; fi
n=0
until [ -e done ] || [ "$n" -ge 600 ]; do sleep 0.1; n=$((n + 1)); done
kill "$a"
"#;
    let child = Command::new("unshare")
        .current_dir(&dir)
        .args(["--user", "--map-root-user", "--pid", "--fork", "--mount-proc", "/bin/sh", "-c", script, "sh"])
        .arg(&writer)
        .arg(&reader)
        .arg(&outer_pid)
        .arg(&outer_identity)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    while !dir.join("inner.txt").exists() && started.elapsed() < std::time::Duration::from_secs(20) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let inner: Vec<String> = std::fs::read_to_string(dir.join("inner.txt"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    let value = |lines: &[String], key: &str| -> Option<String> {
        let prefix = format!("{key}=");
        lines.iter().find_map(|line| line.strip_prefix(prefix.as_str()).map(str::to_string))
    };
    // Outward: the inner pid file read where its number names the outer
    // sleep.
    let outward: Vec<String> = match (value(&inner, "pid"), value(&inner, "identity")) {
        (Some(pid), Some(identity)) => Command::new(&reader)
            .args([pid, identity])
            .output()
            .map(|out| text(&out.stdout).lines().map(str::to_string).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let outer_alive = matches!(outer.try_wait(), Ok(None));
    std::fs::write(dir.join("done"), "").unwrap();
    let out = child.wait_with_output().unwrap();
    let _ = outer.kill();
    let _ = outer.wait();
    assert!(out.status.success(), "unshare: {}{}", text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&inner, "attach"), "ok", "{inner:?}");
    assert_eq!(field(&lines, "inner"), outer_pid, "the inner sleep missed the number: {lines:?}");
    assert_eq!(field(&inner, "pid"), outer_pid, "{inner:?}");
    assert_ne!(field(&inner, "identity"), outer_identity, "{inner:?}");
    assert_eq!(field(&outward, "read"), "notFound", "inside's pid file read outside: {outward:?}");
    assert!(outer_alive, "the outer sleep ended before the outward read");
    assert_eq!(field(&lines, "inward"), "notFound", "outside's pid file read inside: {lines:?}");
    assert_eq!(field(&lines, "innerAlive"), "yes", "{lines:?}");
}

/// A process that ended but is not reaped still reads, as a zombie
/// (`lsc doc processes`, item 13). The zombie is this test's own child,
/// killed and not yet waited for: the program's own children the runtime
/// reaps at their end, so they never read as zombies through a handle.
const ZOMBIE: &str = "fn main[proc.read, proc.inspect, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 1
  got <= proc.attach(pid, identity: null)
  if got is IoError:
    _ <= log.out(\"state=attach \" + got.message)
    return
  info <= proc.info(got)
  _ <= log.out(\"state=\" + (if info is IoError: \"error \" + info.message else: info.state))
  words <= proc.args(got)
  _ <= log.out(\"args=\" + (if words is IoError: \"error \" + words.message else: f'${words.length()}'))
  let mut h = got
  now h.close()
";

#[test]
fn a_zombie_still_reads_through_its_handle() {
    if !cfg!(target_os = "linux") || no_pidfs() {
        return;
    }
    let dir = fresh("zombie");
    let exe = built(&dir, ZOMBIE, &[]);
    let mut sleep = sleeper();
    let pid = sleep.id().to_string();
    sleep.kill().unwrap();
    // Until the kernel marks it a zombie.
    let stat = format!("/proc/{pid}/stat");
    for _ in 0..200 {
        let now = std::fs::read_to_string(&stat).unwrap_or_default();
        if now.rsplit(") ").next().is_some_and(|rest| rest.starts_with('Z')) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let out = lines_with(&exe, &[&pid]);
    sleep.wait().unwrap();
    assert_eq!(field(&out, "state"), "zombie", "{out:?}");
    // A zombie's arguments are none (`proc.args`).
    assert_eq!(field(&out, "args"), "0", "{out:?}");
}

/// Part 3's reaper race (the design's second test): `proc.attach(p)` of a
/// child that ends while the attach is between its check and its
/// pidfd_open. The runtime's test hook (runtime/processes.lsc,
/// `attachTestPause`), only in a build with the test-only
/// `--test-clock-hook` and only with LSC_TEST_ATTACH_PAUSE set, kills the
/// child there, waits for its zombie and pauses 500 ms under the
/// reaper's lock, and ends the program with status 97 if the open then
/// misses (the reaper took the child: without the lock, mutant 10).
fn race_source() -> String {
    format!(
        "{SHOWN}
fn main[proc, log]():
  child <= proc.start(\"/bin/sleep\", args: [\"30\"])
  if child is IoError:
    _ <= log.out(\"start=\" + shown(child))
    return
  got <= proc.attach(child)
  if got is IoError:
    _ <= log.out(\"attach=\" + shown(got))
  else:
    let mut h = got
    _ <= log.out(\"attach=ok\")
    _ <= log.out(\"same=\" + (if h.pid == child.pid: \"yes\" else: \"no\"))
    ended <= h.wait(timeout_ms: 300)
    _ <= log.out(\"ended=\" + (if ended is IoError: shown(ended) else: \"yes\"))
    now h.close()
  now child.kill(force: true)
  _ <= child.wait()
"
    )
}

/// `race_source()` built into `dir`, with `--dev` and, when `hooked`,
/// the test-only `--test-clock-hook`; then run with
/// LSC_TEST_ATTACH_PAUSE=1: its exit status, its lines and how long it
/// took.
fn race_run(dir: &Path, hooked: bool) -> (std::process::ExitStatus, Vec<String>, std::time::Duration) {
    std::fs::write(dir.join("main.lsc"), race_source()).unwrap();
    let exe = dir.join("main");
    let mut args = vec!["build", "--dev"];
    if hooked {
        args.push("--test-clock-hook");
    }
    args.extend(["main.lsc", "-o", exe.to_str().unwrap()]);
    let built = lsc(dir, &args);
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let start = std::time::Instant::now();
    let out = Command::new(&exe).env("LSC_TEST_ATTACH_PAUSE", "1").output().unwrap();
    let took = start.elapsed();
    let lines = text(&out.stdout).lines().map(str::to_string).collect();
    (out.status, lines, took)
}

#[test]
fn an_attach_holds_the_reaper_off_a_child_that_ends_meanwhile() {
    if !cfg!(target_os = "linux") || no_pidfs() {
        return;
    }
    let dir = fresh("race");
    let (status, out, took) = race_run(&dir, true);
    // 97: the open missed the child, which the reaper took in the pause.
    assert!(status.success(), "{status:?}: {out:?}");
    // The hook ran: its pause is 500 ms.
    assert!(took >= std::time::Duration::from_millis(500), "{took:?}: {out:?}");
    // The open reached the zombie, so the handle names the child. Once the
    // lock is free the reaper may reap it before the identity is read, and
    // then attach is `NotFoundError`, never another process's handle.
    let attach = field(&out, "attach");
    assert!(attach == "ok" || attach == "notFound", "{out:?}");
    if attach == "ok" {
        assert_eq!(field(&out, "same"), "yes", "{out:?}");
        // Its exit, from before the identity, is the handle's: the wait
        // ends at once, not at its timeout.
        assert_eq!(field(&out, "ended"), "yes", "{out:?}");
    }
}

#[test]
fn a_plain_build_ignores_the_attach_pause() {
    if !cfg!(target_os = "linux") || no_pidfs() {
        return;
    }
    let dir = fresh("plain-race");
    let (status, out, _) = race_run(&dir, false);
    assert!(status.success(), "{status:?}: {out:?}");
    // No hook: the child lives on, so the handle's wait times out.
    assert_eq!(field(&out, "attach"), "ok", "{out:?}");
    assert_eq!(field(&out, "same"), "yes", "{out:?}");
    assert_eq!(field(&out, "ended"), "timedOut", "{out:?}");
}

/// The reaper's two later moments, each pinned by the runtime's reaper-timing hook (io.lsc
/// `heldTestReap`, only under `--test-clock-hook`), which kills the held
/// child through its pidfd and waits until the reaper has reaped it:
/// with LSC_TEST_ATTACH_REAP=1, once the lock is free and before step
/// 5's liveness check, attach is `NotFoundError`; with 2, after that
/// check, attach gives the handle, its read is `NotFoundError` and its
/// wait ends at once. Never another process's facts.
fn reap_source() -> String {
    format!(
        "{SHOWN}
fn main[proc, log]():
  child <= proc.start(\"/bin/sleep\", args: [\"30\"])
  if child is IoError:
    _ <= log.out(\"start=\" + shown(child))
    return
  got <= proc.attach(child)
  if got is IoError:
    _ <= log.out(\"attach=\" + shown(got))
  else:
    let mut h = got
    _ <= log.out(\"attach=ok\")
    info <= proc.info(h)
    _ <= log.out(\"read=\" + (if info is IoError: shown(info) else: \"ok\"))
    ended <= h.wait(timeout_ms: 2000)
    _ <= log.out(\"ended=\" + (if ended is IoError: shown(ended) else: \"yes\"))
    now h.close()
  now child.kill(force: true)
  status <= child.wait()
  _ <= log.out(\"status=\" + (if status is IoError: shown(status) else: \"ok\"))
"
    )
}

#[test]
fn a_child_reaped_after_the_lock_is_free_is_never_held_alive() {
    if !cfg!(target_os = "linux") || no_pidfs() {
        return;
    }
    let dir = fresh("reap-late");
    std::fs::write(dir.join("main.lsc"), reap_source()).unwrap();
    let hooked = dir.join("hooked");
    let plain = dir.join("plain");
    for (exe, extra) in [(&hooked, Some("--test-clock-hook")), (&plain, None)] {
        let mut args = vec!["build", "--dev"];
        args.extend(extra);
        args.extend(["main.lsc", "-o", exe.to_str().unwrap()]);
        let built = lsc(&dir, &args);
        assert!(built.status.success(), "build: {}", text(&built.stderr));
    }
    let run = |exe: &Path, when: &str| -> Vec<String> {
        let out = Command::new(exe).env("LSC_TEST_ATTACH_REAP", when).output().unwrap();
        assert!(out.status.success(), "{when}: {}{}", text(&out.stdout), text(&out.stderr));
        text(&out.stdout).lines().map(str::to_string).collect()
    };
    // Reaped before step 5: no handle.
    let out = run(&hooked, "1");
    assert_eq!(field(&out, "attach"), "notFound", "{out:?}");
    assert_eq!(field(&out, "status"), "ok", "{out:?}");
    // Reaped after step 5: the handle, whose read is `NotFoundError` and
    // whose wait ends at once.
    let out = run(&hooked, "2");
    assert_eq!(field(&out, "attach"), "ok", "{out:?}");
    assert_eq!(field(&out, "read"), "notFound", "{out:?}");
    assert_eq!(field(&out, "ended"), "yes", "{out:?}");
    assert_eq!(field(&out, "status"), "ok", "{out:?}");
    // A plain build ignores the variable: the child lives through the
    // read, and the wait times out.
    let out = run(&plain, "2");
    assert_eq!(field(&out, "attach"), "ok", "{out:?}");
    assert_eq!(field(&out, "read"), "ok", "{out:?}");
    assert_eq!(field(&out, "ended"), "timedOut", "{out:?}");
}

/// A process reaped during a read or a narrowed send
/// through a handle, whose pid another user's process may then hold, is
/// `NotFoundError`, never the error that pid's read gives. The runtime's
/// hooks, only under `--test-clock-hook`, with LSC_TEST_ATTACH_REAP
/// holding 3 (io.lsc `heldTestReadRace`): a read of one process by pid,
/// the read between a handle's two liveness checks, kills the held child,
/// waits until the reaper has reaped it and is refused as EACCES, as
/// another user's process at the pid would refuse it; with 4
/// (`heldTestReap`), a `proc.signal.user(name)` send kills and reaps the
/// held child before its check of the process's user, and that check then
/// answers as another user's process at the pid would. The first argument
/// names the call: `info`, `args`, `cwd` or `files` through a child's
/// handle, `pid` for the pid form's attach, `send` for the narrowed send.
fn read_race_source() -> String {
    format!(
        "{SHOWN}
fn signalWith[proc.signal, log](h: proc.Handle):
  sent = proc.sendSignal(h, \"term\")
  _ <= log.out(\"read=\" + (if sent is IoError: shown(sent) else: \"ok\"))

fn main[proc, env, log, args]():
  mode = args.list().get(0) ?: \"\"
  name = env.userName() ?: \"\"
  child <= proc.start(\"/bin/sleep\", args: [\"30\"])
  if child is IoError:
    _ <= log.out(\"start=\" + shown(child))
    return
  if mode == \"pid\":
    held <= proc.attach(child.pid, identity: null)
    if held is IoError:
      _ <= log.out(\"read=\" + shown(held))
    else:
      let mut k = held
      _ <= log.out(\"read=ok\")
      now k.close()
  else:
    got <= proc.attach(child)
    if got is IoError:
      _ <= log.out(\"attach=\" + shown(got))
    else:
      let mut h = got
      _ <= log.out(\"attach=ok\")
      if mode == \"info\":
        info <= proc.info(h)
        _ <= log.out(\"read=\" + (if info is IoError: shown(info) else: \"ok\"))
      elif mode == \"args\":
        words <= proc.args(h)
        _ <= log.out(\"read=\" + (if words is IoError: shown(words) else: \"ok\"))
      elif mode == \"cwd\":
        folder <= proc.cwd(h)
        _ <= log.out(\"read=\" + (if folder is IoError: shown(folder) else: \"ok\"))
      elif mode == \"files\":
        fds <= proc.files(h)
        _ <= log.out(\"read=\" + (if fds is IoError: shown(fds) else: \"ok\"))
      elif mode == \"send\" and name != \"\":
        await signalWith[proc.signal.user(name), log](h)
      now h.close()
  now child.kill(force: true)
  status <= child.wait()
  _ <= log.out(\"status=\" + (if status is IoError: shown(status) else: \"ok\"))
"
    )
}

#[test]
fn a_process_reaped_during_a_read_or_send_is_not_found() {
    if !cfg!(target_os = "linux") || no_pidfs() {
        return;
    }
    let dir = fresh("read-race");
    std::fs::write(dir.join("main.lsc"), read_race_source()).unwrap();
    let hooked = dir.join("hooked");
    let plain = dir.join("plain");
    for (exe, extra) in [(&hooked, Some("--test-clock-hook")), (&plain, None)] {
        let mut args = vec!["build", "--dev"];
        args.extend(extra);
        args.extend(["main.lsc", "-o", exe.to_str().unwrap()]);
        let built = lsc(&dir, &args);
        assert!(built.status.success(), "build: {}", text(&built.stderr));
    }
    let run = |exe: &Path, when: &str, mode: &str| -> Vec<String> {
        let out = Command::new(exe).arg(mode).env("LSC_TEST_ATTACH_REAP", when).output().unwrap();
        assert!(out.status.success(), "{when} {mode}: {}{}", text(&out.stdout), text(&out.stderr));
        text(&out.stdout).lines().map(str::to_string).collect()
    };
    // Reaped during the read, each read through a child's handle and the
    // pid form's attach: `NotFoundError`, never the refusal.
    for mode in ["info", "args", "cwd", "files", "pid"] {
        let out = run(&hooked, "3", mode);
        assert_eq!(field(&out, "read"), "notFound", "{mode}: {out:?}");
        assert_eq!(field(&out, "status"), "ok", "{mode}: {out:?}");
    }
    // Reaped before the narrowed send's check of its user: `NotFoundError`.
    let out = run(&hooked, "4", "send");
    assert_eq!(field(&out, "attach"), "ok", "{out:?}");
    assert_eq!(field(&out, "read"), "notFound", "{out:?}");
    // A plain build ignores the variable: each read and the send succeed.
    for mode in ["info", "args", "cwd", "files", "pid"] {
        let out = run(&plain, "3", mode);
        assert_eq!(field(&out, "read"), "ok", "{mode}: {out:?}");
    }
    let out = run(&plain, "4", "send");
    assert_eq!(field(&out, "read"), "ok", "{out:?}");
}

/// A handle's wait takes its deadline labeled, and its close changes the
/// handle, so it is written `now h.close()`, as a Stream's and a
/// channel's.
#[test]
fn a_handles_wait_takes_its_label_and_its_close_takes_now() {
    let dir = fresh("handle-forms");
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn main[proc.read, log]():
  got <= proc.attach(1, identity: null)
  if got is IoError: return
  ended <= got.wait(100)
  if ended is IoError: _ <= log.out(ended.message)
",
        "`wait` takes its deadline with the `timeout_ms:` label",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn main[proc.read]():
  got <= proc.attach(1, identity: null)
  if got is IoError: return
  let mut h = got
  h.close()
",
        "`close` changes `h`; write `now h.close(...)`",
    );
    // Both written as they should be: the check passes.
    std::fs::write(
        dir.join("main.lsc"),
        "fn main[proc.read, log]():
  got <= proc.attach(1, identity: null)
  if got is IoError: return
  let mut h = got
  ended <= h.wait(timeout_ms: 100)
  if ended is IoError: _ <= log.out(ended.message)
  now h.close()
",
    )
    .unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
}

/// A `proc.Handle(...)` literal alone, with no annotation or call that
/// names the type, still loads the hidden `grants` module that holds it,
/// so the program checks.
#[test]
fn a_handle_literal_alone_finds_its_type() {
    let dir = fresh("handle-literal");
    std::fs::write(
        dir.join("main.lsc"),
        "fn held(s: Stream) -> int:
  h = proc.Handle(pid: 1, identity: \"x\", held: s)
  h.pid

fn main():
  pass
",
    )
    .unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(out.status.success(), "check: {}{}", text(&out.stdout), text(&out.stderr));
}

/// The same-tick case: a
/// stranger at the held pid that also starts in the old process's clock
/// tick (field 22 of /proc/<pid>/stat, the same), which an identity made
/// of the pid and the start time could not tell apart. The identity is
/// pidfs's inode, so the old identity still attaches to nothing. A try
/// runs `sleep 60` (A), reads A's identity with this program, kills and
/// reaps A and starts a stranger at A's pid (`ns_last_pid`); only a try
/// whose stranger has A's pid and A's start tick counts, up to 200
/// tries. Needs user namespaces, as the test before it.
const IDENTIFIED: &str = "fn shown(e: IoError) -> str:
  if e is NotFoundError: return \"notFound\"
  \"error: \" + e.message

fn main[proc.read, log, args]():
  words = args.list()
  pid = int.parse(words.get(0) ?: \"\") catch 1
  got <= proc.attach(pid, identity: words.get(1))
  if got is IoError:
    _ <= log.out(\"again=\" + shown(got))
    return
  let mut h = got
  _ <= log.out(\"identity=\" + h.identity)
  now h.close()
";

#[test]
fn a_stranger_in_the_same_clock_tick_has_another_identity() {
    if !cfg!(target_os = "linux") {
        return;
    }
    if std::env::var_os("LSC_REQUIRE_USERNS").is_none_or(|v| v != "1") {
        eprintln!(
            "skipped: needs user namespaces; PR hosts refuse them (LSC_REQUIRE_USERNS=1 runs it, off the PR hosts)"
        );
        return;
    }
    let dir = fresh("same-tick");
    let exe = built(&dir, IDENTIFIED, &[]);
    let script = r#"
exe="$1"
i=0
while [ "$i" -lt 200 ]; do
  i=$((i + 1))
  sleep 60 & a=$!
  ta=$(cut -d' ' -f22 "/proc/$a/stat")
  id=$("$exe" "$a" | sed -n 's/^identity=//p')
  kill -9 "$a"
  wait "$a" 2>/dev/null
  echo $((a - 1)) > /proc/sys/kernel/ns_last_pid
  sleep 61 & s=$!
  ts=$(cut -d' ' -f22 "/proc/$s/stat")
  if [ -n "$id" ] && [ "$s" = "$a" ] && [ "$ts" = "$ta" ]; then
    echo "tries=$i"
    echo "sameTick=yes"
    "$exe" "$s" "$id"
    if kill -0 "$s" 2>/dev/null; then echo strangerAlive=yes; else echo strangerAlive=no; fi
    kill "$s"
    wait "$s" 2>/dev/null
    exit 0
  fi
  kill "$s"
  wait "$s" 2>/dev/null
done
echo "sameTick=no"
"#;
    let out = Command::new("unshare")
        .current_dir(&dir)
        .args(["--user", "--map-root-user", "--pid", "--fork", "--mount-proc", "/bin/sh", "-c", script, "sh"])
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "unshare: {}{}", text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&lines, "sameTick"), "yes", "no try put a stranger in the old tick: {lines:?}");
    assert_eq!(field(&lines, "again"), "notFound", "{lines:?}");
    assert_eq!(field(&lines, "strangerAlive"), "yes", "{lines:?}");
}

/// A user ID past 2^31 is an account's like any other:
/// in a user namespace that maps this account as 3000000000, with an
/// /etc/passwd that names 3000000000 `lsc-big-uid`, the program's own
/// child runs as that ID, and `proc.signal.user("lsc-big-uid")` signals
/// it. A parse that stops at 2^31 refuses the status line. The test
/// supplies a passwd entry for UID 3000000000; environment variables do
/// not establish the account name: an outer
/// user and mount namespace, as root there, bind-mounts the test's
/// passwd file over /etc/passwd, and an inner user namespace maps that
/// root as 3000000000 and runs the program. Needs user namespaces, as
/// the tests before it.
#[test]
fn a_user_id_past_2_31_passes_its_own_signal_narrowing() {
    if !cfg!(target_os = "linux") {
        return;
    }
    if std::env::var_os("LSC_REQUIRE_USERNS").is_none_or(|v| v != "1") {
        eprintln!(
            "skipped: needs user namespaces; PR hosts refuse them (LSC_REQUIRE_USERNS=1 runs it, off the PR hosts)"
        );
        return;
    }
    let dir = fresh("big-uid");
    let exe = built(&dir, &narrowed_source(), &[]);
    let passwd = dir.join("passwd");
    std::fs::write(&passwd, "lsc-big-uid:x:3000000000:3000000000::/:/bin/sh\n").unwrap();
    let inner = "mount --bind \"$1\" /etc/passwd && exec unshare --user --map-user=3000000000 --map-group=3000000000 \"$2\"";
    let out = Command::new("unshare")
        .current_dir(&dir)
        .args(["--user", "--map-root-user", "--mount", "/bin/sh", "-c", inner, "sh"])
        .arg(&passwd)
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "unshare: {}{}", text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&lines, "user"), "lsc-big-uid", "{lines:?}");
    assert_eq!(field(&lines, "attach"), "ok", "{lines:?}");
    assert_eq!(field(&lines, "readMine"), "ok", "{lines:?}");
    assert_eq!(field(&lines, "mine"), "ok", "{lines:?}");
}

/// Part 9: a /proc file of the program's own that is
/// missing, as /proc mounted with `subset=pid` hides /proc/sys, says so
/// (`OtherIoError`), and is never the `NotFoundError` of a process that
/// has ended, which a supervisor would take for a job that is gone. The
/// runtime's test hook (runtime/io.lsc, `heldTestMissing`), only in a
/// build with the test-only `--test-clock-hook`, fails the read that
/// LSC_TEST_ATTACH_MISSING's digit names as ENOENT would: 1
/// /proc/self/status, 2 the pidfd's fdinfo at attach, 3 boot_id at
/// attach, 4 overflowuid (`proc.signal.user`'s), 5 the fdinfo at a read's
/// liveness check, 6 boot_id at a read's identity check, 7 the fdinfo at
/// a send's liveness check, 8 the procfs check of /proc
/// after a missing status file. The variable may hold several digits.
/// A missing status file on a procfs is the namespace refusal
/// (`UnsupportedError`), not a missing file. The pid form's attach makes
/// a read's two checks itself; the child form makes neither, so its read
/// shows 5 and 6.
fn missing_source() -> String {
    format!(
        "{SHOWN}
fn signalWith[proc.signal, log](label: str, h: proc.Handle):
  sent = proc.sendSignal(h, \"term\")
  _ <= log.out(label + \"=\" + (if sent is IoError: shown(sent) else: \"ok\"))

fn viaChild[proc.read, log](child: Process):
  kid <= proc.attach(child)
  if kid is IoError:
    _ <= log.out(\"child=\" + shown(kid))
    return
  let mut k = kid
  _ <= log.out(\"child=ok\")
  info <= proc.info(k)
  _ <= log.out(\"childRead=\" + (if info is IoError: shown(info) else: \"ok\"))
  now k.close()

fn main[proc, env, log]():
  name = env.userName() ?: \"\"
  _ <= log.out(\"user=\" + name)
  child <= proc.start(\"/bin/sleep\", args: [\"30\"])
  if child is IoError: return
  await viaChild[proc.read, log](child)
  got <= proc.attach(child.pid, identity: null)
  if got is IoError:
    _ <= log.out(\"attach=\" + shown(got))
    now child.kill(force: true)
    _ <= child.wait()
    return
  let mut h = got
  _ <= log.out(\"attach=ok\")
  info <= proc.info(h)
  _ <= log.out(\"read=\" + (if info is IoError: shown(info) else: \"ok\"))
  if name != \"\":
    await signalWith[proc.signal.user(name), log](\"mine\", h)
  await signalWith[proc.signal, log](\"whole\", h)
  now child.kill(force: true)
  _ <= child.wait()
  now h.close()
"
    )
}

#[test]
fn a_missing_proc_file_is_no_ended_process() {
    if !cfg!(target_os = "linux") || no_pidfs() {
        return;
    }
    let dir = fresh("missing");
    std::fs::write(dir.join("main.lsc"), missing_source()).unwrap();
    let hooked = dir.join("hooked");
    let plain = dir.join("plain");
    for (exe, extra) in [(&hooked, Some("--test-clock-hook")), (&plain, None)] {
        let mut args = vec!["build", "--dev"];
        args.extend(extra);
        args.extend(["main.lsc", "-o", exe.to_str().unwrap()]);
        let built = lsc(&dir, &args);
        assert!(built.status.success(), "build: {}", text(&built.stderr));
    }
    let run = |exe: &Path, which: &str| -> Vec<String> {
        let out = Command::new(exe).env("LSC_TEST_ATTACH_MISSING", which).output().unwrap();
        assert!(out.status.success(), "{which}: {}{}", text(&out.stdout), text(&out.stderr));
        text(&out.stdout).lines().map(str::to_string).collect()
    };
    let missing = "error: a /proc file that proc.attach reads is missing";
    // A missing /proc/self/status on a procfs is a /proc of an inner PID
    // namespace, where this process has no pid: the namespace refusal.
    // With no procfs at /proc (digit 8 makes the procfs
    // check say no) it is a missing file.
    let out = run(&hooked, "1");
    assert_eq!(field(&out, "child"), "unsupported", "{out:?}");
    assert_eq!(field(&out, "attach"), "unsupported", "{out:?}");
    let out = run(&hooked, "18");
    assert_eq!(field(&out, "child"), missing, "{out:?}");
    assert_eq!(field(&out, "attach"), missing, "{out:?}");
    // Digit 8 alone changes nothing: the procfs check runs only for a
    // missing status file.
    let out = run(&hooked, "8");
    assert_eq!(field(&out, "child"), "ok", "{out:?}");
    assert_eq!(field(&out, "attach"), "ok", "{out:?}");
    for which in ["2", "3"] {
        let out = run(&hooked, which);
        assert_eq!(field(&out, "child"), missing, "{which}: {out:?}");
        assert_eq!(field(&out, "attach"), missing, "{which}: {out:?}");
    }
    // A read's liveness check (`heldAliveCall`) and identity check
    // (`heldFacts`) are the pid form's own second check too, so its
    // attach meets them first; the child form's read meets them.
    for which in ["5", "6"] {
        let out = run(&hooked, which);
        assert_eq!(field(&out, "child"), "ok", "{which}: {out:?}");
        assert_eq!(field(&out, "childRead"), missing, "{which}: {out:?}");
        assert_eq!(field(&out, "attach"), missing, "{which}: {out:?}");
    }
    let named = |out: &[String]| {
        let has = !field(out, "user").is_empty();
        if !has {
            eprintln!("skipped the `proc.signal.user` send: this account has no name");
        }
        has
    };
    let out = run(&hooked, "4");
    assert_eq!(field(&out, "child"), "ok", "{out:?}");
    assert_eq!(field(&out, "childRead"), "ok", "{out:?}");
    assert_eq!(field(&out, "attach"), "ok", "{out:?}");
    assert_eq!(field(&out, "read"), "ok", "{out:?}");
    if named(&out) {
        assert_eq!(field(&out, "mine"), missing, "{out:?}");
    }
    assert_eq!(field(&out, "whole"), "ok", "{out:?}");
    // A send's liveness check (`signalHeldCall`), narrowed or not.
    let out = run(&hooked, "7");
    assert_eq!(field(&out, "attach"), "ok", "{out:?}");
    assert_eq!(field(&out, "read"), "ok", "{out:?}");
    if named(&out) {
        assert_eq!(field(&out, "mine"), missing, "{out:?}");
    }
    assert_eq!(field(&out, "whole"), missing, "{out:?}");
    // A plain build ignores the variable.
    for which in ["1", "6", "7"] {
        let out = run(&plain, which);
        assert_eq!(field(&out, "child"), "ok", "{which}: {out:?}");
        assert_eq!(field(&out, "childRead"), "ok", "{which}: {out:?}");
        assert_eq!(field(&out, "attach"), "ok", "{which}: {out:?}");
        assert_eq!(field(&out, "read"), "ok", "{which}: {out:?}");
        let whole = field(&out, "whole");
        if named(&out) {
            // The process ended at "mine": the background reaper may
            // already have reaped it, so the second send may succeed on
            // the zombie or be NotFoundError.
            assert_eq!(field(&out, "mine"), "ok", "{which}: {out:?}");
            assert!(whole == "ok" || whole == "notFound", "{which}: {out:?}");
        } else {
            assert_eq!(whole, "ok", "{which}: {out:?}");
        }
    }
}
