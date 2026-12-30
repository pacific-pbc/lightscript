//! `proc.start(..., contain: true)`, `now p.killTree(force:)` and
//! `p.waitTree(timeout_ms:)`.
//! On Linux a contained child starts in a cgroup v2 of its own under the
//! caller's (clone3 with CLONE_INTO_CGROUP), so `killTree(force: true)`
//! (`cgroup.kill`) and `waitTree` (`cgroup.events`) reach everything it
//! ever started, by any route. Each numbered test is the design's item of
//! that number:
//!
//! 1. What fails today: a wrapper (`group: true`) starts a sleeper
//!    (`group: true`) that writes a marker after 2 s. `killGroup` of the
//!    wrapper misses it, the documented control; `contain:` with
//!    `killTree(force: true)` kills it, and `waitTree` gives `null`.
//! 2. Escapes: a `setsid` grandchild and a double-forked orphan outlive a
//!    kill of the child, and the `setsid` grandchild a kill of its group
//!    (the controls); both die with `killTree`.
//! 3. Crash of the middle: the wrapper alone is SIGKILLed; `killTree` still
//!    reaches its nested group, and `waitTree` gives `null`.
//! 4. Settle is an event: `waitTree` gives `TimedOutError` while a
//!    grandchild runs, then `null` within 200 ms of its marker.
//! 5. TERM: `killTree()` reaches a member that traps TERM.
//! 6. Refusal: in a cgroup this user cannot write, `contain: true` gives
//!    `UnsupportedError` that names the path and `Delegate=yes`, and starts
//!    nothing.
//! 7. Cleanup: the containment's directory is there while `p` is held and
//!    gone once it is released.
//! 9. The checker: `contain:` takes `proc.Contain`; node refuses `contain:`,
//!    `killTree` and `waitTree` by name; `waitTree` needs `timeout_ms:`;
//!    `killTree` needs `now`, and its error cannot be dropped.
//! 10. macOS: `contain: true` gives `UnsupportedError` and starts nothing,
//!     and the group control of item 1 holds.
//! 11. The kernel's own fixes: members that fork in a tight loop while
//!     `cgroup.kill` runs, and a member whose leader thread has exited
//!     while its other threads run, all end, and `waitTree` gives `null`.
//! 12. Nesting: an outer containment whose child makes its own settles both
//!     with one `killTree(force: true)`, the TERM form reaches the nested
//!     containment's members, and no directory is left.
//! 13. A leftover name: an existing `lsc-<pid>-<n>` is never adopted or
//!     removed; the start takes the next name.
//!
//! Item 8 (phase P2): a task stopped while it holds a contained child,
//! running or ended with its tree still running, kills the tree, where a
//! group kill misses a `setsid` grandchild (the control); and
//! `proc.output(..., contain: true)` with a piped background grandchild
//! returns at its deadline with the tree settled, ends what the child left
//! running when it returns, and kills the tree when its task is stopped.
//!
//! Also here: `killTree` and `waitTree` on a child started without
//! `contain:` give `UnsupportedError` (by design); a start with `confine:` too is contained
//! (`confine:`'s seccomp filter allows clone3); and the leak cleanup's own: the folders
//! of containments a long-lived program dropped while they ran go once
//! they have ended, at its next contained start or release (the leak
//! bound); `killTree(force: true)` ends a member whose leader
//! thread has exited and that forks during the kill;
//! and `killTree` reaches more members than the program may open files
//! (a follow-up). A `Process` that a task returns,
//! contained or leading a group, goes once its caller lets it go; and a
//! contained start that fails after its child has started kills the child
//! where its `cgroup.kill` can't be opened (a seccomp filter fails both).
//! From the security read of `tied:`: a contained start
//! can be tied, and its child ends when the program is SIGKILLed; and a
//! contained tied child with `p.stopOnExit()` gets its SIGTERM first when
//! `main` returns (it is tied to the tie thread, not a worker).
//!
//! A grandchild's survival is a marker file it writes after a delay, so no
//! test lists or signals a pid it did not start. Each fixture owns a fresh
//! folder, and each run a fresh cgroup that the harness makes and keeps by
//! path (`run_group`): the program moves into it before it executes, so
//! its containments are made there, and the harness's stop of a run that
//! took too long, and its cleanup, reach that cgroup alone, never a folder
//! named after a pid (`the_harness_stop_reaches_its_own_run_alone`).
//!
//! **Under the PR sandbox** (the build hosts' PR isolation), each job's start
//! sweeps the PR user's processes that no live job holds: a process is
//! held when its cgroup is a live job's scope itself, its parent is held,
//! or a held process shares its cgroup. A control's orphan, in a run's
//! cgroup below the scope, is held only while its fixture runs there, so
//! each control fixture stays until its escapees' markers appear.
//!
//! **Where Linux gives no writable cgroup.** Each test that `NEEDS_CGROUP`
//! names (items 1's contained half, 2 to 8, 11, 12 and 13, the confined
//! start, the harness's stop, and the leak bound, forking survivor,
//! open-file limit, returned `Process` and late failure, the end's sweep
//! over many `lsc test` runs, a killed holder's containment going at the
//! next start, and a locked one staying) needs a cgroup
//! v2 that this user can write: it says so on standard error and passes,
//! unless `LSC_REQUIRE_CGROUP=1`, which makes it fail instead, as
//! `LSC_REQUIRE_STRACE=1` does for tests/proc_send_signal.rs. Item 6 also
//! needs a user that file modes bind, so it says so and passes as root.

// Most fixtures run on Linux only; macOS runs items 9 and 10 and the
// uncontained child.
#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn signal(signum: i32, handler: usize) -> usize;
    safe fn kill(pid: i32, signum: i32) -> i32;
    safe fn flock(fd: i32, operation: i32) -> i32;
}

/// Every test that needs a writable cgroup v2 and passes, saying so,
/// where there is none (`cgroup_or_skip`), unless `LSC_REQUIRE_CGROUP=1`.
const NEEDS_CGROUP: &[&str] = &[
    "contain_kills_what_a_group_kill_misses",
    "tracked_on_linux_uses_the_strict_cgroup_backend",
    "tracked_output_on_linux_ends_what_the_child_left_running",
    "contain_kills_setsid_and_double_fork_escapes",
    "contain_survives_a_crash_of_the_middle",
    "wait_tree_settles_on_the_event",
    "kill_tree_term_reaches_each_member",
    "contain_refuses_an_unwritable_cgroup_and_starts_nothing",
    "release_removes_the_containment",
    "kill_tree_ends_members_that_fork_in_a_tight_loop",
    "kill_tree_ends_threads_that_outlive_their_leader",
    "nested_containments_settle_with_one_kill",
    "a_leftover_name_is_never_adopted",
    "a_confined_start_can_be_contained",
    "a_program_confined_with_fs_and_proc_can_contain_a_child",
    "the_harness_stop_reaches_its_own_run_alone",
    "a_stopped_task_kills_its_tree",
    "output_contain_returns_at_its_deadline_settled",
    "output_contain_ends_what_the_child_left_running",
    "output_contain_in_a_stopped_task_kills_its_tree",
    "dropped_containments_leave_no_folders_once_they_end",
    "kill_tree_ends_a_survivor_that_forks_during_the_kill",
    "kill_tree_reaches_more_members_than_open_files",
    "a_process_returned_from_a_task_goes_when_let_go",
    "a_late_start_failure_kills_the_child_without_cgroup_kill",
    "a_contained_start_can_be_tied",
    "a_contained_tied_child_gets_stop_on_exit_first",
    "many_lsc_test_runs_leave_no_containment",
    "a_killed_programs_ended_containment_goes_at_the_next_contained_start",
    "a_dead_pids_containment_whose_lock_is_held_stays",
];

/// How long any one run may take before the harness stops it, with all it
/// started, and fails.
const RUN_LIMIT: Duration = Duration::from_secs(60);

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, under this test binary's temporary
/// directory. It is never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
        .join("proc_contain")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built with `lsc build --dev` into a folder `name` of `dir`.
fn built(dir: &Path, name: &str, source: &str) -> PathBuf {
    let folder = dir.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let src = folder.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = folder.join("main");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build of {name}: {}", text(&out.stderr));
    exe
}

fn os(word: &str) -> &std::ffi::OsStr {
    std::ffi::OsStr::new(word)
}

/// `program` with `args`, as a `Command`.
fn command<S: AsRef<std::ffi::OsStr>>(program: &Path, args: &[S]) -> Command {
    let mut command = Command::new(program);
    command.args(args);
    command
}

/// This process's cgroup v2 folder, from `/proc/self/cgroup`'s `0::` line,
/// where `/sys/fs/cgroup` is a cgroup v2 mount; else null.
fn own_cgroup() -> Option<PathBuf> {
    let root = Path::new("/sys/fs/cgroup");
    if !root.join("cgroup.controllers").is_file() {
        return None;
    }
    let groups = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let line = groups.lines().find(|line| line.starts_with("0::"))?;
    Some(root.join(line[3..].trim_start_matches('/')))
}

/// This process's cgroup, where this user can make a child cgroup there
/// with `cgroup.kill` (Linux 5.14); else why not.
fn writable_cgroup() -> Result<PathBuf, String> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let own = own_cgroup().ok_or("no cgroup v2 at /sys/fs/cgroup")?;
    let probe = own.join(format!(
        "proc-contain-probe-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir(&probe).map_err(|e| format!("{} is not writable here: {e}", own.display()))?;
    let kill = probe.join("cgroup.kill").is_file();
    std::fs::remove_dir(&probe).unwrap();
    if !kill {
        return Err("this kernel has no cgroup.kill (Linux 5.14)".into());
    }
    Ok(own)
}

/// The writable cgroup that `test`, one of `NEEDS_CGROUP`, needs; or null,
/// once it has said on standard error why it passes without running.
/// With `LSC_REQUIRE_CGROUP=1` a missing one fails the test instead.
fn cgroup_or_skip(test: &str) -> Option<PathBuf> {
    assert!(NEEDS_CGROUP.contains(&test), "{test} is not listed in NEEDS_CGROUP");
    match writable_cgroup() {
        Ok(own) => Some(own),
        Err(why) => {
            let required = std::env::var_os("LSC_REQUIRE_CGROUP").is_some_and(|v| v == "1");
            assert!(!required, "{test}: {why}, and LSC_REQUIRE_CGROUP=1 is set");
            eprintln!(
                "{test}: passes without running: {why}; contain: needs a cgroup v2 this user can write"
            );
            None
        }
    }
}

/// The containments the program `pid` made in `group`: its `lsc-<pid>-<n>`
/// folders.
fn containments(group: &Path, pid: u32) -> Vec<String> {
    let prefix = format!("lsc-{pid}-");
    let mut names: Vec<String> = std::fs::read_dir(group)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with(&prefix))
        .collect();
    names.sort();
    names
}

/// A fresh cgroup for one run, made under this process's cgroup where this
/// user can write it (`writable_cgroup`); else null. The run's program
/// moves into it before it executes (`prepared`), so everything it starts,
/// its containments included, is in it, and the harness's stop
/// (`stop_run`) and cleanup (`retire`) reach this folder alone, by the path
/// the harness made, never a folder named after a pid.
fn run_group() -> Option<PathBuf> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let own = writable_cgroup().ok()?;
    // The time as well as the pid, so a folder a failed run left can't
    // meet a later process that has the same pid.
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let group = own.join(format!(
        "proc-contain-run-{}-{stamp}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir(&group).unwrap();
    Some(group)
}

/// The harness's own stop of a run that took too long: SIGKILL to the
/// process group it leads, then `cgroup.kill` of the run's own cgroup
/// (`run_group`), which holds everything the run started and nothing
/// else. Neither reaches a process this test did not start.
fn stop_run(child: &mut Child, group: Option<&Path>) {
    kill(-(child.id() as i32), 9);
    if let Some(group) = group {
        let _ = std::fs::write(group.join("cgroup.kill"), "1");
    }
}

/// Whether nothing runs in the cgroup `group` within `limit`. A cgroup
/// that is gone holds nothing; one whose `cgroup.events` can't be read, or
/// reads as neither `populated 0` nor `populated 1`, is not taken as
/// settled: that says so on standard error and counts as still running.
fn settles(group: &Path, limit: Duration) -> bool {
    let started = Instant::now();
    loop {
        match std::fs::read_to_string(group.join("cgroup.events")) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !group.exists() => return true,
            Err(e) => eprintln!("settles: {}/cgroup.events is unreadable: {e}", group.display()),
            Ok(events) => {
                if events.lines().any(|line| line == "populated 0") {
                    return true;
                }
                if !events.lines().any(|line| line == "populated 1") {
                    eprintln!("settles: {}/cgroup.events reads {events:?}", group.display());
                }
            }
        }
        if started.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Removes the cgroup `group` and each one below it, deepest first, as far
/// as nothing runs there.
fn remove_groups(group: &Path) {
    if let Ok(entries) = std::fs::read_dir(group) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                remove_groups(&entry.path());
            }
        }
    }
    let _ = std::fs::remove_dir(group);
}

/// A run's cgroup at the run's end: once nothing runs in it (a control's
/// escapee writes its marker and ends within a few seconds), or after 15 s,
/// when what still runs there, all of it this run's, is killed, it goes
/// with the cgroups below it.
fn retire(group: Option<PathBuf>) {
    let Some(group) = group else { return };
    let started = Instant::now();
    let settled = settles(&group, Duration::from_secs(15));
    if !settled {
        let _ = std::fs::write(group.join("cgroup.kill"), "1");
        settles(&group, Duration::from_secs(5));
    }
    eprintln!(
        "retire {}: {} after {:?}",
        group.display(),
        if settled { "settled" } else { "killed" },
        started.elapsed()
    );
    remove_groups(&group);
}

/// What a run gets beyond `prepared`'s defaults.
#[derive(Clone, Copy, Default)]
struct Limits {
    /// Once the program is in its cgroup, that cgroup's `cgroup.procs` is
    /// made read-only (0444), so this user can't write it.
    lock_procs: bool,
    /// The soft RLIMIT_NOFILE the program starts with.
    open_files: Option<u64>,
}

/// `command` made ready to run under the harness: SIGHUP and SIGINT at
/// their defaults, standard input closed, its output piped, leading a
/// process group of its own, so `stop_run` reaches it, and moved into
/// `group` (`run_group`) before it executes, where one is given.
fn prepared(command: Command, group: Option<&Path>) -> Command {
    prepared_with(command, group, Limits::default())
}

/// RLIMIT_NOFILE on Linux, x86_64 and arm64 alike.
const RLIMIT_NOFILE: i32 = 7;

