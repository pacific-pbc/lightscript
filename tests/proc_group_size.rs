//! `n <= p.groupSize()`: how
//! many processes of the group a `group: true`, `session: true` or `pty:`
//! child leads have not ended. The runtime keeps such a leader a zombie while
//! its `Process` is held, so the group's id names that group alone; the
//! count leaves out zombies, the exited leader's included. Each numbered
//! test is a case of the design:
//!
//! 1. A leader that exits alone: 0 once `p.wait()` gives its status, for
//!    `group: true` and for `session: true`. The mutant that counts
//!    zombies gives 1.
//! 2. A leader that leaves a background member and exits: 1; then 0 once
//!    `p.killGroup(force: true)` has reached the member.
//! 3. A leader that runs: 1.
//! 4. A `Process` that leads no group it holds (no `group:`, or
//!    `detach: true`): `UnsupportedError` that says how to start one.
//! 5. Linux: in a new user and PID namespace whose `/proc` is the outer
//!    one's, `/proc` describes another namespace, so `UnsupportedError`;
//!    with `/proc` mounted again with `hidepid=2`, `UnsupportedError`,
//!    never a short count. The mutant that skips the `hidepid` check
//!    gives a count. Each needs `unshare -Urpf`; where it can't run, the
//!    test says so on standard error and passes, unless
//!    `LSC_REQUIRE_USERNS=1`, which makes it fail instead.
//!
//!    The PR hosts mount /proc with `hidepid=invisible` under the PR sandbox, so
//!    there tests 1 to 3 see the refusal in place of a count, and say so
//!    (`host_seen`); `LSC_REQUIRE_PROC_COUNT=1` asks for the counts
//!    there anyway, which fails unless the hidepid check is patched out
//!    (how the count path was checked on a PR host).
//!
//!    Linux, a scan can miss a live member, so a 0 is "no
//!    member seen". A build with `--test-clock-hook` has a scan hook
//!    (LSC_TEST_GROUP_GONE) that hides a named member as if it had ended
//!    at its stat: the count reads 0 while it lives, and the
//!    `killGroup(force: true)` after the 0 still ends it; a plain build
//!    ignores the variable. A chain that forks and exits as fast as it
//!    can is an `--ignored` diagnostic, not a bound. A `/proc` whose
//!    `hidepid=` mode is `1`, `2`, `noaccess` or `invisible` hides
//!    nothing from a program that holds its `gid=` group as its
//!    filesystem or a supplementary group under the full identity
//!    gid_map, so there the counts run. Our CI's test user (ci-pr) is not
//!    in that group on its hosts: three CI hosts mount /proc
//!    `hidepid=invisible,gid=986`, group 986 (`proc`) holds only ubuntu,
//!    and ci-pr stays out of it as PR isolation (the PR isolation design), so there tests 1 to 3 check the
//!    refusal (`counts_refused`).
//!    The same hooked build reads the hidepid rule's texts, and the
//!    status's `NSpid:` line, from a fixture folder (LSC_TEST_HIDEPID_DIR), so
//!    the rule, the visible-mount choice among stacked `/proc` mounts and
//!    the PID-namespace refusal are checked on every Linux host.
//! 6. The checker: `groupSize` waits, so it needs `<=`; it takes no
//!    argument; node refuses it by name; beside a function `groupSize`
//!    of the program's own or imported, that takes a `Process`, the
//!    method call is an error that says to write `groupSize(p)`, which
//!    `lsc fix` writes (`own-group-size`).
//! 7. macOS arm64's route (sysctl `KERN_PROC_PGRP`) builds; the built
//!    program, run by hand on a macOS CI host, printed tests 1 to 4's lines.
//!
//! Every program runs in a process group of its own (`run_within`). On
//! Linux this test process is a child subreaper, so whatever a program
//! leaves, in its group or in one or a session of its own, becomes this
//! process's child, and the harness kills and reaps all of it at the end
//! and on a timeout, signalling only ids it still holds unreaped. The
//! outer group kill alone would not reach children in groups or sessions
//! of their own: on macOS (no subreaper) the harness kills only the
//! program's original group, and descendants in other groups or sessions
//! are not cleaned up. The program's wait has a deadline;
//! reader threads drain its stdout and stderr while it runs, and the
//! harness joins them after that cleanup.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use std::os::raw::c_int;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn kill(pid: c_int, signal: c_int) -> c_int;
}

/// Linux's `siginfo_t` as waitid(2) fills it, as tests/proc_parent_pid.rs
/// has it.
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
unsafe extern "C" {
    fn prctl(option: c_int, ...) -> c_int;
    fn waitid(idtype: i32, id: u32, info: *mut SigInfo, options: i32) -> i32;
}

#[cfg(not(target_os = "linux"))]
unsafe extern "C" {
    fn waitid(idtype: i32, id: u32, info: *mut u8, options: i32) -> i32;
}

/// waitid(P_PID, pid, ..., options): its result and the pid it reports
/// (0 where none has changed state).
#[cfg(target_os = "linux")]
fn wait_pid(pid: c_int, options: c_int) -> (c_int, c_int) {
    let mut info = SigInfo::default();
    // SAFETY: `info` is a whole `siginfo_t`; it waits for `pid` alone.
    let r = unsafe { waitid(P_PID, pid as u32, &mut info, options) };
    (r, info.pid)
}

#[cfg(not(target_os = "linux"))]
fn wait_pid(pid: c_int, options: c_int) -> (c_int, c_int) {
    let mut info = [0u8; 256];
    // SAFETY: `info` is larger than a `siginfo_t` (104 bytes on macOS);
    // it waits for `pid` alone.
    let r = unsafe { waitid(P_PID, pid as u32, info.as_mut_ptr(), options) };
    (r, i32::from_ne_bytes(info[12..16].try_into().unwrap()))
}

fn lsc(args: &[&str]) -> Output {
    let _spawning = spawn_lock();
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
        .join("proc_group_size")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built natively into `dir`.
fn built(dir: &Path, name: &str, source: &str) -> PathBuf {
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let exe = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "build of {name}: {}", text(&out.stderr));
    exe
}

/// Held by every spawn in this file (`lsc`, `run`, `userns_or_skip`), so
/// that while `run` ends what its program left, every child this test
/// process has is that program's or one of its descendants: under a plain
/// `cargo test`, whose tests share one process, another test's child is
/// never among them. A panic while held leaves it usable. `lsc` holds it
/// while `lsc_test_compiler::path()` builds lsc2's stage 2 too, once per
/// run where no compiler is named, since that build's processes are this
/// process's children; so another test can wait a minute or more for it.
static SPAWN: Mutex<()> = Mutex::new(());

fn spawn_lock() -> MutexGuard<'static, ()> {
    SPAWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Runs `command` in a process group of its own, at most 30 s
/// (`run_within`).
fn run(command: Command) -> Output {
    run_within(command, Duration::from_secs(30))
}

/// Runs `command` in a process group of its own, at most `limit`, then
/// ends it and, on Linux, everything it left, and gives the output; past
/// `limit` it panics, after the same cleanup.
///
/// A pid or group id is signalled only while this process
/// holds it unreaped, so a number the kernel gave to someone else is
/// never signalled. On Linux this process is a child subreaper
/// (PR_SET_CHILD_SUBREAPER), so a process the program leaves, in its
/// group or in a group or session of its own, becomes this process's
/// child when its parent ends, and stays unreaped until `end_left` has
/// killed it. The program's exit is seen with `WNOWAIT`, so it is still
/// unreaped, its group id held, when its group is killed. While the
/// program runs, a thread reaps only zombie children that lead no group
/// (a member that forked its successor and exited, `group_size_hops_diagnostic`'s
/// chain), so they don't pile up, and it stops before the cleanup
/// starts. Reader threads drain stdout and stderr concurrently; the harness
/// joins them after the cleanup, which on Linux has ended every process
/// that held the pipes, so the join can't outlast it there.
/// Linux uses a subreaper to kill and reap descendants. macOS kills only
/// the program's original process group, while its leader is unreaped;
/// descendants in other groups or sessions are not cleaned up by this
/// helper (`end_left` is empty there), and one that holds a pipe can hold
/// the join.
///
/// `limit` starts once this holds the spawn lock (`SPAWN`), so a wait for
/// another test's build or run never counts against it.
fn run_within(command: Command, limit: Duration) -> Output {
    run_holding(spawn_lock(), command, limit)
}

