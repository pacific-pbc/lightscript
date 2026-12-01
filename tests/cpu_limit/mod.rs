//! A time limit on a test's child process that a loaded box does not trip
//! A limit by the clock failed under load: a 2.3 s
//! `lsc build` passed 20 s in a full `CI=1` run at load 33-71 on a build host.
//! The tests that run beside a child slow it down by the clock, but they
//! do not count against its own CPU time. So the limit is on CPU time,
//! user plus system, of the child and of the children it reaped (clang,
//! for `lsc build`). A child that hangs blocked uses no CPU time, so a
//! clock limit of `WALL_FACTOR` times the CPU limit, at most `WALL_MAX`,
//! stays as a backstop.
//!
//! The backstop's clock runs slow on a box with more runnable threads than
//! cores (`Backstop`): at load 190 on a 64-core host, with 16 test suites
//! at once (Nov 2), a thread gets a third of a core, and the shared lsc
//! build (157 s by the clock and 333 s of CPU on a quiet build host, Nov 3) went
//! past a plain 600 s clock at load 85 and over. A second counts as the
//! share of a core that each runnable thread gets, cores / load, at most
//! 1: on a box with no more load than cores a second is a second, so a
//! hang that blocks still stops at the same clock limit there, and on a
//! loaded box it stops when the limit's worth of a quiet box's time has
//! passed. tests/m26.rs reads a child's CPU time with wait4 in the same
//! way.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::os::raw::c_long;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};

/// How many times its CPU limit a child may take by the clock before it is
/// killed: a loaded box gives a child less of a CPU, and a hung one uses
/// none.
pub const WALL_FACTOR: u32 = 10;

/// The most a child may take by the clock, whatever its CPU limit: a child
/// that blocks with no CPU must not hold a test for `WALL_FACTOR` times a
/// long limit (300 s of CPU would give 50 minutes).
pub const WALL_MAX: Duration = Duration::from_secs(600);

/// The clock limit for a CPU limit of `limit`: `WALL_FACTOR` times it, and
/// at most `WALL_MAX`, in a quiet box's seconds (`Backstop`).
pub fn wall_limit(limit: Duration) -> Duration {
    (limit * WALL_FACTOR).min(WALL_MAX)
}

/// How many times the CPU time a child takes alone a test's CPU limit
/// allows it, so that the limit holds on a loaded CI host with two threads
/// per core. There a child takes several times the CPU it takes alone: two
/// hyperthreads that share a core each count a whole second, and builds on
/// many cores at once share the cache and memory. Spinning is not it:
/// on a CI host (Xeon 8375C, 32 cores, 64 threads, main da872373, Nov 12
/// 2026), 32 builds of agent-tool programs at once (2 workers each, 24.2 s of CPU
/// alone) took 50.5 s each on 32 cores, 68.7 s on 16 cores' 32 threads
/// and 35.6 s squeezed onto 8 cores, and perf found no samples in
/// runtime/heap.lsc's `spinLock`. In a CI run on a CI host (16
/// cores, 32 threads, 32 test threads) on Nov 11 2026, compiler_lsc_gaps'
/// builds of the
/// agent-tool programs took 3.6 times their time alone and more, and compiler_lsc_check_jobs' checks of them at 16 jobs 4.7 times
/// and more. Most were stopped at their limits, so how much more
/// is not measured. 6 leaves room past the builds', and check_jobs'
/// `CHECK_LIMIT` keeps more than 6 times. Each suite measures its own time
/// alone, cold, and holds its limit at or above this many times it, in a
/// test: compiler_lsc_gaps' `QUIET_LARGEST` and
/// compiler_lsc_check_jobs' `QUIET_LARGEST_CHECK`. Measure with an empty
/// cache at an absolute path, or none: lsc ignores a relative
/// `XDG_CACHE_HOME` (compiler/lsc/cache.lsc, `cacheHomeDir`), and a warm
/// cache moves the time.
pub const LOADED_SMT_FACTOR: u32 = 6;

/// How often `Backstop` reads the load (`share`).
const LOAD_EVERY: Duration = Duration::from_secs(1);

/// How often `timed`'s clock reads the load: its children run for a few
/// seconds, and the load can change within one.
const TIMED_LOAD_EVERY: Duration = Duration::from_millis(10);

/// A clock limit whose seconds stretch with the box's load: each stretch
/// of clock time counts as that time times `share()`, the part of a core
/// that a runnable thread gets. `passed` says when the counted time is
/// over the limit.
pub struct Backstop {
    limit: Duration,
    counted: Duration,
    started: Instant,
    last: Instant,
    share: f64,
    every: Duration,
    sampled: Instant,
    highest_load: f64,
    /// The load read last, and each stretch of clock time times the load
    /// read then, summed: `mean_load_per_core`.
    load: f64,
    load_seconds: f64,
    reading: Reading,
}

/// Which load a `Backstop` divides the cores by (`share`).
#[derive(Clone, Copy)]
enum Reading {
    /// The larger of the 1 minute average and the runnable threads: a
    /// hang's backstop, which must not stop a child early on a box whose
    /// load rose with the test.
    Larger,
    /// The runnable threads alone, where Linux gives them, else the
    /// average: a bound on how fast a child ran (`timed`), which the
    /// average would loosen for a minute after a spike. On a build host just after
    /// a burn (runnable 3-5, average 87-94), the larger reading counted a
    /// 3 s sleep as 2.16 s (test-reliability review).
    Now,
}

impl Backstop {
    pub fn new(limit: Duration) -> Self {
        Backstop::reading_every(limit, LOAD_EVERY)
    }

    /// A `Backstop` that reads the load each `every`.
    pub fn reading_every(limit: Duration, every: Duration) -> Self {
        Backstop::reading(limit, every, Reading::Larger)
    }

    fn reading(limit: Duration, every: Duration, reading: Reading) -> Self {
        let now = Instant::now();
        let (share, load) = share(reading);
        Backstop {
            limit,
            counted: Duration::ZERO,
            started: now,
            last: now,
            share,
            every,
            sampled: now,
            highest_load: load,
            load,
            load_seconds: 0.0,
            reading,
        }
    }