/// `prepared`, with `limits`.
fn prepared_with(mut command: Command, group: Option<&Path>, limits: Limits) -> Command {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.process_group(0);
    let procs = group.map(|group| {
        std::ffi::CString::new(group.join("cgroup.procs").into_os_string().into_encoded_bytes()).unwrap()
    });
    // The hard limit stays as it is.
    let mut files = Rlimit { cur: 0, max: 0 };
    // SAFETY: getrlimit(2) fills the struct it is given.
    if limits.open_files.is_some() && unsafe { getrlimit(RLIMIT_NOFILE, &mut files) } != 0 {
        panic!("getrlimit: {}", std::io::Error::last_os_error());
    }
    // SAFETY: signal(2), open(2), write(2), fchmod(2) and close(2) are
    // async-signal-safe; setrlimit(2), which POSIX's list does not name, is
    // one system call whose libc wrapper takes no lock and allocates
    // nothing; and the path was made before the fork. "0" moves the writer,
    // the child, into the cgroup.
    unsafe {
        command.pre_exec(move || {
            signal(1, 0);
            signal(2, 0);
            if let Some(procs) = &procs {
                let fd = open(procs.as_ptr(), 1);
                if fd < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                let wrote = write(fd, b"0".as_ptr().cast(), 1);
                let locked = !limits.lock_procs || fchmod(fd, 0o444) == 0;
                close(fd);
                if wrote != 1 || !locked {
                    return Err(std::io::Error::last_os_error());
                }
            }
            if let Some(open_files) = limits.open_files {
                let wanted = Rlimit { cur: open_files, max: files.max };
                if setrlimit(RLIMIT_NOFILE, &wanted) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    command
}

/// A thread that reads all of `from`, and sends it once the pipe ends.
fn drained(mut from: Box<dyn Read + Send>) -> Receiver<Vec<u8>> {
    let (send, bytes) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut read = Vec::new();
        let _ = from.read_to_end(&mut read);
        let _ = send.send(read);
    });
    bytes
}

/// What `drained` read, once its pipe has ended, within 20 s of the run's
/// end. Past that, whatever still holds the pipe, all of it this run's, is
/// killed through the run's cgroup (`group`), and the pipe gets 10 s more;
/// a pipe that never ends fails the test, naming `what`.
fn collected(bytes: &Receiver<Vec<u8>>, group: Option<&Path>, what: &str) -> Vec<u8> {
    if let Ok(read) = bytes.recv_timeout(Duration::from_secs(20)) {
        return read;
    }
    if let Some(group) = group {
        let _ = std::fs::write(group.join("cgroup.kill"), "1");
    }
    bytes
        .recv_timeout(Duration::from_secs(10))
        .unwrap_or_else(|_| panic!("the run's {what} never ended, 30 s after the run did"))
}

/// Waits for `child` to end, stopping it (`stop_run`) and failing past
/// `RUN_LIMIT` from `started`. This thread alone reaps it.
fn ended(child: &mut Child, started: Instant, group: Option<&Path>) -> ExitStatus {
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if started.elapsed() >= RUN_LIMIT {
            stop_run(child, group);
            let _ = child.wait();
            panic!("took longer than {RUN_LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Runs `command` to its end under the harness (`prepared`), in a fresh
/// cgroup of its own where there is one (`run_group`).
fn run(command: Command) -> Output {
    run_in(command, run_group())
}

/// Runs `command` to its end under the harness, moved into `group` where
/// one is given, which goes at the end (`retire`).
fn run_in(command: Command, group: Option<PathBuf>) -> Output {
    run_with(command, group, Limits::default())
}

/// `run_in`, with `limits`.
fn run_with(command: Command, group: Option<PathBuf>, limits: Limits) -> Output {
    let mut child = prepared_with(command, group.as_deref(), limits).spawn().unwrap();
    let stdout = drained(Box::new(child.stdout.take().unwrap()));
    let stderr = drained(Box::new(child.stderr.take().unwrap()));
    let status = ended(&mut child, Instant::now(), group.as_deref());
    let stdout = collected(&stdout, group.as_deref(), "standard output");
    let stderr = collected(&stderr, group.as_deref(), "standard error");
    let out = Output { status, stdout, stderr };
    retire(group);
    out
}

/// A run whose standard output the test reads line by line as it comes,
/// for the tests that look at the containment while the program holds it.
/// It runs in a fresh cgroup of its own (`run_group`), so these tests need
/// one. A session dropped before `finish` (a failed assertion, unwinding)
/// stops its own run and cgroup alone, reaps the program and retires the
/// cgroup's folders (`Drop`), so a failing test leaves nothing running.
struct Session {
    child: Child,
    group: PathBuf,
    lines: Receiver<String>,
    seen: Vec<String>,
    stderr: Receiver<Vec<u8>>,
    started: Instant,
    /// Set once `finish` has retired `group`.
    finished: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        // A program already reaped (`try_wait` keeps its status) is not
        // signalled again by its pid, which may now be another's.
        if matches!(self.child.try_wait(), Ok(None)) {
            stop_run(&mut self.child, Some(self.group.as_path()));
            let _ = self.child.wait();
        } else {
            let _ = std::fs::write(self.group.join("cgroup.kill"), "1");
        }
        retire(Some(std::mem::take(&mut self.group)));
    }
}

/// A `Session`'s end (`Session::finish`).
struct Finished {
    status: ExitStatus,
    /// The lines printed after the last one read.
    rest: Vec<String>,
    stderr: String,
    /// The containments the program left in the run's cgroup once it
    /// ended, before that cgroup goes.
    left: Vec<String>,
}

impl Session {
    /// `command` run as `test`, one of `NEEDS_CGROUP`, in a fresh cgroup of
    /// its own; or null where there is none, once `cgroup_or_skip` has said
    /// why (and failed the test under `LSC_REQUIRE_CGROUP=1`).
    fn start(test: &str, command: Command) -> Option<Session> {
        let Some(group) = run_group() else {
            cgroup_or_skip(test)?;
            panic!("{test}: no cgroup for the run, though this user can write one");
        };
        let mut child = prepared(command, Some(group.as_path())).spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (send, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let stderr = drained(Box::new(child.stderr.take().unwrap()));
        Some(Session {
            child,
            group,
            lines,
            seen: Vec::new(),
            stderr,
            started: Instant::now(),
            finished: false,
        })
    }

    fn pid(&self) -> u32 {
        self.child.id()
    }

    /// The run's own cgroup, where the program makes its containments.
    fn group(&self) -> &Path {
        &self.group
    }

    /// The next line of standard output.
    fn line(&mut self) -> String {
        let left = RUN_LIMIT.saturating_sub(self.started.elapsed());
        match self.lines.recv_timeout(left) {
            Ok(line) => {
                self.seen.push(line.clone());
                line
            }
            Err(RecvTimeoutError::Timeout) => {
                stop_run(&mut self.child, Some(self.group.as_path()));
                let _ = self.child.wait();
                panic!("no line within {RUN_LIMIT:?}; printed {:?}", self.seen);
            }
            Err(RecvTimeoutError::Disconnected) => {
                let status = self.child.wait().unwrap();
                panic!("ended ({status:?}) after printing {:?}", self.seen);
            }
        }
    }

    /// The run's end (`Finished`).
    fn finish(mut self) -> Finished {
        let status = ended(&mut self.child, self.started, Some(self.group.as_path()));
        let stderr = text(&collected(&self.stderr, Some(self.group.as_path()), "standard error"));
        // Standard output's lines until its pipe ends, on `collected`'s
        // terms.
        let mut rest = Vec::new();
        let mut until = Instant::now() + Duration::from_secs(20);
        let mut killed = false;
        loop {
            match self.lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(line) => rest.push(line),
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) if !killed => {
                    let _ = std::fs::write(self.group.join("cgroup.kill"), "1");
                    killed = true;
                    until = Instant::now() + Duration::from_secs(10);
                }
                Err(RecvTimeoutError::Timeout) => {
                    panic!("standard output never ended, 30 s after the run did")
                }
            }
        }
        let left = containments(&self.group, self.child.id());
        self.finished = true;
        retire(Some(std::mem::take(&mut self.group)));
        Finished { status, rest, stderr, left }
    }
}

/// Whether `path` stays absent for all of `limit`.
fn stays_absent(path: &Path, limit: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if path.exists() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    !path.exists()
}

/// Asserts that `out` succeeded and printed exactly `expected`.
fn printed(out: &Output, expected: &str) {
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), expected, "standard error: {}", text(&out.stderr));
}

/// Helpers every program below starts with.
const COMMON: &str = r#"
fn shown(r: null | IoError) -> str:
  if r is TimedOutError: return "timed out"
  if r is UnsupportedError: return "unsupported: " + r.message
  if r is IoError: return "error: " + r.message
  "settled"

// Whether `path` exists within about 20 s.
fn appears[fs, clock](path: str) -> bool:
  let tries = 0
  while tries < 2000:
    found <= fs.exists(path)
    if (found catch false): return true
    await clock.sleepMs(10)
    now tries = tries + 1
  false

// Whether `path` exists within about `ms` milliseconds: for a marker that
// a contained escapee would write, so the program, which holds the job's
// cgroup while it runs, sees for itself whether it did.
fn appearsWithin[fs, clock](path: str, ms: int) -> bool:
  let waited = 0
  while waited < ms:
    found <= fs.exists(path)
    if (found catch false): return true
    await clock.sleepMs(10)
    now waited = waited.add(10, saturate)
  false
"#;

/// Item 1's wrapper: it starts a sleeper that leads a process group of its
/// own, writes `<marker>.up` at once and the marker named by its argument
/// after 2 s, then waits.
const WRAPPER: &str = r#"
fn main[args, proc]() -> null | IoError:
  marker = args.list().get(0) ?: ""
  up = marker + ".up"
  script = (
    "echo $$ > "
    + up
    + "; cat /proc/$$/cgroup >> "
    + up
    + "; sleep 2; echo slept >> "
    + up
    + "; echo done > "
    + marker
  )
  started <= proc.start("/bin/sh", args: ["-c", script], env: ["PATH=/usr/bin:/bin"], group: true)
  p = started!
  _ <= p.wait()
  null
"#;

/// Items 1 and 3's outer program: `<mode> <wrapper> <marker>`. It starts
/// the wrapper (`group: true`, and `contain:` unless the mode is "group"),
/// and once the sleeper has written `<marker>.up` it kills: "group", the
/// wrapper's group (the control), then waits for the marker and says
/// whether it appeared; "contain", the tree; "crash", the wrapper alone,
/// then the tree.
fn tree_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  words = args.list()
  mode = words.get(0) ?: ""
  wrapper = words.get(1) ?: ""
  marker = words.get(2) ?: ""
  contained = mode != "group"
  started <= proc.start(wrapper, args: [marker], group: true, contain: contained)
  p = started!
  up <= appears(marker + ".up")
  log(f'up: ${up}')
  if mode == "group":
    now p.killGroup(force: true)
    _ <= p.wait()
    log("group killed")
    // This program stays until the sleeper's marker appears, so its cgroup
    // holds a live process of the job while the orphaned sleeper runs:
    // the sandbox's sweep stops a process that no live job's cgroup holds.
    escaped <= appears(marker)
    log(f'escaped: ${escaped}')
    return null
  if mode == "crash":
    now p.kill(force: true)
    status <= p.wait()
    code = status!
    log(f'wrapper ended: ${code}')
  now p.killTree(force: true)!
  settled <= p.waitTree(timeout_ms: 5000)
  log(shown(settled))
  null
"#
}

/// `lsc test` drops each test's Process just as it ends, and a Process's
/// release removes its containment on a worker, which the program's end
/// does not wait for: before the end swept them (runtime/processes.lsc,
/// `lsc.contain_exit_sweep`), most runs left one empty `lsc-<pid>-<n>`,
/// and a long-lived unit gathered thousands (Nov 27 2026: 5,187 on one
/// PR sandbox host, which refused its admission). 200 runs, each in a cgroup
/// of the harness's own, so that no run's start sweeps another's (the
/// dead-pid sweep, `deadSweep`), leave none in any.
#[cfg(target_os = "linux")]
#[test]
fn many_lsc_test_runs_leave_no_containment() {
    if cgroup_or_skip("many_lsc_test_runs_leave_no_containment").is_none() {
        return;
    }
    let dir = fresh("many-lsc-test-runs");
    std::fs::write(dir.join("x.test.lsc"), "describe \"one\":\n  it \"passes\":\n    pass\n").unwrap();
    let mut groups = Vec::new();
    let mut failed = 0;
    for _ in 0..200 {
        let group = run_group().unwrap();
        let mut command = Command::new(lsc_test_compiler::path());
        command.current_dir(&dir).env("XDG_CACHE_HOME", dir.join("cache")).args(["test", "x.test.lsc"]);
        let mut child = prepared(command, Some(&group)).spawn().unwrap();
        let stdout = drained(Box::new(child.stdout.take().unwrap()));
        let stderr = drained(Box::new(child.stderr.take().unwrap()));
        let status = ended(&mut child, Instant::now(), Some(&group));
        let _ = collected(&stdout, Some(&group), "standard output");
        let err = collected(&stderr, Some(&group), "standard error");
        if !status.success() {
            failed += 1;
            eprintln!("lsc test failed: {}", text(&err));
        }
        groups.push(group);
    }
    let mut left: Vec<String> = Vec::new();
    for group in &groups {
        left.extend(
            std::fs::read_dir(group)
                .unwrap()
                .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .filter(|name| name.starts_with("lsc-")),
        );
    }
    for group in groups {
        retire(Some(group));
    }
    assert_eq!(failed, 0, "lsc test failed on {failed} of 200 runs");
    assert!(left.is_empty(), "200 lsc test runs left {} containments, as {:?}", left.len(), left.first());
}

/// A program SIGKILL or SIGTERM ends (one that does not catch it) never
/// runs its end's sweep, so a containment it held stays once what ran in
/// it ends. The next contained start in the
/// same cgroup removes it, as its pid no longer lives and nothing runs in
/// it (runtime/processes.lsc, `deadSweep`).
#[cfg(target_os = "linux")]
#[test]
fn a_killed_programs_ended_containment_goes_at_the_next_contained_start() {
    if cgroup_or_skip("a_killed_programs_ended_containment_goes_at_the_next_contained_start").is_none() {
        return;
    }
    let dir = fresh("killed-holder");
    let holder = built(
        &dir,
        "holder",
        "fn main[proc, log, clock]() -> null | IoError:\n  p <= proc.start(\"/bin/sleep\", args: [\"1\"], contain: true)\n  if p is IoError: return p\n  log(\"started\")\n  await clock.sleepMs(30000)\n  _ <= p.wait()\n  null\n",
    );
    let starter = built(
        &dir,
        "starter",
        "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: [], contain: true)\n  if p is IoError: return p\n  _ <= p.wait()\n  null\n",
    );
    // SIGKILL, and SIGTERM, which the holder does not catch: neither runs
    // the end's sweep.
    for signal in [9, 15] {
        let group = run_group().unwrap();
        let mut child = prepared(command(&holder, &[] as &[&str]), Some(&group)).spawn().unwrap();
        let pid = child.id();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        assert_eq!(line, "started\n");
        let held = containments(&group, pid);
        assert_eq!(held, [format!("lsc-{pid}-0")], "while the holder runs");
        kill(pid as i32, signal);
        child.wait().unwrap();
        assert!(
            settles(&group.join(&held[0]), Duration::from_secs(10)),
            "the containment's sleep never ended"
        );
        assert_eq!(containments(&group, pid), held, "signal {signal} ran no sweep");
        let mut next = prepared(command(&starter, &[] as &[&str]), Some(&group)).spawn().unwrap();
        let status = ended(&mut next, Instant::now(), Some(&group));
        let left = containments(&group, pid);
        retire(Some(group));
        assert!(status.success(), "{status:?}");
        assert_eq!(
            left,
            Vec::<String>::new(),
            "after signal {signal}, the next contained start kept the dead holder's containment"
        );
    }
}

/// The holder's lock keeps its folder. A pid seen from another pid
/// namespace can read as dead while its holder lives, so a contained start
/// removes a dead pid's empty containment only where its LOCK_EX is free
/// (runtime/processes.lsc, `deadSweep`; the holder takes it in
/// `containOpened`). Here the test holds that lock on a planted
/// `lsc-<pid of a reaped child>-0`: a contained start keeps the folder,
/// and, once the lock goes, removes it.
#[cfg(target_os = "linux")]
#[test]
fn a_dead_pids_containment_whose_lock_is_held_stays() {
    use std::os::fd::AsRawFd;
    if cgroup_or_skip("a_dead_pids_containment_whose_lock_is_held_stays").is_none() {
        return;
    }
    let dir = fresh("locked-holder");
    let starter = built(
        &dir,
        "starter",
        "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: [], contain: true)\n  if p is IoError: return p\n  _ <= p.wait()\n  null\n",
    );
    let mut reaped = Command::new("true").spawn().unwrap();
    let dead = reaped.id();
    reaped.wait().unwrap();
    let group = run_group().unwrap();
    let planted = group.join(format!("lsc-{dead}-0"));
    std::fs::create_dir(&planted).unwrap();
    let held = std::fs::File::open(&planted).unwrap();
    // LOCK_EX (2), as a live holder keeps it.
    assert_eq!(flock(held.as_raw_fd(), 2), 0, "the test could not lock {}", planted.display());
    let start = |label: &str| {
        let mut next = prepared(command(&starter, &[] as &[&str]), Some(&group)).spawn().unwrap();
        let status = ended(&mut next, Instant::now(), Some(&group));
        assert!(status.success(), "{label}: {status:?}");
    };
    start("while the lock is held");
    let kept = planted.is_dir();
    drop(held);
    start("once the lock is gone");
    let gone = !planted.exists();
    retire(Some(group));
    assert!(kept, "a contained start removed a dead pid's containment whose lock was held");
    assert!(gone, "a contained start kept a dead pid's empty containment once its lock was free");
}

/// Item 1. With `group:`, the nested group outlives `killGroup` (the
/// control, which passes on main). With `contain:`, `killTree` ends it and
/// `waitTree` says so; on main this half does not compile.
#[cfg(target_os = "linux")]
#[test]
fn contain_kills_what_a_group_kill_misses() {
    let dir = fresh("tree");
    let wrapper = built(&dir, "wrapper", WRAPPER);
    let exe = built(&dir, "outer", &tree_program());
    let control = dir.join("group.marker");
    let out = run(command(&exe, &[os("group"), wrapper.as_os_str(), control.as_os_str()]));
    // The control: the sleeper's record (its pid, its cgroup, and `slept`
    // once its sleep ended) says where it ran and how far it got.
    eprintln!(
        "control record: group kill: {:?}",
        std::fs::read_to_string(dir.join("group.marker.up")).unwrap_or_default()
    );
    printed(&out, "up: true\ngroup killed\nescaped: true\n");
    assert!(control.exists(), "the control: a group kill should miss the nested group");
    let Some(_own) = cgroup_or_skip("contain_kills_what_a_group_kill_misses") else { return };
    let marker = dir.join("contain.marker");
    let out = run(command(&exe, &[os("contain"), wrapper.as_os_str(), marker.as_os_str()]));
    printed(&out, "up: true\nsettled\n");
    assert!(stays_absent(&marker, Duration::from_secs(4)), "the contained sleeper outlived killTree");
}