/// `run_within`, for a caller that already holds the spawn lock and times
/// the run and its cleanup from there, outside the lock's wait
/// (`ends_a_slow_program_soon`).
fn run_holding(_spawning: MutexGuard<'static, ()>, mut command: Command, limit: Duration) -> Output {
    become_subreaper();
    command.process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let pid = child.id() as c_int;
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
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
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reaper = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                reap_leaderless_zombies(pid);
                std::thread::sleep(Duration::from_millis(20));
            }
        })
    };
    let deadline = Instant::now() + limit;
    let mut exited = false;
    while Instant::now() < deadline {
        if exited_unreaped(pid) {
            exited = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    stop.store(true, Ordering::SeqCst);
    reaper.join().unwrap();
    // SAFETY: kill(2) takes no pointer. `pid` is this process's child,
    // not yet reaped, so the group it made is still its.
    unsafe {
        kill(-pid, 9);
    }
    let status = child.wait().unwrap();
    end_left();
    let stdout = out.join().unwrap();
    let stderr = err.join().unwrap();
    assert!(exited, "took longer than {} ms; its stderr:\n{}", limit.as_millis(), text(&stderr));
    Output { status, stdout, stderr }
}

/// waitid(2)'s P_PID, WEXITED, WNOHANG and WNOWAIT.
const P_PID: c_int = 1;
const WEXITED: c_int = 4;
const WNOHANG: c_int = 1;
#[cfg(target_os = "linux")]
const WNOWAIT: c_int = 0x0100_0000;
#[cfg(not(target_os = "linux"))]
const WNOWAIT: c_int = 0x20;

/// Whether child `pid` has exited, leaving it unreaped.
fn exited_unreaped(pid: c_int) -> bool {
    wait_pid(pid, WEXITED | WNOHANG | WNOWAIT) == (0, pid)
}

/// This test process's children, each (pid, process group, state), from
/// /proc (Linux).
#[cfg(target_os = "linux")]
fn own_children() -> Vec<(c_int, c_int, char)> {
    let me = std::process::id() as c_int;
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<c_int>().ok()) else { continue };
        let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
        let Some(rest) = stat.rsplit_once(')').map(|(_, rest)| rest) else { continue };
        let fields: Vec<&str> = rest.split_whitespace().collect();
        let state = fields.first().and_then(|s| s.chars().next()).unwrap_or('?');
        let parent = fields.get(1).and_then(|s| s.parse::<c_int>().ok());
        let group = fields.get(2).and_then(|s| s.parse::<c_int>().ok());
        if parent == Some(me)
            && let Some(group) = group
        {
            found.push((pid, group, state));
        }
    }
    found
}

#[cfg(target_os = "linux")]
fn become_subreaper() {
    // SAFETY: prctl(PR_SET_CHILD_SUBREAPER, 1) takes no pointer.
    unsafe {
        prctl(36, 1usize, 0usize, 0usize, 0usize);
    }
}

#[cfg(not(target_os = "linux"))]
fn become_subreaper() {}

