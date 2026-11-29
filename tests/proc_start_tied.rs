//! `proc.start(..., tied: true)`: the child is tied to this program's
//! life. On Linux the child sets PR_SET_PDEATHSIG to SIGKILL before it
//! executes, so when the program that started it ends, however it ends,
//! SIGKILL included, the kernel ends the child too. Asked for by a
//! review: a supervisor that SIGKILLs `lsc run`'s pid
//! left the program running (measured on a PR build host, Nov 16 2026, on the
//! native cached, cache-off and `--target node` paths alike). `lsc run`
//! takes the label up once a release that has it builds the compiler.
//!
//! 1. A parent with a `tied: true` child, a `tied: true` child beside
//!    `nice: 19`, and an untied child is SIGKILLed: each adopted tied
//!    child must end by SIGKILL, verified through waitid(P_PIDFD), while
//!    the untied child runs on.
//! 2. A parent that returns from `main` with a tied child still running
//!    takes the child with it, as its end is an end too.
//! 3. When `main` returns, a tied child with `p.stopOnExit()` gets the
//!    cleanup's SIGTERM before the tie fires.
//! 4. Eight tied starts from concurrent tasks each get a child of their
//!    own (distinct pids), and each ends by SIGKILL with the parent.
//! 5. The checker: `tied:` takes a bool, with its help; a misnamed label
//!    (`pdeathsig:`) says to write `tied:`; node refuses `tied: true` by
//!    name and takes `tied: false`.
//! 6. macOS arm64 builds it on any host; on macOS itself the start
//!    refuses `tied: true` with an `UnsupportedError` and starts nothing
//!    (macOS has no PR_SET_PDEATHSIG).
//! 7. A tied start holds no descriptor of its own: it succeeds at the
//!    lowest open-file limit an untied start does (the tie thread and its starts meet on
//!    futex words, with no pipe to fail, close or end).
//! 8. A tied start whose tie thread can't be made (RLIMIT_NPROC set to
//!    0 on the running program, after its startup) fails naming `tied:`
//!    and the thread, and a tied start after the limit is raised again
//!    succeeds. Whether the kernel exempts the program from the limit (host
//!    root, or a capability that survives exec) is decided by the ignored
//!    helper test `rlimit_nproc_probe_helper`, which item 8 runs from a fresh
//!    copy of this binary (`nproc_probe_copy`), written with mode 0755 into
//!    the folder item 8 builds its program in; where it is exempt, a `started`
//!    result passes without the failure message being checked. Why a copy: see
//!    item 8's doc comment.
//! 9. `tied:` with `confine:`: confined tied and untied children each
//!    install a seccomp filter in addition to those inherited from their
//!    parent; the tied one ends by SIGKILL with its
//!    SIGKILLed parent, and the untied one runs on
//!    (`tied:` with `contain:` is in tests/proc_contain.rs).
//! 10. Between starts the tie thread sleeps: an idle program with a tie
//!     thread uses under a quarter of a second of CPU over 2 s.
//! 11. Item 3 with `confine:`: a confined tied child is tied to the tie
//!     thread, so `stopOnExit`'s SIGTERM still reaches it first.
//!
//! Signals: children eligible for fixture adoption carry an environment
//! mark unique to their run and label; the stopOnExit test disables
//! adoption. The fixture accepts only pidfds whose identity was
//! established while the reported child was still unreaped: the mark
//! is read once the pidfd is open, and the process is shown unreaped
//! after that read, so the read was of the pinned process
//! (`reaper::Pidfd::open`). Subsequent signals and waits use that
//! descriptor. A pid it cannot pin is not signalled at all. Never by a
//! pattern.
#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
#[path = "support/seccomp_filter.rs"]
mod seccomp_filter;
#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_start_tied")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built with `lsc build --dev` (and `extra` flags) into `dir`.
fn built(dir: &Path, source: &str, extra: &[&str]) -> Result<PathBuf, String> {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let mut args = vec!["build", "--dev"];
    args.extend_from_slice(extra);
    args.extend_from_slice(&[src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    let out = lsc(&args);
    if out.status.success() { Ok(exe) } else { Err(text(&out.stderr)) }
}

/// `lsc check` of `source` in `dir`, with `extra` flags.
fn checked(dir: &Path, source: &str, extra: &[&str]) -> Output {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let mut args = vec!["check"];
    args.extend_from_slice(extra);
    args.push(src.to_str().unwrap());
    lsc(&args)
}

// The test process is a child subreaper (PR_SET_CHILD_SUBREAPER): when
// a parent program ends, its children become this process's own, so
// `waitid` gives the exact signal that ended each one. Children
// admitted to Family.children pass the mark check; the directly spawned
// stray is owned separately through its Child handle (`Owned`). So the
// test signals and reaps each pinned child through its pidfd (`Pidfd`),
// and never another process, its runner's own children and the parent's
// other children included.
#[cfg(target_os = "linux")]
mod reaper {
    use std::os::raw::{c_int, c_long, c_ulong};
    use std::time::{Duration, Instant};

    unsafe extern "C" {
        // Same shape as tests/support/seccomp_filter.rs and
        // tests/cpu_limit/mod.rs (loaded through lsc_test_compiler's build
        // helpers): two shapes in one crate fail clashing_extern_declarations.
        fn prctl(option: i32, ...) -> i32;
        fn syscall(number: c_long, ...) -> c_long;
        fn close(fd: c_int) -> c_int;
    }

    const PR_SET_CHILD_SUBREAPER: c_int = 36;
    const SYS_PIDFD_OPEN: c_long = 434;
    const SYS_PIDFD_SEND_SIGNAL: c_long = 424;
    const SYS_WAITID: c_long = crate::syscall_numbers::waitid() as c_long;
    const P_PIDFD: c_long = 3;
    const NO_SIGNAL: c_long = 0;
    const WNOHANG: c_long = 1;
    const WEXITED: c_long = 4;
    const CLD_EXITED: i32 = 1;
    const ECHILD: i32 = 10;
    const ESRCH: i32 = 3;
    pub const SIGKILL: i32 = 9;

    /// Makes this process a child subreaper.
    pub fn become_subreaper() {
        // SAFETY: prctl with integer arguments only.
        let done = unsafe { prctl(PR_SET_CHILD_SUBREAPER, 1 as c_ulong) };
        assert_eq!(done, 0, "PR_SET_CHILD_SUBREAPER failed");
    }

    /// The parent pid in /proc/<pid>/stat, or None when it is gone.
    pub fn parent_of(pid: i32) -> Option<i32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let (_, rest) = stat.rsplit_once(") ")?;
        rest.split(' ').nth(1)?.parse().ok()
    }

    /// Waits up to `limit` for `pid` to become this process's child, as
    /// it does once its parent has ended; whether it did. It only reads.
    pub fn adopted_within(pid: i32, limit: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < limit {
            match parent_of(pid) {
                Some(parent) if parent == std::process::id() as i32 => return true,
                None => return false,
                _ => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        false
    }

    /// A process pinned by a pidfd: signals and waits through it reach
    /// that process alone, whatever its pid comes to name.
    #[derive(Debug)]
    pub struct Pidfd {
        fd: c_int,
        pub pid: i32,
    }

    impl Pidfd {
        /// The pidfd of `pid`, or None (fail closed) unless, once it is
        /// open, the environment of the process at `pid` holds `mark`
        /// (`NAME=value`) and the pinned process is still unreaped after
        /// that read, so the read was of the pinned process and not of one
        /// given its pid later. A process without the mark is never
        /// pinned, whoever its parent: a pid reaped and given to another,
        /// the runner's own child or a sibling under another label. A
        /// read without the mark, as a child's is in the moment its exec
        /// has woken its parent (its parent's environment until the exec
        /// swaps in the new image's memory, then empty until the new
        /// image's environment is set), is made again every 5 ms for up to
        /// 2 s while the pinned process is unreaped; one still without the
        /// mark then is refused.
        pub fn open(pid: i32, mark: &str) -> Option<Pidfd> {
            let pinned = Pidfd::of(pid)?;
            let start = Instant::now();
            loop {
                if marked(pid, mark) {
                    return if pinned.unreaped() { Some(pinned) } else { None };
                }
                if !pinned.unreaped() || start.elapsed() >= Duration::from_secs(2) {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        /// The pidfd of `pid` as it is now, unchecked; None when there is
        /// no such process.
        pub fn of(pid: i32) -> Option<Pidfd> {
            // SAFETY: pidfd_open with integer arguments only.
            let fd = unsafe { syscall(SYS_PIDFD_OPEN, pid as c_long, 0 as c_long) };
            if fd < 0 { None } else { Some(Pidfd { fd: fd as c_int, pid }) }
        }

        /// Whether the pinned process is not reaped yet (a zombie counts):
        /// pidfd_send_signal with no signal, which checks only that it can
        /// be reached.
        pub fn unreaped(&self) -> bool {
            // SAFETY: pidfd_send_signal with integer arguments and a null info.
            let sent = unsafe {
                syscall(SYS_PIDFD_SEND_SIGNAL, self.fd as c_long, NO_SIGNAL, 0 as c_long, 0 as c_long)
            };
            sent == 0
        }

        /// SIGKILL to the pinned process, checked; one that has ended
        /// already (ESRCH) is no failure.
        pub fn kill(&self) {
            // SAFETY: pidfd_send_signal with integer arguments and a null info.
            let sent = unsafe {
                syscall(SYS_PIDFD_SEND_SIGNAL, self.fd as c_long, SIGKILL as c_long, 0 as c_long, 0 as c_long)
            };
            let error = std::io::Error::last_os_error().raw_os_error();
            assert!(sent == 0 || error == Some(ESRCH), "pidfd_send_signal({}) failed: {error:?}", self.pid);
        }

        /// How the pinned process ended, once it has and is this
        /// process's child: the signal that ended it (`Err`) or its exit
        /// status (`Ok`), and it is reaped; None when that had not
        /// happened within `limit`.
        pub fn ended_within(&self, limit: Duration) -> Option<Result<i32, i32>> {
            let start = Instant::now();
            loop {
                let mut info = [0i32; 32];
                // SAFETY: waitid writes one 128-byte siginfo into `info`.
                let got = unsafe {
                    syscall(
                        SYS_WAITID,
                        P_PIDFD,
                        self.fd as c_long,
                        info.as_mut_ptr(),
                        WEXITED | WNOHANG,
                        0 as c_long,
                    )
                };
                if got == 0 && info[4] != 0 {
                    // si_code at byte 8, si_status at byte 24.
                    return Some(if info[2] == CLD_EXITED { Ok(info[6]) } else { Err(info[6]) });
                }
                if got != 0 {
                    // ECHILD can mean the process has not been adopted yet
                    // or has already been reaped.
                    let error = std::io::Error::last_os_error().raw_os_error();
                    assert_eq!(error, Some(ECHILD), "waitid on the pidfd of {} failed", self.pid);
                }
                if start.elapsed() >= limit {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    /// Whether the environment of the process at `pid` holds `mark`
    /// exactly; false when it reads empty or cannot be read (a zombie's
    /// is empty).
    fn marked(pid: i32, mark: &str) -> bool {
        match std::fs::read(format!("/proc/{pid}/environ")) {
            Ok(environ) => environ.split(|b| *b == 0).any(|entry| entry == mark.as_bytes()),
            Err(_) => false,
        }
    }

    impl Drop for Pidfd {
        fn drop(&mut self) {
            // SAFETY: the descriptor is this value's own.
            unsafe { close(self.fd) };
        }
    }
}

/// A parent program and the children it said it started, owned by the
/// test from the parent's start. Each child is pinned by a pidfd when it
/// is read (`reaper::Pidfd::open`), only when it carries its label's
/// mark: one that cannot be pinned, as one its parent program has
/// reaped already or a process that is not that child, is not the
/// family's, and a pid read twice is pinned once. Dropping the family,
/// on a failure too, kills the parent, then kills each pinned child
/// through its pidfd and reaps it once this process has adopted it. A
/// child leaves the family as soon as `reap` reaps it.
#[cfg(target_os = "linux")]
struct Family {
    parent: Child,
    children: Vec<reaper::Pidfd>,
}

#[cfg(target_os = "linux")]
impl Family {
    /// Whether `pid` is pinned in this family.
    fn owns(&self, pid: i32) -> bool {
        self.children.iter().any(|c| c.pid == pid)
    }

    /// How `pid`, pinned in this family, ended (`reaper::Pidfd::ended_within`);
    /// once it is reaped it leaves the family.
    fn reap(&mut self, pid: i32, limit: Duration) -> Option<Result<i32, i32>> {
        let at = self.children.iter().position(|c| c.pid == pid).expect("the child is pinned in the family");
        let ended = self.children[at].ended_within(limit);
        if ended.is_some() {
            self.children.remove(at);
        }
        ended
    }
}

#[cfg(target_os = "linux")]
impl Drop for Family {
    fn drop(&mut self) {
        let _ = self.parent.kill();
        let _ = self.parent.wait();
        for child in std::mem::take(&mut self.children) {
            child.kill();
            let _ = child.ended_within(Duration::from_secs(5));
        }
    }
}

/// A token unique to this test run, for the children's marks.
fn token() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    format!("{}-{stamp}-{n}", std::process::id())
}

/// The environment entry that marks the child under `label` in the run
/// `token`; a parent program gives it with `env:`.
fn mark(token: &str, label: &str) -> String {
    format!("LSC_TIED_TEST={token}-{label}")
}

/// A child the test spawns itself, killed and reaped when this is
/// dropped, on a failure too.
#[cfg(target_os = "linux")]
struct Owned(Child);

#[cfg(target_os = "linux")]
impl Drop for Owned {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The parent of items 1 and 2: three children that sleep 300 s, two
/// tied (one with `nice: 19` too) and one not, each with its label's mark
/// in run `token`, each pid on its own line, then "ready"; then it waits
/// for a line on its standard input (`start_family` sends one once it has
/// pinned the children), sleeps `rest_ms` and returns.
fn parent_program(rest_ms: u64, token: &str) -> String {
    format!(
        r#"
fn show[log](label: str, started: Process | IoError):
  if started is IoError:
    _ <= log.out(label + " failed: " + started.message)
    return
  _ <= log.out(f'${{label}} ${{started.pid}}')

fn main[proc, clock, log, stdio]():
  tied <= proc.start("/bin/sleep", args: ["300"], env: ["{tied}"], tied: true)
  await show("tied", tied)
  niced <= proc.start("/bin/sleep", args: ["300"], env: ["{niced}"], nice: 19, tied: true)
  await show("niced", niced)
  free <= proc.start("/bin/sleep", args: ["300"], env: ["{free}"], tied: false)
  await show("free", free)
  _ <= log.out("ready")
  _ <= stdio.input.read(max: 16)
  await clock.sleepMs({rest_ms})
"#,
        tied = mark(token, "tied"),
        niced = mark(token, "niced"),
        free = mark(token, "free"),
    )
}

/// Starts `program` and reads the pids of the children it names in
/// `labels`, up to "ready", within 60 s: the pids in `labels`' order (a
/// label read twice keeps its last). The `Family` owns the parent from
/// its start. With `adopt` false, the fixture records reported PIDs
/// without opening descriptors; otherwise it attempts to acquire each
/// child's descriptor, with the mark of its label in run `token`. It
/// starts reading only after `lag`. After "ready" it writes a line to
/// the parent's standard input, which a parent that waits for it (as
/// `parent_program`'s) takes as the go-ahead to go on to its end.
#[cfg(target_os = "linux")]
fn start_family(
    program: &Path,
    labels: &[&str],
    adopt: bool,
    token: &str,
    lag: Duration,
) -> (Family, Vec<i32>) {
    start_family_by(Command::new(program), labels, adopt, token, lag)
}

/// `start_family`, with the parent started by `command` (which may
/// carry, say, a `pre_exec` of its own).
#[cfg(target_os = "linux")]
fn start_family_by(
    mut command: Command,
    labels: &[&str],
    adopt: bool,
    token: &str,
    lag: Duration,
) -> (Family, Vec<i32>) {
    reaper::become_subreaper();
    let mut parent = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let out = parent.stdout.take().unwrap();
    let mut go = parent.stdin.take().unwrap();
    let mut family = Family { parent, children: Vec::new() };
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines() {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    std::thread::sleep(lag);
    let mut pids = vec![0; labels.len()];
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let line = match receive.recv_timeout(left) {
            Ok(Ok(line)) => line,
            other => panic!("the parent did not say \"ready\" within 60 s: {other:?}"),
        };
        if line == "ready" {
            break;
        }
        let Some((label, pid)) = line.split_once(' ') else { panic!("unexpected line {line:?}") };
        let Ok(pid) = pid.parse::<i32>() else { panic!("unexpected line {line:?}") };
        let Some(at) = labels.iter().position(|l| *l == label) else { panic!("unexpected line {line:?}") };
        pids[at] = pid;
        if adopt
            && !family.owns(pid)
            && let Some(pinned) = reaper::Pidfd::open(pid, &mark(token, label))
        {
            family.children.push(pinned);
        }
    }
    // A parent that has ended, or does not read, may refuse the line.
    let _ = std::io::Write::write_all(&mut go, b"go\n");
    drop(go);
    assert!(pids.iter().all(|p| *p > 0), "the parent did not start each child: {pids:?}");
    (family, pids)
}

/// Checks that each of `pids`, tied children of a parent program that has
/// ended, pinned in `family`, is adopted and ends by SIGKILL, reaping
/// each.
#[cfg(target_os = "linux")]
fn each_ends_by_sigkill(family: &mut Family, pids: &[i32]) {
    for &pid in pids {
        assert!(family.owns(pid), "the tied child {pid} could not be pinned");
        assert!(
            reaper::adopted_within(pid, Duration::from_secs(5)),
            "the tied child {pid} was reaped by another"
        );
        let ended = family.reap(pid, Duration::from_secs(5));
        assert_eq!(ended, Some(Err(reaper::SIGKILL)), "the tied child {pid} did not end by SIGKILL");
    }
}

/// Item 1: SIGKILL the parent; each adopted tied child must end by
/// SIGKILL, verified through waitid(P_PIDFD), while the untied child runs
/// on.
#[cfg(target_os = "linux")]
#[test]
fn a_tied_child_ends_when_its_parent_is_killed_and_an_untied_one_runs_on() {
    let dir = fresh("killed");
    let run = token();
    let program = built(&dir, &parent_program(300_000, &run), &[]).unwrap();
    let (mut family, pids) = start_family(&program, &["tied", "niced", "free"], true, &run, Duration::ZERO);
    let [tied, niced, free] = [pids[0], pids[1], pids[2]];
    family.parent.kill().unwrap();
    family.parent.wait().unwrap();
    each_ends_by_sigkill(&mut family, &[tied, niced]);
    assert!(reaper::adopted_within(free, Duration::from_secs(5)), "the untied child {free} is gone");
    assert_eq!(family.reap(free, Duration::from_millis(500)), None, "the untied child ended");
}

/// Item 2: the parent returns from `main`; each tied child ends by
/// SIGKILL once the parent has ended, the untied one runs on. The test
/// reads the parent's lines only after 500 ms, longer than the parent's
/// 200 ms rest, so this holds only because the parent waits for the
/// go-ahead the test sends once it has pinned the children.
#[cfg(target_os = "linux")]
#[test]
fn a_tied_child_ends_when_its_parent_returns() {
    let dir = fresh("returns");
    let run = token();
    let program = built(&dir, &parent_program(200, &run), &[]).unwrap();
    let lag = Duration::from_millis(500);
    let (mut family, pids) = start_family(&program, &["tied", "niced", "free"], true, &run, lag);
    let [tied, niced, free] = [pids[0], pids[1], pids[2]];
    let status = family.parent.wait().unwrap();
    assert!(status.success(), "the parent failed: {status:?}");
    each_ends_by_sigkill(&mut family, &[tied, niced]);
    assert!(reaper::adopted_within(free, Duration::from_secs(5)), "the untied child {free} is gone");
    assert_eq!(family.reap(free, Duration::from_millis(500)), None, "the untied child ended");
}

/// Item 3: a tied child with `p.stopOnExit()` gets the cleanup's SIGTERM
/// when the parent returns from `main`, before the tie's SIGKILL: its
/// TERM handler writes `marker`. The parent polls for `armed`, which the
/// child writes once its trap is set, with a nominal 30-second budget,
/// then returns; the test requires both `armed` and the TERM marker after
/// the parent exits. The handler runs when the shell's current
/// `sleep 0.05` ends, well within the cleanup's 1,000 ms.
/// The parent's cleanup reaps the child, so it is not the family's.
#[cfg(target_os = "linux")]
#[test]
fn stop_on_exit_reaches_a_tied_child_before_the_tie() {
    stop_on_exit_reaches("stop-on-exit", "", "");
}

/// Item 3's program (`stop_on_exit_reaches`), with `prelude` (lines of
/// `main` before the start) and `options` (more arguments of the start,
/// each after a comma). tests/proc_contain.rs's
/// `a_contained_tied_child_gets_stop_on_exit_first` runs its own copy of
/// this program (its `stop_on_exit_program`, which takes the two paths as
/// arguments) with `contain: true`, under its own cgroup harness; a
/// change to one belongs in the other.
#[cfg(target_os = "linux")]
fn stop_on_exit_program(marker: &Path, armed: &Path, prelude: &str, options: &str) -> String {
    format!(
        r#"
fn main[proc, clock, fs.read, log]():
{prelude}  started <= proc.start("/bin/sh", args: ["-c", "trap 'echo term > {marker}; exit 0' TERM; echo armed > {armed}; while :; do /bin/sleep 0.05; done"], stdout: "/dev/null", tied: true{options})
  if started is IoError:
    _ <= log.out("child failed: " + started.message)
    return
  _ = started.stopOnExit()
  let waited = 0
  while waited < 30000:
    there <= fs.exists("{armed}")
    if there is bool and there: break
    await clock.sleepMs(20)
    now waited = waited + 20
  _ <= log.out(f'child ${{started.pid}}')
  _ <= log.out("ready")
"#,
        marker = marker.display(),
        armed = armed.display()
    )
}

/// Item 3's check, in a fresh folder named `name`.
#[cfg(target_os = "linux")]
fn stop_on_exit_reaches(name: &str, prelude: &str, options: &str) {
    let dir = fresh(name);
    let marker = dir.join("marker");
    let armed = dir.join("armed");
    let program = built(&dir, &stop_on_exit_program(&marker, &armed, prelude, options), &[]).unwrap();
    let (mut family, _) = start_family(&program, &["child"], false, &token(), Duration::ZERO);
    let status = family.parent.wait().unwrap();
    assert!(status.success(), "the parent failed: {status:?}");
    assert!(armed.exists(), "the child never set its trap");
    let said = std::fs::read_to_string(&marker).unwrap_or_default();
    assert_eq!(said.trim(), "term", "the tied child's TERM handler did not run before the tie");
}

/// Item 11: item 3 with `confine:`.
/// Only a child tied to the tie thread outlives `main`'s return long
/// enough for `stopOnExit`'s SIGTERM; one tied to the thread that called
/// `proc.start` (a worker) is SIGKILLed first. Item 9's SIGKILL of the
/// whole program can't tell the two apart; this can, so a confined tied
/// start that left the tie thread fails here.
#[cfg(target_os = "linux")]
#[test]
fn stop_on_exit_reaches_a_confined_tied_child_before_the_tie() {
    let prelude = r#"  grants = proc.grantsOf(["fs", "proc"], best_effort: true)
  if grants is IoError:
    _ <= log.out("grants failed: " + grants.message)
    return
"#;
    stop_on_exit_reaches("stop-on-exit-confined", prelude, ", confine: grants");
}

/// Item 4: eight tied starts from concurrent tasks, each through the one
/// tie thread, get eight distinct children, and each ends by SIGKILL
/// when the parent is SIGKILLed.
#[cfg(target_os = "linux")]
#[test]
fn concurrent_tied_starts_each_get_their_own_child() {
    let dir = fresh("concurrent");
    let run = token();
    let source = r#"
fn startOne[proc, log](label: str):
  started <= proc.start("/bin/sleep", args: ["300"], env: ["LSC_TIED_TEST=@RUN@-" + label], tied: true)
  if started is IoError:
    _ <= log.out(label + " failed: " + started.message)
    return
  _ <= log.out(f'${label} ${started.pid}')

fn main[proc, clock, log, task]():
  tasks.all:
    task startOne("a")
    task startOne("b")
    task startOne("c")
    task startOne("d")
    task startOne("e")
    task startOne("f")
    task startOne("g")
    task startOne("h")
  _ <= log.out("ready")
  await clock.sleepMs(300000)
"#
    .replace("@RUN@", &run);
    let program = built(&dir, &source, &[]).unwrap();
    let labels = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let (mut family, pids) = start_family(&program, &labels, true, &run, Duration::ZERO);
    let mut distinct = pids.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), pids.len(), "two tied starts gave one pid: {pids:?}");
    family.parent.kill().unwrap();
    family.parent.wait().unwrap();
    each_ends_by_sigkill(&mut family, &pids);
}

#[test]
fn the_checker_takes_a_bool_names_the_label_and_node_refuses_it() {
    let dir = fresh("checker");
    let wrong = checked(
        &dir,
        "fn main[proc]():\n  p <= proc.start(\"/bin/true\", args: [], tied: 1)\n  if p is Process: _ <= p.wait()\n",
        &[],
    );
    let said = text(&wrong.stderr);
    assert!(!wrong.status.success(), "tied: 1 compiled");
    assert!(said.contains("`tied:` takes a bool"), "{said}");

    let misnamed = checked(
        &dir,
        "fn main[proc]():\n  p <= proc.start(\"/bin/true\", args: [], pdeathsig: true)\n  if p is Process: _ <= p.wait()\n",
        &[],
    );
    let said = text(&misnamed.stderr);
    assert!(!misnamed.status.success(), "pdeathsig: compiled");
    assert!(said.contains("write `tied: true`"), "{said}");

    let refused = checked(
        &dir,
        "fn main[proc]():\n  p <= proc.start(\"/bin/true\", args: [], tied: true)\n  if p is Process: _ <= p.wait()\n",
        &["--target", "node"],
    );
    let said = text(&refused.stderr);
    assert!(!refused.status.success(), "node took tied: true");
    assert!(said.contains("`tied:` is native only"), "{said}");
    assert!(said.contains("build for native Linux,"), "{said}");

    let taken = checked(
        &dir,
        "fn main[proc]():\n  p <= proc.start(\"/bin/true\", args: [], tied: false)\n  if p is Process: _ <= p.wait()\n",
        &["--target", "node"],
    );
    assert!(taken.status.success(), "node refused tied: false: {}", text(&taken.stderr));
}

#[test]
fn the_parent_builds_for_macos() {
    let dir = fresh("macos");
    built(&dir, &parent_program(1000, &token()), &["--target", "arm64-macos"]).unwrap();
}

/// The fixture itself. It checks rejection of an already reaped PID when
/// it remains unused, and deduplication of a live child's repeated PID;
/// it does not exercise PID reuse. The parent program reports the pid of
/// a child the test itself started (`stray`), which is not pinned and is
/// still running after the family's cleanup. The test also checks
/// directly that the live sibling's PID is rejected with the mark of a
/// label no child carries (`posing`) and accepted with its own (`sib`).
/// Last, a pidfd of the test's child stops counting it unreaped once it
/// is reaped, which `reaper::Pidfd::open` relies on.
#[cfg(target_os = "linux")]
#[test]
fn the_family_pins_only_the_reported_live_children_once() {
    let dir = fresh("family");
    let run = token();
    let mut stray = Owned(Command::new("/bin/sleep").arg("300").stdin(Stdio::null()).spawn().unwrap());
    let source = format!(
        r#"
fn main[proc, clock, log]():
  gone <= proc.start("/bin/true", args: [], env: ["{gone}"], tied: true)
  if gone is IoError:
    _ <= log.out("gone failed: " + gone.message)
    return
  _ <= gone.wait()
  await clock.sleepMs(200)
  _ <= log.out(f'gone ${{gone.pid}}')
  _ <= log.out("stray {stray}")
  sib <= proc.start("/bin/sleep", args: ["300"], env: ["{sib}"], tied: true)
  if sib is IoError:
    _ <= log.out("sib failed: " + sib.message)
    return
  _ <= log.out(f'sib ${{sib.pid}}')
  live <= proc.start("/bin/sleep", args: ["300"], env: ["{live}"], tied: true)
  if live is IoError:
    _ <= log.out("live failed: " + live.message)
    return
  _ <= log.out(f'live ${{live.pid}}')
  _ <= log.out(f'live ${{live.pid}}')
  _ <= log.out("ready")
  await clock.sleepMs(300000)
"#,
        gone = mark(&run, "gone"),
        stray = stray.0.id(),
        sib = mark(&run, "sib"),
        live = mark(&run, "live"),
    );
    let program = built(&dir, &source, &[]).unwrap();
    {
        let labels = ["gone", "stray", "sib", "live"];
        let (mut family, pids) = start_family(&program, &labels, true, &run, Duration::ZERO);
        let [gone, stray_pid, sib, live] = [pids[0], pids[1], pids[2], pids[3]];
        assert_eq!(stray_pid, stray.0.id() as i32);
        assert!(!family.owns(gone), "a child its parent had reaped was pinned");
        assert!(!family.owns(stray_pid), "the test's own child was pinned");
        assert_eq!(family.children.len(), 2, "sib and live, live read twice, were not pinned once each");
        assert!(family.owns(sib) && family.owns(live));
        // The sibling, alive: rejected under the mark of a label no child
        // carries, taken under its own.
        assert!(
            reaper::Pidfd::open(sib, &mark(&run, "posing")).is_none(),
            "sib was pinned under posing's mark"
        );
        assert!(
            reaper::Pidfd::open(sib, &mark(&run, "sib")).is_some(),
            "sib was not pinned under its own mark"
        );
        family.parent.kill().unwrap();
        family.parent.wait().unwrap();
        each_ends_by_sigkill(&mut family, &[sib, live]);
        assert!(family.children.is_empty());
    }
    let still = stray.0.try_wait().unwrap();
    assert_eq!(still, None, "the family's cleanup ended the test's own child");
    let pinned = reaper::Pidfd::of(stray.0.id() as i32).expect("the test's own child is gone");
    assert!(pinned.unreaped());
    drop(stray);
    assert!(!pinned.unreaped(), "a reaped process still counts as unreaped");
}

/// The test's own child (`Owned`) is killed and reaped when a failure
/// unwinds past it.
#[cfg(target_os = "linux")]
#[test]
fn an_owned_child_is_killed_and_reaped_on_a_failure() {
    let owned = Owned(Command::new("/bin/sleep").arg("300").stdin(Stdio::null()).spawn().unwrap());
    let pinned = reaper::Pidfd::of(owned.0.id() as i32).expect("the child is gone");
    assert!(pinned.unreaped());
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _held = owned;
        panic!("an early failure, on purpose");
    }));
    assert!(failed.is_err());
    assert!(!pinned.unreaped(), "the test's own child outlived the failure");
}

/// Item 7: a tied start
/// holds no descriptor of its own, so it can't fail at an open-file limit
/// where an untied start succeeds. The tie thread and its starts meet on
/// two words of memory (futex(2)), not pipes, which an open-file limit,
/// a closed descriptor or an end of file could stop. The program, given
/// `tied` or `free`, makes one start of /bin/true, tied or not, its first
/// start; it is run under open-file limits from 3 up until it succeeds.
/// The lowest limit at which each succeeds must be the same: a tie thread
/// that took even one descriptor (as the two pipes, four descriptors, of
/// an earlier design did) fails this test.
#[cfg(target_os = "linux")]
#[test]
fn a_tied_start_needs_no_more_descriptors_than_an_untied_one() {
    use std::os::unix::process::CommandExt;

    #[repr(C)]
    struct Rlimit {
        current: u64,
        max: u64,
    }
    unsafe extern "C" {
        fn setrlimit(resource: i32, limit: *const Rlimit) -> i32;
    }
    const RLIMIT_NOFILE: i32 = 7;

    let dir = fresh("tie-descriptors");
    let source = r#"
fn main[args, proc, log]():
  tied = (args.list().get(0) ?: "") == "tied"
  started <= proc.start("/bin/true", args: [], tied: tied)
  if started is IoError:
    _ <= log.out("failed: " + started.message)
    return
  _ <= started.wait()
  _ <= log.out("started")
"#;
    let program = built(&dir, source, &[]).unwrap();
    let lowest = |mode: &str| -> (u64, Vec<String>) {
        let mut failures = Vec::new();
        for limit in 3u64..=256 {
            let mut command = Command::new(&program);
            command.arg(mode).stdin(Stdio::null());
            // SAFETY: the closure makes one system call, setrlimit (glibc's
            // prlimit64 wrapper, which takes no lock and allocates nothing),
            // and touches only the child's own limits.
            unsafe {
                command.pre_exec(move || {
                    let wanted = Rlimit { current: limit, max: limit };
                    if setrlimit(RLIMIT_NOFILE, &wanted) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let out = command.output().unwrap();
            let stdout = text(&out.stdout);
            if stdout.lines().any(|line| line == "started") {
                return (limit, failures);
            }
            failures.push(format!("{limit}: {}", stdout.trim()));
        }
        panic!("the {mode} start never succeeded under an open-file limit up to 256: {failures:?}");
    };
    let (free, _) = lowest("free");
    let (tied, failures) = lowest("tied");
    assert_eq!(
        tied, free,
        "the tied start needs an open-file limit of {tied}, the untied one {free}; the tied start's failures below it: {failures:?}"
    );
}

/// Item 8's probe, run only when item 8 starts this test binary again with
/// `LSC_TIED_NPROC_PROBE=1` (otherwise it returns at once): the process sets
/// its own RLIMIT_NPROC soft limit to 0, keeping the hard limit, and forks
/// once. It prints one `probe: ` line and exits 0 only when that fork
/// worked; a refused fork prints the error (EAGAIN for a user the limit
/// holds) and exits 3, and a prlimit error exits 2. Item 8 runs it from
/// `nproc_probe_copy`, a fresh copy of this binary, in the folder it builds
/// its program in; why a copy: see item 8's doc comment.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "item 8's RLIMIT_NPROC probe; item 8 runs it from a fresh copy of this binary"]
fn rlimit_nproc_probe_helper() {
    if std::env::var_os("LSC_TIED_NPROC_PROBE").is_none() {
        return;
    }
    #[repr(C)]
    struct Rlimit {
        current: u64,
        max: u64,
    }
    unsafe extern "C" {
        fn prlimit(pid: i32, resource: i32, new: *const Rlimit, old: *mut Rlimit) -> i32;
        fn fork() -> i32;
        fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
        fn _exit(code: i32) -> !;
    }
    const RLIMIT_NPROC: i32 = 6;
    let mut old = Rlimit { current: 0, max: 0 };
    // SAFETY: prlimit with a null new limit only reads this process's limit.
    if unsafe { prlimit(0, RLIMIT_NPROC, std::ptr::null(), &mut old) } != 0 {
        println!("probe: reading RLIMIT_NPROC failed: {}", std::io::Error::last_os_error());
        std::process::exit(2);
    }
    let none = Rlimit { current: 0, max: old.max };
    // SAFETY: lowers this helper process's own soft limit; it exits below.
    if unsafe { prlimit(0, RLIMIT_NPROC, &none, std::ptr::null_mut()) } != 0 {
        println!("probe: setting RLIMIT_NPROC to 0 failed: {}", std::io::Error::last_os_error());
        std::process::exit(2);
    }
    // SAFETY: the forked child calls only _exit, which is async-signal-safe,
    // and the parent reaps it.
    match unsafe { fork() } {
        -1 => {
            println!("probe: fork under RLIMIT_NPROC 0 refused: {}", std::io::Error::last_os_error());
            std::process::exit(3);
        }
        0 => unsafe { _exit(0) },
        grandchild => {
            let mut status = 0;
            // SAFETY: waits for our own child only.
            unsafe { waitpid(grandchild, &mut status, 0) };
            println!("probe: fork worked");
            std::process::exit(0);
        }
    }
}

/// A fresh copy of this test binary for item 8's probe, at `dir/nproc-probe`:
/// its bytes only, written to a new file with mode 0755. Writing the source
/// bytes into a fresh file does not copy its `security.capability` attribute,
/// and the mode has no set-user-ID or set-group-ID bit, so exec'ing it gives
/// the same credentials as exec'ing a generated program with neither, which
/// item 8 checks its program is.
#[cfg(target_os = "linux")]
fn nproc_probe_copy(from: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let to = dir.join("nproc-probe");
    let bytes = std::fs::read(from)?;
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o755).open(&to)?;
    std::io::Write::write_all(&mut file, &bytes)?;
    drop(file);
    std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755))?;
    Ok(to)
}

/// What a file adds to its exec's credentials: its set-user-ID and
/// set-group-ID bits, and whether it carries a `security.capability`
/// (file capabilities), as `capability_from_getxattr` reads getxattr's
/// answer. `Err` when the attribute can't be read for another reason than
/// its absence.
#[cfg(target_os = "linux")]
fn exec_additions(file: &Path) -> std::io::Result<(u32, bool)> {
    use std::ffi::c_char;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    unsafe extern "C" {
        fn getxattr(path: *const u8, name: *const c_char, value: *mut u8, size: usize) -> isize;
    }
    let set_id = std::fs::metadata(file)?.permissions().mode() & 0o6000;
    let mut path = file.as_os_str().as_bytes().to_vec();
    path.push(0);
    let mut buffer = [0u8; 64];
    // SAFETY: both strings are NUL-terminated and `buffer` is 64 bytes.
    let got = unsafe {
        getxattr(path.as_ptr(), c"security.capability".as_ptr(), buffer.as_mut_ptr(), buffer.len())
    };
    let errno = if got >= 0 { 0 } else { std::io::Error::last_os_error().raw_os_error().unwrap_or(0) };
    Ok((set_id, capability_from_getxattr(got, errno)?))
}

/// Whether getxattr's answer for `security.capability` (`got`, and `errno`
/// when `got` is negative) means the file carries file capabilities. ENODATA
/// (no such attribute) and EOPNOTSUPP (ENOTSUP on Linux: the filesystem has
/// no extended attributes) both mean none, as the kernel itself reads both
/// as none when it looks for file capabilities at exec
/// (security/commoncap.c, get_vfs_caps_from_disk); any other error is an
/// error.
#[cfg(target_os = "linux")]
fn capability_from_getxattr(got: isize, errno: i32) -> std::io::Result<bool> {
    const ENODATA: i32 = 61;
    const EOPNOTSUPP: i32 = 95;
    match (got >= 0, errno) {
        (true, _) => Ok(true),
        (false, ENODATA | EOPNOTSUPP) => Ok(false),
        (false, other) => Err(std::io::Error::from_raw_os_error(other)),
    }
}

/// Regression: getxattr's answers
/// read as the kernel reads them. An attribute is a capability, ENODATA and
/// EOPNOTSUPP (a filesystem without extended attributes) are none, and
/// another error, such as EACCES, stays an error.
#[cfg(target_os = "linux")]
#[test]
fn getxattr_answers_read_as_file_capabilities_as_the_kernel_reads_them() {
    assert!(capability_from_getxattr(20, 0).unwrap());
    assert!(!capability_from_getxattr(-1, 61).unwrap(), "ENODATA");
    assert!(!capability_from_getxattr(-1, 95).unwrap(), "EOPNOTSUPP");
    assert_eq!(capability_from_getxattr(-1, 13).unwrap_err().raw_os_error(), Some(13), "EACCES");
}

/// Regression: the probe's copy
/// drops what could give the probe capabilities or ids the generated
/// program lacks. The source file gets the set-user-ID and set-group-ID
/// bits (an owner may set them; the kernel drops set-group-ID for a group
/// the caller is not in) and, where this user may (CAP_SETFCAP), a
/// `security.capability` granting cap_sys_resource=ep. The copy must have
/// mode 0755 and no `security.capability`. Where setting the capability fails
/// (EPERM for a runner without CAP_SETFCAP, or any other error), the test says
/// so on standard error and checks only that the copy carries none.
#[cfg(target_os = "linux")]
#[test]
fn the_nproc_probe_copy_carries_no_file_capability_or_set_id_bit() {
    use std::ffi::c_char;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    unsafe extern "C" {
        fn setxattr(path: *const u8, name: *const c_char, value: *const u8, size: usize, flags: i32) -> i32;
    }
    let dir = fresh("nproc-probe-copy");
    let from = dir.join("source");
    std::fs::write(&from, b"#!/bin/true\n").unwrap();
    std::fs::set_permissions(&from, std::fs::Permissions::from_mode(0o6755)).unwrap();
    let source_mode = std::fs::metadata(&from).unwrap().permissions().mode() & 0o7777;
    let path = |p: &Path| {
        let mut bytes = p.as_os_str().as_bytes().to_vec();
        bytes.push(0);
        bytes
    };
    let name = c"security.capability";
    // VFS_CAP_REVISION_2 with the effective flag; permitted = CAP_SYS_RESOURCE (24).
    let mut cap = Vec::new();
    for word in [0x0200_0001u32, 1 << 24, 0, 0, 0] {
        cap.extend_from_slice(&word.to_le_bytes());
    }
    let source = path(&from);
    // SAFETY: both strings are NUL-terminated and `cap` is 20 bytes.
    let set = unsafe { setxattr(source.as_ptr(), name.as_ptr(), cap.as_ptr(), cap.len(), 0) };
    let set =
        if set == 0 { "set".to_string() } else { format!("refused: {}", std::io::Error::last_os_error()) };
    eprintln!(
        "the_nproc_probe_copy_carries_no_file_capability_or_set_id_bit: source mode {source_mode:o}, cap_sys_resource=ep on the source {set}"
    );
    if set == "set" {
        assert!(
            exec_additions(&from).unwrap().1,
            "the source's security.capability was set but does not read back"
        );
    }
    let to = nproc_probe_copy(&from, &dir).unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), std::fs::read(&from).unwrap());
    assert_eq!(std::fs::metadata(&to).unwrap().permissions().mode() & 0o7777, 0o755);
    assert_eq!(
        exec_additions(&to).unwrap(),
        (0, false),
        "the probe's copy adds set-ID bits or file capabilities"
    );
}

/// Item 8: when the tie thread can't be
/// made, the start fails naming `tied:` and the thread, and leaves no state
/// behind. The program first starts an untied child (so any machinery a
/// start needs is made), reads one line, says `ready`, and waits for a
/// second line. The test then sets the running program's RLIMIT_NPROC to 0
/// (prlimit(2)), so its next clone, the tie thread's, fails with EAGAIN;
/// after the failure line it raises the limit again, and a second tied
/// start must succeed. The kernel exempts host root, and a task with
/// CAP_SYS_RESOURCE or CAP_SYS_ADMIN in the initial user namespace, from
/// RLIMIT_NPROC. Namespace UID 0 mapped to a non-root host UID, without
/// either capability in the initial user namespace, remains subject to the
/// limit. A probe in the test process itself would measure the test's
/// credentials, which the tested program may lose at exec. Only capabilities
/// retained by the tested program can exempt its clone. A probe exec'd from a
/// file with capabilities or set-ID bits could gain what the generated program
/// lacks, so the probe runs from a copy with neither, and the test checks the
/// program has neither. So the test decides the exemption with a probe that
/// does not use the code under test, not by the uid, and that makes the same
/// exec transition as the program: it execs `nproc_probe_copy`, a fresh copy of this test binary, in
/// the program's folder, for `rlimit_nproc_probe_helper`, which sets its own
/// RLIMIT_NPROC to 0 and forks once. The test prints the probe's result on
/// standard error every run. Only when that fork works (the kernel exempts
/// the exec'd probe) does a "started" from the first tied start pass without
/// the message check; otherwise, such a namespace UID 0 included, the first
/// tied start must fail with the full message. The program is held by
/// `Owned`, so a failed assert kills and reaps it, and each read of its
/// output and its exit are bounded (30 s each), so a start that left
/// `tieLock` held fails the test instead of hanging it.
#[cfg(target_os = "linux")]
#[test]
fn a_tied_start_whose_tie_thread_fails_names_tied_and_the_thread() {
    use std::io::Write;

    #[repr(C)]
    struct Rlimit {
        current: u64,
        max: u64,
    }
    unsafe extern "C" {
        fn prlimit(pid: i32, resource: i32, new: *const Rlimit, old: *mut Rlimit) -> i32;
        safe fn getuid() -> u32;
    }
    const RLIMIT_NPROC: i32 = 6;

    // Whether the kernel exempts a freshly exec'd program with this test's
    // credentials from RLIMIT_NPROC, decided without the code under test: a
    // fresh copy of this binary (`nproc_probe_copy`: no file capability, no
    // set-ID bit, in the generated program's folder; why a copy: see this
    // test's doc comment) runs `rlimit_nproc_probe_helper`, which forks
    // under a soft limit of 0. Only its exit 0 with "probe: fork worked"
    // counts as an exemption; a refused fork, a probe error, a missing line
    // or a probe that did not start all count as none, so the full check
    // runs. Once the program is built, the test checks that it too has no
    // file capability and no set-ID bit, so both make the same exec
    // transition.
    let dir = fresh("tie-thread");
    let probe = nproc_probe_copy(&std::env::current_exe().unwrap(), &dir).and_then(|copy| {
        let mut command = Command::new(copy);
        command
            .args(["rlimit_nproc_probe_helper", "--exact", "--ignored", "--nocapture", "--test-threads=1"])
            .env("LSC_TIED_NPROC_PROBE", "1")
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        // The copy was just written by this multithreaded test process, so
        // a child another test thread forked meanwhile may still hold it
        // open for writing until that child execs: the exec then fails with
        // ETXTBSY. Try again, as tests/compiler_lsc2_build_cache.rs's
        // `output_of` does, up to 100 times 20 ms; any other error is "did
        // not start".
        let mut busy = 0;
        loop {
            match command.output() {
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && busy < 100 => {
                    busy += 1;
                    std::thread::sleep(Duration::from_millis(20));
                }
                other => break other,
            }
        }
    });
    // libtest prints "test rlimit_nproc_probe_helper ... " before the
    // helper's own output, on the same line, so the probe line starts
    // where "probe: " does.
    let said = |out: &Output| {
        text(&out.stdout)
            .lines()
            .find_map(|line| line.find("probe: ").map(|at| line[at..].to_string()))
            .unwrap_or_else(|| "no probe line".to_string())
    };
    let exempt = matches!(&probe, Ok(out) if out.status.success() && said(out) == "probe: fork worked");
    let probe = match &probe {
        Ok(out) => format!("{}, {:?}", out.status, said(out)),
        Err(error) => format!("the probe did not start: {error}"),
    };
    eprintln!(
        "a_tied_start_whose_tie_thread_fails_names_tied_and_the_thread: probe under RLIMIT_NPROC 0: {probe}"
    );

    let source = r#"
fn member(e: IoError) -> str:
  if e is OtherIoError: return "OtherIoError"
  "another member"

fn tiedOnce[proc, log]():
  started <= proc.start("/bin/true", args: [], tied: true)
  if started is IoError:
    _ <= log.out("failed: " + started.message + " [" + member(started) + "]")
    return
  _ <= started.wait()
  _ <= log.out("started")

fn main[proc, log, stdio]():
  warm <= proc.start("/bin/true", args: [])
  if warm is Process: _ <= warm.wait()
  r = stdio.input.reader()
  _ <= r.readLine()
  _ <= log.out("ready")
  _ <= r.readLine()
  await tiedOnce()
  _ <= log.out("again?")
  _ <= r.readLine()
  await tiedOnce()
"#;
    let program = built(&dir, source, &[]).unwrap();
    assert_eq!(
        exec_additions(&program).unwrap(),
        (0, false),
        "the generated program has set-ID bits or file capabilities, so the probe's copy would not make its exec transition"
    );
    let mut spawned = Command::new(&program).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let pid = spawned.id() as i32;
    let mut input = spawned.stdin.take().unwrap();
    let out = spawned.stdout.take().unwrap();
    let mut child = Owned(spawned);
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines() {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    // The program's next line within 30 s, or what came instead.
    let next = |wanted: &str| -> String {
        match receive.recv_timeout(Duration::from_secs(30)) {
            Ok(Ok(line)) => line,
            other => format!("(no {wanted:?} line within 30 s: {other:?})"),
        }
    };
    writeln!(input, "first").unwrap();
    assert_eq!(next("ready"), "ready");
    let mut old = Rlimit { current: 0, max: 0 };
    // SAFETY: prlimit with a null new limit only reads the child's limit.
    assert_eq!(unsafe { prlimit(pid, RLIMIT_NPROC, std::ptr::null(), &mut old) }, 0);
    let none = Rlimit { current: 0, max: old.max };
    // SAFETY: lowers the soft limit of our own child only.
    assert_eq!(
        unsafe { prlimit(pid, RLIMIT_NPROC, &none, std::ptr::null_mut()) },
        0,
        "{}",
        std::io::Error::last_os_error()
    );
    writeln!(input, "go").unwrap();
    let failed = next("failed");
    // SAFETY: restores the child's own soft limit.
    assert_eq!(
        unsafe { prlimit(pid, RLIMIT_NPROC, &old, std::ptr::null_mut()) },
        0,
        "{}",
        std::io::Error::last_os_error()
    );
    if failed == "started" && exempt {
        eprintln!(
            "a_tied_start_whose_tie_thread_fails_names_tied_and_the_thread: the failure message was not checked: an independent probe, after its own exec, forked under RLIMIT_NPROC 0 ({probe}), so the kernel exempts a freshly exec'd program with this test's credentials (host root, or CAP_SYS_RESOURCE or CAP_SYS_ADMIN in the initial user namespace; real uid {}) from the limit",
            getuid()
        );
    } else {
        assert_eq!(
            failed,
            "failed: proc.start \"/bin/true\": tied: this program could not start its tie thread, for example at its thread or memory limit [OtherIoError]",
            "EAGAIN keeps kind 0, OtherIoError; the independent probe's fork under RLIMIT_NPROC 0 {} (exempt: {exempt})",
            if exempt {
                format!("worked ({probe})")
            } else {
                format!(
                    "did not work (refused, or the probe failed: {probe}), so the tie thread's clone should have failed"
                )
            }
        );
    }
    assert_eq!(next("again?"), "again?");
    writeln!(input, "go").unwrap();
    assert_eq!(next("started"), "started", "a tied start after the thread's failure did not succeed");
    drop(input);
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "the program did not exit within 30 s of its last line");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "{status:?}");
}

/// Item 6: macOS refuses `tied: true` with an `UnsupportedError` that says
/// why, and starts nothing (the child would make `marker`).
#[cfg(target_os = "macos")]
#[test]
fn macos_refuses_tied_and_starts_nothing() {
    let dir = fresh("macos-run");
    let marker = dir.join("marker");
    let source = format!(
        r#"
fn main[proc, log]():
  started <= proc.start("/bin/sh", args: ["-c", "touch {}"], tied: true)
  if started is UnsupportedError:
    _ <= log.out("unsupported: " + started.message)
  elif started is IoError:
    _ <= log.out("other: " + started.message)
  else:
    _ <= started.wait()
    _ <= log.out("started")
"#,
        marker.display()
    );
    let program = built(&dir, &source, &[]).unwrap();
    let out = Command::new(&program).output().unwrap();
    let stdout = text(&out.stdout);
    assert!(stdout.starts_with("unsupported: proc.start \"/bin/sh\": tied: macOS has no way"), "{stdout:?}");
    std::thread::sleep(Duration::from_millis(200));
    assert!(!marker.exists(), "the refused start ran its child");
}

/// Item 9: `tied:` with
/// `confine:`. The child sets its PR_SET_PDEATHSIG before its seccomp
/// filter and Landlock rules (`childSettings`, then `confineInChild`),
/// on the tie thread; a confined start that lost the tied bit would
/// leave the child running when the program is SIGKILLed. This test
/// can't see which thread the child is tied to (a SIGKILL ends them
/// all); item 11 can.
/// The parent starts a confined tied sleeper and a confined untied one
/// (grants `fs` and `proc`, best effort, as tests/proc_contain.rs's
/// confined start does; `env` too, so the children keep the test's mark
/// variable). The parent runs under the runner's filters plus an
/// allow-all seccomp filter the test adds, so both children inherit at
/// least one. Each child must report more seccomp filters than its
/// parent (/proc/<pid>/status `Seccomp_filters`).
/// Then the parent is SIGKILLed: the tied one must end by SIGKILL and
/// the untied one run on. `tied:` with `contain:` is tests/proc_contain.rs's
/// `a_contained_start_can_be_tied`.
#[cfg(target_os = "linux")]
#[test]
fn a_confined_child_is_tied_too() {
    let dir = fresh("confined");
    let run = token();
    let source = format!(
        r#"
fn show[log](label: str, started: Process | IoError):
  if started is IoError:
    _ <= log.out(label + " failed: " + started.message)
    return
  _ <= log.out(f'${{label}} ${{started.pid}}')

fn main[proc, clock, log, stdio]():
  grants = proc.grantsOf(["fs", "proc", "env"], best_effort: true)
  if grants is IoError:
    _ <= log.out("grants failed: " + grants.message)
    return
  tied <= proc.start("/bin/sleep", args: ["300"], env: ["{tied}"], confine: grants, tied: true)
  await show("tied", tied)
  free <= proc.start("/bin/sleep", args: ["300"], env: ["{free}"], confine: grants, tied: false)
  await show("free", free)
  _ <= log.out("ready")
  _ <= stdio.input.read(max: 16)
  await clock.sleepMs(300000)
"#,
        tied = mark(&run, "tied"),
        free = mark(&run, "free"),
    );
    let program = built(&dir, &source, &[]).unwrap();
    // The parent runs under a filter of its own that allows everything
    // (SECCOMP_RET_ALLOW), so its children inherit one: `Seccomp: 2`
    // alone can't tell their own filter from it.
    let command = seccomp_filter::under_filter(Command::new(&program), vec![(0x06, 0, 0, 0x7fff_0000)]);
    // The runner may already run this test under filters of its own; the
    // parent inherits those from this thread and adds the allow-all one.
    let runner = seccomp_filters_of("/proc/thread-self/status");
    let (mut family, pids) = start_family_by(command, &["tied", "free"], true, &run, Duration::ZERO);
    let [tied, free] = [pids[0], pids[1]];
    let inherited = seccomp_filters(family.parent.id() as i32);
    assert_eq!(
        inherited,
        runner + 1,
        "the parent should run under this thread's {runner} filters plus the test's allow-all one"
    );
    // Each child must install a seccomp filter in addition to those
    // inherited from its parent.
    for (label, pid) in [("tied", tied), ("untied", free)] {
        let own = seccomp_filters(pid);
        assert!(
            own > inherited,
            "the {label} confined child {pid} has {own} seccomp filters, no more than the {inherited} it inherited"
        );
    }
    family.parent.kill().unwrap();
    family.parent.wait().unwrap();
    each_ends_by_sigkill(&mut family, &[tied]);
    assert!(reaper::adopted_within(free, Duration::from_secs(5)), "the untied confined child {free} is gone");
    assert_eq!(family.reap(free, Duration::from_millis(500)), None, "the untied confined child ended");
}

/// The number of seccomp filters process `pid` runs under
/// (/proc/<pid>/status `Seccomp_filters`, Linux 5.9 and later).
#[cfg(target_os = "linux")]
fn seccomp_filters(pid: i32) -> u32 {
    seccomp_filters_of(&format!("/proc/{pid}/status"))
}

/// `seccomp_filters` of the status file at `path`.
#[cfg(target_os = "linux")]
fn seccomp_filters_of(path: &str) -> u32 {
    let status = std::fs::read_to_string(path).unwrap();
    let Some(count) = status.lines().find_map(|line| line.strip_prefix("Seccomp_filters:")) else {
        panic!("{path} has no Seccomp_filters line (Linux before 5.9?):\n{status}")
    };
    count.trim().parse().unwrap()
}

/// Item 10: the tie thread
/// and a start each wait by sleeping on their word (futex(2)), never by
/// spinning. The program makes a tied start of /bin/true, so the tie
/// thread exists and waits for the next start, waits for the child,
/// says `idle` and sleeps 3 s. Over 2 s of that sleep, its user and
/// system time together (/proc/<pid>/stat, fields 14 and 15) must grow by
/// less than a quarter of a second: a tie thread that polled its word
/// instead would use about all of one CPU.
#[cfg(target_os = "linux")]
#[test]
fn the_tie_thread_sleeps_between_starts() {
    let dir = fresh("idle");
    let source = r#"
fn main[proc, clock, log]():
  started <= proc.start("/bin/true", args: [], tied: true)
  if started is IoError:
    _ <= log.out("failed: " + started.message)
    return
  _ <= started.wait()
  _ <= log.out("idle")
  await clock.sleepMs(3000)
"#;
    let program = built(&dir, source, &[]).unwrap();
    let mut child =
        Owned(Command::new(&program).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap());
    let pid = child.0.id();
    let mut lines = BufReader::new(child.0.stdout.take().unwrap()).lines();
    let first = lines.next().expect("the program printed nothing").unwrap();
    assert_eq!(first, "idle", "the tied start failed");
    let cpu = || -> u64 {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        // The fields after the command, which is in parentheses and may
        // hold spaces: field 3 (the state) is the first of them.
        let rest = &stat[stat.rfind(')').unwrap() + 2..];
        let fields: Vec<&str> = rest.split(' ').collect();
        fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap()
    };
    // SAFETY: sysconf takes no lock and changes nothing.
    let ticks = unsafe { sysconf(2) } as u64; // _SC_CLK_TCK
    let before = cpu();
    std::thread::sleep(Duration::from_secs(2));
    let after = cpu();
    assert!(
        (after - before) * 4 < ticks,
        "the idle program used {} clock ticks over 2 s, at {ticks} a second; the bound is a quarter of a second",
        after - before
    );
    let status = child.0.wait().unwrap();
    assert!(status.success(), "{status:?}");
}

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn sysconf(name: i32) -> i64;
}