/// Item 3: the wrapper alone is SIGKILLed first, so nothing of its own
/// cleanup runs; `killTree` still reaches the sleeper's group.
#[cfg(target_os = "linux")]
#[test]
fn contain_survives_a_crash_of_the_middle() {
    let Some(_own) = cgroup_or_skip("contain_survives_a_crash_of_the_middle") else { return };
    let dir = fresh("crash");
    let wrapper = built(&dir, "wrapper", WRAPPER);
    let exe = built(&dir, "outer", &tree_program());
    let marker = dir.join("crash.marker");
    let out = run(command(&exe, &[os("crash"), wrapper.as_os_str(), marker.as_os_str()]));
    printed(&out, "up: true\nwrapper ended: 137\nsettled\n");
    assert!(
        stays_absent(&marker, Duration::from_secs(4)),
        "the sleeper outlived its crashed wrapper and killTree"
    );
}

/// Item 2's program: `<mode> <dir>`. A shell starts a `setsid` grandchild
/// and a double-forked orphan, each writing a marker after 2 s, writes
/// `ready`, and becomes a sleep. The controls: "child" kills the child
/// alone, which both escape; "group" kills the shell's group, which the
/// `setsid` grandchild escapes and the orphan, still in the group, does
/// not; each control then waits for its escapees' markers and says which
/// appeared. "contain" kills the tree. Nothing is killed before each
/// escapee has written that it runs.
fn escape_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  words = args.list()
  mode = words.get(0) ?: ""
  dir = words.get(1) ?: ""
  // Each escapee records its pid and cgroup, then whether its sleep ended.
  setsid_up = dir + "/setsid-up"
  orphan_up = dir + "/orphan-up"
  script = (
    "setsid sh -c 'echo $$ > "
    + setsid_up
    + "; cat /proc/$$/cgroup >> "
    + setsid_up
    + "; sleep 2; echo slept >> "
    + setsid_up
    + "; echo a > "
    + dir
    + "/setsid' & (sh -c 'echo $$ > "
    + orphan_up
    + "; cat /proc/$$/cgroup >> "
    + orphan_up
    + "; sleep 2; echo slept >> "
    + orphan_up
    + "; echo b > "
    + dir
    + "/orphan' &); echo ready > "
    + dir
    + "/ready; exec sleep 30"
  )
  started <= proc.start(
    "/bin/sh"
    args: ["-c", script]
    env: ["PATH=/usr/bin:/bin"]
    group: true
    contain: mode == "contain"
  )
  p = started!
  // Each escapee says it runs before anything is killed.
  ready <= appears(dir + "/ready")
  setsid_ran <= appears(setsid_up)
  orphan_ran <= appears(orphan_up)
  all_up = ready and setsid_ran and orphan_ran
  log(f'ready: ${all_up}')
  // A control stays until its escapees' markers appear, so its cgroup holds
  // a live process of the job while the orphans run: the sandbox's sweep stops
  // a process that no live job's cgroup holds.
  if mode == "child":
    now p.kill(force: true)
    _ <= p.wait()
    log("child killed")
    setsid_escaped <= appears(dir + "/setsid")
    orphan_escaped <= appears(dir + "/orphan")
    log(f'setsid: ${setsid_escaped}, orphan: ${orphan_escaped}')
    return null
  if mode == "group":
    now p.killGroup(force: true)
    _ <= p.wait()
    log("group killed")
    setsid_escaped <= appears(dir + "/setsid")
    log(f'setsid: ${setsid_escaped}')
    return null
  now p.killTree(force: true)!
  settled <= p.waitTree(timeout_ms: 5000)
  log(shown(settled))
  null
"#
}

/// Item 2.
#[cfg(target_os = "linux")]
#[test]
fn contain_kills_setsid_and_double_fork_escapes() {
    let Some(_own) = cgroup_or_skip("contain_kills_setsid_and_double_fork_escapes") else { return };
    let exe = built(&fresh("escape-build"), "escape", &escape_program());
    // The controls: each escapee's record (its pid, its cgroup, and `slept`
    // once its sleep ended) says where it ran and how far it got.
    let record = |dir: &Path, name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    let control = fresh("escape-child");
    let out = run(command(&exe, &[os("child"), control.as_os_str()]));
    eprintln!(
        "control records: child kill: {:?} {:?}",
        record(&control, "setsid-up"),
        record(&control, "orphan-up")
    );
    printed(&out, "ready: true\nchild killed\nsetsid: true, orphan: true\n");
    let control = fresh("escape-group");
    let out = run(command(&exe, &[os("group"), control.as_os_str()]));
    eprintln!("control records: group kill: {:?}", record(&control, "setsid-up"));
    printed(&out, "ready: true\ngroup killed\nsetsid: true\n");
    let dir = fresh("escape-contain");
    let out = run(command(&exe, &[os("contain"), dir.as_os_str()]));
    printed(&out, "ready: true\nsettled\n");
    assert!(
        stays_absent(&dir.join("setsid"), Duration::from_secs(4)),
        "the setsid grandchild outlived killTree"
    );
    assert!(!dir.join("orphan").exists(), "the double-forked orphan outlived killTree");
}

/// Item 4's program: `<marker>`. A contained shell writes the marker after
/// 1 s and ends. The first `waitTree` ends at its deadline; the second at
/// the event, and the program prints how long after the marker's write.
fn settle_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  marker = args.list().get(0) ?: ""
  script = "sleep 1; echo done > " + marker
  started <= proc.start("/bin/sh", args: ["-c", script], env: ["PATH=/usr/bin:/bin"], contain: true)
  p = started!
  first <= p.waitTree(timeout_ms: 300)
  log("first: " + shown(first))
  second <= p.waitTree(timeout_ms: 10000)
  settled_at = clock.nowMs()
  log("second: " + shown(second))
  info <= fs.info(marker)
  written = info!.modifiedMs
  log(f'lag: ${settled_at.sub(written, saturate)}')
  null
"#
}

/// Item 4.
#[cfg(target_os = "linux")]
#[test]
fn wait_tree_settles_on_the_event() {
    let Some(_own) = cgroup_or_skip("wait_tree_settles_on_the_event") else { return };
    let dir = fresh("settle");
    let exe = built(&dir, "settle", &settle_program());
    let out = run(command(&exe, &[dir.join("marker")]));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let stdout = text(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    let [first, second, lag] = lines[..] else { panic!("printed {stdout:?}: {}", text(&out.stderr)) };
    assert_eq!((first, second), ("first: timed out", "second: settled"));
    let lag: i64 = lag.strip_prefix("lag: ").unwrap().parse().unwrap();
    assert!((-20..=200).contains(&lag), "settled {lag} ms after the last member's marker");
}

/// Item 5's program: `<dir>`. A contained shell traps TERM, writing `term`,
/// starts a sleep, then writes `ready` and waits on it; `killTree()` TERMs
/// each member. The sleep is forked before `ready`, so the walk lists it,
/// and the walk waits for its `sleeper-up`, written once it has left the
/// trapping shell's handlers by exec, so its TERM can't fall between the
/// fork and the exec.
fn term_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  dir = args.list().get(0) ?: ""
  script = (
    "trap 'echo term > "
    + dir
    + "/term; exit 0' TERM; sh -c 'echo up > "
    + dir
    + "/sleeper-up; exec sleep 30' & echo ready > "
    + dir
    + "/ready; wait"
  )
  started <= proc.start("/bin/sh", args: ["-c", script], env: ["PATH=/usr/bin:/bin"], contain: true)
  p = started!
  ready <= appears(dir + "/ready")
  sleeper_up <= appears(dir + "/sleeper-up")
  all_up = ready and sleeper_up
  log(f'ready: ${all_up}')
  now p.killTree()!
  settled <= p.waitTree(timeout_ms: 10000)
  log(shown(settled))
  null
"#
}

/// Item 5.
#[cfg(target_os = "linux")]
#[test]
fn kill_tree_term_reaches_each_member() {
    let Some(_own) = cgroup_or_skip("kill_tree_term_reaches_each_member") else { return };
    let dir = fresh("term");
    let exe = built(&dir, "program", &term_program());
    let out = run(command(&exe, &[&dir]));
    printed(&out, "ready: true\nsettled\n");
    assert_eq!(std::fs::read_to_string(dir.join("term")).unwrap(), "term\n");
}

/// Items 6 and 10's program: `<marker>`. A contained start of a shell that
/// would write the marker, then a contained `proc.output` of one that would
/// write `<marker>.output`; each prints its refusal.
fn refusal_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, log]() -> null | IoError:
  marker = args.list().get(0) ?: ""
  started <= proc.start("/bin/sh", args: ["-c", "echo ran > " + marker], contain: true)
  if started is UnsupportedError:
    log("unsupported: " + started.message)
  elif started is IoError:
    log("error: " + started.message)
  else:
    _ <= started.wait()
    log("started")
  out <= proc.output(
    "/bin/sh"
    args: ["-c", "echo ran > " + marker + ".output"]
    timeout_ms: 10000
    contain: true
  )
  if out is UnsupportedError:
    log("output unsupported: " + out.message)
  elif out is IoError:
    log("output error: " + out.message)
  else:
    log("output ran")
  null
"#
}

unsafe extern "C" {
    fn open(path: *const std::ffi::c_char, flags: i32, ...) -> i32;
    fn write(fd: i32, data: *const std::ffi::c_void, count: usize) -> isize;
    fn close(fd: i32) -> i32;
    fn fchmod(fd: i32, mode: u32) -> i32;
    fn getrlimit(resource: i32, limit: *mut Rlimit) -> i32;
    fn setrlimit(resource: i32, limit: *const Rlimit) -> i32;
    safe fn geteuid() -> u32;
}

/// A `struct rlimit`, as tests/cpu_limit/mod.rs declares it, so the two
/// declarations of setrlimit(2) agree.
#[repr(C)]
#[derive(Clone, Copy)]
struct Rlimit {
    cur: u64,
    max: u64,
}

/// Item 6's refusal, as `refusal_program` prints it in `group`: both the
/// start and `proc.output` refuse, naming the folder and the fix, and run
/// nothing.
fn refused_in(group: &Path, out: &Output, marker: &Path) {
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let stdout = text(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    let [start, output] = lines[..] else { panic!("printed {stdout:?}") };
    assert!(start.starts_with("unsupported: proc.start \"/bin/sh\": contain: "), "{stdout:?}");
    assert!(output.starts_with("output unsupported: proc.start \"/bin/sh\": contain: "), "{stdout:?}");
    for line in [start, output] {
        assert!(line.contains(&format!("{} is not writable", group.display())), "names the cgroup: {line:?}");
        assert!(line.contains("Delegate=yes"), "names the fix: {line:?}");
    }
    assert!(stays_absent(marker, Duration::from_millis(500)), "the refused start ran the shell");
    assert!(!marker.with_extension("output").exists(), "the refused proc.output ran the shell");
}

/// Item 6: the harness makes a child cgroup of its own, makes it
/// unwritable (0555), and moves the test program into it before exec;
/// then again with the folder writable and its `cgroup.procs` made
/// read-only (0444) once the program is in it.
#[cfg(target_os = "linux")]
#[test]
fn contain_refuses_an_unwritable_cgroup_and_starts_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let Some(own) = cgroup_or_skip("contain_refuses_an_unwritable_cgroup_and_starts_nothing") else { return };
    if geteuid() == 0 {
        eprintln!(
            "contain_refuses_an_unwritable_cgroup_and_starts_nothing: passes without running: root writes a 0555 folder"
        );
        return;
    }
    // Both modes keep the Linux delegation requirement, for start and output.
    for mode in ["true", ".tracked"] {
        let dir = fresh("refuse");
        let source = refusal_program().replace("contain: true", &format!("contain: {mode}"));
        let exe = built(&dir, "refuse", &source);
        let group = own.join(format!("proc-contain-refuse-{}", dir.file_name().unwrap().to_str().unwrap()));
        std::fs::create_dir(&group).unwrap();
        std::fs::set_permissions(&group, std::fs::Permissions::from_mode(0o555)).unwrap();
        let marker = dir.join("marker");
        // The program runs in that folder as its run's cgroup (`prepared`),
        // which goes at its end (`retire`).
        let out = run_in(command(&exe, &[&marker]), Some(group.clone()));
        refused_in(&group, &out, &marker);
        let procs = own.join(format!("proc-contain-procs-{}", dir.file_name().unwrap().to_str().unwrap()));
        std::fs::create_dir(&procs).unwrap();
        let marker = dir.join("procs-marker");
        let limits = Limits { lock_procs: true, ..Limits::default() };
        let out = run_with(command(&exe, &[&marker]), Some(procs.clone()), limits);
        refused_in(&procs, &out, &marker);
    }
}

/// Item 7's program: `<dir>`. It holds a contained child that has ended
/// until `go-1` appears, then releases it, then waits for `go-2`.
fn release_program() -> String {
    COMMON.to_string()
        + r#"
fn held[proc, fs, clock, log](dir: str) -> null | IoError:
  started <= proc.start("/bin/true", args: [], contain: true)
  p = started!
  _ <= p.wait()
  settled <= p.waitTree(timeout_ms: 10000)
  log("held: " + shown(settled))
  go <= appears(dir + "/go-1")
  log(f'go: ${go}')
  null

fn main[args, proc, fs, clock, log]() -> null | IoError:
  dir = args.list().get(0) ?: ""
  await held(dir)!
  log("released")
  go <= appears(dir + "/go-2")
  log(f'go: ${go}')
  null
"#
}

/// Item 7.
#[cfg(target_os = "linux")]
#[test]
fn release_removes_the_containment() {
    let Some(_own) = cgroup_or_skip("release_removes_the_containment") else { return };
    let dir = fresh("release");
    let exe = built(&dir, "release", &release_program());
    let Some(mut session) = Session::start("release_removes_the_containment", command(&exe, &[&dir])) else {
        return;
    };
    let pid = session.pid();
    assert_eq!(session.line(), "held: settled");
    assert_eq!(containments(session.group(), pid), [format!("lsc-{pid}-0")], "while the Process is held");
    std::fs::write(dir.join("go-1"), "").unwrap();
    assert_eq!(session.line(), "go: true");
    assert_eq!(session.line(), "released");
    assert_eq!(containments(session.group(), pid), Vec::<String>::new(), "once the Process is released");
    std::fs::write(dir.join("go-2"), "").unwrap();
    let Finished { status, rest, stderr, left, .. } = session.finish();
    assert!(status.success(), "{status:?}: {stderr}");
    assert_eq!(rest, ["go: true"]);
    assert_eq!(left, Vec::<String>::new());
}