/// Reaps this process's zombie children that lead no group, other than
/// `program`: reaping one frees no id that this file signals.
#[cfg(target_os = "linux")]
fn reap_leaderless_zombies(program: c_int) {
    for (pid, group, state) in own_children() {
        if state == 'Z' && pid != group && pid != program {
            wait_pid(pid, WEXITED | WNOHANG);
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn reap_leaderless_zombies(_: c_int) {}

/// Kills and reaps every child this process has, until none is left: a
/// child that leads its group has the group killed first (the child is
/// unreaped, so the group id is still its), then the child itself; each
/// reaped child's own orphans become this process's children, and the
/// next pass reaches them.
#[cfg(target_os = "linux")]
fn end_left() {
    loop {
        let children = own_children();
        if children.is_empty() {
            break;
        }
        for &(pid, group, _) in &children {
            // SAFETY: kill(2) takes no pointer; `pid` is an unreaped child.
            unsafe {
                if group == pid {
                    kill(-pid, 9);
                }
                kill(pid, 9);
            }
        }
        for &(pid, _, _) in &children {
            wait_pid(pid, WEXITED);
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn end_left() {}

fn printed(out: &Output, expected: &str) {
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), expected, "standard error: {}", text(&out.stderr));
}

const COMMON: &str = r#"
fn shown(r: int | IoError) -> str:
  if r is UnsupportedError: return "unsupported: " + r.message
  if r is IoError: return "error: " + r.message
  f'${r}'
"#;

const UNSUPPORTED_NONE: &str = "unsupported: the child leads no process group this program holds: start it with `group: true`, `session: true` or `pty:`, without `detach: true`";

/// Tests 1 to 4, in one program.
fn sizes_program() -> String {
    COMMON.to_string()
        + r#"
fn main[proc, clock, log]() -> null | IoError:
  alone_started <= proc.start("/bin/sh", args: ["-c", "exit 0"], group: true)
  alone = alone_started!
  _ <= alone.wait()
  alone_size <= alone.groupSize()
  _ <= log.out("alone: " + shown(alone_size))
  session_started <= proc.start("/bin/sh", args: ["-c", "exit 0"], session: true)
  session = session_started!
  _ <= session.wait()
  session_size <= session.groupSize()
  _ <= log.out("session: " + shown(session_size))
  left_started <= proc.start(
    "/bin/sh"
    args: ["-c", "sleep 30 </dev/null >/dev/null 2>&1 &"]
    env: ["PATH=/usr/bin:/bin"]
    group: true
  )
  left = left_started!
  _ <= left.wait()
  left_size <= left.groupSize()
  _ <= log.out("left: " + shown(left_size))
  now left.killGroup(force: true)
  let after = "never 0"
  let tries = 0
  while tries < 1000:
    size <= left.groupSize()
    now after = shown(size)
    if after == "0" or size is IoError: break
    await clock.sleepMs(10)
    now tries = tries + 1
  _ <= log.out("killed: " + after)
  running_started <= proc.start("/bin/sleep", args: ["30"], group: true)
  running = running_started!
  running_size <= running.groupSize()
  _ <= log.out("running: " + shown(running_size))
  now running.killGroup(force: true)
  _ <= running.wait()
  plain_started <= proc.start("/bin/sh", args: ["-c", "exit 0"])
  plain = plain_started!
  plain_size <= plain.groupSize()
  _ <= plain.wait()
  _ <= log.out("plain: " + shown(plain_size))
  detached_started <= proc.start("/bin/sh", args: ["-c", "exit 0"], detach: true)
  detached = detached_started!
  detached_size <= detached.groupSize()
  _ <= log.out("detached: " + shown(detached_size))
  null
"#
}

const UNSUPPORTED_HIDDEN: &str =
    "unsupported: /proc hides processes (hidepid), so the group's members cannot be counted";

const UNSUPPORTED_MOUNT: &str = "unsupported: /proc/self/mountinfo shows no single /proc mount on top, so the group's members cannot be counted";

const UNSUPPORTED_NAMESPACE: &str =
    "unsupported: /proc is not this PID namespace's, so the group's members cannot be counted";

const UNSUPPORTED_NO_NSPID: &str = "unsupported: /proc/self/status has no NSpid line (a Linux before 4.1, or built without PID namespaces), so the group's members cannot be counted";

/// What the runtime's /proc rule gives (`seen_by`): counts, the hidepid
/// refusal, or the refusal for a mountinfo with no single `/proc` mount
/// on top.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seen {
    Counts,
    Hidden,
    Unknown,
}

impl Seen {
    /// The line a refused count prints, or none where it counts.
    fn refusal(self) -> Option<&'static str> {
        match self {
            Seen::Counts => None,
            Seen::Hidden => Some(UNSUPPORTED_HIDDEN),
            Seen::Unknown => Some(UNSUPPORTED_MOUNT),
        }
    }
}

/// What this host's /proc gives a program, by the runtime's own rule
/// (`seen_by`): the PR hosts' `hidepid=invisible` under the PR sandbox refuses
/// (test 5), so there test 1 to 3's counts can't be seen, and the test
/// checks the refusal in their place and says so (`counts_refused`).
#[cfg(target_os = "linux")]
fn host_seen() -> Seen {
    let read = |name: &str| std::fs::read_to_string(format!("/proc/self/{name}"));
    // As the runtime has it: no gid_map at all is the identity map, one
    // that can't be read is no map.
    let map = match read("gid_map") {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => Some(String::new()),
    };
    seen_by(&read("mountinfo").unwrap_or_default(), &read("status").unwrap_or_default(), map.as_deref())
}

#[cfg(not(target_os = "linux"))]
fn host_seen() -> Seen {
    Seen::Counts
}

/// The runtime's rule (runtime/processes.lsc `procHides`) as a pure function of mountinfo, /proc/self/status
/// and /proc/self/gid_map (`None`: there is none). The `/proc` mount seen
/// is the one no other `/proc` line names as its parent (stacked on it),
/// whatever the order of the lines; none, or more than one, is `Unknown`.
/// That mount hides when its `hidepid=` is not `0` or
/// `off`, unless the mode is one whose `gid=` the kernel honours (`1`,
/// `2`, `noaccess`, `invisible`: the sandbox's `gidExempts`; never
/// `ptraceable`), gid_map is exactly the full identity map
/// `0 0 4294967295` (or there is no gid_map) and the program holds that
/// group (a missing `gid=` is 0) as its filesystem group (`Gid:`'s
/// fourth number, which `in_group_p` reads) or a supplementary one.
#[cfg(target_os = "linux")]
fn seen_by(mountinfo: &str, status: &str, gid_map: Option<&str>) -> Seen {
    let rows: Vec<&str> = mountinfo.lines().filter(|line| line.split(' ').nth(4) == Some("/proc")).collect();
    let number = |line: &str, n: usize| line.split(' ').nth(n).and_then(|f| f.parse::<u64>().ok());
    let tops: Vec<&str> = rows
        .iter()
        .copied()
        .filter(|row| {
            let id = number(row, 0);
            id.is_none() || !rows.iter().any(|other| number(other, 1) == id)
        })
        .collect();
    let [line] = tops[..] else { return Seen::Unknown };
    // A top mount that is not proc shows no process.
    if line.split(" - ").nth(1).and_then(|rest| rest.split(' ').next()) != Some("proc") {
        return Seen::Unknown;
    }
    let options: Vec<&str> = line.rsplit(' ').next().unwrap_or("").split(',').collect();
    let mode = options.iter().rev().find_map(|o| o.strip_prefix("hidepid="));
    let hiding = mode.is_some_and(|v| v != "0" && v != "off");
    let exemptible = mode.is_some_and(|v| ["1", "2", "noaccess", "invisible"].contains(&v));
    let gid = match options.iter().rev().find_map(|o| o.strip_prefix("gid=")) {
        None => Some(0u32),
        Some(g) => g.parse::<u32>().ok(),
    };
    let identity_map =
        gid_map.is_none_or(|map| map.split_whitespace().collect::<Vec<_>>() == ["0", "0", "4294967295"]);
    if hiding && !(exemptible && identity_map && gid.is_some_and(|g| holds(status, g))) {
        Seen::Hidden
    } else {
        Seen::Counts
    }
}

/// Whether /proc/self/status text `status` holds group `gid` as its
/// filesystem group (`Gid:`, fourth number) or a supplementary one.
#[cfg(target_os = "linux")]
fn holds(status: &str, gid: u32) -> bool {
    let ids = |key: &str| -> Vec<u32> {
        status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .map(|rest| rest.split_whitespace().filter_map(|w| w.parse().ok()).collect())
            .unwrap_or_default()
    };
    ids("Gid:").get(3) == Some(&gid) || ids("Groups:").contains(&gid)
}

/// The refusal `test` checks in place of its counts, if any: the one
/// this host's /proc gives (by the runtime's own rule, `host_seen`), where
/// the counts are not required. They are required with
/// `LSC_REQUIRE_PROC_COUNT=1`, and on CI (`CI` set, or `LSC_CI_HOME` on
/// a CI runner, as tests/compiler_lsc2_secrets.rs's
/// `LSC_REQUIRE_VALGRIND` does) unless the rule's mirror says this host's
/// /proc hides other processes (`Seen::Hidden`). Our CI's hosts with
/// hidepid (three of them) keep their test user out of /proc's `gid=`
/// group as PR isolation, so there CI
/// accepts only the hidepid refusal; on every CI host without hidepid the
/// counts must run, and a change that refuses them fails rather than
/// turning into a skip. Where the rule says the counts
/// run, a refusal fails the count cases' output check. Says so when it
/// checks the refusal.
fn counts_refused(test: &str) -> Option<&'static str> {
    let on_ci = std::env::var_os("CI").is_some() || std::env::var_os("LSC_CI_HOME").is_some();
    let required = std::env::var_os("LSC_REQUIRE_PROC_COUNT").is_some_and(|v| v == "1")
        || (on_ci && host_seen() != Seen::Hidden);
    let refusal = if required { None } else { host_seen().refusal() };
    if let Some(line) = refusal {
        eprintln!("{test}: this host's /proc refuses the counts ({line}); checking the refusal");
    }
    refusal
}

#[test]
fn group_size_counts_the_members_that_have_not_ended() {
    let dir = fresh("sizes");
    let exe = built(&dir, "sizes", &sizes_program());
    let out = run(Command::new(&exe));
    if let Some(h) = counts_refused("group_size_counts_the_members_that_have_not_ended") {
        printed(
            &out,
            &format!(
                "alone: {h}\nsession: {h}\nleft: {h}\nkilled: {h}\nrunning: {h}\nplain: {UNSUPPORTED_NONE}\ndetached: {UNSUPPORTED_NONE}\n"
            ),
        );
        return;
    }
    printed(
        &out,
        &format!(
            "alone: 0\nsession: 0\nleft: 1\nkilled: 0\nrunning: 1\nplain: {UNSUPPORTED_NONE}\ndetached: {UNSUPPORTED_NONE}\n"
        ),
    );
}

/// Waits for `path` (about 20 s at most), then counts `p`'s group: once
/// at once, then after `killGroup(force: true)` until it reads 0.
const LEADER_GONE_PROGRAM: &str = r#"
fn appears[fs, clock](path: str) -> bool:
  let tries = 0
  while tries < 2000:
    found <= fs.exists(path)
    if (found catch false): return true
    await clock.sleepMs(10)
    now tries = tries + 1
  false

fn main[args, proc, fs, clock, log]() -> null | IoError:
  words = args.list()
  helper = words.get(0) ?: ""
  dir = words.get(1) ?: ""
  started <= proc.start(
    helper
    args: ["group_size_helper_leader_exits", "--exact", "--nocapture", "--test-threads=1"]
    env: ["GROUP_SIZE_HELPER=" + dir]
    group: true
  )
  p = started!
  ready <= appears(dir + "/ready")
  _ <= log.out(f'ready: ${ready}')
  size <= p.groupSize()
  _ <= log.out("threads: " + shown(size))
  now p.killGroup(force: true)
  let after = "never 0"
  let tries = 0
  while tries < 1000:
    left <= p.groupSize()
    now after = shown(left)
    if after == "0" or left is IoError: break
    await clock.sleepMs(10)
    now tries = tries + 1
  _ <= log.out("killed: " + after)
  null
"#;

/// exit(2), which ends the calling thread alone, and tgkill(2).
#[cfg(target_os = "linux")]
const SYS_EXIT: i64 = syscall_numbers::exit() as i64;
#[cfg(target_os = "linux")]
const SYS_TGKILL: i64 = syscall_numbers::tgkill() as i64;

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn syscall(number: i64, ...) -> i64;
    fn signal(signum: i32, handler: usize) -> usize;
}