    /// Counts the time since the last call, at the share read at most
    /// one `every` ago, and says whether the limit has passed.
    pub fn passed(&mut self) -> bool {
        let now = Instant::now();
        self.counted += (now - self.last).mul_f64(self.share);
        self.load_seconds += (now - self.last).as_secs_f64() * self.load;
        self.last = now;
        if now - self.sampled >= self.every {
            let (share, load) = share(self.reading);
            self.share = share;
            self.sampled = now;
            self.highest_load = self.highest_load.max(load);
            self.load = load;
        }
        self.counted > self.limit
    }

    /// The box's mean load per online core from the backstop's start to
    /// its last `passed`, by the clock, as it read the load (each reading
    /// standing until the next, as for `counted`); the load it read at its
    /// start before any time has passed. Below one runnable thread per
    /// core too, where the share is 1: tests/compiler_lsc_n7.rs stretches
    /// its CPU limit by it.
    pub fn mean_load_per_core(&self) -> f64 {
        let seconds = (self.last - self.started).as_secs_f64();
        let load = if seconds > 0.0 { self.load_seconds / seconds } else { self.load };
        load / cores() as f64
    }

    /// The time counted so far: each stretch of clock time times the
    /// share of a core a thread had then, about what a quiet box takes.
    pub fn counted(&self) -> Duration {
        self.counted
    }

    /// Why the backstop stopped a child: the limit, the clock time, and
    /// the highest load it read.
    pub fn report(&self) -> String {
        format!(
            "{CLOCK_REPORT}{:?} by the clock ({:.0} s by the clock, at a load of up to {:.0} on {} cores)",
            self.limit,
            self.started.elapsed().as_secs_f64(),
            self.highest_load,
            cores()
        )
    }
}

/// The cores the box has online, which the load is a count over: the
/// load average and /proc/loadavg count the whole box's threads, not those
/// of the CPUs that affinity or a cgroup leaves this process, which
/// `available_parallelism` counts (test-reliability review).
fn cores() -> usize {
    // SAFETY: sysconf(3) takes a name and reads no memory of ours.
    let online = unsafe { sysconf(SC_NPROCESSORS_ONLN) };
    if online > 0 {
        online as usize
    } else {
        std::thread::available_parallelism().map_or(1, |count| count.get())
    }
}

/// sysconf's name for the online processors.
#[cfg(target_os = "linux")]
const SC_NPROCESSORS_ONLN: i32 = 84;
#[cfg(target_os = "macos")]
const SC_NPROCESSORS_ONLN: i32 = 58;

/// The part of a core that each runnable thread gets now: cores / load, at
/// most 1; and the load. For `Reading::Larger`, the load is the larger of
/// the 1 minute load average and, on Linux, the threads runnable at this
/// moment: the average lags a change by about a minute, and a load that
/// rose with the test (Nov 3: from 25 to 180 within m14's first run on
/// a build host) would otherwise count a loaded second as a quiet one. For
/// `Reading::Now`, it is the runnable threads, and the average only where
/// they cannot be read (macOS). 1 when neither can be read.
fn share(reading: Reading) -> (f64, f64) {
    let mut loads = [0f64; 3];
    // SAFETY: getloadavg(3) writes at most `nelem` doubles into `loads`.
    let average = if unsafe { getloadavg(loads.as_mut_ptr(), 1) } < 1 { 0.0 } else { loads[0] };
    let load = match (reading, runnable()) {
        (Reading::Larger, now) => average.max(now.unwrap_or(0.0)),
        (Reading::Now, Some(now)) => now,
        (Reading::Now, None) => average,
    };
    let cores = cores() as f64;
    (if load > cores { cores / load } else { 1.0 }, load)
}

/// How many times as many runnable threads as cores the box has now, at
/// least 1: 1 / `share`.
pub fn load_factor() -> f64 {
    1.0 / share(Reading::Larger).0
}

/// The threads runnable at this moment, this one among them: Linux's
/// /proc/loadavg has them as "runnable/all" in its fourth field.
fn runnable() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/loadavg").ok()?;
    text.split_whitespace().nth(3)?.split('/').next()?.parse().ok()
}

/// Runs `command` to its end with its stdout and stderr piped, and returns
/// its output and the time it took by a `Backstop`'s clock, about what it
/// takes on a quiet box. A test of how fast a program runs bounds that:
/// the clock alone runs slow on a loaded box (tests/m14.rs's 4 s fan-in
/// took 4.6 s at load 110 on a build host, Nov 2), and the CPU time of a program
/// whose threads wake each other counts each core it ran on. The child's
/// own runnable threads count in the load too, so a child with more of
/// them than the box has cores counts a little less than the clock even on
/// a quiet box. Its clock reads the runnable threads alone (`Reading::Now`),
/// so a load spike that has ended does not loosen the bound.
pub fn timed(command: &mut Command) -> (Output, Duration) {
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let stdout = drain(Box::new(child.stdout.take().unwrap()));
    let stderr = drain(Box::new(child.stderr.take().unwrap()));
    let mut clock = Backstop::reading(Duration::MAX, TIMED_LOAD_EVERY, Reading::Now);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        clock.passed();
        std::thread::sleep(Duration::from_millis(1));
    };
    clock.passed();
    let output = Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() };
    check_fault(command.get_program(), &output);
    (output, clock.counted())
}

/// Reads all of `pipe` on a thread of its own: a child that writes more
/// than a pipe holds would otherwise block, and look like a hang.
fn drain(mut pipe: Box<dyn std::io::Read + Send>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes).ok();
        bytes
    })
}