/// The checker's answer to `source`, with `lsc check --dev`: whether it
/// passed, and its standard error.
fn checked(name: &str, source: &str) -> (bool, String) {
    let dir = fresh(name);
    let src = dir.join("check.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    (out.status.success(), text(&out.stderr))
}

fn refused(name: &str, source: &str, expected: &str) {
    let (passed, stderr) = checked(name, source);
    assert!(!passed && stderr.contains(expected), "{source}\nexpected {expected:?}, got:\n{stderr}");
}

fn passed(name: &str, source: &str) {
    let (passed, stderr) = checked(name, source);
    assert!(passed, "{source}\n{stderr}");
}

/// `source` built for node: whether it built, and its standard error.
fn node_built(name: &str, source: &str) -> (bool, String) {
    let dir = fresh(name);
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
    (out.status.success(), text(&out.stderr))
}

/// Item 9.
#[test]
fn the_checker_holds_contain_kill_tree_and_wait_tree() {
    let start = |rest: &str| {
        format!(
            "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: []{rest})\n  _ <= p!.wait()\n  null\n"
        )
    };
    passed("contain", &start(", contain: true"));
    passed(
        "contain-variable",
        "fn f[proc](c: bool) -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: [], contain: c)\n  _ <= p!.wait()\n  null\nfn main(): pass\n",
    );
    refused("contain-int", &start(", contain: 1"), "`proc.Contain`");
    let tree = |body: &str| format!("fn f[proc](p: Process) -> null | IoError:\n{body}\nfn main(): pass\n");
    passed("kill-force", &tree("  now p.killTree(force: true)!\n  null"));
    passed("kill-term", &tree("  now p.killTree()!\n  null"));
    passed("kill-bound", &tree("  killed = now p.killTree(force: false)\n  killed"));
    passed("wait", &tree("  r <= p.waitTree(timeout_ms: 1000)\n  r"));
    refused(
        "kill-no-now",
        &tree("  p.killTree(force: true)!\n  null"),
        "`killTree` changes its receiver; write `now",
    );
    refused(
        "kill-dropped",
        "fn f[proc](p: Process):\n  now p.killTree(force: true)\nfn main(): pass\n",
        "is dropped",
    );
    refused("kill-force-int", &tree("  now p.killTree(force: 1)!\n  null"), "bool");
    refused("wait-no-deadline", &tree("  r <= p.waitTree()\n  r"), "timeout_ms:");
    refused(
        "wait-unlabeled",
        &tree("  r <= p.waitTree(1000)\n  r"),
        "`waitTree` takes its deadline with the `timeout_ms:` label",
    );
    refused("wait-not-waited", &tree("  p.waitTree(timeout_ms: 1000)"), "waits for I/O");
    refused(
        "wait-dropped",
        "fn f[proc](p: Process):\n  await p.waitTree(timeout_ms: 1000)\nfn main(): pass\n",
        "is dropped",
    );
    // Node: each is a compile error that names it.
    let (built, stderr) = node_built("node-contain", &start(", contain: true"));
    assert!(!built && stderr.contains("contain:"), "node built `contain:`: {stderr}");
    let (built, stderr) = node_built("node-contain-false", &start(", contain: false"));
    assert!(built, "node refused `contain: false`: {stderr}");
    let (built, stderr) = node_built(
        "node-kill-tree",
        "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: [])\n  q = p!\n  now q.killTree(force: true)!\n  null\n",
    );
    assert!(!built && stderr.contains("killTree"), "node built `killTree`: {stderr}");
    let (built, stderr) = node_built(
        "node-wait-tree",
        "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: [])\n  r <= p!.waitTree(timeout_ms: 100)\n  r\n",
    );
    assert!(!built && stderr.contains("waitTree"), "node built `waitTree`: {stderr}");
}

/// Item 9: `proc.output`'s `contain:` takes `proc.Contain`, a misnamed label
/// says to write it, and node refuses it at the call (but the literal
/// `false`) and builds a call without it, whose hidden module then has no
/// tree method. And a follow-up: a written `confine: null` beside
/// `contain:` is the error it is without `contain:`, not "no OS rules".
#[test]
fn the_checker_holds_output_contain() {
    let output = |rest: &str| {
        format!(
            "fn main[proc]() -> null | IoError:\n  o <= proc.output(\"/bin/true\", args: [], timeout_ms: 1000{rest})\n  if o is IoError: return o\n  null\n"
        )
    };
    passed("output-contain", &output(", contain: true"));
    passed("output-contain-group", &output(", group: true, contain: true"));
    passed(
        "output-contain-variable",
        "fn f[proc](c: bool) -> null | IoError:\n  o <= proc.output(\"/bin/true\", args: [], timeout_ms: 1000, contain: c)\n  if o is IoError: return o\n  null\nfn main(): pass\n",
    );
    refused("output-contain-int", &output(", contain: 1"), "`proc.Contain`");
    refused("output-contained", &output(", contained: true"), "write `contain: true`");
    let (built, stderr) = node_built("node-output-contain", &output(", contain: true"));
    assert!(!built, "node built `proc.output` with `contain:`");
    assert!(stderr.contains("`proc.output` with `contain:`"), "names it: {stderr}");
    assert!(stderr.contains(":2:"), "at the call's line: {stderr}");
    assert!(!stderr.contains("lsc-builtin"), "shows a hidden name: {stderr}");
    let (built, stderr) = node_built("node-output-contain-false", &output(", contain: false"));
    assert!(built, "node refused `contain: false`: {stderr}");
    let (built, stderr) = node_built("node-output-plain", &output(""));
    assert!(built, "node refused a `proc.output` call without `contain:`: {stderr}");
    let start = |rest: &str| {
        format!(
            "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: []{rest})\n  _ <= p!.wait()\n  null\n"
        )
    };
    let (alone, alone_stderr) = checked("confine-null", &start(", confine: null"));
    let (beside, beside_stderr) = checked("confine-null-contain", &start(", confine: null, contain: true"));
    assert!(!alone, "`confine: null` checked: {alone_stderr}");
    assert!(!beside, "`confine: null` beside `contain:` checked as no OS rules");
    // Each file is in a folder of its own: the error after its place.
    let first = |stderr: &str| {
        let line = stderr.lines().find(|line| line.contains("error:")).unwrap_or_default();
        line.split_once("error:").map(|(_, message)| message.to_string()).unwrap_or_default()
    };
    assert!(!first(&alone_stderr).is_empty(), "no error line: {alone_stderr}");
    assert_eq!(first(&beside_stderr), first(&alone_stderr), "the same error with and without `contain:`");
}

/// A child started without `contain:` has no tree: `killTree` and
/// `waitTree` give `UnsupportedError` (by design). This
/// needs no cgroup, and runs on macOS too, so it starts /usr/bin/true,
/// which both have: macOS has no /bin/true (darwin-confine's run at
/// 8c45bab on a macOS CI host, Nov 26 2026).
const UNCONTAINED: &str = r#"
fn shown(r: null | IoError) -> str:
  if r is UnsupportedError: return "unsupported: " + r.message
  if r is IoError: return "error: " + r.message
  "settled"

fn main[proc, log]() -> null | IoError:
  started <= proc.start("/usr/bin/true", args: [])
  p = started!
  _ <= p.wait()
  killed = now p.killTree(force: true)
  log("killTree: " + shown(killed))
  settled <= p.waitTree(timeout_ms: 1000)
  log("waitTree: " + shown(settled))
  null
"#;

#[test]
fn a_child_started_without_contain_has_no_tree() {
    let exe = built(&fresh("uncontained"), "uncontained", UNCONTAINED);
    let out = run(Command::new(&exe));
    let refusal = "unsupported: the child was started without `contain: true` or `contain: .tracked`, so it has no tree";
    printed(&out, &format!("killTree: {refusal}\nwaitTree: {refusal}\n"));
}

/// Item 10: macOS refuses `contain: true` and starts nothing; the group
/// control of item 1 still holds there.
#[cfg(target_os = "macos")]
#[test]
fn macos_refuses_contain_and_starts_nothing() {
    let dir = fresh("macos");
    let exe = built(&dir, "refuse", &refusal_program());
    let marker = dir.join("marker");
    let out = run(command(&exe, &[&marker]));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.starts_with("unsupported: proc.start \"/bin/sh\": contain: macOS"), "{stdout:?}");
    assert!(
        stdout.contains("\noutput unsupported: proc.start \"/bin/sh\": contain: macOS"),
        "proc.output refuses too: {stdout:?}"
    );
    assert!(stdout.contains("contain: .tracked"), "strict refusal names the opt-in: {stdout:?}");
    assert!(stays_absent(&marker, Duration::from_millis(500)), "the refused start ran the shell");
    assert!(!marker.with_extension("output").exists(), "the refused proc.output ran the shell");
    let wrapper = built(&dir, "wrapper", WRAPPER);
    let outer = built(&dir, "outer", &tree_program());
    let control = dir.join("group.marker");
    let out = run(command(&outer, &[os("group"), wrapper.as_os_str(), control.as_os_str()]));
    printed(&out, "up: true\ngroup killed\nescaped: true\n");
    assert!(control.exists(), "the control: a group kill should miss the nested group");
}

/// The intermediary must really be a separately compiled main[proc], not
/// a function in a test bundle whose generated entry already has env/args.
#[cfg(target_os = "macos")]
#[test]
fn macos_proc_only_main_preserves_its_tracking_token_with_env_empty() {
    let dir = fresh("macos-proc-only");
    let helper = built(
        &dir,
        "proc-only",
        r#"// Standalone Darwin fixture: this entry MUST have only [proc], not [env],
// [args], [fs] or [log]. A generated startup that captures the containment
// marker only while setting up one of those other capabilities loses it.
// Compiled directly by tests/proc_contain.rs (macos_proc_only_main_preserves_its_tracking_token_with_env_empty) and started tracked.
fn main[proc]() -> int in 0..255:
  got <= proc.output("/usr/bin/env", args: [], env: [], timeout_ms: 5000)
  if got is IoError: return 2
  if got.status != 0: return 3
  if not got.stdout.textLossy().contains("__LSC_CONTAIN="): return 4
  0
"#,
    );
    let source = format!(
        r#"
fn main[proc, log]() -> null | IoError:
  got <= proc.output({helper:?}, args: [], env: [], timeout_ms: 10000, contain: .tracked)
  log(got!.status)
  null
"#,
        helper = helper.to_str().unwrap()
    );
    let exe = built(&dir, "driver", &source);
    let out = run(Command::new(&exe));
    printed(&out, "0\n");
}

/// Process-only startup keeps canonical marker bytes, not a heap-backed
/// environment snapshot. Exercise malformed/duplicate inputs and more than
/// eight tokens while the separately compiled checked program has no args/env.
#[cfg(target_os = "macos")]
#[test]
fn macos_proc_only_startup_retains_no_heap_blocks_with_a_tracking_token() {
    let dir = fresh("macos-proc-only-checked-heap");
    let tokens: Vec<String> = (1..=10).map(|n| format!("{n:016x}")).collect();
    let inherited = format!("bad,{},0123456789ABCDEF,{}", tokens.join(","), tokens[8]);
    let expected = format!("__LSC_CONTAIN={}\n", tokens[2..].join(","));
    let source = format!(
        r#"
fn main[proc]() -> int in 0..255:
  got <= proc.output("/usr/bin/env", args: [], env: [], timeout_ms: 5000)
  if got is IoError: return 2
  if got.status != 0: return 3
  if got.stdout.textLossy() != {expected:?}: return 4
  0
"#
    );
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let built =
        lsc(&["build", "--dev", "--checked-heap", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(built.status.success(), "checked proc-only build: {}", text(&built.stderr));
    let mut cmd = Command::new(&exe);
    cmd.env_clear()
        .env("LSC_CPU_WORKERS", "2")
        .env("__LSC_CONTAIN", inherited)
        .env("CONTAIN_UNRELATED_STARTUP_ENTRY", "must-not-be-snapshotted");
    let out = run(cmd);
    assert!(out.status.success(), "checked proc-only run: {:?}: {}", out.status, text(&out.stderr));
    assert!(out.stdout.is_empty(), "unexpected stdout: {}", text(&out.stdout));
    assert_eq!(text(&out.stderr), "heap: 0 blocks live\n", "startup retained heap blocks");
}

/// Exec needs stdio, but neither capability here should initialize argv/envp.
/// No start/output operation, env or args capability can mask a missing exec
/// startup export in this separately compiled intermediary.
#[cfg(target_os = "macos")]
#[test]
fn macos_proc_exec_preserves_its_tracking_token_with_env_empty() {
    let dir = fresh("macos-proc-exec-only");
    let helper = built(
        &dir,
        "proc-exec-only",
        r#"
fn main[proc, stdio]() -> null | IoError:
  failed <= proc.exec(
    "/bin/sh"
    args: ["-c", "case \${__LSC_CONTAIN-} in ''|*[!0-9a-f]*) exit 7;; esac; test \${#__LSC_CONTAIN} -eq 16"]
    env: []
  )
  failed
"#,
    );
    let source = format!(
        r#"
fn main[proc, log]() -> null | IoError:
  got <= proc.output({helper:?}, args: [], env: [], timeout_ms: 10000, contain: .tracked)
  log(got!.status)
  null
"#,
        helper = helper.to_str().unwrap()
    );
    let exe = built(&dir, "driver", &source);
    printed(&run(Command::new(&exe)), "0\n");
}

/// Item 11's first program: `<dir>`. Four contained loops each start 300
/// sleeps as fast as the shell forks; the tree is killed while they fork.
/// Anything that outlives the kill is killed again, so the host keeps
/// nothing, and the test fails on the first answer.
fn forks_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  dir = args.list().get(0) ?: ""
  forks = "i=0; while [ $i -lt 300 ]; do sleep 30 & i=$((i+1)); done; wait"
  script = (
    "("
    + forks
    + ") & ("
    + forks
    + ") & ("
    + forks
    + ") & ("
    + forks
    + ") & echo ready > "
    + dir
    + "/ready; wait"
  )
  started <= proc.start("/bin/sh", args: ["-c", script], env: ["PATH=/usr/bin:/bin"], contain: true)
  p = started!
  ready <= appears(dir + "/ready")
  await clock.sleepMs(20)
  now p.killTree(force: true)!
  settled <= p.waitTree(timeout_ms: 10000)
  log(f'ready: ${ready}')
  log("forks: " + shown(settled))
  if settled is IoError:
    now p.killTree(force: true)!
    again <= p.waitTree(timeout_ms: 10000)
    log("again: " + shown(again))
  null
"#
}

/// Item 11, the race between fork and `cgroup.kill` (stable 6.12.16's
/// "cgroup: fix race between fork and cgroup.kill").
#[cfg(target_os = "linux")]
#[test]
fn kill_tree_ends_members_that_fork_in_a_tight_loop() {
    let Some(_own) = cgroup_or_skip("kill_tree_ends_members_that_fork_in_a_tight_loop") else { return };
    let dir = fresh("forks");
    let exe = built(&dir, "forks", &forks_program());
    let out = run(command(&exe, &[&dir]));
    printed(&out, "ready: true\nforks: settled\n");
}

/// Item 11's second program: `<test binary> <dir> [forks]`. It starts this
/// test binary's `contain_helper_leader_exits` contained, waits for it to
/// say its leader thread has exited, and kills the tree once. With `forks`,
/// the helper's surviving thread then forks sleepers as fast as it can, so
/// forks land while the kill runs.
fn threads_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  words = args.list()
  helper = words.get(0) ?: ""
  dir = words.get(1) ?: ""
  vars = if (words.get(2) ?: "") == "forks":
    ["PROC_CONTAIN_HELPER=" + dir, "PROC_CONTAIN_HELPER_FORKS=1"]
  else:
    ["PROC_CONTAIN_HELPER=" + dir]
  started <= proc.start(
    helper
    args: ["contain_helper_leader_exits", "--exact", "--nocapture", "--test-threads=1"]
    env: vars
    contain: true
  )
  p = started!
  ready <= appears(dir + "/ready")
  log(f'ready: ${ready}')
  now p.killTree(force: true)!
  settled <= p.waitTree(timeout_ms: 10000)
  log("threads: " + shown(settled))
  if settled is IoError:
    now p.killTree(force: true)!
    again <= p.waitTree(timeout_ms: 10000)
    log("again: " + shown(again))
  null
"#
}

/// exit(2), which ends the calling thread alone, and tgkill(2).
const SYS_EXIT: i64 = syscall_numbers::exit() as i64;
const SYS_TGKILL: i64 = syscall_numbers::tgkill() as i64;

unsafe extern "C" {
    fn syscall(number: i64, ...) -> i64;
}

/// SIGUSR1's handler for `contain_helper_leader_exits`: it ends the
/// thread it runs on, the leader, alone, with no unwinding.
extern "C" fn end_this_thread(_: i32) {
    // SAFETY: the exit system call (SYS_EXIT, not libc's exit) ends only
    // this thread; it is one system call that takes no lock and allocates
    // nothing, though POSIX's list names only _exit and _Exit.
    unsafe {
        syscall(SYS_EXIT, 0);
    }
}

unsafe extern "C" {
    fn fork() -> i32;
    fn sleep(seconds: u32) -> u32;
}

/// Up to `count` children of this process, forked as fast as it can, each
/// sleeping until a signal ends it: forks that land while `killTree` runs.
fn fork_sleepers(count: usize) {
    for _ in 0..count {
        // SAFETY: the child calls only sleep(3), which is
        // async-signal-safe, until a signal ends it.
        let pid = unsafe { fork() };
        if pid == 0 {
            loop {
                // SAFETY: as above.
                unsafe {
                    sleep(30);
                }
            }
        }
        if pid < 0 {
            break;
        }
    }
}