/// SIGUSR1's handler for `group_size_helper_leader_exits`: it ends the
/// thread it runs on, the leader thread, alone.
#[cfg(target_os = "linux")]
extern "C" fn end_this_thread(_: i32) {
    // SAFETY: exit(2) is async-signal-safe and ends only this thread.
    unsafe {
        syscall(SYS_EXIT, 0);
    }
}

/// The helper for `group_size_counts_a_process_whose_leader_thread_exited`,
/// which passes at once in an ordinary run (tests/proc_contain.rs's
/// `contain_helper_leader_exits`, the same fixture). With
/// `GROUP_SIZE_HELPER=<dir>`: a second thread waits until /proc shows the
/// leader thread a zombie, which it ends by exit(2) alone, then writes
/// `<dir>/ready` and sleeps 30 s.
#[cfg(target_os = "linux")]
#[test]
fn group_size_helper_leader_exits() {
    let Some(dir) = std::env::var_os("GROUP_SIZE_HELPER") else { return };
    let dir = PathBuf::from(dir);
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
        std::thread::sleep(Duration::from_secs(30));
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

/// A process whose leader thread has exited shows `Z` in
/// /proc but runs on in its other threads, so it is a member: 1, then 0
/// once `killGroup(force: true)` ends it. The mutant that takes every
/// `Z` for a zombie gives 0 at once.
#[cfg(target_os = "linux")]
#[test]
fn group_size_counts_a_process_whose_leader_thread_exited() {
    let dir = fresh("threads");
    let exe = built(&dir, "threads", &(COMMON.to_string() + LEADER_GONE_PROGRAM));
    let helper = std::env::current_exe().unwrap();
    let mut command = Command::new(&exe);
    command.arg(&helper).arg(&dir);
    let out = run(command);
    let ready = std::fs::read_to_string(dir.join("ready")).unwrap_or_default();
    assert_eq!(ready, "leader gone", "the helper's leader thread should exit first: {}", text(&out.stderr));
    if let Some(h) = counts_refused("group_size_counts_a_process_whose_leader_thread_exited") {
        printed(&out, &format!("ready: true\nthreads: {h}\nkilled: {h}\n"));
        return;
    }
    printed(&out, "ready: true\nthreads: 1\nkilled: 0\n");
}

/// Counts a group whose one member keeps forking its successor and
/// exiting (`hop.sh`), 300 times, then kills it.
const HOPPER_PROGRAM: &str = r#"
fn main[args, proc, clock, log]() -> null | IoError:
  words = args.list()
  dir = words.get(0) ?: ""
  started <= proc.start(dir + "/hop.sh", args: [], env: ["PATH=/usr/bin:/bin"], group: true)
  p = started!
  _ <= log.out(f'group: ${p.pid}')
  _ <= p.wait()
  // A 0 followed by a count above 0 is a false 0; zeros at the end mean
  // the chain stopped.
  let zeros = 0
  let trailing = 0
  let refused = ""
  let polls = 0
  while polls < 300:
    size <= p.groupSize()
    if size is IoError:
      now refused = shown(size)
      break
    if size == 0:
      now trailing = trailing.add(1, saturate)
    else:
      now zeros = zeros.add(trailing, saturate)
      now trailing = 0
    now polls = polls + 1
  now p.killGroup(force: true)
  let after = "never 0"
  let tries = 0
  while tries < 1000:
    left <= p.groupSize()
    now after = shown(left)
    if after == "0" or left is IoError: break
    now p.killGroup(force: true)
    await clock.sleepMs(10)
    now tries = tries + 1
  let said = f'hops: ${zeros} false zeros, ${trailing} at the end'
  if refused != "": now said = "hops: " + refused
  _ <= log.out(said)
  _ <= log.out("killed: " + after)
  null
"#;

/// `source` built natively into `dir` with the test-only
/// `--test-clock-hook`, which also gives `groupSize`'s scan hook
/// (runtime/processes.lsc, `goneHook`: LSC_TEST_GROUP_GONE).
#[cfg(target_os = "linux")]
fn built_hooked(dir: &Path, name: &str, source: &str) -> PathBuf {
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let exe = dir.join(name);
    let out =
        lsc(&["build", "--dev", "--test-clock-hook", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "build of {name}: {}", text(&out.stderr));
    exe
}

/// A leader that leaves a member and exits; the member's pid goes to
/// `<dir>/member`. The count with no hook, then with the member hidden by
/// the hook (`<dir>/gone` holds its pid), then, after
/// `killGroup(force: true)` and the hook taken away, until it reads 0.
const HIDDEN_PROGRAM: &str = r#"
fn main[args, proc, clock, log]() -> null | IoError:
  words = args.list()
  dir = words.get(0) ?: ""
  started <= proc.start(
    "/bin/sh"
    args: ["-c", "sleep 30 </dev/null >/dev/null 2>&1 & echo $! > \"$1\"", "sh", dir + "/member"]
    env: ["PATH=/usr/bin:/bin"]
    group: true
  )
  p = started!
  _ <= p.wait()
  seen <= p.groupSize()
  _ <= log.out("seen: " + shown(seen))
  budget = words.get(1) ?: ""
  hide_started <= proc.start(
    "/bin/sh"
    args: ["-c", "printf '%s%s' \"$(cat \"$1\")\" \"$2\" > \"$3\"", "sh", dir + "/member", budget, dir + "/gone"]
    env: ["PATH=/usr/bin:/bin"]
  )
  hide = hide_started!
  _ <= hide.wait()
  hidden <= p.groupSize()
  _ <= log.out("hidden: " + shown(hidden))
  now p.killGroup(force: true)
  show_started <= proc.start("/bin/rm", args: [dir + "/gone"])
  show = show_started!
  _ <= show.wait()
  let after = "never 0"
  let tries = 0
  while tries < 1000:
    left <= p.groupSize()
    now after = shown(left)
    if after == "0" or left is IoError: break
    await clock.sleepMs(10)
    now tries = tries + 1
  _ <= log.out("killed: " + after)
  null
"#;

/// A scan can miss a live member (one that forks its
/// successor and exits behind the scan), so `groupSize` can read 0 while
/// the group has one; the stop's KILL after the 0 must still end it. The
/// scan hook makes the miss happen on purpose: the member's stat is opened
/// as one that does not exist, the ENOENT a process that ended after the
/// listing gives. So: 1 with no hook; 0 with the member hidden (the mutant
/// that fails on a vanished pid gives `ENOENT` here); and after
/// `killGroup(force: true)`, with the hook taken away, 0: the KILL reached
/// the member the count missed.
#[cfg(target_os = "linux")]
#[test]
fn group_size_misses_a_hidden_member_and_the_kill_still_ends_it() {
    let dir = fresh("hidden");
    let exe = built_hooked(&dir, "hidden", &(COMMON.to_string() + HIDDEN_PROGRAM));
    let mut command = Command::new(&exe);
    command
        .arg(&dir)
        .env("LSC_TEST_GROUP_GONE", dir.join("gone"))
        .env("LSC_TEST_HIDEPID_DIR", shows_all(&dir));
    printed(&run(command), "seen: 1\nhidden: 0\nkilled: 0\n");
}

/// A fixture folder (LSC_TEST_HIDEPID_DIR, read only by a hooked build) whose
/// /proc has no `hidepid=`, so a hooked test's counts run on every Linux
/// host, the PR hosts' `hidepid=invisible` ones included: its members are
/// the test user's own processes, which hidepid never hides from it, so
/// the scan of the real /proc still sees each of them.
#[cfg(target_os = "linux")]
fn shows_all(dir: &Path) -> PathBuf {
    let folder = dir.join("shows-all");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("mountinfo"), "22 1 0:21 / /proc rw - proc proc rw\n").unwrap();
    std::fs::write(folder.join("status"), "Gid:\t1\t1\t1\t1\nGroups:\t\n").unwrap();
    std::fs::write(folder.join("gid_map"), format!("{IDENTITY}\n")).unwrap();
    folder
}

/// Exactly three empty scans come before a 0. The hook hides
/// the member from only the first n scans of each call (`pid:n`): with
/// n = 2 the third scan sees it, so 1 (a mutant that stops after one or
/// two empty scans gives 0); with n = 3 all three are empty, so 0 (a
/// mutant that needs a fourth gives 1).
#[cfg(target_os = "linux")]
#[test]
fn group_size_answers_0_only_after_three_empty_scans() {
    for (budget, hidden) in [(":2", "1"), (":3", "0")] {
        let dir = fresh("scans");
        let exe = built_hooked(&dir, "scans", &(COMMON.to_string() + HIDDEN_PROGRAM));
        let mut command = Command::new(&exe);
        command.arg(&dir).arg(budget).env("LSC_TEST_GROUP_GONE", dir.join("gone"));
        command.env("LSC_TEST_HIDEPID_DIR", shows_all(&dir));
        printed(&run(command), &format!("seen: 1\nhidden: {hidden}\nkilled: 0\n"));
    }
}

/// The hidepid rule's fixtures: (super options of the `/proc` line, status's `Gid:` and
/// `Groups:`, gid_map, whether it hides); `ABSENT` as `Groups:` leaves
/// that line out of status, and as gid_map leaves the file out;
/// `UNREADABLE` as gid_map makes one that can't be read. A build
/// with `--test-clock-hook` reads the three texts from
/// LSC_TEST_HIDEPID_DIR in place of /proc/self's, so these run on every
/// Linux host.
#[cfg(target_os = "linux")]
const HIDEPID_FIXTURES: &[(&str, &str, &str, &str, bool)] = &[
    // No hiding.
    ("rw,hidepid=0", "1 1 1 1", "", IDENTITY, false),
    ("rw,hidepid=off,gid=5", "1 1 1 1", "", IDENTITY, false),
    ("rw", "1 1 1 1", "", IDENTITY, false),
    // The check itself: hidepid=2 with no `gid=`, outside group 0.
    ("rw,hidepid=2", "1 1 1 1", "", IDENTITY, true),
    // No `gid=` is group 0's exemption.
    ("rw,hidepid=2", "0 0 0 0", "", IDENTITY, false),
    // ptraceable checks ptrace first: a member is not exempt.
    ("rw,hidepid=ptraceable,gid=5", "5 5 5 5", "5", IDENTITY, true),
    ("rw,hidepid=4,gid=5", "5 5 5 5", "5", IDENTITY, true),
    // An unknown mode exempts nobody.
    ("rw,hidepid=7,gid=5", "5 5 5 5", "5", IDENTITY, true),
    // A gid the program doesn't hold.
    ("rw,hidepid=2,gid=5", "1 1 1 1", "7", IDENTITY, true),
    // Not a number.
    ("rw,hidepid=2,gid=x", "5 5 5 5", "5", IDENTITY, true),
    // Membership through `Groups:` alone.
    ("rw,hidepid=invisible,gid=5", "1 1 1 1", "7 5", IDENTITY, false),
    // Through the filesystem group (`Gid:`'s fourth) alone.
    ("rw,hidepid=noaccess,gid=5", "1 1 1 5", "", IDENTITY, false),
    ("rw,hidepid=1,gid=5", "1 1 1 5", "", IDENTITY, false),
    // The effective group with the filesystem group moved (setfsgid):
    // `in_group_p` reads the filesystem group, so not exempt.
    ("rw,hidepid=2,gid=5", "1 5 1 1", "", IDENTITY, true),
    // A map other than the full identity one (a userns's single GID).
    ("rw,hidepid=invisible,gid=5", "5 5 5 5", "5", "0 1002 1", true),
    // The same without `gid=` (group 0 by default) and with no
    // `Groups:` line: a userns's GID 0 is not the host's, so refused;
    // a runtime that skips the map counts it.
    ("rw,hidepid=2", "0 0 0 0", ABSENT, "0 1002 1", true),
    // No gid_map at all (a kernel without user namespaces): the identity
    // map, so a member counts and a non-member is still refused.
    ("rw,hidepid=invisible,gid=5", "5 5 5 5", "5", ABSENT, false),
    ("rw,hidepid=invisible,gid=5", "1 1 1 1", "", ABSENT, true),
    // A gid_map that exists but can't be read is no map: a member is
    // refused; a runtime that reads every failure as the
    // identity map counts it.
    ("rw,hidepid=invisible,gid=5", "5 5 5 5", "5", UNREADABLE, true),
];

#[cfg(target_os = "linux")]
const IDENTITY: &str = "         0          0 4294967295";

/// A fixture's `Groups:` line, or its gid_map, left out.
#[cfg(target_os = "linux")]
const ABSENT: &str = "-";

/// A fixture's gid_map that exists but can't be read (a folder, so the
/// read fails with EISDIR): no map, as the runtime has it.
#[cfg(target_os = "linux")]
const UNREADABLE: &str = "?";

/// A fixture folder `case` for the hooked build: `mountinfo`, a status
/// with `Gid:` (`gid`, its four numbers) and `Groups:` (`groups`, or no
/// such line), and `gid_map` (`map`, or no such file); and what the
/// test's mirror (`seen_by`) says of it.
#[cfg(target_os = "linux")]
fn fixture(case: &Path, mountinfo: &str, gid: &str, groups: &str, map: &str) -> Seen {
    std::fs::create_dir_all(case).unwrap();
    let mut status = format!("Name:\tone\nGid:\t{}\n", gid.replace(' ', "\t"));
    if groups != ABSENT {
        status += &format!("Groups:\t{groups} \n");
    }
    std::fs::write(case.join("mountinfo"), mountinfo).unwrap();
    std::fs::write(case.join("status"), &status).unwrap();
    if map == UNREADABLE {
        std::fs::create_dir_all(case.join("gid_map")).unwrap();
        return seen_by(mountinfo, &status, Some(""));
    }
    let gid_map = (map != ABSENT).then(|| format!("{map}\n"));
    if let Some(text) = &gid_map {
        std::fs::write(case.join("gid_map"), text).unwrap();
    }
    seen_by(mountinfo, &status, gid_map.as_deref())
}

/// What the hooked `one_program` prints for `seen`.
#[cfg(target_os = "linux")]
fn printed_for(seen: Seen) -> String {
    match seen.refusal() {
        Some(line) => format!("{line}\n"),
        None => "0\n".to_string(),
    }
}

#[cfg(target_os = "linux")]
#[test]
fn group_size_hidepid_rule_on_fixtures() {
    let dir = fresh("fixtures");
    let exe = built_hooked(&dir, "one", &one_program());
    for (n, (options, gid, groups, map, hides)) in HIDEPID_FIXTURES.iter().enumerate() {
        let case = dir.join(format!("case{n}"));
        let mountinfo = format!(
            "21 1 0:20 / /sys rw - sysfs sysfs rw\n22 1 0:21 / /proc rw,nosuid - proc proc {options}\n"
        );
        let mirror = fixture(&case, &mountinfo, gid, groups, map);
        let want = if *hides { Seen::Hidden } else { Seen::Counts };
        assert_eq!(mirror, want, "the test's mirror, case {n}: {options}");
        let mut command = Command::new(&exe);
        command.env("LSC_TEST_HIDEPID_DIR", &case);
        let out = run(command);
        assert_eq!(
            text(&out.stdout),
            printed_for(want),
            "case {n}: {options}, Gid {gid}, Groups {groups}, map {map}"
        );
    }
}

/// Which `/proc` mount a program sees is the one no other
/// `/proc` line is stacked on (its mount id is no other's parent id), in
/// either order of the lines; with none, or two, the count is refused
/// (`UNSUPPORTED_MOUNT`). (mountinfo, what the runtime gives.) A runtime
/// that takes the last `/proc` line is caught by case 1 (it counts) and
/// case 3 (it refuses).
#[cfg(target_os = "linux")]
const MOUNT_FIXTURES: &[(&str, Seen)] = &[
    // A hiding mount stacked on a plain one, either order: hidden.
    ("22 1 0:21 / /proc rw - proc proc rw\n30 22 0:40 / /proc rw - proc proc rw,hidepid=2\n", Seen::Hidden),
    ("30 22 0:40 / /proc rw - proc proc rw,hidepid=2\n22 1 0:21 / /proc rw - proc proc rw\n", Seen::Hidden),
    // A plain mount stacked on a hiding one, either order: counts.
    ("22 1 0:21 / /proc rw - proc proc rw,hidepid=2\n30 22 0:40 / /proc rw - proc proc rw\n", Seen::Counts),
    ("30 22 0:40 / /proc rw - proc proc rw\n22 1 0:21 / /proc rw - proc proc rw,hidepid=2\n", Seen::Counts),
    // No `/proc` line at all.
    ("21 1 0:20 / /sys rw - sysfs sysfs rw\n", Seen::Unknown),
    // Two `/proc` lines, neither stacked on the other.
    ("22 1 0:21 / /proc rw - proc proc rw\n30 1 0:40 / /proc rw - proc proc rw\n", Seen::Unknown),
    // A tmpfs, or a bind mount of another filesystem,
    // stacked on the real proc covers it: no process shows, so refused,
    // never a count of 0. The fixtures cover tmpfs over `/proc` in both
    // line orders and an ext4 bind mount in one order. A
    // runtime that checks only the mount point counts these.
    ("22 1 0:21 / /proc rw - proc proc rw\n30 22 0:40 / /proc rw - tmpfs tmpfs rw\n", Seen::Unknown),
    ("30 22 0:40 / /proc rw - tmpfs tmpfs rw\n22 1 0:21 / /proc rw - proc proc rw\n", Seen::Unknown),
    (
        "22 1 0:21 / /proc rw - proc proc rw\n31 22 8:1 /empty /proc rw shared:1 - ext4 /dev/sda1 rw\n",
        Seen::Unknown,
    ),
    // A plain proc stacked on a tmpfs: the proc is on top, so it counts.
    ("22 1 0:40 / /proc rw - tmpfs tmpfs rw\n30 22 0:21 / /proc rw - proc proc rw\n", Seen::Counts),
];

#[cfg(target_os = "linux")]
#[test]
fn group_size_takes_the_proc_mount_on_top() {
    let dir = fresh("mounts");
    let exe = built_hooked(&dir, "one", &one_program());
    for (n, (mountinfo, want)) in MOUNT_FIXTURES.iter().enumerate() {
        let case = dir.join(format!("mount{n}"));
        let mirror = fixture(&case, mountinfo, "1 1 1 1", "", IDENTITY);
        assert_eq!(mirror, *want, "the test's mirror, mount case {n}:\n{mountinfo}");
        let mut command = Command::new(&exe);
        command.env("LSC_TEST_HIDEPID_DIR", &case);
        assert_eq!(text(&run(command).stdout), printed_for(*want), "mount case {n}:\n{mountinfo}");
    }
}

/// The PID-namespace refusal on every Linux host, PR hosts
/// and our CI included, which give no user namespaces: in a hooked build
/// the fixture status's `NSpid:` line stands for /proc/self/status's
/// check: two pids, as
/// an outer namespace's /proc lists, or one that is not this program's,
/// is refused; the mutant that drops the check counts 0.
/// The wrapper writes its PID before exec, so this fixture checks that a
/// matching first PID does not make a multi-PID namespace valid (a
/// runtime that reads only the first pid counts it), beside a matching
/// single-PID control, which counts. Beside them, the same folder with
/// no `NSpid:` line reads /proc/self/status and counts, and a file
/// `no-nspid` in it stands for a /proc/self/status with no `NSpid:`
/// line (a kernel without PID namespaces), which is refused with its own
/// text, not as another namespace's /proc.
#[cfg(target_os = "linux")]
#[test]
fn group_size_refuses_a_proc_of_another_namespace_on_a_fixture() {
    let dir = fresh("namespace-fixture");
    let exe = built_hooked(&dir, "one", &one_program());
    let folder = shows_all(&dir);
    let mut plain = Command::new(&exe);
    plain.env("LSC_TEST_HIDEPID_DIR", &folder);
    printed(&run(plain), "0\n");
    for nspid in ["NSpid:\t4242\t1\n", "NSpid:\t1\t4242\n", "NSpid:\t1\n"] {
        std::fs::write(folder.join("status"), format!("Gid:\t1\t1\t1\t1\nGroups:\t\n{nspid}")).unwrap();
        let mut command = Command::new(&exe);
        command.env("LSC_TEST_HIDEPID_DIR", &folder);
        assert_eq!(text(&run(command).stdout), format!("{UNSUPPORTED_NAMESPACE}\n"), "{nspid:?}");
    }
    // The program's own pid first: `sh` writes `$$` into the fixture,
    // then execs the program, which keeps that pid. With a second pid
    // after it (an outer namespace's view) it is refused; alone, counted.
    let script = "printf 'Gid:\\t1\\t1\\t1\\t1\\nGroups:\\t\\nNSpid:\\t%s%s\\n' \"$$\" \"$2\" > \"$1/status\" && exec \"$0\"";
    for (rest, want) in [("\t7", format!("{UNSUPPORTED_NAMESPACE}\n")), ("", "0\n".to_string())] {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg(script).arg(&exe).arg(&folder).arg(rest);
        command.env("LSC_TEST_HIDEPID_DIR", &folder);
        let out = run(command);
        let status = std::fs::read_to_string(folder.join("status")).unwrap();
        assert!(status.contains("NSpid:\t"), "the wrapper wrote no NSpid line:\n{status}");
        assert_eq!(text(&out.stdout), want, "own pid first, then {rest:?}:\n{status}\n{}", text(&out.stderr));
    }
    std::fs::write(folder.join("no-nspid"), "").unwrap();
    let mut absent = Command::new(&exe);
    absent.env("LSC_TEST_HIDEPID_DIR", &folder);
    assert_eq!(text(&run(absent).stdout), format!("{UNSUPPORTED_NO_NSPID}\n"), "a status with no NSpid line");
}

/// A build without `--test-clock-hook` never reads LSC_TEST_HIDEPID_DIR:
/// a fixture folder that would refuse changes nothing. The
/// fixture's mountinfo has no `/proc` line, so a build that read it would
/// print the mount refusal, which no real host gives (the hidepid refusal
/// a PR host's own `/proc` gives would not tell the two apart).
#[cfg(target_os = "linux")]
#[test]
fn group_size_fixture_folder_is_off_in_a_plain_build() {
    let host = host_seen();
    assert_ne!(host, Seen::Unknown, "this host's own /proc must show a single mount on top");
    let dir = fresh("fixtures-off");
    std::fs::write(dir.join("mountinfo"), "21 1 0:20 / /sys rw - sysfs sysfs rw\n").unwrap();
    std::fs::write(dir.join("status"), "Gid:\t1\t1\t1\t1\nGroups:\t\n").unwrap();
    std::fs::write(dir.join("gid_map"), format!("{IDENTITY}\n")).unwrap();
    let exe = built(&dir, "one", &one_program());
    let mut command = Command::new(&exe);
    command.env("LSC_TEST_HIDEPID_DIR", &dir);
    printed(&run(command), &printed_for(host));
}

/// A build without `--test-clock-hook` never reads LSC_TEST_GROUP_GONE:
/// the same program, the same variable, and the member is counted.
#[cfg(target_os = "linux")]
#[test]
fn group_size_hook_is_off_in_a_plain_build() {
    let dir = fresh("unhooked");
    let exe = built(&dir, "unhooked", &(COMMON.to_string() + HIDDEN_PROGRAM));
    let mut command = Command::new(&exe);
    command.arg(&dir).env("LSC_TEST_GROUP_GONE", dir.join("gone"));
    let out = run(command);
    if let Some(h) = counts_refused("group_size_hook_is_off_in_a_plain_build") {
        printed(&out, &format!("seen: {h}\nhidden: {h}\nkilled: {h}\n"));
        return;
    }
    printed(&out, "seen: 1\nhidden: 1\nkilled: 0\n");
}

/// Diagnostic, not a pass/fail bound: a
/// member that forks its successor and exits as fast as it can, counted
/// 300 times; prints how many counts read a false 0. Run by hand with
/// `--ignored` (the PR's author's note records the numbers: one scan
/// against three). Asserts only that the KILL ends the chain.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn group_size_hops_diagnostic() {
    let dir = fresh("hops");
    let hop = dir.join("hop.sh");
    std::fs::write(&hop, "#!/bin/sh\n\"$0\" </dev/null >/dev/null 2>&1 &\nexit 0\n").unwrap();
    std::fs::set_permissions(&hop, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let exe = built(&dir, "hops", &(COMMON.to_string() + HOPPER_PROGRAM));
    let mut command = Command::new(&exe);
    command.arg(&dir);
    // The chain leads a group of its own, which the outer group kill
    // misses; `run_within` ends it, on a timeout too, by its members,
    // which are this process's children. A group id the
    // program printed is never signalled after the program has ended: an
    // exited, reaped leader does not reserve an empty group's id.
    let out = run(command);
    let said = text(&out.stdout);
    let rest = said.split_once('\n').map(|(_, rest)| rest).unwrap_or("");
    let out = Output { stdout: rest.as_bytes().to_vec(), ..out };
    if let Some(h) = counts_refused("group_size_hops_diagnostic") {
        printed(&out, &format!("hops: {h}\nkilled: {h}\n"));
        return;
    }
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let said = text(&out.stdout);
    eprintln!("group_size_hops_diagnostic: {}", said.lines().next().unwrap_or(""));
    assert!(said.ends_with("killed: 0\n"), "standard output: {said}");
}

/// One leader that exits alone, its count printed.
fn one_program() -> String {
    COMMON.to_string()
        + r#"
fn main[proc, log]() -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", "exit 0"], group: true)
  p = started!
  _ <= p.wait()
  size <= p.groupSize()
  _ <= log.out(shown(size))
  null
"#
}

/// Whether `unshare -Urpf` runs here; else says so, and fails under
/// `LSC_REQUIRE_USERNS=1`.
#[cfg(target_os = "linux")]
fn userns_or_skip(test: &str) -> bool {
    let probe = {
        let _spawning = spawn_lock();
        Command::new("unshare").args(["-Urpf", "--mount-proc", "true"]).output()
    };
    let ok = matches!(&probe, Ok(out) if out.status.success());
    if !ok {
        let why = match probe {
            Ok(out) => text(&out.stderr),
            Err(e) => e.to_string(),
        };
        assert!(
            std::env::var_os("LSC_REQUIRE_USERNS").is_none_or(|v| v != "1"),
            "{test}: `unshare -Urpf --mount-proc` can't run here and LSC_REQUIRE_USERNS=1: {why}"
        );
        eprintln!(
            "{test}: skipped: needs user namespaces; PR hosts refuse them (`unshare -Urpf --mount-proc` can't run here, so this test passes untested: {why})"
        );
    }
    ok
}

#[cfg(target_os = "linux")]
#[test]
fn group_size_refuses_another_namespace_s_proc() {
    if !userns_or_skip("group_size_refuses_another_namespace_s_proc") {
        return;
    }
    let dir = fresh("namespace");
    let exe = built(&dir, "one", &one_program());
    // No `--mount-proc`: /proc is still the outer namespace's.
    let mut command = Command::new("unshare");
    command.arg("-Urpf").arg(&exe);
    let out = run(command);
    printed(&out, &format!("{UNSUPPORTED_NAMESPACE}\n"));
}

#[cfg(target_os = "linux")]
#[test]
fn group_size_refuses_a_proc_that_hides_processes() {
    if !userns_or_skip("group_size_refuses_a_proc_that_hides_processes") {
        return;
    }
    let dir = fresh("hidepid");
    let exe = built(&dir, "one", &one_program());
    // The control first: the same namespace with a plain /proc counts.
    let mut plain = Command::new("unshare");
    plain.arg("-Urpf").arg("--mount-proc").arg(&exe);
    printed(&run(plain), "0\n");
    let mut command = Command::new("unshare");
    command.args([
        "-Urpf",
        "--mount-proc",
        "/bin/sh",
        "-c",
        "mount -o remount,hidepid=2 /proc && exec \"$0\"",
    ]);
    command.arg(&exe);
    let out = run(command);
    printed(&out, &format!("{UNSUPPORTED_HIDDEN}\n"));
    // hidepid with `gid=` naming the program's own group (0 inside the
    // namespace, mapped by -r) is still refused: its single-GID map does
    // not satisfy the full-range identity-map requirement.
    let mut member = Command::new("unshare");
    member.args([
        "-Urpf",
        "--mount-proc",
        "/bin/sh",
        "-c",
        "mount -o remount,hidepid=2,gid=0 /proc && exec \"$0\"",
    ]);
    member.arg(&exe);
    printed(&run(member), &format!("{UNSUPPORTED_HIDDEN}\n"));
}

/// `lsc check --dev` of one program, or of it for `target`.
fn check(name: &str, source: &str, target: Option<&str>) -> (bool, String) {
    let dir = fresh(name);
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let out = match target {
        Some(target) => {
            let js = dir.join("main.mjs");
            lsc(&[
                "build",
                "--dev",
                "--target",
                target,
                "--main",
                src.to_str().unwrap(),
                "-o",
                js.to_str().unwrap(),
            ])
        }
        None => lsc(&["check", "--dev", src.to_str().unwrap()]),
    };
    (out.status.success(), text(&out.stderr))
}

#[test]
fn group_size_needs_a_wait_and_no_argument() {
    let unwaited = "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: [], group: true)\n  q = p!\n  n = q.groupSize()\n  null\n";
    let (ok, stderr) = check("unwaited", unwaited, None);
    assert!(!ok, "an unwaited groupSize compiled:\n{stderr}");
    assert!(stderr.contains("`groupSize` waits for I/O; write `x <= q.groupSize(...)`"), "{stderr}");
    let argued = "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: [], group: true)\n  q = p!\n  n <= q.groupSize(1)\n  null\n";
    let (ok, stderr) = check("argued", argued, None);
    assert!(!ok, "groupSize(1) compiled:\n{stderr}");
    assert!(stderr.contains("`groupSize` takes 0 arguments, found 1"), "{stderr}");
    let typed = "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: [], group: true)\n  q = p!\n  n <= q.groupSize()\n  m: int = n!\n  null\n";
    let (ok, stderr) = check("typed", typed, None);
    assert!(ok, "groupSize's int | IoError:\n{stderr}");
}

#[test]
fn group_size_is_native_only() {
    // No `proc.start(..., group:)` here: node refuses that label first.
    let source = "fn f(p: Process) -> int | IoError:\n  n <= p.groupSize()\n  n\nfn main(): pass\n";
    let (ok, stderr) = check("node", source, Some("node"));
    assert!(!ok, "node built groupSize:\n{stderr}");
    assert!(stderr.contains("`p.groupSize` is native only"), "{stderr}");
    assert!(stderr.contains("help: "), "{stderr}");
}

/// Beside the program's own
/// `groupSize` that takes a `Process`, or one it imports, the method call
/// is an error that says to write the plain call, which `lsc fix`
/// writes.
#[test]
fn group_size_beside_your_own_function_says_so() {
    let call = "fn main[proc]() -> null | IoError:\n  s <= proc.start(\"/bin/true\", args: [], group: true)\n  p = s!\n  n <= p.groupSize()\n  null\n";
    let yours = "write `groupSize(p)`; `lsc fix` writes it so";
    let own = format!("fn groupSize(p: Process) -> int:\n  0\n\n{call}");
    let (ok, stderr) = check("own", &own, None);
    assert!(!ok, "p.groupSize() beside an own groupSize compiled:\n{stderr}");
    assert!(stderr.contains("is `Process`'s built-in method `groupSize`"), "{stderr}");
    assert!(stderr.contains(yours), "{stderr}");
    let dir = fresh("imported");
    std::fs::create_dir_all(dir.join("m")).unwrap();
    std::fs::write(dir.join("m").join("m.lsc"), "pub fn groupSize(p: Process) -> int:\n  0\n").unwrap();
    let src = dir.join("main.lsc");
    std::fs::write(&src, format!("import m.{{groupSize}}\n\n{call}")).unwrap();
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "p.groupSize() beside an imported groupSize compiled:\n{stderr}");
    assert!(stderr.contains(yours), "{stderr}");
}