/// Runs `command` with its stdout and stderr piped and returns its output,
/// killing it once a `Backstop` of `limit` has passed (a child that waits
/// forever fails its test rather than hanging it), with the backstop's
/// report on standard error. Both pipes are read from the start, each on a
/// thread of its own (`drain`), not after the child ends: a child that
/// writes more than a pipe holds blocks until someone reads it. A pipe
/// holds 64 KiB on a quiet Linux box but only 8 KiB (two pages) once the
/// user's pipes pass `fs.pipe-user-pages-soft`, as a loaded CI host's do:
/// tests/web.rs's `a_reply_only_route_writes_no_decoder`, waiting for its
/// child before reading, had its `lsc expand` (over 8 KiB of output, 1.5 s
/// of CPU) block on exactly 8,192 bytes until this backstop killed it at
/// 172 and 182 s by the clock on Nov 30, 2026, and passed alone in 0.9 s.
/// It checks the child for a fault signal, as `timed` does.
pub fn backstopped(command: &mut Command, limit: Duration) -> Output {
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let stdout = drain(Box::new(child.stdout.take().unwrap()));
    let stderr = drain(Box::new(child.stderr.take().unwrap()));
    let mut backstop = Backstop::new(limit);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if backstop.passed() {
            child.kill().unwrap();
            let program = std::path::Path::new(command.get_program()).file_name().unwrap_or_default();
            let arguments: Vec<&OsStr> = command.get_args().collect();
            eprintln!("{} {arguments:?} {}", program.to_string_lossy(), backstop.report());
            break child.wait().unwrap();
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let output = Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() };
    check_fault(command.get_program(), &output);
    output
}

/// Runs `command` with its stdout and stderr piped, and returns its output.
/// It fails if the command takes more than `limit` of CPU time, or more than
/// `wall_limit(limit)` by a `Backstop`'s clock. The kernel kills a child
/// that spins one second past `limit` (`RLIMIT_CPU`), so a spinning hang
/// fails as soon as it did with a clock limit on an idle box. Each
/// grandchild gets the same limit of its own; the check after the child
/// ends counts them together. On Linux the child also ends with the test
/// process that started it (`die_with_parent`).
pub fn run(command: &mut Command, limit: Duration) -> Result<Output, String> {
    run_timed(command, limit).map(|(output, _)| output)
}

/// The start of `Backstop::report`: the child passed its clock limit.
const CLOCK_REPORT: &str = "took longer than ";

/// What `run`'s error says after the CPU time, when the child and the
/// children it reaped took more than its CPU limit.
const CPU_REPORT: &str = " of CPU time, over ";

/// SIGXCPU, which the kernel sends a child at its `RLIMIT_CPU`, on Linux
/// and macOS.
const SIGXCPU: i32 = 24;

/// Whether `run`'s `result` is a child it stopped for time: at its clock
/// limit (`Backstop::report`), at its CPU limit by the kernel (SIGXCPU),
/// or over its CPU limit by the count after it ended. A loaded box
/// stretches all three: the backstop's clock reads the load once a
/// second, and hyperthreads that share a core each take more CPU time.
/// tests/support/shared_build.rs builds once more after one: on Nov 8
/// 2026 one lsc build passed its clock limit at a load of up to 135 on
/// a 48-core host (998 s by the clock), and 557 tests of its suite
/// failed with its report.
/// A child that a fault signal killed, whose error starts with
/// `FAULT_MARKER`, is no time-out, whatever CPU time it took.
pub fn ran_out_of_time(result: &Result<Output, String>) -> bool {
    match result {
        Err(error) if error.starts_with(FAULT_MARKER) => false,
        Err(error) => error.starts_with(CLOCK_REPORT) || error.contains(CPU_REPORT),
        Ok(output) => output.status.signal() == Some(SIGXCPU),
    }
}

/// `run`, which also returns the CPU time, user plus system, that the
/// child and the children it reaped took: a measure that the tests running
/// beside it do not change, where the clock is (tests/l8_tls_roots.rs's
/// `pem_lines_in_time_in_proportion` took 21 times as long by the clock
/// for 8 times the bytes at load 100 on the Mac, Nov 5, and 7 times as
/// long by CPU time).
pub fn run_timed(command: &mut Command, limit: Duration) -> Result<(Output, Duration), String> {
    run_limited(command, limit, false, true, None)
}

/// `run`, for a caller that must write what happened down first, as
/// tests/support/shared_build.rs writes its report for the processes
/// waiting on its build. This variant does not immediately panic on a
/// fault: a reaped fault within the CPU limit returns Output, while one
/// over the limit returns an error beginning with FAULT_MARKER. Reporting
/// callers must preserve the marker at the start of a line.
pub fn run_keeping_faults(command: &mut Command, limit: Duration) -> Result<Output, String> {
    run_limited(command, limit, false, false, None).map(|(output, _)| output)
}

/// `run`, which on Linux also kills what the child leaves behind: the
/// child starts in a process group of its own (`setpgid`), which the
/// children it starts join, and when it ends, or passes its clock limit,
/// the whole group gets SIGKILL before the child is reaped.
/// `die_with_parent` reaches the child alone, as a fork clears it, and so
/// does `run`'s kill. Arm64 programs that compiler_lsc_compare ran
/// through QEMU forked children that deadlocked with every signal but
/// SIGKILL blocked, and those outlived the child that `run` killed at its
/// limit by hours (6.5 h, 6 h and 49 min on a build host on Nov 7). The
/// group's id is the child's process id, which the kernel gives no other
/// process while the child is unreaped, so the kill reaches no one else's
/// group. A process that moves to a group or session of its own is out of
/// its reach. So is the group of a test process that is itself stopped,
/// by nextest, a terminal's Ctrl-C or `timeout`: a signal to the test's
/// own group misses the child's, and `die_with_parent` takes the child
/// alone; a sweep by session, as our CI's, still reaches it. Elsewhere it
/// is `run`: macOS has no `PR_SET_PDEATHSIG` either
/// (tests/cpu_limit_orphans.rs).
pub fn run_group(command: &mut Command, limit: Duration) -> Result<Output, String> {
    run_limited(command, limit, cfg!(target_os = "linux"), true, None).map(|(output, _)| output)
}