/// Item 11's helper, which passes at once in an ordinary run. With
/// `PROC_CONTAIN_HELPER=<dir>` it is the multi-threaded member whose leader
/// thread exits: a second thread sleeps, the leader thread ends by exit(2)
/// alone, and once /proc shows the leader a zombie it writes `<dir>/ready`
/// and sleeps 30 s more, then writes `<dir>/survived`. With
/// `PROC_CONTAIN_HELPER_FORKS=1` too, the second thread forks 1,000
/// sleepers after `ready` (`fork_sleepers`).
#[cfg(target_os = "linux")]
#[test]
fn contain_helper_leader_exits() {
    let Some(dir) = std::env::var_os("PROC_CONTAIN_HELPER") else { return };
    let dir = PathBuf::from(dir);
    let forks = std::env::var_os("PROC_CONTAIN_HELPER_FORKS").is_some();
    let survivor = std::thread::spawn(move || {
        let pid = std::process::id();
        let leader = format!("/proc/{pid}/task/{pid}/stat");
        let started = Instant::now();
        let mut gone = false;
        while started.elapsed() < Duration::from_secs(10) {
            let stat = std::fs::read_to_string(&leader).unwrap_or_default();
            if stat.rsplit(')').next().is_some_and(|rest| rest.trim_start().starts_with('Z')) {
                gone = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        std::fs::write(dir.join("ready"), if gone { "leader gone" } else { "leader alive" }).unwrap();
        if forks {
            fork_sleepers(1000);
        }
        std::thread::sleep(Duration::from_secs(30));
        std::fs::write(dir.join("survived"), "").unwrap();
    });
    let pid = std::process::id() as i64;
    // SAFETY: signal(2) installs a handler that only makes exit(2), and
    // tgkill(2) sends SIGUSR1 (10) to this process's leader thread.
    unsafe {
        signal(10, end_this_thread as *const () as usize);
        syscall(SYS_TGKILL, pid, pid, 10i64);
    }
    survivor.join().unwrap();
}

/// Item 11, threads that outlive their leader (commit 2152c755f76a).
#[cfg(target_os = "linux")]
#[test]
fn kill_tree_ends_threads_that_outlive_their_leader() {
    let Some(_own) = cgroup_or_skip("kill_tree_ends_threads_that_outlive_their_leader") else { return };
    let dir = fresh("threads");
    let exe = built(&dir, "threads", &threads_program());
    let helper = std::env::current_exe().unwrap();
    let out = run(command(&exe, &[helper.as_os_str(), dir.as_os_str()]));
    let ready = std::fs::read_to_string(dir.join("ready")).unwrap_or_default();
    assert_eq!(ready, "leader gone", "the helper's leader thread should exit first: {}", text(&out.stderr));
    printed(&out, "ready: true\nthreads: settled\n");
    assert!(!dir.join("survived").exists());
}

/// Item 12's program: `middle <dir>` starts a contained shell that traps
/// TERM, writing `term`, starts a sleep (which writes `sleeper-up` once it
/// has left the shell's handlers by exec) before it writes `ready`, and
/// waits for it; `outer <force|term> <self>
/// <dir>` starts the middle contained, says when the shell is ready, and
/// kills the whole tree once the test, having looked at the containments,
/// writes `go`.
fn nest_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  words = args.list()
  if (words.get(0) ?: "") == "middle":
    inner = words.get(1) ?: ""
    script = (
      "trap 'echo term > "
      + inner
      + "/term; exit 0' TERM; sh -c 'echo up > "
      + inner
      + "/sleeper-up; exec sleep 30' & echo ready > "
      + inner
      + "/ready; wait"
    )
    started <= proc.start("/bin/sh", args: ["-c", script], env: ["PATH=/usr/bin:/bin"], contain: true)
    p = started!
    _ <= p.wait()
    return null
  how = words.get(1) ?: ""
  middle = words.get(2) ?: ""
  dir = words.get(3) ?: ""
  started <= proc.start(middle, args: ["middle", dir], contain: true)
  p = started!
  ready <= appears(dir + "/ready")
  sleeper_up <= appears(dir + "/sleeper-up")
  all_up = ready and sleeper_up
  log(f'ready: ${all_up}')
  go <= appears(dir + "/go")
  log(f'go: ${go}')
  if how == "force":
    now p.killTree(force: true)!
  else:
    now p.killTree()!
  settled <= p.waitTree(timeout_ms: 10000)
  log(shown(settled))
  null
"#
}

/// Item 12.
#[cfg(target_os = "linux")]
#[test]
fn nested_containments_settle_with_one_kill() {
    let Some(_own) = cgroup_or_skip("nested_containments_settle_with_one_kill") else { return };
    let exe = built(&fresh("nest-build"), "nest", &nest_program());
    for how in ["force", "term"] {
        let dir = fresh(&format!("nest-{how}"));
        let Some(mut session) = Session::start(
            "nested_containments_settle_with_one_kill",
            command(&exe, &[os("outer"), os(how), exe.as_os_str(), dir.as_os_str()]),
        ) else {
            return;
        };
        let pid = session.pid();
        assert_eq!(session.line(), "ready: true", "{how}");
        // The program kills nothing until `go`.
        let held = containments(session.group(), pid);
        assert_eq!(held, [format!("lsc-{pid}-0")], "{how}");
        let nested: Vec<String> = std::fs::read_dir(session.group().join(&held[0]))
            .unwrap()
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.starts_with("lsc-"))
            .collect();
        assert_eq!(nested.len(), 1, "{how}: the middle's own containment: {nested:?}");
        std::fs::write(dir.join("go"), "").unwrap();
        assert_eq!(session.line(), "go: true", "{how}");
        let Finished { status, rest, stderr, left, .. } = session.finish();
        assert!(status.success(), "{how}: {status:?}: {stderr}");
        assert_eq!(rest, ["settled"], "{how}: {stderr}");
        assert_eq!(left, Vec::<String>::new(), "{how}: left after the release");
        let term = dir.join("term");
        if how == "term" {
            assert_eq!(
                std::fs::read_to_string(&term).unwrap(),
                "term\n",
                "the TERM walk missed the nested member"
            );
        } else {
            assert!(!term.exists(), "SIGKILL ran the trap");
        }
    }
}

/// A start with `confine:` and `contain:`: `<marker>`. The confined shell
/// starts a sleeper that writes `<marker>.up` at once and would write the
/// marker after 2 s; the tree is killed once it is up. `best_effort: true`
/// starts it with whichever of Landlock and seccomp this kernel has.
fn confined_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  marker = args.list().get(0) ?: ""
  grants = proc.grantsOf(["fs", "proc"], best_effort: true)!
  script = "(echo up > " + marker + ".up; /bin/sleep 2; echo done > " + marker + ") & /bin/sleep 30"
  started <= proc.start("/bin/sh", args: ["-c", script], confine: grants, contain: true)
  p = started!
  up <= appears(marker + ".up")
  log(f'up: ${up}')
  now p.killTree(force: true)!
  settled <= p.waitTree(timeout_ms: 5000)
  log(shown(settled))
  null
"#
}

#[cfg(target_os = "linux")]
#[test]
fn a_confined_start_can_be_contained() {
    let Some(_own) = cgroup_or_skip("a_confined_start_can_be_contained") else { return };
    let dir = fresh("confined");
    let exe = built(&dir, "confined", &confined_program());
    let marker = dir.join("marker");
    let out = run(command(&exe, &[&marker]));
    printed(&out, "up: true\nsettled\n");
    assert!(stays_absent(&marker, Duration::from_secs(3)), "the confined sleeper outlived killTree");
}

/// A program confined with `fs` and `proc` can itself contain a child:
/// its `fs.write` leaves
/// /sys/fs/cgroup out only without `proc` (runtime/sandbox.lsc,
/// `cgroupKeptOut`), so its `contain: true` makes its cgroup as on main.
/// The outer program starts `<inner> <marker>` confined with
/// `fs`, `proc`, `args`, `log` and `clock`, waits for it, and prints the
/// lines it wrote to `<marker>.said`.
fn confined_containing_program() -> String {
    r#"
fn main[args, proc, fs, log]() -> null | IoError:
  inner = args.list().get(0) ?: ""
  marker = args.list().get(1) ?: ""
  grants = proc.grantsOf(["fs", "proc", "args", "log", "clock"], best_effort: true)!
  started <= proc.start(inner, args: [marker], confine: grants)
  p = started!
  _ <= p.wait(timeout_ms: 60000)
  said <= fs.readTextStrict(marker + ".said")
  log(said catch "nothing said")
  null
"#
    .to_string()
}

/// The inner program: a contained sleeper, as `confined_program` starts,
/// but with no `confine:` of its own; it writes what it saw to
/// `<marker>.said`.
fn containing_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  marker = args.list().get(0) ?: ""
  script = "(echo up > " + marker + ".up; /bin/sleep 2; echo done > " + marker + ") & /bin/sleep 30"
  started <= proc.start("/bin/sh", args: ["-c", script], contain: true)
  if started is IoError:
    _ <= fs.writeText(marker + ".said", shown(started) + "\n")
    return null
  p = started
  up <= appears(marker + ".up")
  now p.killTree(force: true)!
  settled <= p.waitTree(timeout_ms: 5000)
  _ <= fs.writeText(marker + ".said", f'up: ${up}\n' + shown(settled) + "\n")
  null
"#
}

#[cfg(target_os = "linux")]
#[test]
fn a_program_confined_with_fs_and_proc_can_contain_a_child() {
    let Some(_own) = cgroup_or_skip("a_program_confined_with_fs_and_proc_can_contain_a_child") else {
        return;
    };
    let dir = fresh("confined-containing");
    let inner = built(&dir, "inner", &containing_program());
    let outer = built(&dir, "outer", &confined_containing_program());
    let marker = dir.join("marker");
    let out = run(command(&outer, &[&inner, &marker]));
    printed(&out, "up: true\nsettled\n\n");
    assert!(stays_absent(&marker, Duration::from_secs(3)), "the contained sleeper outlived killTree");
}

/// `tied:` with `contain:`:
/// the program starts a contained tied sleeper and a contained untied one,
/// each writing nothing, says `ready` with their pids and sleeps. Once the
/// test has seen each child alone in its own containment (its
/// `cgroup.procs`, not only the folder), it SIGKILLs the program alone, so none of its own
/// cleanup runs and nothing but the tie can end a child: the tied one's
/// containment must empty within 5 s, while the untied one's still runs a
/// second later (the control). The test then kills that one itself.
fn tied_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  tied <= proc.start("/bin/sleep", args: ["300"], contain: true, tied: true, stdout: "/dev/null")
  t = tied!
  free <= proc.start("/bin/sleep", args: ["300"], contain: true, tied: false, stdout: "/dev/null")
  f = free!
  log(f'ready ${t.pid} ${f.pid}')
  await clock.sleepMs(300000)
  null
"#
}

#[cfg(target_os = "linux")]
#[test]
fn a_contained_start_can_be_tied() {
    let Some(_own) = cgroup_or_skip("a_contained_start_can_be_tied") else { return };
    let dir = fresh("tied");
    let exe = built(&dir, "tied", &tied_program());
    let Some(mut session) = Session::start("a_contained_start_can_be_tied", command(&exe, &[&dir])) else {
        return;
    };
    let pid = session.pid();
    let ready = session.line();
    let children: Vec<u32> = ready
        .strip_prefix("ready ")
        .unwrap_or_else(|| panic!("{ready}"))
        .split(' ')
        .map(|p| p.parse().unwrap_or_else(|_| panic!("{ready}")))
        .collect();
    assert_eq!(children.len(), 2, "{ready}");
    let held = containments(session.group(), pid);
    assert_eq!(held, [format!("lsc-{pid}-0"), format!("lsc-{pid}-1")], "both starts are contained");
    // A folder alone proves nothing: each child must be the one process in
    // its own containment.
    for (child, name) in children.iter().zip(&held) {
        let procs = std::fs::read_to_string(session.group().join(name).join("cgroup.procs")).unwrap();
        assert_eq!(procs.trim(), child.to_string(), "child {child} is not alone in {name}");
    }
    let tied = session.group().join(&held[0]);
    let free = session.group().join(&held[1]);
    assert_eq!(kill(pid as i32, 9), 0, "the program could not be killed");
    assert!(settles(&tied, Duration::from_secs(5)), "the contained tied child outlived its program");
    assert!(!settles(&free, Duration::from_secs(1)), "the control: the contained untied child ended too");
    let _ = std::fs::write(free.join("cgroup.kill"), "1");
    assert!(settles(&free, Duration::from_secs(5)), "the untied child outlived its cgroup.kill");
    let Finished { status, .. } = session.finish();
    assert_eq!(std::os::unix::process::ExitStatusExt::signal(&status), Some(9), "{status:?}");
}

/// tests/proc_start_tied.rs's item 3 with `contain:`: `<marker> <armed>`. A contained tied shell with
/// `p.stopOnExit()` must get the cleanup's SIGTERM when `main` returns,
/// before the tie's SIGKILL. Only a child tied to the tie thread outlives
/// `main`'s return that long; one tied to the worker that called
/// `proc.start` is SIGKILLed first, which `a_contained_start_can_be_tied`
/// (a SIGKILL of the whole program) can't tell apart.
fn stop_on_exit_program() -> String {
    r#"
fn main[args, proc, clock, fs.read, log]():
  marker = args.list().get(0) ?: ""
  armed = args.list().get(1) ?: ""
  script = "trap 'echo term > " + marker + "; exit 0' TERM; echo armed > " + armed + "; while :; do /bin/sleep 0.05; done"
  started <= proc.start("/bin/sh", args: ["-c", script], stdout: "/dev/null", tied: true, contain: true)
  if started is IoError:
    log("child failed: " + started.message)
    return
  _ = started.stopOnExit()
  let waited = 0
  while waited < 30000:
    there <= fs.exists(armed)
    if there is bool and there: break
    await clock.sleepMs(20)
    now waited = waited + 20
  log("ready")
"#
    .to_string()
}

#[cfg(target_os = "linux")]
#[test]
fn a_contained_tied_child_gets_stop_on_exit_first() {
    let Some(_own) = cgroup_or_skip("a_contained_tied_child_gets_stop_on_exit_first") else { return };
    let dir = fresh("tied-stop");
    let exe = built(&dir, "tied-stop", &stop_on_exit_program());
    let marker = dir.join("marker");
    let armed = dir.join("armed");
    let out = run(command(&exe, &[&marker, &armed]));
    printed(&out, "ready\n");
    assert!(armed.exists(), "the child never set its trap");
    let said = std::fs::read_to_string(&marker).unwrap_or_default();
    assert_eq!(said.trim(), "term", "the contained tied child's TERM handler did not run before the tie");
}

/// Item 13's program: `<dir>`. Once `go-1` appears it starts a contained
/// sleeper and says so; once `go-2` appears it kills and settles it.
fn leftover_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  dir = args.list().get(0) ?: ""
  log("waiting")
  go <= appears(dir + "/go-1")
  started <= proc.start("/bin/sh", args: ["-c", "sleep 30"], env: ["PATH=/usr/bin:/bin"], contain: true)
  p = started!
  log(f'started: ${go}')
  go_again <= appears(dir + "/go-2")
  now p.killTree(force: true)!
  settled <= p.waitTree(timeout_ms: 10000)
  log(f'${go_again} ${shown(settled)}')
  null
"#
}

/// Item 13.
#[cfg(target_os = "linux")]
#[test]
fn a_leftover_name_is_never_adopted() {
    let Some(_own) = cgroup_or_skip("a_leftover_name_is_never_adopted") else { return };
    let dir = fresh("leftover");
    let exe = built(&dir, "leftover", &leftover_program());
    let Some(mut session) = Session::start("a_leftover_name_is_never_adopted", command(&exe, &[&dir])) else {
        return;
    };
    let pid = session.pid();
    assert_eq!(session.line(), "waiting");
    let group = session.group().to_path_buf();
    let leftover = group.join(format!("lsc-{pid}-0"));
    std::fs::create_dir(&leftover).unwrap();
    std::fs::write(dir.join("go-1"), "").unwrap();
    assert_eq!(session.line(), "started: true");
    assert_eq!(containments(&group, pid), [format!("lsc-{pid}-0"), format!("lsc-{pid}-1")]);
    assert_eq!(
        std::fs::read_to_string(leftover.join("cgroup.procs")).unwrap(),
        "",
        "the leftover was adopted"
    );
    let taken = std::fs::read_to_string(group.join(format!("lsc-{pid}-1")).join("cgroup.procs")).unwrap();
    assert!(!taken.is_empty(), "the child is not in the next name");
    std::fs::write(dir.join("go-2"), "").unwrap();
    let Finished { status, rest, stderr, left, .. } = session.finish();
    assert!(status.success(), "{status:?}: {stderr}");
    assert_eq!(rest, ["true settled"], "{stderr}");
    assert_eq!(left, [format!("lsc-{pid}-0")], "the release removed the leftover too");
}

/// The harness's own stop (`stop_run`) reaches its run's cgroup alone: a
/// populated folder in this process's cgroup, named as the run program's
/// first containment would be and holding another child of this test, is
/// left running, while the run and its own containment end.
#[cfg(target_os = "linux")]
#[test]
fn the_harness_stop_reaches_its_own_run_alone() {
    let Some(own) = cgroup_or_skip("the_harness_stop_reaches_its_own_run_alone") else { return };
    let dir = fresh("stop");
    let exe = built(&dir, "leftover", &leftover_program());
    let Some(mut session) =
        Session::start("the_harness_stop_reaches_its_own_run_alone", command(&exe, &[&dir]))
    else {
        return;
    };
    let pid = session.pid();
    assert_eq!(session.line(), "waiting");
    let stale = own.join(format!("lsc-{pid}-0"));
    std::fs::create_dir(&stale).unwrap();
    let mut bystander = Bystander {
        child: prepared(command(Path::new("/bin/sleep"), &["30"]), Some(stale.as_path())).spawn().unwrap(),
        folder: stale.clone(),
    };
    std::fs::write(dir.join("go-1"), "").unwrap();
    assert_eq!(session.line(), "started: true");
    let group = session.group().to_path_buf();
    assert_eq!(containments(&group, pid), [format!("lsc-{pid}-0")]);
    stop_run(&mut session.child, Some(group.as_path()));
    let _ = session.child.wait();
    let stopped = settles(&group, Duration::from_secs(10));
    // A signal still on its way would show within this.
    std::thread::sleep(Duration::from_millis(500));
    let alive = bystander.child.try_wait().unwrap().is_none();
    let held = std::fs::read_to_string(stale.join("cgroup.procs")).unwrap();
    let id = bystander.child.id();
    drop(bystander);
    retire(Some(group));
    assert!(stopped, "the run's cgroup still runs after the stop");
    assert!(alive, "the stop killed a process in a folder it did not make");
    assert_eq!(held.trim(), id.to_string());
}