/// `lsc fix`'s
/// `own-group-size` writes `p.groupSize()` beside the program's own or
/// imported `groupSize` of a `Process` as `groupSize(p)`, which keeps
/// calling it, and the program then checks. A `p.groupSize()` with no
/// such function is the built-in method, which the fix leaves.
#[test]
fn lsc_fix_writes_the_plain_call_beside_your_own_group_size() {
    let call = "fn main[proc]() -> null | IoError:\n  s <= proc.start(\"/bin/true\", args: [], group: true)\n  p = s!\n  n <= p.groupSize()\n  m <= (p).groupSize()\n  null\n";
    // The own function returns a plain `int`, so `lsc fix` also writes
    // the wait `<=` as `=` (nothing to wait on).
    let plain = call
        .replace("n <= p.groupSize()", "n = groupSize(p)")
        .replace("m <= (p).groupSize()", "m = groupSize(p)");
    let own_fn = "fn groupSize(p: Process) -> int:\n  0\n\n";
    let cases: [(&str, String, Option<&str>); 2] = [
        ("own", format!("{own_fn}{call}"), None),
        (
            "imported",
            format!("import m.{{groupSize}}\n\n{call}"),
            Some("pub fn groupSize(p: Process) -> int:\n  0\n"),
        ),
    ];
    for (name, source, module) in cases {
        let dir = fresh(&format!("fix-{name}"));
        if let Some(m) = module {
            std::fs::create_dir_all(dir.join("m")).unwrap();
            std::fs::write(dir.join("m").join("m.lsc"), m).unwrap();
        }
        let src = dir.join("main.lsc");
        std::fs::write(&src, &source).unwrap();
        let fix = lsc(&["fix", src.to_str().unwrap()]);
        let said = format!("{}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(fix.status.success(), "{name}: lsc fix failed:\n{said}");
        assert!(said.contains("own-group-size"), "{name}: {said}");
        let fixed = std::fs::read_to_string(&src).unwrap();
        let want = source.replace(call, &plain);
        assert_eq!(fixed, want, "{name}");
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(out.status.success(), "{name}: the fixed program fails its check:\n{}", text(&out.stderr));
    }
    // The receivers nearest the shared helper's aside: one whose parentheses span lines, one with an
    // interpolated string inside. The aside needs a receiver whose last
    // token is an interpolated string, which is a String, never a
    // `Process`, so `lsc fix` writes both plain calls.
    let pick = "fn pick(p: Process, s: str) -> Process: p\n\n";
    let edges: [(&str, &str, &str, &str); 2] = [
        ("split", "", "n <= (p\n  ).groupSize()", "n = groupSize(p)"),
        (
            "interpolated",
            pick,
            "k = 1\n  n <= pick(p, f'${k}').groupSize()",
            "k = 1\n  n = groupSize(pick(p, f'${k}'))",
        ),
    ];
    for (name, extra, before, after) in edges {
        let head = "fn main[proc]() -> null | IoError:\n  s <= proc.start(\"/bin/true\", args: [], group: true)\n  p = s!\n  ";
        let source = [own_fn, extra, head, before, "\n  null\n"].concat();
        let want = [own_fn, extra, head, after, "\n  null\n"].concat();
        let dir = fresh(&["fix-edge-", name].concat());
        let src = dir.join("main.lsc");
        std::fs::write(&src, &source).unwrap();
        let fix = lsc(&["fix", src.to_str().unwrap()]);
        let said = format!("{}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(fix.status.success(), "{name}: lsc fix failed:\n{said}");
        assert!(!said.contains("would write does not read"), "{name}: {said}");
        assert_eq!(std::fs::read_to_string(&src).unwrap(), want, "{name}");
    }
    // No own function: the built-in method, which the fix leaves.
    let dir = fresh("fix-builtin");
    let src = dir.join("main.lsc");
    std::fs::write(&src, call).unwrap();
    let fix = lsc(&["fix", src.to_str().unwrap()]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(&src).unwrap(), call);
}

/// The harness's own deadline: a program that outlives
/// its 2 s limit makes `run_holding`, the body of `run_within`, panic,
/// saying so, only after it has ended the program and what it left in a
/// session of its own; and within 30 s of holding the spawn lock
/// (`ends_a_slow_program_soon`).
#[cfg(target_os = "linux")]
#[test]
fn run_within_ends_what_a_slow_program_left() {
    ends_a_slow_program_soon("slow", Duration::from_secs(2), Duration::from_secs(30));
}

/// `ends_a_slow_program_soon` times the run and its cleanup, not the wait
/// for the spawn lock. Under `cargo test`, whose tests share one process,
/// another test can hold the lock for a minute or more while it builds
/// lsc2's stage 2 (`SPAWN`): beside the count tests on a PR host a timer
/// started before the lock read 65 and 76 s, past the 30 s bound, though
/// the cleanup itself took milliseconds. Here a thread holds the lock for
/// 5 s first, as such a test would; the run's limit is 1 s and the bound
/// 4 s, so a timer that counts the wait fails at about 6 s. The 1 s gives
/// `sh` time to write the member's pid file before the kill even on a
/// loaded host, where 0.2 s might not.
#[cfg(target_os = "linux")]
#[test]
fn run_within_bound_leaves_out_the_spawn_lock_wait() {
    let (taken, has_it) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        let _spawning = spawn_lock();
        taken.send(()).unwrap();
        std::thread::sleep(Duration::from_secs(5));
    });
    has_it.recv().unwrap();
    ends_a_slow_program_soon("slow-held", Duration::from_secs(1), Duration::from_secs(4));
    holder.join().unwrap();
}