/// `run_group`, which also gives what the child left running: each process
/// other than the child that is still running in the child's group
/// `LEFTOVER_SETTLE` after the child ended, just before the group's kill,
/// as its pid and its name in /proc. compiler_lsc_compare's arm64 failed
/// starts check that none is left. It fails when /proc cannot show
/// the group. Elsewhere than Linux it is `run`, and the list is empty.
pub fn run_group_leftovers(command: &mut Command, limit: Duration) -> Result<(Output, Vec<String>), String> {
    let mut left = Ok(Vec::new());
    let output = run_limited(command, limit, cfg!(target_os = "linux"), true, Some(&mut left))?.0;
    Ok((output, left?))
}

/// How long `run_group_leftovers` lets the processes in the child's group
/// end after the child did: under QEMU's user mode a start's child is a
/// plain fork that the program does not wait for, so it may still be on
/// its way out when the program ends. What was stranded stays for good.
const LEFTOVER_SETTLE: Duration = Duration::from_secs(2);

/// `run_timed`, and with `group` `run_group`; with `faults`, a child killed
/// by a fault signal fails the test (`check_fault`), else it is returned
/// (`run_keeping_faults`). With `left`, a group's members other than the
/// child once they settle (`settled_members`), or why /proc could not show
/// them, go into it.
fn run_limited(
    command: &mut Command,
    limit: Duration,
    group: bool,
    faults: bool,
    mut left: Option<&mut Result<Vec<String>, String>>,
) -> Result<(Output, Duration), String> {
    let seconds = limit.as_secs() + 1;
    let parent = std::process::id() as i32;
    // SAFETY: setrlimit(2) reads only `cpu`, on the child's own stack, and
    // is one system call whose libc wrapper takes no lock and allocates
    // nothing, so it is safe between fork and exec, though POSIX's
    // async-signal-safe list does not name it; `die_with_parent` makes
    // only prctl(2), likewise one system call that POSIX's list does not
    // name, and getppid(2), which is async-signal-safe.
    unsafe {
        command.pre_exec(move || {
            let cpu = Rlimit { cur: seconds, max: seconds };
            if setrlimit(RLIMIT_CPU, &cpu) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            die_with_parent(parent)
        });
    }
    if group {
        command.process_group(0);
    }
    let mut child =
        command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|error| error.to_string())?;
    let stdout = drain(Box::new(child.stdout.take().unwrap()));
    let stderr = drain(Box::new(child.stderr.take().unwrap()));
    let mut backstop = Backstop::new(wall_limit(limit));
    let pid = child.id() as i32;
    let mut status = 0;
    let mut usage = ResourceUsage::default();
    // What the child and its children were doing as their CPU time passed
    // each of `SNAPSHOTS_AT` of the limit (`threads_snapshot`), for the
    // report, and the polls since the last tree read (`TREE_EVERY_POLLS`).
    let mut snapshots: Vec<(f64, String)> = Vec::new();
    let mut polls: u32 = 0;
    loop {
        if group {
            // The child ends, but stays unreaped until its group is killed:
            // a reaped child's id could go to another process's group.
            match exited(pid) {
                Ok(false) => {}
                Ok(true) => {
                    if let Some(left) = left.as_deref_mut() {
                        *left = settled_members(pid);
                    }
                    kill_group(pid);
                    reap(pid, &mut status, &mut usage)?;
                    break;
                }
                // ECHILD says something else reaped the child, so its id
                // may be another process's by now: no kill. Any other
                // error leaves the child ours and unreaped.
                Err(error) if error.raw_os_error() == Some(ECHILD) => {
                    return Err(format!("waitid failed: {error}"));
                }
                Err(error) => {
                    kill_group(pid);
                    child.kill().ok();
                    reap(pid, &mut status, &mut usage).ok();
                    return Err(format!("waitid failed: {error}"));
                }
            }
        } else {
            // SAFETY: the pointers are aligned, initialized, and valid for
            // the entire call.
            let reaped = unsafe { wait4(pid, &mut status, WNOHANG, &mut usage) };
            if reaped == pid {
                break;
            }
            if reaped != 0 {
                return Err(format!("wait4 failed: {}", std::io::Error::last_os_error()));
            }
        }
        if backstop.passed() {
            if group {
                kill_group(pid);
            }
            // The child too, by its id, in case it left its group.
            child.kill().ok();
            // SAFETY: as above.
            unsafe { wait4(pid, &mut status, 0, &mut usage) };
            return Err(backstop.report());
        }
        polls += 1;
        if polls >= TREE_EVERY_POLLS && snapshots.len() < SNAPSHOTS_AT.len() {
            polls = 0;
            let at = SNAPSHOTS_AT[snapshots.len()];
            if tree_cpu(pid) >= limit.mul_f64(at) {
                snapshots.push((at, threads_snapshot(pid)));
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let time = seconds_of(&usage.user) + seconds_of(&usage.system);
    let output = Output {
        status: ExitStatus::from_raw(status),
        stdout: stdout.join().unwrap(),
        stderr: stderr.join().unwrap(),
    };
    if faults {
        check_fault(command.get_program(), &output);
    }
    if time > limit {
        // A child that a fault signal killed after its CPU limit passed,
        // and before the kernel's SIGXCPU, crashed: under `faults` it
        // failed the test above; otherwise (`run_keeping_faults`) its
        // fault leads the error, so it is never taken for a time-out
        // (`ran_out_of_time`).
        let fault = fault_line(command.get_program(), &output.status).map(|line| format!("{line}\n"));
        return Err(format!(
            "{}took {time:?}{CPU_REPORT}{limit:?} ({}): {}",
            fault.unwrap_or_default(),
            over_limit_detail(&usage, &snapshots),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok((output, time))
}

/// What `run`'s error adds after the CPU limit: the user and system time
/// apart, on Linux the host's load and pressure as the child ended
/// (`host_pressure`), and, where `run` took them, what the child and its
/// children were doing at `SNAPSHOTS_AT` of the limit (`threads_snapshot`).
/// A child over its limit by system time on a quiet host spun in the
/// kernel; by user time, in its own code. tests/golden_node.rs's
/// `lsc_run_ends_a_killed_program_the_same_way_on_both_targets` took
/// about 2 s of user time and 20 s of system time on our CI's 256-core
/// hosts on Nov 24 2026, at no memory pressure, and nothing in its log
/// said where.
fn over_limit_detail(usage: &ResourceUsage, snapshots: &[(f64, String)]) -> String {
    let user = seconds_of(&usage.user);
    let system = seconds_of(&usage.system);
    let host = host_pressure();
    let mut out = format!("user {user:.1?}, system {system:.1?}");
    if !host.is_empty() {
        out.push_str("; ");
        out.push_str(&host);
    }
    for (at, snapshot) in snapshots.iter().filter(|(_, s)| !s.is_empty()) {
        out.push_str(&format!("; at {:.0}% of the limit: {snapshot}", at * 100.0));
    }
    out
}

/// The shares of its CPU limit at which `run` reads what the child and its
/// children were doing (`threads_snapshot`), each once: late enough that
/// only a run near its limit takes them, and two, so that a child whose
/// many threads burn the rest of the limit within one tree read still has
/// the first.
const SNAPSHOTS_AT: [f64; 2] = [0.5, 0.8];

/// How often, in polls of 10 ms, `run` reads the whole tree's CPU time
/// (`tree_cpu`), which lists each process's threads: every 100 ms, so a
/// child with hundreds of threads costs the test little.
const TREE_EVERY_POLLS: u32 = 10;

/// The most processes `descendants` lists, to bound each tree read, and
/// the most processes and thread groups per process that
/// `threads_snapshot` names, so the report stays a line.
const TREE_PROCESSES: usize = 64;
const SNAPSHOT_PROCESSES: usize = 8;
const SNAPSHOT_GROUPS: usize = 4;

/// The CPU time, user and system, of `pid` and each descendant still
/// running, with the children each of them has reaped (cutime, cstime),
/// from /proc (Linux): about the time the count after the child ends holds
/// against the limit. Zero where /proc doesn't read.
fn tree_cpu(pid: i32) -> Duration {
    let (procs, _) = descendants(pid);
    let ticks: u64 = procs.iter().map(|p| process_ticks(*p)).sum();
    Duration::from_millis(ticks * 1000 / clock_ticks())
}

/// `pid` and its descendants, breadth first, from each task's `children`
/// (Linux): at most `TREE_PROCESSES`, to bound each poll's reads, and how
/// many beyond that were left out of `tree_cpu` and the snapshot.
fn descendants(pid: i32) -> (Vec<i32>, usize) {
    let mut out = vec![pid];
    let mut left_out = 0;
    let mut at = 0;
    while at < out.len() {
        let p = out[at];
        at += 1;
        let Ok(tasks) = std::fs::read_dir(format!("/proc/{p}/task")) else { continue };
        for task in tasks.flatten() {
            let Ok(text) = std::fs::read_to_string(task.path().join("children")) else { continue };
            for child in text.split_whitespace().filter_map(|w| w.parse::<i32>().ok()) {
                if out.len() < TREE_PROCESSES {
                    out.push(child);
                } else {
                    left_out += 1;
                }
            }
        }
    }
    (out, left_out)
}

/// /proc/<pid>/stat's fields after the command name: `(comm)` may hold
/// spaces, so the fields start after its last `)`.
fn stat_fields(path: &str) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(path).ok()?;
    let at = text.rfind(')')?;
    Some(text[at + 1..].split_whitespace().map(str::to_string).collect())
}

/// The number at index `i` of `stat_fields`, 0 where it doesn't read.
fn field(f: &[String], i: usize) -> u64 {
    f.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0)
}

/// A process's user and system clock ticks with its reaped children's
/// (stat fields 14 to 17).
fn process_ticks(pid: i32) -> u64 {
    let Some(f) = stat_fields(&format!("/proc/{pid}/stat")) else { return 0 };
    field(&f, 11) + field(&f, 12) + field(&f, 13) + field(&f, 14)
}

/// The clock ticks a second (`_SC_CLK_TCK`), 100 where sysconf fails.
fn clock_ticks() -> u64 {
    // SAFETY: sysconf(3) takes a name and reads no memory of ours.
    let ticks = unsafe { sysconf(SC_CLK_TCK) };
    if ticks > 0 { ticks as u64 } else { 100 }
}

/// sysconf's name for the clock ticks a second.
#[cfg(target_os = "linux")]
const SC_CLK_TCK: i32 = 2;
#[cfg(target_os = "macos")]
const SC_CLK_TCK: i32 = 3;

/// A /proc/<pid>/status line's number, as `voluntary_ctxt_switches`.
fn status_number(pid: i32, key: &str) -> u64 {
    let text = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    text.lines()
        .find_map(|l| l.strip_prefix(key).and_then(|r| r.trim_start_matches(':').trim().parse().ok()))
        .unwrap_or(0)
}

/// What `pid` and its descendants were doing, from /proc (Linux). Each
/// process is `<pid> (<comm>) user U s, system S s, minor faults F,
/// switches V/N` (voluntary, involuntary), then its threads grouped by
/// thread name, state, system call and kernel wait (wchan), with how many
/// and their user and system time, only the busiest `SNAPSHOT_GROUPS`.
/// A thread blocked in a system call shows its number; one on the CPU
/// reads `running`, in a system call or not, as the kernel gives no call
/// for a running task. So a child spinning in the kernel
/// shows as system time on running threads, and the faults and switches
/// tell a fault or yield storm from a busy loop. "" where /proc doesn't
/// read (macOS).
fn threads_snapshot(pid: i32) -> String {
    let tck = clock_ticks() as f64;
    let (all, left_out) = descendants(pid);
    let mut procs = Vec::new();
    for p in all.iter().copied().take(SNAPSHOT_PROCESSES) {
        let comm = std::fs::read_to_string(format!("/proc/{p}/comm")).unwrap_or_default();
        let Some(f) = stat_fields(&format!("/proc/{p}/stat")) else { continue };
        let mut groups: Vec<(String, usize, u64, u64)> = Vec::new();
        if let Ok(tasks) = std::fs::read_dir(format!("/proc/{p}/task")) {
            for task in tasks.flatten() {
                let dir = task.path();
                let Some(tf) = stat_fields(&dir.join("stat").to_string_lossy()) else { continue };
                let name = std::fs::read_to_string(dir.join("comm")).unwrap_or_default();
                let state = tf.first().cloned().unwrap_or_default();
                let call = std::fs::read_to_string(dir.join("syscall")).unwrap_or_default();
                let call = call.split_whitespace().next().unwrap_or("?").to_string();
                let wchan = std::fs::read_to_string(dir.join("wchan")).unwrap_or_default();
                let wchan = if wchan.is_empty() || wchan == "0" { "-".to_string() } else { wchan };
                let key = format!("{} {state} syscall {call} wchan {wchan}", name.trim());
                let (user, system) = (field(&tf, 11), field(&tf, 12));
                match groups.iter_mut().find(|g| g.0 == key) {
                    Some(g) => {
                        g.1 += 1;
                        g.2 += user;
                        g.3 += system;
                    }
                    None => groups.push((key, 1, user, system)),
                }
            }
        }
        let shown = groups.len().min(SNAPSHOT_GROUPS);
        groups.sort_by_key(|g| std::cmp::Reverse(g.2 + g.3));
        let mut parts: Vec<String> = groups
            .iter()
            .take(SNAPSHOT_GROUPS)
            .map(|(key, count, user, system)| {
                format!("{count}x {key} {:.1}/{:.1}s", *user as f64 / tck, *system as f64 / tck)
            })
            .collect();
        if groups.len() > shown {
            parts.push(format!("{} more groups", groups.len() - shown));
        }
        procs.push(format!(
            "{p} ({}) user {:.1}s, system {:.1}s, minor faults {}, switches {}/{}: {}",
            comm.trim(),
            field(&f, 11) as f64 / tck,
            field(&f, 12) as f64 / tck,
            field(&f, 7),
            status_number(p, "voluntary_ctxt_switches"),
            status_number(p, "nonvoluntary_ctxt_switches"),
            parts.join(", ")
        ));
    }
    let more = all.len().saturating_sub(SNAPSHOT_PROCESSES) + left_out;
    if more > 0 {
        procs.push(format!("{more} more processes"));
    }
    procs.join(" | ")
}

/// The host's 1-minute load and online core count (`cores`), and the `avg10` of each line of
/// /proc/pressure's `memory`, `cpu` and `io` (Linux PSI): "" where none of
/// them reads, as on macOS or a kernel without PSI.
fn host_pressure() -> String {
    let mut parts = Vec::new();
    let load = std::fs::read_to_string("/proc/loadavg").ok();
    if let Some(one) = load.as_deref().and_then(|text| text.split_whitespace().next()) {
        // The whole box's cores, as the load counts (`cores`), as
        // `Backstop::report` says.
        parts.push(format!("load {one} on {} cores", cores()));
    }
    for kind in ["memory", "cpu", "io"] {
        let Ok(text) = std::fs::read_to_string(format!("/proc/pressure/{kind}")) else { continue };
        let mut lines = Vec::new();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(which) = words.next() else { continue };
            if let Some(avg) = words.find_map(|w| w.strip_prefix("avg10=")) {
                lines.push(format!("{which} {avg}"));
            }
        }
        if !lines.is_empty() {
            parts.push(format!("{kind} pressure {}", lines.join(", ")));
        }
    }
    parts.join("; ")
}

/// What a test's panic says, at the start of a line, when a child it ran
/// was killed by a fault signal. Our CI reads it
/// (the CI service's `crashMarker`): a crash is never a flake,
/// so the run fails whatever the test's rerun alone says.
pub const FAULT_MARKER: &str = "crashed by a fault signal:";

/// The fault signals by number on this platform: a child killed by one of
/// them crashed. Any other signal is no crash: SIGKILL from a budget or a
/// test's own time limit, SIGXCPU at `RLIMIT_CPU`, and the TERM, INT and
/// HUP that tests/cleanups.rs sends on purpose. Three test files run a
/// child that dies by a fault signal on purpose, through
/// `run_keeping_faults`: tests/compiler_lsc_signal_stacks.rs's control,
/// whose program's signal frames land on its stack segments without
/// SA_ONSTACK; tests/runtime_read_bytes_limit.rs's crash children; and
/// tests/shared_build_tries.rs's `spinfault` build.
#[cfg(not(target_os = "macos"))]
const FAULT_SIGNALS: [(i32, &str); 6] =
    [(4, "SIGILL"), (5, "SIGTRAP"), (6, "SIGABRT"), (7, "SIGBUS"), (8, "SIGFPE"), (11, "SIGSEGV")];

/// macOS numbers SIGBUS 10.
#[cfg(target_os = "macos")]
const FAULT_SIGNALS: [(i32, &str); 6] =
    [(4, "SIGILL"), (5, "SIGTRAP"), (6, "SIGABRT"), (10, "SIGBUS"), (8, "SIGFPE"), (11, "SIGSEGV")];

/// The name of the fault signal that killed a child that ended with
/// `status`, or None when none did.
pub fn fault_signal(status: &ExitStatus) -> Option<&'static str> {
    let signal = status.signal()?;
    FAULT_SIGNALS.iter().find(|(number, _)| *number == signal).map(|(_, name)| *name)
}

/// Fails the test when a fault signal killed `program`, whose run gave
/// `output`: its panic starts a line with `FAULT_MARKER`, and holds the
/// child's output. `run`, `run_timed`, `run_group`, `timed` and
/// `CheckedOutput::checked_output` call it on every child they run;
/// `CheckedStatus::checked_status` calls `check_fault_status`.
pub fn check_fault(program: &OsStr, output: &Output) {
    if let Some(line) = fault_line(program, &output.status) {
        panic!(
            "{line}\n--- stdout\n{}\n--- stderr\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// `check_fault` for a child run through `Command::status`, which keeps no
/// output: the panic holds only the line.
pub fn check_fault_status(program: &OsStr, status: &ExitStatus) {
    if let Some(line) = fault_line(program, status) {
        panic!("{line}");
    }
}

/// `FAULT_MARKER`'s line for `program`, which ended with `status`, when a
/// fault signal killed it: `crashed by a fault signal: <program> died by
/// SIGSEGV (<status>)`.
pub fn fault_line(program: &OsStr, status: &ExitStatus) -> Option<String> {
    let name = fault_signal(status)?;
    Some(format!("{FAULT_MARKER} {} died by {name} ({status})", program.to_string_lossy()))
}

/// `Command::output` that fails the test when the child cannot start, or
/// when a fault signal killed it (`check_fault`): for the tests that run a
/// child with no CPU limit.
pub trait CheckedOutput {
    fn checked_output(&mut self) -> Output;
}

impl CheckedOutput for Command {
    fn checked_output(&mut self) -> Output {
        let output = self
            .output()
            .unwrap_or_else(|error| panic!("cannot run {}: {error}", self.get_program().to_string_lossy()));
        check_fault(self.get_program(), &output);
        output
    }
}

/// `Command::status` that fails the test when the child cannot start, or
/// when a fault signal killed it (`check_fault_status`): for the tests that
/// run a child with no CPU limit and keep no output.
pub trait CheckedStatus {
    fn checked_status(&mut self) -> ExitStatus;
}

impl CheckedStatus for Command {
    fn checked_status(&mut self) -> ExitStatus {
        let status = self
            .status()
            .unwrap_or_else(|error| panic!("cannot run {}: {error}", self.get_program().to_string_lossy()));
        check_fault_status(self.get_program(), &status);
        status
    }
}

/// Reaps the child `pid`, waiting for it, with its status and the CPU time
/// it and the children it reaped took.
fn reap(pid: i32, status: &mut i32, usage: &mut ResourceUsage) -> Result<(), String> {
    // SAFETY: the pointers are aligned, initialized, and valid for the
    // entire call.
    if unsafe { wait4(pid, status, 0, usage) } == pid {
        Ok(())
    } else {
        Err(format!("wait4 failed: {}", std::io::Error::last_os_error()))
    }
}

/// Whether the child `pid` has ended, leaving it unreaped (`WNOWAIT`), so
/// its process id, which is its group's, stays its own.
#[cfg(target_os = "linux")]
pub fn exited(pid: i32) -> std::io::Result<bool> {
    let mut info = SigInfo::default();
    // SAFETY: waitid(2) writes at most a siginfo_t into `info`, which has
    // its size and alignment, and reads nothing else of ours.
    if unsafe { waitid(P_PID, pid as u32, &mut info, WEXITED | WNOHANG | WNOWAIT) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // With WNOHANG and the child still running, waitid leaves `pid` 0.
    Ok(info.pid == pid)
}

/// Only Linux starts a child in a group of its own (`run_group`).
#[cfg(not(target_os = "linux"))]
pub fn exited(_pid: i32) -> std::io::Result<bool> {
    Err(std::io::Error::other("process groups are used on Linux only"))
}

/// Sends SIGKILL to each process in the process group `pid`, the child's
/// own, which the child is still in, unreaped. A `pid` of 0 would reach
/// this test's own group, and 1 every process the user has (glibc's
/// killpg is kill(-pgrp); POSIX leaves a group of 1 or less undefined), so
/// they are refused. killpg(3) rather than kill(2) because other
/// test files declare `kill` with signatures of their own, which clippy
/// refuses beside this one (`clashing_extern_declarations`). ESRCH, no
/// process left in the group, is no failure; any other error says the
/// group is still running, and is printed.
#[cfg(target_os = "linux")]
pub fn kill_group(pid: i32) {
    assert!(pid > 1, "no process group to kill for process id {pid}");
    // SAFETY: killpg(3) takes two numbers and reads no memory.
    if unsafe { killpg(pid, SIGKILL as i32) } != 0 {
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() != Some(ESRCH) {
            eprintln!("cpu_limit: cannot kill process group {pid}: {error}");
        }
    }
}

/// Only Linux starts a child in a group of its own (`run_group`).
#[cfg(not(target_os = "linux"))]
pub fn kill_group(_pid: i32) {}

/// The members of the process group `group` other than its leader
/// (`group_members`), once none is left or `LEFTOVER_SETTLE` has passed,
/// read again every 20 ms meanwhile.
fn settled_members(group: i32) -> Result<Vec<String>, String> {
    let started = Instant::now();
    loop {
        let members = group_members(group)?;
        if members.is_empty() || started.elapsed() >= LEFTOVER_SETTLE {
            return Ok(members);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The running processes in the process group `group`, other than its
/// leader, each as `<pid> (<name>)`, sorted, from each /proc/<pid>/stat's
/// third and fifth fields: a zombie, which has ended, is left out. The
/// leader is the child of `run_limited`, unreaped, so the group's id is no
/// other process's: each one is a process the child started, or one of
/// theirs. A process that ends meanwhile is left out. It fails when /proc
/// cannot be listed, or does not show the leader, which it would if it
/// showed this user's processes: then it could show none of the group's.
#[cfg(target_os = "linux")]
fn group_members(group: i32) -> Result<Vec<String>, String> {
    if let Err(error) = std::fs::read_to_string(format!("/proc/{group}/stat")) {
        return Err(format!("cannot read /proc/{group}/stat to list what the child left: {error}"));
    }
    let entries = std::fs::read_dir("/proc").map_err(|error| format!("cannot list /proc: {error}"))?;
    let mut members = Vec::new();
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<i32>().ok()) else {
            continue;
        };
        if pid == group {
            continue;
        }
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        // "<pid> (<name>) <state> <ppid> <pgrp> ...": the name may hold
        // spaces and parentheses, so the fields after it start after the
        // last ") ".
        let Some((head, rest)) = stat.rsplit_once(") ") else {
            continue;
        };
        let fields: Vec<&str> = rest.split_whitespace().collect();
        let running = fields.first() != Some(&"Z");
        if running && fields.get(2).and_then(|field| field.parse::<i32>().ok()) == Some(group) {
            let name = head.split_once(" (").map_or("", |(_, name)| name);
            members.push(format!("{pid} ({name})"));
        }
    }
    members.sort();
    Ok(members)
}

/// Only Linux starts a child in a group of its own (`run_group`).
#[cfg(not(target_os = "linux"))]
fn group_members(_group: i32) -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

/// Linux's siginfo_t on 64-bit machines, 128 bytes: for a child that has
/// changed state, its process id follows the signal, error and code
/// numbers and 4 bytes of padding.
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

// On 32-bit Linux `si_pid` follows the code at byte 12, so `SigInfo`
// would read the wrong field, and a run would last to its backstop.
#[cfg(target_os = "linux")]
const _: () = assert!(std::mem::size_of::<usize>() == 8, "SigInfo is 64-bit Linux's siginfo_t");

/// ECHILD, "no child processes": waitid's error for a child that is not
/// this process's to wait for, on Linux and macOS.
const ECHILD: i32 = 10;

/// waitid(2)'s `idtype` for one process, on Linux.
#[cfg(target_os = "linux")]
const P_PID: i32 = 1;

/// waitid(2)'s option to report children that have ended, on Linux.
#[cfg(target_os = "linux")]
const WEXITED: i32 = 4;

/// waitid(2)'s option to leave the child unreaped, on Linux.
#[cfg(target_os = "linux")]
const WNOWAIT: i32 = 0x0100_0000;

/// Has the kernel send the child SIGKILL when the thread that started it
/// ends (`PR_SET_PDEATHSIG`), which `run_timed` outlives only after it
/// has reaped the child. So a test process that is killed, as by a
/// cancelled run or a harness's timeout, leaves no child behind. Without
/// it, arm64 programs run through QEMU that deadlocked with every signal
/// but SIGKILL blocked stayed for hours: on Nov 6, 18 on one build host and
/// 24 on another, all `io-error-kinds` from compiler_lsc_compare. A child whose
/// parent ended before the call is already an orphan, so it fails to start
/// with ESRCH. Called in the child between fork and exec, so it allocates
/// nothing: prctl(2) and getppid(2) are each one system call whose libc
/// wrapper takes no lock, though POSIX's async-signal-safe list names only
/// getppid.
#[cfg(target_os = "linux")]
fn die_with_parent(parent: i32) -> std::io::Result<()> {
    // SAFETY: prctl(2) with PR_SET_PDEATHSIG takes a signal number and
    // reads no memory; getppid(2) takes nothing.
    unsafe {
        if prctl(PR_SET_PDEATHSIG, SIGKILL) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        if getppid() != parent {
            return Err(std::io::Error::from_raw_os_error(ESRCH));
        }
    }
    Ok(())
}

/// macOS has no `PR_SET_PDEATHSIG`; a child there outlives a killed test.
#[cfg(not(target_os = "linux"))]
fn die_with_parent(_parent: i32) -> std::io::Result<()> {
    Ok(())
}

/// Limits `command`'s address space to `bytes` (`RLIMIT_AS`): a child whose
/// memory grows without bound fails when it reaches the limit, and does not
/// fill the box first. Linux only: macOS refuses a small `RLIMIT_AS`
/// (tests/m4_limits.rs).
#[cfg(target_os = "linux")]
pub fn limit_address_space(command: &mut Command, bytes: u64) -> &mut Command {
    // SAFETY: as in `run`; the closure reads only `space`, on its own stack.
    unsafe {
        command.pre_exec(move || {
            let space = Rlimit { cur: bytes, max: bytes };
            if setrlimit(RLIMIT_AS, &space) == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
        });
    }
    command
}

#[repr(C)]
struct Rlimit {
    cur: u64,
    max: u64,
}

/// `RLIMIT_CPU`, on Linux and macOS.
const RLIMIT_CPU: i32 = 0;

/// `RLIMIT_AS`, on Linux.
#[cfg(target_os = "linux")]
const RLIMIT_AS: i32 = 9;

#[repr(C)]
#[derive(Default)]
struct Timeval {
    seconds: c_long,
    #[cfg(target_os = "macos")]
    microseconds: i32,
    #[cfg(not(target_os = "macos"))]
    microseconds: c_long,
}

#[repr(C)]
#[derive(Default)]
struct ResourceUsage {
    user: Timeval,
    system: Timeval,
    other_fields: [c_long; 14],
}

/// wait4's option to return at once when the child is still running, on
/// Linux and macOS.
const WNOHANG: i32 = 1;

/// prctl(2)'s option that sets the signal a process gets when its parent
/// thread ends, on Linux.
#[cfg(target_os = "linux")]
const PR_SET_PDEATHSIG: i32 = 1;

/// SIGKILL, which a process cannot block or catch.
#[cfg(target_os = "linux")]
const SIGKILL: std::os::raw::c_ulong = 9;

/// ESRCH, "no such process": the error of a child whose parent has ended.
#[cfg(target_os = "linux")]
const ESRCH: i32 = 3;

unsafe extern "C" {
    fn setrlimit(resource: i32, limit: *const Rlimit) -> i32;
    fn wait4(pid: i32, status: *mut i32, options: i32, usage: *mut ResourceUsage) -> i32;
    fn getloadavg(loads: *mut f64, count: i32) -> i32;
    fn sysconf(name: i32) -> c_long;
    #[cfg(target_os = "linux")]
    fn prctl(option: i32, ...) -> i32;
    #[cfg(target_os = "linux")]
    fn getppid() -> i32;
    #[cfg(target_os = "linux")]
    fn waitid(idtype: i32, id: u32, info: *mut SigInfo, options: i32) -> i32;
    #[cfg(target_os = "linux")]
    fn killpg(group: i32, signal: i32) -> i32;
}

fn seconds_of(time: &Timeval) -> Duration {
    Duration::from_secs(time.seconds as u64) + Duration::from_micros(time.microseconds as u64)
}