/// A child of the test in a cgroup folder the test made, `folder`. Dropped
/// (at the test's end, or as a failed assertion unwinds), it ends through
/// that folder, never by a pid that `try_wait` may have let go, is reaped,
/// and the folder is retired.
struct Bystander {
    child: Child,
    folder: PathBuf,
}

impl Drop for Bystander {
    fn drop(&mut self) {
        let _ = std::fs::write(self.folder.join("cgroup.kill"), "1");
        let _ = self.child.wait();
        retire(Some(std::mem::take(&mut self.folder)));
    }
}

/// Item 8's stops: `<mode> <dir>`. A task starts a shell, contained unless
/// the mode is "group", and leading a process group (`group: true`) unless
/// it is "exited". The shell starts a `setsid` grandchild, which a group
/// kill misses, that records that it runs and writes `setsid` after 2 s;
/// then the shell writes `ready` and becomes a sleep, or in "exited" ends
/// at once, so the task holds a child, which leads no group, that has
/// ended while its tree runs (it waits on `waitTree` then). Once the
/// grandchild runs, the task is stopped
/// (`h.cancel()`). The program then waits 4 s for the grandchild's marker
/// and says whether it appeared: in "group", the control, it does, as a
/// stopped task kills the group alone; contained, it must not. The program
/// stays meanwhile, so its cgroup holds a live process of the job while
/// any escapee would run (the sandbox's sweep, above).
fn stop_program() -> String {
    COMMON.to_string()
        + r#"
fn hold[proc](mode: str, dir: str) -> null | IoError:
  rest = if mode == "exited": "" else: "; exec sleep 30"
  script = (
    "setsid sh -c 'echo $$ > "
    + dir
    + "/setsid-up; sleep 2; echo slept >> "
    + dir
    + "/setsid-up; echo a > "
    + dir
    + "/setsid' & echo ready > "
    + dir
    + "/ready"
    + rest
  )
  started <= proc.start(
    "/bin/sh"
    args: ["-c", script]
    env: ["PATH=/usr/bin:/bin"]
    group: mode != "exited"
    contain: mode != "group"
  )
  p = started!
  _ <= p.wait()
  settled <= p.waitTree(timeout_ms: 30000)
  settled

fn main[args, proc, fs, clock, log, task]() -> null | IoError:
  words = args.list()
  mode = words.get(0) ?: ""
  dir = words.get(1) ?: ""
  h = task hold(mode, dir)
  ready <= appears(dir + "/ready")
  up <= appears(dir + "/setsid-up")
  all_up = ready and up
  log(f'ready: ${all_up}')
  r <= h.cancel()
  stopped = if r is CancelledError: "cancelled" else: "ended"
  log("stopped: " + stopped)
  escaped <= appearsWithin(dir + "/setsid", 4000)
  log(f'setsid: ${escaped}')
  null
"#
}

/// Item 8: a task stopped while it holds a contained child kills the
/// child's tree, whether the child still runs and leads a group
/// ("contain") or has ended, leading none, while its tree runs ("exited"),
/// as a stopped task kills a group leader's group. The control: a group
/// kill misses the `setsid` grandchild.
#[cfg(target_os = "linux")]
#[test]
fn a_stopped_task_kills_its_tree() {
    let Some(_own) = cgroup_or_skip("a_stopped_task_kills_its_tree") else { return };
    let exe = built(&fresh("stop-build"), "stop", &stop_program());
    let control = fresh("stop-group");
    let out = run(command(&exe, &[os("group"), control.as_os_str()]));
    eprintln!(
        "control record: group kill: {:?}",
        std::fs::read_to_string(control.join("setsid-up")).unwrap_or_default()
    );
    printed(&out, "ready: true\nstopped: cancelled\nsetsid: true\n");
    let mut got = Vec::new();
    for mode in ["contain", "exited"] {
        let dir = fresh(&format!("stop-{mode}"));
        let out = run(command(&exe, &[os(mode), dir.as_os_str()]));
        assert!(out.status.success(), "{mode}: {:?}: {}", out.status, text(&out.stderr));
        got.push((mode, text(&out.stdout)));
    }
    let expected = "ready: true\nstopped: cancelled\nsetsid: false\n";
    assert_eq!(
        got,
        [("contain", expected.to_string()), ("exited", expected.to_string())],
        "a setsid grandchild outlived its task's stop"
    );
}

/// Item 8's `proc.output`: `<mode> <dir>`. A shell starts a `setsid`
/// grandchild that records that it runs and writes `marker` 4 s later. It
/// holds the call's pipes, except in "left", where it lets go of them and
/// the shell waits for it to run, then prints `hi` and ends.
/// 1. "group", the control: `group: true`, a 1 s deadline. The call times
///    out and kills the group, which the grandchild escapes.
/// 2. "contain": `contain: true`, a 1 s deadline. The call times out, kills
///    the tree, and returns once it has settled.
/// 3. "left": `contain: true`. The call gives the shell's status and
///    output, and what it left running is killed and settled first.
/// 4. "stopped": a task makes the "contain" call with a 30 s deadline, and
///    is stopped once the grandchild runs.
///
/// Each then waits 6 s for the marker and says whether it appeared.
fn output_program() -> String {
    COMMON.to_string()
        + r#"
fn captured[proc](mode: str, dir: str, timeout_ms: int) -> ProcessOutput | IoError:
  grandchild = (
    "setsid sh -c 'echo $$ > "
    + dir
    + "/up; sleep 4; echo slept >> "
    + dir
    + "/up; echo a > "
    + dir
    + "/marker'"
  )
  script = if mode == "left":
    grandchild + " >/dev/null 2>&1 & while [ ! -e " + dir + "/up ]; do sleep 0.05; done; echo hi"
  else:
    grandchild + " & echo started"
  out <= proc.output(
    "/bin/sh"
    args: ["-c", script]
    env: ["PATH=/usr/bin:/bin"]
    timeout_ms: timeout_ms
    group: mode == "group"
    contain: mode != "group"
  )
  out

fn told(out: ProcessOutput | IoError) -> str:
  if out is IoError: return "error: " + out.message
  f'status ${out.status}, ${out.stdout.length()} bytes'

fn main[args, proc, fs, clock, log, task]() -> null | IoError:
  words = args.list()
  mode = words.get(0) ?: ""
  dir = words.get(1) ?: ""
  if mode == "stopped":
    h = task captured(mode, dir, 30000)
    up <= appears(dir + "/up")
    log(f'up: ${up}')
    r <= h.cancel()
    stopped = if r is CancelledError: "cancelled" else: "ended"
    log("stopped: " + stopped)
  else:
    t0 = clock.monoNs()
    out <= captured(mode, dir, 1000)
    took = clock.monoNs().sub(t0, saturate) / 1000000
    log("out: " + told(out))
    if mode != "left":
      log(f'at the deadline: ${took >= 900 and took < 3500}')
  escaped <= appearsWithin(dir + "/marker", 6000)
  log(f'escaped: ${escaped}')
  null
"#
}

/// Item 8: `proc.output(..., contain: true)` with a piped background
/// grandchild returns at its deadline, settled: the grandchild is dead and,
/// as the call's containment had settled when the call released it, its
/// folder is gone. The control: a group kill misses the grandchild, which
/// writes its marker.
#[cfg(target_os = "linux")]
#[test]
fn output_contain_returns_at_its_deadline_settled() {
    const TEST: &str = "output_contain_returns_at_its_deadline_settled";
    let Some(_own) = cgroup_or_skip(TEST) else { return };
    let exe = built(&fresh("output-build"), "output", &output_program());
    let control = fresh("output-group");
    let out = run(command(&exe, &[os("group"), control.as_os_str()]));
    eprintln!(
        "control record: group kill: {:?}",
        std::fs::read_to_string(control.join("up")).unwrap_or_default()
    );
    printed(&out, "out: error: timed out\nat the deadline: true\nescaped: true\n");
    let dir = fresh("output-contain");
    let Some(session) = Session::start(TEST, command(&exe, &[os("contain"), dir.as_os_str()])) else {
        return;
    };
    let Finished { status, rest, stderr, left, .. } = session.finish();
    assert!(status.success(), "{status:?}: {stderr}");
    assert_eq!(rest, ["out: error: timed out", "at the deadline: true", "escaped: false"], "{stderr}");
    assert_eq!(left, Vec::<String>::new(), "the call's containment still ran when the call let it go");
}

/// Item 8: a `proc.output(..., contain: true)` call that succeeds kills and
/// settles what the child left running before it returns.
#[cfg(target_os = "linux")]
#[test]
fn output_contain_ends_what_the_child_left_running() {
    const TEST: &str = "output_contain_ends_what_the_child_left_running";
    let Some(_own) = cgroup_or_skip(TEST) else { return };
    let exe = built(&fresh("output-left-build"), "output", &output_program());
    let dir = fresh("output-left");
    let Some(session) = Session::start(TEST, command(&exe, &[os("left"), dir.as_os_str()])) else { return };
    let Finished { status, rest, stderr, left, .. } = session.finish();
    assert!(status.success(), "{status:?}: {stderr}");
    assert_eq!(rest, ["out: status 0, 3 bytes", "escaped: false"], "{stderr}");
    assert_eq!(left, Vec::<String>::new(), "the call's containment still ran when the call let it go");
}

/// Item 8: a task stopped in a `proc.output(..., contain: true)` call kills
/// the call's tree.
#[cfg(target_os = "linux")]
#[test]
fn output_contain_in_a_stopped_task_kills_its_tree() {
    const TEST: &str = "output_contain_in_a_stopped_task_kills_its_tree";
    let Some(_own) = cgroup_or_skip(TEST) else { return };
    let exe = built(&fresh("output-stopped-build"), "output", &output_program());
    let dir = fresh("output-stopped");
    let out = run(command(&exe, &[os("stopped"), dir.as_os_str()]));
    printed(&out, "up: true\nstopped: cancelled\nescaped: false\n");
}

/// The leak bound's program `<dir>`. It starts 80
/// contained shells and lets each `Process` go while it runs; each writes
/// `up-<i>` and runs until `end` appears. Once `go` appears it makes one
/// more contained start, which it waits for, settles and releases; then it
/// waits for `done`.
fn dropped_program() -> String {
    COMMON.to_string()
        + r#"
fn dropOne[proc](dir: str, i: int) -> null | IoError:
  script = "echo up > " + dir + f'/up-${i}' + "; while [ ! -e " + dir + "/end ]; do sleep 0.2; done"
  started <= proc.start("/bin/sh", args: ["-c", script], env: ["PATH=/usr/bin:/bin"], contain: true)
  if started is IoError: return started
  null

fn once[proc]() -> null | IoError:
  started <= proc.start("/bin/true", args: [], contain: true)
  p = started!
  _ <= p.wait()
  settled <= p.waitTree(timeout_ms: 10000)
  settled

fn main[args, proc, fs, clock, log]() -> null | IoError:
  dir = args.list().get(0) ?: ""
  let i = 0
  while i < 80:
    await dropOne(dir, i)!
    now i = i + 1
  let all_up = true
  now i = 0
  while i < 80:
    up <= appears(dir + f'/up-${i}')
    if not up: now all_up = false
    now i = i + 1
  log(f'dropped: ${all_up}')
  go <= appears(dir + "/go")
  again <= once()
  log(f'go: ${go}, ' + shown(again))
  done <= appears(dir + "/done")
  log(f'done: ${done}')
  null
"#
}

/// The leak bound: a long-lived program that lets
/// running containments go keeps one folder for each while it runs (the
/// measure), and none once they have ended and the program has made its
/// next contained start and release, each of which removes up to 64
/// released containments that nothing runs in any more.
#[cfg(target_os = "linux")]
#[test]
fn dropped_containments_leave_no_folders_once_they_end() {
    const TEST: &str = "dropped_containments_leave_no_folders_once_they_end";
    let Some(_own) = cgroup_or_skip(TEST) else { return };
    let dir = fresh("dropped");
    let exe = built(&dir, "dropped", &dropped_program());
    let Some(mut session) = Session::start(TEST, command(&exe, &[&dir])) else { return };
    let pid = session.pid();
    assert_eq!(session.line(), "dropped: true");
    let group = session.group().to_path_buf();
    let running = containments(&group, pid);
    eprintln!("80 containments let go while they run keep {} folders", running.len());
    assert_eq!(running.len(), 80, "one folder for each running containment let go: {running:?}");
    std::fs::write(dir.join("end"), "").unwrap();
    for name in &running {
        assert!(settles(&group.join(name), Duration::from_secs(20)), "{name} still runs");
    }
    assert_eq!(containments(&group, pid).len(), 80, "nothing removes them before the next start");
    std::fs::write(dir.join("go"), "").unwrap();
    assert_eq!(session.line(), "go: true, settled");
    assert_eq!(containments(&group, pid), Vec::<String>::new(), "the next start and its release left some");
    std::fs::write(dir.join("done"), "").unwrap();
    let Finished { status, rest, stderr, left, .. } = session.finish();
    assert!(status.success(), "{status:?}: {stderr}");
    assert_eq!(rest, ["done: true"], "{stderr}");
    assert_eq!(left, Vec::<String>::new());
}

/// The returned `Process`'s program: `<mode> <dir>`. A task starts a
/// shell that exits at once, contained ("contain") or leading a group
/// ("group"), waits for it and returns its `Process`; the caller waits for
/// the task and for the child, and lets both go. One round, then, once
/// `go` appears, 40 more; then it waits for `done`.
fn returned_program() -> String {
    COMMON.to_string()
        + r#"
fn started[proc](mode: str) -> Process | IoError:
  begun <= proc.start(
    "/bin/sh"
    args: ["-c", "exit 0"]
    env: ["PATH=/usr/bin:/bin"]
    group: mode == "group"
    contain: mode == "contain"
  )
  p = begun!
  _ <= p.wait()
  p

fn round[proc, task](mode: str) -> null | IoError:
  h = task started(mode)
  got <= h
  p = got!
  _ <= p.wait()
  null

fn main[args, proc, fs, clock, log, task]() -> null | IoError:
  words = args.list()
  mode = words.get(0) ?: ""
  dir = words.get(1) ?: ""
  first <= round(mode)
  if first is IoError: return first
  log("first: ok")
  go <= appears(dir + "/go")
  let failed = 0
  let i = 0
  while i < 40:
    r <= round(mode)
    if r is IoError: now failed = failed.add(1, saturate)
    now i = i + 1
  log(f'go: ${go}, failed: ${failed}')
  done <= appears(dir + "/done")
  log(f'done: ${done}')
  null
"#
}

/// How many descriptors the process `pid` holds open.
fn descriptors(pid: u32) -> usize {
    std::fs::read_dir(format!("/proc/{pid}/fd")).map(|entries| entries.count()).unwrap_or(usize::MAX)
}