/// Runs a program that outlives `limit` and leaves a member in a session
/// of its own: `run_holding` panics, saying so, within `bound` of holding
/// the spawn lock, and the member has ended.
#[cfg(target_os = "linux")]
fn ends_a_slow_program_soon(name: &str, limit: Duration, bound: Duration) {
    let dir = fresh(name);
    let pidfile = dir.join("member");
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "setsid sleep 300 </dev/null >/dev/null 2>&1 & echo $! > \"$0\"; exec sleep 300"]);
    command.arg(&pidfile);
    let spawning = spawn_lock();
    let started = Instant::now();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_holding(spawning, command, limit);
    }));
    let elapsed = started.elapsed();
    let Err(payload) = caught else { panic!("a 300 s program finished within {limit:?}") };
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default();
    assert!(message.contains(&format!("took longer than {} ms", limit.as_millis())), "{message}");
    assert!(elapsed < bound, "the run and its cleanup took {elapsed:?}");
    let member: c_int = std::fs::read_to_string(&pidfile).unwrap().trim().parse().unwrap();
    let stat = std::fs::read_to_string(format!("/proc/{member}/stat")).unwrap_or_default();
    assert!(!stat.contains("(sleep)"), "the session's sleep {member} lives on: {stat}");
}

#[test]
fn group_size_builds_for_macos() {
    let dir = fresh("macos");
    let src = dir.join("sizes.lsc");
    std::fs::write(&src, sizes_program()).unwrap();
    let exe = dir.join("sizes");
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