/// The containments the program `pid` holds in `group` and how many
/// descriptors it holds open: once it holds no containment and at most
/// `most` descriptors, or as they are after `limit`.
fn held_after(group: &Path, pid: u32, most: usize, limit: Duration) -> (Vec<String>, usize) {
    let started = Instant::now();
    loop {
        let folders = containments(group, pid);
        let open = descriptors(pid);
        if (folders.is_empty() && open <= most) || started.elapsed() >= limit {
            return (folders, open);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A `Process` that a task returns goes once its caller
/// lets it go, contained or leading a group, as one the caller started
/// itself does. An exited child's record that stays listed for a stop's
/// kill (`reapContained`, `reapLeader`) held its task's handle, the handle
/// held the task's result, and the result held the `Process`, so each
/// round kept its folder (contained), and its exit watch and its zombie
/// (group), for good. After 40 rounds the program holds no containment and
/// no more descriptors than after the first, give or take 2, within 10 s.
#[cfg(target_os = "linux")]
#[test]
fn a_process_returned_from_a_task_goes_when_let_go() {
    const TEST: &str = "a_process_returned_from_a_task_goes_when_let_go";
    let Some(_own) = cgroup_or_skip(TEST) else { return };
    let exe = built(&fresh("returned-build"), "returned", &returned_program());
    let mut got = Vec::new();
    for mode in ["contain", "group"] {
        let dir = fresh(&format!("returned-{mode}"));
        let Some(mut session) = Session::start(TEST, command(&exe, &[os(mode), dir.as_os_str()])) else {
            return;
        };
        let pid = session.pid();
        assert_eq!(session.line(), "first: ok", "{mode}");
        let group = session.group().to_path_buf();
        std::thread::sleep(Duration::from_millis(500));
        let base = descriptors(pid);
        std::fs::write(dir.join("go"), "").unwrap();
        assert_eq!(session.line(), "go: true, failed: 0", "{mode}");
        let (folders, open) = held_after(&group, pid, base + 2, Duration::from_secs(10));
        eprintln!(
            "{mode}: after 40 rounds: {} containments, {open} descriptors, {base} after the first",
            folders.len()
        );
        got.push((mode, folders.len(), open <= base + 2));
        std::fs::write(dir.join("done"), "").unwrap();
        let Finished { status, rest, stderr, left, .. } = session.finish();
        assert!(status.success(), "{mode}: {status:?}: {stderr}");
        assert_eq!(rest, ["done: true"], "{mode}: {stderr}");
        assert_eq!(left, Vec::<String>::new(), "{mode}");
    }
    assert_eq!(
        got,
        [("contain", 0, true), ("group", 0, true)],
        "a returned Process outlived its last reference (mode, containments, descriptors within 2 of the first round's)"
    );
}

/// The member whose leader thread has exited forks
/// sleepers as fast as it can once it is ready, so on a kernel that sends
/// `cgroup.kill`'s signal to the exited leader alone, sleepers it forks
/// while the pidfd walk runs are new members that the walk's first pass did
/// not list. One `killTree(force: true)` still ends them all: the walk goes
/// again until a pass finds no member it had not signalled.
#[cfg(target_os = "linux")]
#[test]
fn kill_tree_ends_a_survivor_that_forks_during_the_kill() {
    let Some(_own) = cgroup_or_skip("kill_tree_ends_a_survivor_that_forks_during_the_kill") else { return };
    let dir = fresh("threads-forks");
    let exe = built(&dir, "threads", &threads_program());
    let helper = std::env::current_exe().unwrap();
    let out = run(command(&exe, &[helper.as_os_str(), dir.as_os_str(), os("forks")]));
    let ready = std::fs::read_to_string(dir.join("ready")).unwrap_or_default();
    assert_eq!(ready, "leader gone", "the helper's leader thread should exit first: {}", text(&out.stderr));
    printed(&out, "ready: true\nthreads: settled\n");
    assert!(!dir.join("survived").exists());
}

/// The program of the open-files case: `<dir>`. A contained shell starts 200
/// sleeps, writes `ready` and waits; `killTree()` TERMs each member, and
/// the program says what the kill and the wait gave.
fn files_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  dir = args.list().get(0) ?: ""
  script = "i=0; while [ $i -lt 200 ]; do sleep 30 & i=$((i+1)); done; echo ready > " + dir + "/ready; wait"
  started <= proc.start("/bin/sh", args: ["-c", script], env: ["PATH=/usr/bin:/bin"], contain: true)
  p = started!
  ready <= appears(dir + "/ready")
  log(f'ready: ${ready}')
  termed = now p.killTree()
  log("term: " + shown(termed))
  settled <= p.waitTree(timeout_ms: 10000)
  log("wait: " + shown(settled))
  if settled is IoError:
    now p.killTree(force: true)!
    again <= p.waitTree(timeout_ms: 10000)
    log("again: " + shown(again))
  null
"#
}

/// With a soft limit of 64 open files, `killTree()`
/// still reaches each of the containment's 201 members, opening their
/// pidfds in batches the limit allows.
#[cfg(target_os = "linux")]
#[test]
fn kill_tree_reaches_more_members_than_open_files() {
    let Some(_own) = cgroup_or_skip("kill_tree_reaches_more_members_than_open_files") else { return };
    let dir = fresh("files");
    let exe = built(&dir, "files", &files_program());
    let limits = Limits { open_files: Some(64), ..Limits::default() };
    let out = run_with(command(&exe, &[&dir]), run_group(), limits);
    printed(&out, "ready: true\nterm: settled\nwait: settled\n");
}

/// The late failure's program: `<mode> <dir>`. It starts a shell, contained
/// but in "plain", that writes `marker` after 1 s, and
/// says how the start ended, then whether the marker appeared within 3 s.
/// Under `late_failure_filter` the start fails after the child has
/// started, so the marker says whether that failure killed the child.
fn late_program() -> String {
    COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  words = args.list()
  mode = words.get(0) ?: ""
  dir = words.get(1) ?: ""
  started <= proc.start(
    "/bin/sh"
    args: ["-c", "sleep 1; echo ran > " + dir + "/marker"]
    env: ["PATH=/usr/bin:/bin"]
    contain: mode != "plain"
  )
  if started is IoError:
    log("start: error: " + started.message)
  else:
    log("start: ok")
  ran <= appearsWithin(dir + "/marker", 3000)
  log(f'ran: ${ran}')
  null
"#
}

/// `command` under a seccomp filter, as tests/file_handle.rs's
/// `under_filter` sets one, that fails every fcntl(2) F_SETFL with EPERM
/// and every openat(2) whose flags are exactly O_WRONLY | O_CLOEXEC with
/// EACCES. The first makes a start fail late: the child has started, and
/// its pipes can't be made nonblocking (runtime/processes.lsc,
/// `startCall`). The second is the runtime's open of a containment's
/// `cgroup.kill` (`treeKillForced`), so that failure's tree kill is
/// refused too. The filter holds on the child as well, which neither call
/// of its touches.
#[cfg(target_os = "linux")]
fn late_failure_filter(mut command: Command) -> Command {
    unsafe extern "C" {
        fn prctl(option: i32, ...) -> i32;
    }
    #[repr(C)]
    struct SockFilter {
        code: u16,
        jt: u8,
        jf: u8,
        k: u32,
    }
    #[repr(C)]
    struct SockFprog {
        len: u16,
        filter: *const SockFilter,
    }
    let (fcntl, openat) = (syscall_numbers::fcntl(), syscall_numbers::openat());
    let filter: Vec<SockFilter> = [
        // The call's number.
        (0x20, 0, 0, 0),
        (0x15, 0, 3, fcntl),
        // fcntl's command, its second argument's low word: F_SETFL (4).
        (0x20, 0, 0, 24),
        (0x15, 0, 5, 4),
        (0x06, 0, 0, 0x0005_0000 | 1),
        (0x15, 0, 3, openat),
        // openat's flags, its third argument's low word.
        (0x20, 0, 0, 32),
        (0x15, 0, 1, 0x80001),
        (0x06, 0, 0, 0x0005_0000 | 13),
        (0x06, 0, 0, 0x7fff_0000),
    ]
    .into_iter()
    .map(|(code, jt, jf, k)| SockFilter { code, jt, jf, k })
    .collect();
    // SAFETY: the closure runs in the forked child before `exec` and makes
    // two prctl calls on memory made here, before the fork.
    unsafe {
        command.pre_exec(move || {
            // PR_SET_NO_NEW_PRIVS, then PR_SET_SECCOMP with a filter.
            if prctl(38, 1u64, 0u64, 0u64, 0u64) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            let program = SockFprog { len: filter.len() as u16, filter: filter.as_ptr() };
            if prctl(22, 2u64, &program as *const SockFprog) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}

/// A contained start that
/// fails after its child has started kills the child even where the
/// containment's `cgroup.kill` can't be opened (by pidfd, the walk alone),
/// as it TERMs an uncontained one (the control, "plain"). It used to
/// signal nothing then, so the child ran on. "free", contained with no
/// filter, starts and lets the child go, which writes its marker: so a
/// missing marker is the kill's, not a shell the filter stopped.
#[cfg(target_os = "linux")]
#[test]
fn a_late_start_failure_kills_the_child_without_cgroup_kill() {
    let Some(_own) = cgroup_or_skip("a_late_start_failure_kills_the_child_without_cgroup_kill") else {
        return;
    };
    let exe = built(&fresh("late-build"), "late", &late_program());
    let mut got = Vec::new();
    for mode in ["plain", "contain", "free"] {
        let dir = fresh(&format!("late-{mode}"));
        let run_it = command(&exe, &[os(mode), dir.as_os_str()]);
        let out = run(if mode == "free" { run_it } else { late_failure_filter(run_it) });
        assert!(out.status.success(), "{mode}: {:?}: {}", out.status, text(&out.stderr));
        got.push((mode, text(&out.stdout)));
    }
    let failed = "start: error: I/O failed\nran: false\n";
    assert_eq!(
        got,
        [
            ("plain", failed.to_string()),
            ("contain", failed.to_string()),
            ("free", "start: ok\nran: true\n".to_string())
        ],
        "a child whose start failed late ran on"
    );
}

/// A `Process` has no menu key, so `builtinWins`' help beside the root
/// module's own function of a method's name goes by its kind:
/// `killTree` is new since lsc-89a37e35, whose `lsc migrate` never wrote
/// its plain call, so the help says no tool rewrites it; `tryWait`, which
/// that release had, keeps the help that `lsc migrate` writes it.
#[test]
fn an_own_kill_tree_beside_the_process_s_says_no_tool_rewrites_it() {
    let source = |name: &str| {
        format!(
            "fn {name}(p: Process) -> int:\n  1\n\nfn main[proc]() -> null | IoError:\n  started <= proc.start(\"/bin/true\", args: [])\n  if started is Process:\n    n = started.{name}()\n    print(n.text())\n  null\n"
        )
    };
    let (passed, said) = checked("own-kill-tree", &source("killTree"));
    assert!(!passed, "{said}");
    assert!(said.contains("`Process`'s built-in method `killTree`, not your function `killTree`"), "{said}");
    assert!(said.contains("`lsc migrate` does not rewrite it"), "{said}");
    let (passed, said) = checked("own-try-wait", &source("tryWait"));
    assert!(!passed, "{said}");
    assert!(said.contains("`Process`'s built-in method `tryWait`, not your function `tryWait`"), "{said}");
    assert!(said.contains("`lsc migrate` wrote it so"), "{said}");
}

/// `.tracked` is only weaker on macOS: Linux keeps strict cgroup v2,
/// including for a union value forwarded through a wrapper. The kind is
/// immutable and remains available after the direct child has exited.
#[cfg(target_os = "linux")]
#[test]
fn tracked_on_linux_uses_the_strict_cgroup_backend() {
    const TEST: &str = "tracked_on_linux_uses_the_strict_cgroup_backend";
    let Some(_own) = cgroup_or_skip(TEST) else { return };
    let source = r#"
fn once[proc, log](mode: proc.Contain) waits -> null | IoError:
  started <= proc.start("/usr/bin/true", args: [], contain: mode)
  p = started!
  log(p.containKind ?: "none")
  _ <= p.wait(timeout_ms: 5000)
  log(p.containKind ?: "none")
  if p.containKind is str:
    settled <= p.waitTree(timeout_ms: 5000)
    settled!
  null

fn main[proc, log]() -> null | IoError:
  await once(false)!
  await once(true)!
  await once(.tracked)!
  null
"#;
    let exe = built(&fresh("tracked-backend"), "backend", source);
    let out = run(Command::new(&exe));
    printed(&out, "none\nnone\ncgroup\ncgroup\ncgroup\ncgroup\n");
}

/// The existing leaked-grandchild fixture, with `.tracked` in the same
/// argument slot, exercises proc.output's forwarding and final settlement.
#[cfg(target_os = "linux")]
#[test]
fn tracked_output_on_linux_ends_what_the_child_left_running() {
    const TEST: &str = "tracked_output_on_linux_ends_what_the_child_left_running";
    let Some(_own) = cgroup_or_skip(TEST) else { return };
    let source = output_program().replace("contain: mode != \"group\"", "contain: .tracked");
    let exe = built(&fresh("tracked-output-build"), "output", &source);
    let dir = fresh("tracked-output-left");
    let Some(session) = Session::start(TEST, command(&exe, &[os("left"), dir.as_os_str()])) else {
        return;
    };
    let Finished { status, rest, stderr, left, .. } = session.finish();
    assert!(status.success(), "{status:?}: {stderr}");
    assert_eq!(rest, ["out: status 0, 3 bytes", "escaped: false"], "{stderr}");
    assert_eq!(left, Vec::<String>::new(), "tracked output did not settle before returning");
}

/// The native compiler/check fixtures of this suite run on the dedicated
/// mac-ci host, with LSC_TEST_COMPILER naming the PR's cross-built compiler.
/// The temporary C fixture has no production dependency: both intermediate
/// parents call _exit immediately after fork, and only its orphan writes
/// marker files. All escapees have a finite lifetime even on a regression.
#[cfg(target_os = "macos")]
fn macos_double_fork_helper(dir: &Path) -> PathBuf {
    let source = dir.join("double-fork.c");
    let exe = dir.join("double-fork");
    std::fs::write(
        &source,
        r#"
#include <sys/mman.h>
#include <sys/types.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <unistd.h>
#include <time.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
static unsigned long long ns(void) {
    struct timespec t; if (clock_gettime(CLOCK_MONOTONIC, &t)) _exit(81);
    return (unsigned long long)t.tv_sec * 1000000000ULL + t.tv_nsec;
}
struct timing { volatile unsigned long long first, middle; };
int main(int argc, char **argv) {
    if (argc != 4) return 80;
    struct timing *t = mmap(0, sizeof(*t), PROT_READ|PROT_WRITE, MAP_SHARED|MAP_ANON, -1, 0);
    if (t == MAP_FAILED) return 82;
    unsigned long long began = ns();
    pid_t a = fork(); if (a < 0) return 83;
    if (a > 0) { unsigned long long at = ns(); t->first = ns() - at + 1; _exit(0); }
    pid_t b = fork(); if (b < 0) _exit(84);
    if (b > 0) { unsigned long long at = ns(); t->middle = ns() - at + 1; _exit(0); }
    unsigned long long elapsed = ns() - began;
    if (setsid() < 0) _exit(85);
    close(0); close(1); close(2);
    for (int i=0; i<1000 && (!t->first || !t->middle); ++i) usleep(1000);
    FILE *f = fopen(argv[2], "w"); if (!f) _exit(86);
    // First value includes both fork syscalls and scheduling. The next two
    // measure user-space delay after each parent's fork returned, NOT the
    // full lifetime of that parent or kernel _exit latency.
    fprintf(f, "%llu %llu %llu\n", elapsed, t->first, t->middle); fclose(f);
    if (!strcmp(argv[1], "empty")) {
        char *args[] = {"/bin/sleep", "1.5", 0}; char *empty[] = {0};
        execve(args[0], args, empty); _exit(87);
    }
    usleep(1500000);
    int fd = open(argv[3], O_WRONLY|O_CREAT|O_TRUNC, 0600);
    if (fd >= 0) { write(fd, "escaped", 7); close(fd); }
    _exit(0);
}
"#,
    )
    .unwrap();
    let out = Command::new("cc")
        .args(["-O2", "-Wall", "-Wextra"])
        .arg(&source)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "C fixture build: {}", text(&out.stderr));
    exe
}

#[cfg(target_os = "macos")]
#[test]
fn macos_contain_union_forwarding_preserves_each_backend() {
    let source = r#"
fn once[proc, log](mode: proc.Contain) waits -> null | IoError:
  started <= proc.start("/usr/bin/true", args: [], contain: mode)
  if mode is bool and mode:
    if started is UnsupportedError:
      log(started.message.contains("contain: .tracked"))
      return null
    return InvalidError(message: "strict macOS containment unexpectedly started")
  p = started!
  log(p.containKind ?: "none")
  status <= p.wait(timeout_ms: 5000)
  if status != 0: return InvalidError(message: "child failed")
  if p.containKind is str:
    settled <= p.waitTree(timeout_ms: 5000)
    settled!
  null
fn main[proc, log]() -> null | IoError:
  await once(false)!
  await once(true)!
  await once(.tracked)!
  null
"#;
    let exe = built(&fresh("macos-union"), "union", source);
    printed(&run(Command::new(exe)), "none\ntrue\nmacos-tracked\n");
}

#[cfg(target_os = "macos")]
#[test]
fn macos_node_refuses_tracked_start_and_output_at_the_public_call() {
    for (name, body) in [
        ("start", "p <= proc.start(\"/usr/bin/true\", args: [], contain: .tracked)\n  _ <= p!.wait()"),
        (
            "output",
            "p <= proc.output(\"/usr/bin/true\", args: [], timeout_ms: 1000, contain: .tracked)\n  p!",
        ),
    ] {
        let source = format!("fn main[proc]() -> null | IoError:\n  {body}\n  null\n");
        let (ok, diagnostic) = node_built(&format!("macos-node-{name}"), &source);
        assert!(
            !ok && diagnostic.contains(&format!("`proc.{name}` with `contain:` is native only")),
            "{diagnostic}"
        );
        assert!(!diagnostic.contains("lsc-builtin"), "{diagnostic}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_tracked_kills_tight_c_double_forks() {
    let dir = fresh("macos-tight-fork");
    let helper = macos_double_fork_helper(&dir);
    let source = COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  words = args.list()
  helper = words.get(0) ?: ""
  dir = words.get(1) ?: ""
  let i = 0
  while i < 50:
    ready = dir + f'/ready-${i}'
    marker = dir + f'/marker-${i}'
    started <= proc.start(helper, args: ["token", ready, marker], contain: .tracked)
    p = started!
    observed <= appears(ready)
    if not observed: return InvalidError(message: "C orphan did not report ready")
    direct <= p.wait(timeout_ms: 5000)
    if direct != 0: return InvalidError(message: "C parent failed")
    now p.killTree(force: true)!
    ended <= p.waitTree(timeout_ms: 5000)
    ended!
    now i = i.add(1, saturate)
  await clock.sleepMs(1700)
  log("50 tight double-fork trees settled")
  null
"#;
    let exe = built(&dir, "driver", &source);
    printed(
        &run(command(&exe, &[helper.as_os_str(), dir.as_os_str()])),
        "50 tight double-fork trees settled\n",
    );
    let mut elapsed = Vec::new();
    let mut delays = Vec::new();
    for i in 0..50 {
        assert!(!dir.join(format!("marker-{i}")).exists(), "orphan {i} survived killTree");
        let record = std::fs::read_to_string(dir.join(format!("ready-{i}"))).unwrap();
        let fields: Vec<u64> = record.split_whitespace().map(|n| n.parse().unwrap()).collect();
        assert_eq!(fields.len(), 3, "{record}");
        assert!(fields[1] > 0 && fields[2] > 0, "parent timing records missing: {record}");
        elapsed.push(fields[0]);
        delays.extend_from_slice(&fields[1..]);
    }
    elapsed.sort_unstable();
    delays.sort_unstable();
    eprintln!(
        "C double-fork ns: median={} p95={} max={}; post-fork user delay ns: median={} p95={} max={} (excludes kernel _exit)",
        elapsed[25], elapsed[47], elapsed[49], delays[50], delays[94], delays[99]
    );
    // This is the deliberately tight user-space race, not a claim that
    // two fork syscalls plus scheduling necessarily finish in 50 us.
    assert!(delays.iter().all(|&ns| ns <= 50_000), "a parent delayed >50 us after fork: {delays:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn macos_empty_env_external_double_fork_times_out_loudly_then_settles() {
    let dir = fresh("macos-empty-fork");
    let helper = macos_double_fork_helper(&dir);
    let source = COMMON.to_string()
        + r#"
fn main[args, proc, fs, clock, log]() -> null | IoError:
  words = args.list()
  helper = words.get(0) ?: ""
  ready = words.get(1) ?: ""
  started <= proc.start(helper, args: ["empty", ready, ready + ".unused"], contain: .tracked)
  p = started!
  observed <= appears(ready)
  if not observed: return InvalidError(message: "empty-env orphan did not report ready")
  status <= p.wait(timeout_ms: 5000)
  if status != 0: return InvalidError(message: "C parent failed")
  first <= p.waitTree(timeout_ms: 30)
  if first is not TimedOutError: return InvalidError(message: "live empty-env orphan was silently declared settled")
  log("waitTree: TimedOutError")
  ended <= p.waitTree(timeout_ms: 5000)
  ended!
  log("natural exit: settled")
  null
"#;
    let exe = built(&dir, "driver", &source);
    printed(
        &run(command(&exe, &[helper.as_os_str(), dir.join("ready").as_os_str()])),
        "waitTree: TimedOutError\nnatural exit: settled\n",
    );
}

#[cfg(target_os = "macos")]
#[test]
fn macos_tracked_output_kills_an_orphan_before_returning() {
    let dir = fresh("macos-output-orphan");
    let helper = macos_double_fork_helper(&dir);
    let source = r#"
fn main[args, proc, log]() -> null | IoError:
  words = args.list()
  helper = words.get(0) ?: ""
  ready = words.get(1) ?: ""
  marker = words.get(2) ?: ""
  // The shell stays until its double-forked descendant has reached the
  // handshake, but the orphan closes both output pipes before sleeping.
  script = "\"" + helper + "\" token \"" + ready + "\" \"" + marker + "\"; while [ ! -f \"" + ready + "\" ]; do /bin/sleep 0.01; done; echo ok"
  result <= proc.output("/bin/sh", args: ["-c", script], timeout_ms: 10000, contain: .tracked)
  out = result!
  log(out.status)
  log(out.stdout.textLossy().trim())
  null
"#;
    let exe = built(&dir, "driver", source);
    printed(
        &run(command(
            &exe,
            &[helper.as_os_str(), dir.join("ready").as_os_str(), dir.join("marker").as_os_str()],
        )),
        "0\nok\n",
    );
    assert!(dir.join("ready").is_file(), "the orphan never reached its handshake");
    assert!(
        stays_absent(&dir.join("marker"), Duration::from_secs(2)),
        "output returned with its orphan alive"
    );
}

/// Native arm64 setup is intentional: Python/libc Mach setup was killed
/// inside task_set_exception_ports on mac-ci before reaching our runtime.
/// This fixture uses Probe9b's raw -47/MIG 3413 packing, verifies BOTH
/// dormant slots are really dead, then execs the LightScript driver. Its
/// first plain child verifies both dead slots again across runtime fork
/// and exec, before tracked start/wait/backend assertions. No test hooks,
/// helper-path environment contract, permission or signing changes.
#[cfg(target_os = "macos")]
#[test]
fn macos_tracked_reclaims_dead_dormant_exception_slots() {
    let dir = fresh("macos-dead-slots");
    let native_source = dir.join("dead-slots.c");
    let native = dir.join("dead-slots");
    std::fs::write(&native_source, r#"
#include <errno.h>
#include <limits.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>
#include <mach/mach.h>
#include <mach-o/dyld.h>

#if !defined(__APPLE__) || !defined(__aarch64__)
#error Darwin arm64 only
#endif

/* Exact inline raw trap helpers from darwin-contain-probe9b.sh. */
static inline int64_t mach_trap0(int64_t num) {
    register int64_t x16 __asm__("x16") = num;
    register int64_t x0 __asm__("x0");
    __asm__ volatile("svc #0x80" : "=r"(x0) : "r"(x16) : "memory", "cc");
    return x0;
}
static inline int64_t mach_trap3(int64_t num, uint64_t a0, uint64_t a1, uint64_t a2) {
    register int64_t x16 __asm__("x16") = num;
    register uint64_t x0 __asm__("x0") = a0;
    register uint64_t x1 __asm__("x1") = a1;
    register uint64_t x2 __asm__("x2") = a2;
    __asm__ volatile("svc #0x80" : "+r"(x0) : "r"(x16), "r"(x1), "r"(x2) : "memory", "cc");
    return (int64_t)x0;
}
static inline int64_t mach_trap4(int64_t num, uint64_t a0, uint64_t a1, uint64_t a2, uint64_t a3) {
    register int64_t x16 __asm__("x16") = num;
    register uint64_t x0 __asm__("x0") = a0;
    register uint64_t x1 __asm__("x1") = a1;
    register uint64_t x2 __asm__("x2") = a2;
    register uint64_t x3 __asm__("x3") = a3;
    __asm__ volatile("svc #0x80" : "+r"(x0) : "r"(x16), "r"(x1), "r"(x2), "r"(x3) : "memory", "cc");
    return (int64_t)x0;
}
static inline int64_t mach_trap8(int64_t num, uint64_t a0, uint64_t a1, uint64_t a2, uint64_t a3,
                                uint64_t a4, uint64_t a5, uint64_t a6, uint64_t a7) {
    register int64_t x16 __asm__("x16") = num;
    register uint64_t x0 __asm__("x0") = a0;
    register uint64_t x1 __asm__("x1") = a1;
    register uint64_t x2 __asm__("x2") = a2;
    register uint64_t x3 __asm__("x3") = a3;
    register uint64_t x4 __asm__("x4") = a4;
    register uint64_t x5 __asm__("x5") = a5;
    register uint64_t x6 __asm__("x6") = a6;
    register uint64_t x7 __asm__("x7") = a7;
    __asm__ volatile("svc #0x80" : "+r"(x0) : "r"(x16), "r"(x1), "r"(x2), "r"(x3),
                     "r"(x4), "r"(x5), "r"(x6), "r"(x7) : "memory", "cc");
    return (int64_t)x0;
}

static const uint32_t dormant_mask = 528;
static uint32_t self_task;

static uint32_t word(const void *data, size_t offset) {
    uint32_t out;
    memcpy(&out, (const char *)data + offset, sizeof(out));
    return out;
}
static void put(void *data, size_t offset, uint32_t value) {
    memcpy((char *)data + offset, &value, sizeof(value));
}
static void drop_send(uint32_t port) {
    if (port && port != UINT32_MAX)
        (void)mach_trap3(-18, self_task, port, 0);
}
static int64_t destroy_receive(uint32_t port) {
    /* Same raw receive destruction as runtime containPortDestroy/Probe9b. */
    return mach_trap4(-25, self_task, port, 0, 0);
}

static int64_t raw_call(uint64_t *storage, uint32_t size, uint32_t msgid, uint32_t descriptors) {
    uint32_t reply = (uint32_t)mach_trap0(-26);
    if (!reply) return -1;
    uint32_t bits = 5395U | (descriptors ? 0x80000000U : 0U);
    put(storage, 0, bits);
    put(storage, 4, size);
    put(storage, 8, self_task);
    put(storage, 12, reply);
    put(storage, 20, msgid);
    uint64_t header = (uint64_t)bits | ((uint64_t)size << 32);
    uint64_t ports = (uint64_t)self_task | ((uint64_t)reply << 32);
    uint64_t id_vouch = (uint64_t)msgid << 32;
    uint64_t desc_rcv = (uint64_t)descriptors | ((uint64_t)reply << 32);
    fprintf(stderr, "stage=10 request=%u descriptors=%u\n", msgid, descriptors);
    int64_t rc = mach_trap8(-47, (uint64_t)(uintptr_t)storage, 0x200000003ULL,
                           header, ports, id_vouch, desc_rcv, 1024, 0);
    while (rc == 268435463)
        rc = mach_trap8(-47, (uint64_t)(uintptr_t)storage, 0x200000003ULL,
                       header, ports, id_vouch, desc_rcv, 1024, 0);
    while (rc == 268451845)
        rc = mach_trap8(-47, (uint64_t)(uintptr_t)storage, 2, 0, 0, 0,
                       (uint64_t)reply << 32, 1024, 0);
    fprintf(stderr, "stage=11 request=%u transport_rc=%lld\n", msgid, (long long)rc);
    int64_t cleanup = mach_trap4(-19, self_task, reply, 1, UINT64_MAX);
    fprintf(stderr, "stage=12 request=%u reply_cleanup_rc=%lld\n", msgid, (long long)cleanup);
    return rc;
}

struct tuple { uint32_t mask, port, behavior, flavor; };
struct snapshot { struct tuple rows[32]; uint32_t count; };

static int get_ports(uint32_t mask, struct snapshot *out, unsigned stage) {
    uint64_t storage[128] = {0};
    memset(out, 0, sizeof(*out));
    put(storage, 28, 1); /* NDR int_rep */
    put(storage, 32, mask);
    int64_t rc = raw_call(storage, 36, 3414, 0);
    uint32_t bits = word(storage, 0), size = word(storage, 4), id = word(storage, 20);
    fprintf(stderr, "stage=%u mask=%u rc=%lld bits=%u size=%u id=%u\n", stage, mask, (long long)rc, bits, size, id);
    if (rc || id != 3514) return 1;
    if (!(bits & 0x80000000U)) {
        fprintf(stderr, "stage=%u kernel_rc=%u\n", stage, word(storage, 32));
        return 2;
    }
    uint32_t descriptors = word(storage, 24), count = word(storage, 420);
    fprintf(stderr, "stage=%u descriptors=%u count=%u\n", stage, descriptors, count);
    if (descriptors != 32 || count < 1 || count > 32 || size != 424 + count * 12) return 3;
    int invalid = 0;
    for (uint32_t i = 0; i < 32; ++i) {
        uint32_t port = word(storage, 28 + i * 12);
        if (((unsigned char *)storage)[28 + i * 12 + 11] != 0) invalid = 1;
        if (i < count) {
            out->rows[i] = (struct tuple){word(storage, 424 + i * 4), port,
                word(storage, 424 + (count + i) * 4), word(storage, 424 + (2 * count + i) * 4)};
            fprintf(stderr, "stage=%u row=%u mask=%u port=%u behavior=%u flavor=%u\n", stage, i,
                   out->rows[i].mask, port, out->rows[i].behavior, out->rows[i].flavor);
        }
        /* Never keep an extra received send reference. Own receive name stays. */
        drop_send(port);
    }
    out->count = count;
    return invalid ? 4 : 0;
}

static int set_port(uint32_t mask, uint32_t port, uint32_t behavior, uint32_t flavor, unsigned stage) {
    uint64_t storage[128] = {0};
    put(storage, 24, 1);
    put(storage, 28, port);
    ((unsigned char *)storage)[38] = 19; /* COPY_SEND; descriptor type0 at39 */
    put(storage, 44, 1); /* NDR int_rep */
    put(storage, 48, mask);
    put(storage, 52, behavior);
    put(storage, 56, flavor);
    fprintf(stderr, "stage=%u mask=%u port=%u behavior=%u flavor=%u before=1\n", stage, mask, port, behavior, flavor);
    int64_t rc = raw_call(storage, 60, 3413, 1);
    uint32_t id = word(storage, 20), bits = word(storage, 0), kernel_rc = word(storage, 32);
    fprintf(stderr, "stage=%u after=1 transport_rc=%lld id=%u kernel_rc=%u\n", stage, (long long)rc, id, kernel_rc);
    return rc || id != 3513 || bits & 0x80000000U || kernel_rc ? 1 : 0;
}

static uint32_t make_port(unsigned stage) {
    uint32_t port = 0;
    int64_t rc = mach_trap3(-16, self_task, 1, (uint64_t)(uintptr_t)&port);
    fprintf(stderr, "stage=%u allocate_rc=%lld port=%u\n", stage, (long long)rc, port);
    if (rc) return 0;
    rc = mach_trap4(-21, self_task, port, port, 20);
    fprintf(stderr, "stage=%u insert_rc=%lld port=%u\n", stage, (long long)rc, port);
    if (rc) { (void)destroy_receive(port); return 0; }
    return port;
}

static int require_dead(unsigned stage) {
    struct snapshot got;
    int rc = get_ports(dormant_mask, &got, stage);
    uint32_t covered = 0;
    if (!rc) for (uint32_t i = 0; i < got.count; ++i)
        if (got.rows[i].port == UINT32_MAX) covered |= got.rows[i].mask & dormant_mask;
    fprintf(stderr, "stage=%u strict_dead_covered=%u required=%u rc=%d\n", stage, covered, dormant_mask, rc);
    return rc || covered != dormant_mask;
}

int main(int argc, char **argv) {
    setvbuf(stderr, NULL, _IONBF, 0);
    alarm(15);
    self_task = (uint32_t)mach_trap0(-28);
    fprintf(stderr, "stage=1 pid=%d task=%u\n", (int)getpid(), self_task);
    if (argc == 2 && !strcmp(argv[1], "--check-dead")) return require_dead(20);
    if (argc != 4 || strcmp(argv[1], "--install-exec")) return 2;
    struct snapshot initial;
    if (get_ports(dormant_mask, &initial, 2)) return 2;
    /* Never overwrite an existing live handler, even in this owned fixture. */
    for (uint32_t i = 0; i < initial.count; ++i)
        if (initial.rows[i].port && initial.rows[i].port != UINT32_MAX) return 3;
    uint32_t port = make_port(4);
    if (!port) return 4;
    if (set_port(dormant_mask, port, 1, 5, 5)) return 5;
    fprintf(stderr, "stage=6 before_destroy=1 port=%u\n", port);
    int64_t destroyed = destroy_receive(port);
    fprintf(stderr, "stage=7 after_destroy=1 rc=%lld\n", (long long)destroyed);
    if (destroyed || require_dead(8)) return 8;
    /* Keep both dead slots across exec; the driver's FIRST plain child
     * rechecks them across a further runtime fork+exec before containment. */
    fprintf(stderr, "stage=9 before_exec_driver=1\n");
    alarm(0);
    char *driver_args[] = {argv[2], argv[3], NULL};
    execv(argv[2], driver_args);
    fprintf(stderr, "stage=9 exec_errno=%d\n", errno);
    return 9;
}
"#).unwrap();
    let compile = Command::new("cc")
        .args(["-O2", "-Wall", "-Wextra"])
        .arg(&native_source)
        .arg("-o")
        .arg(&native)
        .output()
        .unwrap();
    assert!(compile.status.success(), "dead-slot native fixture build: {}", text(&compile.stderr));
    let driver = built(
        &dir,
        "dead-slot-driver",
        r#"
fn main[args, proc, log]() -> null | IoError:
  checker = args.list().get(0) ?: return InvalidError(message: "missing native dead-slot checker")
  checked <= proc.output(checker, args: ["--check-dead"], timeout_ms: 5000)
  check = checked!
  if check.status != 0:
    return InvalidError(message: f'dead-slot checker status ${check.status}; stdout: ${check.stdout.textLossy()}; stderr: ${check.stderr.textLossy()}')
  log("both dormant slots inherited dead")
  started <= proc.start("/usr/bin/true", args: [], contain: .tracked)
  p = started!
  status <= p.wait(timeout_ms: 5000)
  settled <= p.waitTree(timeout_ms: 5000)
  if status != 0: return InvalidError(message: "dead-slot tracked child did not exit successfully")
  settled!
  if p.containKind != "macos-tracked": return InvalidError(message: "dead dormant slot did not select tracked backend")
  log("tracked reclaimed dead slot")
  null
"#,
    );
    let out = run(command(&native, &[os("--install-exec"), driver.as_os_str(), native.as_os_str()]));
    eprintln!("native dead-slot setup stages:\n{}", text(&out.stderr));
    printed(&out, "both dormant slots inherited dead\ntracked reclaimed dead slot\n");
}
