//! Single flight on a run-cache miss, end to end through `lsc run` and
//! `lsc test` (the run cache's "Single flight" design;
//! compiler/lsc/cache.lsc, `cacheFlight` and `cacheFlightFor`, run.lsc,
//! `runFlightCheck`, and tester.lsc, `buildNativeTest`; tests 14 to 19 are
//! `lsc test`'s, of program tests, whose key `lsc run --dev` shares). Runs
//! that miss one key at
//! once build it once: the first holds the key's flight, `<key>.flight`,
//! with an exclusive flock(2), and the others wait for it and then take the
//! hit. A builder that ends without keeping the entry, killed or stopped
//! by SIGTERM, lets one waiter build where no failure mark is on the file; a waiter stops at once on SIGTERM;
//! two keys never wait for each other; and the wait is bounded. Ported
//! from an earlier branch.
//!
//! The order is fixed by what the runs log, not by sleeps: whoever holds
//! the flight, the test itself in most tests, a shell under flock(1) in
//! test 2 and a real `lsc run` or `lsc test` builder in tests 6, 18 and
//! 19, holds it until every run says, in its cache log, that it waits for
//! it. Tests 6, 18 and 19 alone have a race: the builder must still be
//! building when SIGSTOP lands, which its 2000-function program, built on
//! a cold cache, makes seconds; if it loses, its waiter never waits and
//! the test fails, so it can never pass wrongly.
//!
//! Every run and shell a test starts leads a process group of its own,
//! and every wait for one is bounded (`wait_bounded`). A leader is reaped
//! only after its group is continued, killed and forgotten (`end_group`),
//! while the leader's unreaped zombie keeps the group's number from being
//! reused: in `try_reap`, and in `Killed`'s drop; the test's `Cleanup`
//! continues, kills and forgets each group still running when the test
//! ends. A `Run` remembers that it was reaped: a later `try_reap` gives the
//! status it kept, and `signal` refuses it, failing the test, so no signal
//! goes to its old pid. So a failed or hung
//! test leaves no process behind, stopped or running, and no signal ever
//! goes to a number that may name another group.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::cell::RefCell;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

thread_local! {
    /// The process groups this test started whose leaders are not reaped
    /// yet: each `lsc run` and shell is the leader of its own
    /// (`spawn_grouped`).
    static GROUPS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

/// Made first in each test, so it drops last: on every exit, passed or
/// failed, each process group the test started and has not reaped gets
/// SIGCONT (a group the test froze) and then SIGKILL, so no compiler
/// child, stopped or running, outlives the test. Its leaders are not
/// reaped, so each number still names the test's own group.
struct Cleanup;

impl Drop for Cleanup {
    fn drop(&mut self) {
        for group in GROUPS.with(|g| std::mem::take(&mut *g.borrow_mut())) {
            kill_group(group);
        }
    }
}

/// SIGCONT and then SIGKILL to the process group `group`.
fn kill_group(group: u32) {
    for signal in ["-CONT", "-KILL"] {
        let _ = Command::new("kill")
            .arg(signal)
            .arg("--")
            .arg(format!("-{group}"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// A process the test started, the leader of its own process group
/// (`spawn_grouped`), and its status once the test reaped it.
struct Run {
    child: Child,
    status: Option<ExitStatus>,
}

impl Run {
    fn id(&self) -> u32 {
        self.child.id()
    }
}

/// Kills the group `run` leads and forgets it, where the test still has
/// it: `run` is not reaped yet, so the number names its own group.
fn end_group(run: &Run) {
    if run.status.is_some() {
        return;
    }
    let id = run.id();
    let had = GROUPS.with(|g| {
        let mut groups = g.borrow_mut();
        let before = groups.len();
        groups.retain(|&group| group != id);
        groups.len() != before
    });
    if had {
        kill_group(id);
    }
}

/// Whether the process `pid` has exited, read without reaping it: from
/// /proc on Linux, else from ps(1). A zombie has exited.
fn has_exited(pid: u32) -> bool {
    if Path::new("/proc/self/stat").exists() {
        return match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(stat) => stat.rsplit(')').next().is_none_or(|rest| rest.trim_start().starts_with('Z')),
            Err(_) => true,
        };
    }
    match Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output() {
        Ok(out) => {
            let state = String::from_utf8_lossy(&out.stdout);
            state.trim().is_empty() || state.trim().starts_with('Z')
        }
        Err(_) => true,
    }
}

/// `child`'s status once it has exited, else `None`. Once it has, its
/// group is killed before it is reaped (`end_group`), while its zombie
/// keeps the number from being reused, so no later signal can reach
/// another group. Every reap in these tests goes through here, but
/// `Killed`'s drop, which calls `end_group` first too. A run reaped before
/// gives the status it kept, and its old pid is never read again.
fn try_reap(run: &mut Run) -> Option<ExitStatus> {
    if let Some(status) = run.status {
        return Some(status);
    }
    if !has_exited(run.id()) {
        return None;
    }
    end_group(run);
    let status = run.child.wait().unwrap();
    run.status = Some(status);
    Some(status)
}

/// `command` spawned as the leader of a new process group, which the
/// test's `Cleanup` kills when the test ends.
fn spawn_grouped(command: &mut Command) -> Run {
    use std::os::unix::process::CommandExt;
    let child = command.process_group(0).spawn().unwrap();
    GROUPS.with(|g| g.borrow_mut().push(child.id()));
    Run { child, status: None }
}

/// Waits for `child` at most `secs` seconds; past that the test fails
/// (and `Cleanup` kills it), rather than hanging on a regression.
fn wait_bounded(child: &mut Run, what: &str, secs: u64) -> ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(status) = try_reap(child) {
            return status;
        }
        assert!(Instant::now() < deadline, "{what} did not end within {secs} s");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A program that prints one line, so a run that started it says so.
const A: &str = "fn main[log]():\n  log(\"a ran\")\n";

/// Another program, with another key.
const B: &str = "fn main[log]():\n  log(\"b ran\")\n";

/// What a miss logs when another run holds the key's flight.
const WAITING: &str = "lsc run: another run is building this entry; waiting for it";

/// What a run logs when, after its wait, it found the entry another run
/// built.
const WAITED_HIT: &str = "ms for another run's build of the entry";

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("run-cache-single-flight")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.lsc"), A).unwrap();
    std::fs::write(dir.join("b.lsc"), B).unwrap();
    dir
}

fn run_dir(dir: &Path) -> PathBuf {
    dir.join("cache").join("lsc").join("run")
}

/// The key of the one flight file in `dir`'s run cache, if there is one.
fn flight_key(dir: &Path) -> Option<String> {
    let mut keys = Vec::new();
    for entry in std::fs::read_dir(run_dir(dir)).ok()? {
        let file = entry.unwrap().file_name().to_str().unwrap().to_string();
        if let Some(key) = file.strip_suffix(".flight") {
            keys.push(key.to_string());
        }
    }
    assert!(keys.len() <= 1, "more than one flight file: {keys:?}");
    keys.pop()
}

fn lsc_command(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_RUN_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .env_remove("LSC_RUN_CACHE_WAIT_S")
        .envs(env.iter().copied());
    command
}

/// The key `name.lsc` keys to in `dir`'s cache: a first run keeps it, and
/// then its entry and every manifest are removed, so the next run of it
/// misses, as a cold run does. Its lock files stay, as they do in a cache.
fn cold_key(dir: &Path, name: &str) -> String {
    cold_key_of(dir, name, &["run"])
}

/// `cold_key` of `name.lsc` run by `lsc <command...> name.lsc`, as
/// `["run", "--dev"]`, whose key `lsc test name.lsc` shares
/// (compiler/lsc/tester.lsc, `buildNativeTest`).
fn cold_key_of(dir: &Path, name: &str, command: &[&str]) -> String {
    let first_out = dir.join(format!("{name}.first.err"));
    let file = format!("{name}.lsc");
    let mut args: Vec<&str> = command.to_vec();
    args.push(&file);
    let mut first = spawn_grouped(
        lsc_command(dir, &args, &[])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(File::create(&first_out).unwrap()),
    );
    let status = wait_bounded(&mut first, "the first run", 900);
    assert!(status.success(), "{}", std::fs::read_to_string(&first_out).unwrap_or_default());
    let mut key = None;
    for entry in std::fs::read_dir(run_dir(dir)).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap().to_string();
        if file.ends_with(".manifest") {
            std::fs::remove_file(&path).unwrap();
        } else if file.len() == 64 && path.is_dir() && path.join(name).exists() {
            key = Some(file);
        }
    }
    let key = key.expect("the first run kept an entry");
    std::fs::remove_dir_all(run_dir(dir).join(&key)).unwrap();
    std::fs::remove_file(run_dir(dir).join(format!("{key}.{name}.meta"))).unwrap();
    let _ = std::fs::remove_file(run_dir(dir).join(format!("{key}.{name}.meta.id")));
    key
}

/// The flight of `key`, held as a builder holds it: the file opened,
/// made where it is missing, and its exclusive flock taken, its state
/// `o`, as after a build that kept its program, so the runs that wait for
/// it hand off as after a killed builder.
fn hold_build_lock(dir: &Path, key: &str) -> File {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(run_dir(dir).join(format!("{key}.flight")))
        .unwrap();
    file.lock().unwrap();
    set_flight_state(&file, b"o");
    file
}

/// Writes the flight file's state byte, as a run that ends the flight
/// does: `f` where its build kept no program, `o` where it kept one
/// (compiler/lsc/cache.lsc, `cacheFlightFailed`, `cacheFlightKept`).
fn set_flight_state(file: &File, state: &[u8; 1]) {
    use std::os::unix::fs::FileExt;
    file.write_all_at(state, 0).unwrap();
    file.set_len(1).unwrap();
}

/// `lsc run <name>.lsc` started in `dir`, its standard output and error in
/// files named by `tag`, so the test reads them while it runs.
fn start_run(dir: &Path, name: &str, tag: &str, env: &[(&str, &str)]) -> Run {
    spawn_grouped(
        lsc_command(dir, &["run", &format!("{name}.lsc")], env)
            .stdin(Stdio::null())
            .stdout(File::create(dir.join(format!("{tag}.out"))).unwrap())
            .stderr(File::create(dir.join(format!("{tag}.err"))).unwrap()),
    )
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap_or_default()
}

/// Waits until each run of `tags` has logged that it waits for the build
/// lock (`WAITING`), for at most 5 minutes. A run that ended meanwhile, as
/// one that never waits, fails the test at once, whatever it logged: the
/// flight is held, so a run that waits is still running, and no reaped run
/// goes back to a caller that may signal it.
fn until_waiting(dir: &Path, tags: &[String], children: &mut [Run]) {
    until_saying(dir, tags, children, &[WAITING])
}

/// `until_waiting` where the run of each tag says `says`' line of the same
/// place (`WAITING` for `lsc run`, `TEST_WAITING` for `lsc test`), or the
/// only one where `says` holds one.
fn until_saying(dir: &Path, tags: &[String], children: &mut [Run], says: &[&str]) {
    let deadline = Instant::now() + Duration::from_secs(300);
    let say = |i: usize| says[i.min(says.len() - 1)];
    loop {
        for (child, tag) in children.iter_mut().zip(tags) {
            if let Some(status) = try_reap(child) {
                panic!(
                    "{tag} ended ({status:?}) while it should wait:\n{}",
                    read(dir, &format!("{tag}.err"))
                );
            }
        }
        let waiting =
            tags.iter().enumerate().filter(|(i, t)| read(dir, &format!("{t}.err")).contains(say(*i))).count();
        if waiting == tags.len() {
            return;
        }
        let shown: Vec<String> = tags.iter().map(|t| read(dir, &format!("{t}.err"))).collect();
        assert!(Instant::now() < deadline, "{waiting} of {} runs said they wait: {shown:#?}", tags.len());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits for each run of `tags` and checks it printed `ran`; gives each
/// one's standard error.
fn finished(dir: &Path, children: Vec<Run>, tags: &[String], ran: &str) -> Vec<String> {
    let mut errs = Vec::new();
    for (mut child, tag) in children.into_iter().zip(tags) {
        let status = wait_bounded(&mut child, tag, 900);
        let err = read(dir, &format!("{tag}.err"));
        assert!(status.success(), "{tag}: {status:?}\n{err}");
        assert_eq!(read(dir, &format!("{tag}.out")), ran, "{tag}:\n{err}");
        errs.push(err);
    }
    errs
}

/// N runs that miss one key while another holds its flight wait for
/// it; once it goes without an entry or a failure mark, as a builder that was
/// killed or stopped by a signal, exactly one of them builds and the
/// others run what it kept. (A builder that failed marks the flight, and
/// then every waiter builds: `a_failed_build_marks_the_flight`.)
#[test]
fn concurrent_misses_of_one_key_build_it_once() {
    let _cleanup = Cleanup;
    let dir = workspace("once");
    let key = cold_key(&dir, "a");
    let lock = hold_build_lock(&dir, &key);
    let tags: Vec<String> = (0..4).map(|i| format!("run{i}")).collect();
    let mut children: Vec<Run> = tags.iter().map(|t| start_run(&dir, "a", t, &[])).collect();
    until_waiting(&dir, &tags, &mut children);
    drop(lock);
    let errs = finished(&dir, children, &tags, "a ran\n");
    let hits = errs.iter().filter(|e| e.contains(WAITED_HIT)).count();
    assert_eq!(hits, tags.len() - 1, "exactly one run builds: {errs:#?}");
    assert!(run_dir(&dir).join(format!("{key}.flight")).exists(), "the flight file stays for the next run");
}

/// A child killed when the test ends, passed or not: where the test has
/// not reaped it yet, its drop continues and kills its whole process group
/// and forgets it (`end_group`), then reaps it, so a failed test leaves no
/// process behind, stopped or running. A run the test reaped already is
/// left alone.
#[cfg(target_os = "linux")]
struct Killed(Run);

#[cfg(target_os = "linux")]
impl Drop for Killed {
    fn drop(&mut self) {
        if self.0.status.is_none() {
            end_group(&self.0);
            let _ = self.0.child.wait();
        }
    }
}

/// A builder killed while it holds the lock leaves no lock: the kernel
/// lets its flock go, and the run that waited builds.
#[cfg(target_os = "linux")]
#[test]
fn a_killed_builder_lets_a_waiter_build() {
    let _cleanup = Cleanup;
    let dir = workspace("killed");
    let key = cold_key(&dir, "a");
    let lock_path = run_dir(&dir).join(format!("{key}.flight"));
    // The process that holds the lock is the one killed: the shell takes
    // the flock on its own descriptor and then becomes `sleep`.
    let mut builder = Killed(spawn_grouped(
        Command::new("sh")
            .arg("-c")
            .arg("exec 9>\"$1\" && flock -x 9 && exec sleep 600")
            .arg("sh")
            .arg(&lock_path),
    ));
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let probe =
            std::fs::OpenOptions::new().write(true).create(true).truncate(false).open(&lock_path).unwrap();
        if probe.try_lock().is_err() {
            break;
        }
        drop(probe);
        assert!(Instant::now() < deadline, "flock(1) never took the lock");
        std::thread::sleep(Duration::from_millis(20));
    }
    let tags = vec!["waiter".to_string()];
    let mut children = vec![start_run(&dir, "a", "waiter", &[])];
    until_waiting(&dir, &tags, &mut children);
    signal("KILL", &builder.0, false);
    wait_bounded(&mut builder.0, "the killed shell", 60);
    let errs = finished(&dir, children, &tags, "a ran\n");
    assert!(!errs[0].contains(WAITED_HIT), "the waiter built it itself: {}", errs[0]);
    assert!(run_dir(&dir).join(&key).join("a").exists(), "the waiter kept its build");
}

/// A miss of another key never waits for a build of A.
#[test]
fn two_keys_do_not_wait_for_each_other() {
    let _cleanup = Cleanup;
    let dir = workspace("two-keys");
    let a_key = cold_key(&dir, "a");
    let _lock = hold_build_lock(&dir, &a_key);
    let tags = vec!["b".to_string()];
    let children = vec![start_run(&dir, "b", "b", &[])];
    let errs = finished(&dir, children, &tags, "b ran\n");
    assert!(!errs[0].contains(WAITING), "{}", errs[0]);
}

/// The wait is bounded: after `LSC_RUN_CACHE_WAIT_S`, a run whose builder
/// still holds the lock builds and runs the program itself, and says so.
#[test]
fn a_run_stops_waiting_after_the_bound_and_builds() {
    let _cleanup = Cleanup;
    let dir = workspace("bound");
    let key = cold_key(&dir, "a");
    let _lock = hold_build_lock(&dir, &key);
    let tags = vec!["bounded".to_string()];
    let mut children = vec![start_run(&dir, "a", "bounded", &[("LSC_RUN_CACHE_WAIT_S", "1")])];
    // The wait alone, apart from the build, timed by the test itself: from
    // when the test sees `WAITING`, which the run logs just after the
    // refused try that begins its wait, to when it sees `another run held`,
    // which the run logs as it gives up, both before it builds. So the
    // test's time is a little short of the run's, and bounds it only above.
    until_waiting(&dir, &tags, &mut children);
    let began = Instant::now();
    let deadline = began + Duration::from_secs(60);
    while !read(&dir, "bounded.err").contains("another run held ") {
        assert!(Instant::now() < deadline, "it never gave up:\n{}", read(&dir, "bounded.err"));
        std::thread::sleep(Duration::from_millis(5));
    }
    let seen = began.elapsed().as_millis();
    let errs = finished(&dir, children, &tags, "a ran\n");
    assert!(errs[0].contains("so the run builds without one"), "{}", errs[0]);
    // At least the bound by the run's own clock, and under 3 s by either
    // clock: a wait of three times the bound or more fails (twice passes),
    // leaving 2 s for a loaded host's scheduling.
    let held = held_ms(&errs[0]);
    assert!((1000..3000).contains(&held), "waited {held} ms for a bound of 1 s: {}", errs[0]);
    assert!(seen < 3000, "the test saw it wait {seen} ms for a bound of 1 s: {}", errs[0]);
}

/// The milliseconds a run's cache log says it was refused the flight
/// before it gave up: `another run held <path> for <n> ms`.
fn held_ms(err: &str) -> u64 {
    let line =
        err.lines().find(|l| l.contains("another run held ")).expect("the run says how long it was held");
    let n = line.split(" for ").last().unwrap().split(' ').next().unwrap();
    n.parse().unwrap_or_else(|_| panic!("no number of ms in: {line}"))
}

/// Sends `signal` (`TERM`, `KILL`, `STOP`, `CONT`) with kill(1) to `run`, or to
/// the whole process group it leads. A run the test has reaped fails the
/// test instead: its pid may name another process by now. One not reaped
/// yet holds its pid, as a zombie where it has ended.
#[cfg(target_os = "linux")]
fn signal(signal: &str, run: &Run, group: bool) {
    assert!(run.status.is_none(), "kill -{signal} to a run already reaped ({:?})", run.status);
    let target = if group { format!("-{}", run.id()) } else { run.id().to_string() };
    let status = Command::new("kill").arg(format!("-{signal}")).arg("--").arg(&target).status().unwrap();
    assert!(status.success(), "kill -{signal} {target}: {status:?}");
}

/// A run waiting for the flight stops at once on SIGTERM, as a run in its
/// build does, with 143, and builds nothing: a caller's `timeout` (SIGTERM
/// by default) ends it.
#[cfg(target_os = "linux")]
#[test]
fn a_waiter_stops_at_once_on_sigterm() {
    let _cleanup = Cleanup;
    let dir = workspace("term-waiter");
    let key = cold_key(&dir, "a");
    let _lock = hold_build_lock(&dir, &key);
    let tags = vec!["waiter".to_string()];
    let mut children = vec![start_run(&dir, "a", "waiter", &[])];
    until_waiting(&dir, &tags, &mut children);
    let mut waiter = children.pop().unwrap();
    let sent = Instant::now();
    signal("TERM", &waiter, false);
    let deadline = sent + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = try_reap(&mut waiter) {
            break status;
        }
        assert!(Instant::now() < deadline, "the waiter ignored SIGTERM:\n{}", read(&dir, "waiter.err"));
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(status.code(), Some(143), "{}", read(&dir, "waiter.err"));
    assert!(!run_dir(&dir).join(&key).join("a").exists(), "the waiter built nothing");
}

/// A program big enough that its build takes a while, so the test can stop
/// its builder mid-build: a chain of `n` functions.
#[cfg(target_os = "linux")]
fn big_program(n: usize) -> String {
    let mut text = String::from("fn f0(x: int) -> int:\n  x\n\n");
    for i in 1..n {
        text.push_str(&format!("fn f{i}(x: int) -> int:\n  f{}(x).add({i}, wrap)\n\n", i - 1));
    }
    text.push_str(&format!("fn main[log]():\n  _ = f{}(0)\n  log(\"c ran\")\n", n - 1));
    text
}

/// A builder stopped by SIGTERM mid-build, as a caller's `timeout` stops
/// it, leaves the flight's mark as it was: the run that waited builds and keeps the
/// program, and does not take the failed-build path, where every waiter
/// would build at once. The builder's process group is frozen with SIGSTOP
/// once it holds the flight, so the waiter surely waits; then the builder
/// gets SIGTERM and the group SIGCONT.
#[cfg(target_os = "linux")]
#[test]
fn a_builder_stopped_by_sigterm_lets_one_waiter_build() {
    let _cleanup = Cleanup;
    let dir = workspace("term-builder");
    std::fs::write(dir.join("c.lsc"), big_program(2000)).unwrap();
    // A cache that has never seen the program, so the build is a full
    // one; its key is read from the flight file the builder makes.
    let mut builder = Killed(spawn_grouped(
        lsc_command(&dir, &["run", "c.lsc"], &[])
            .stdin(Stdio::null())
            .stdout(File::create(dir.join("builder.out")).unwrap())
            .stderr(File::create(dir.join("builder.err")).unwrap()),
    ));
    // `cache miss` is logged once the run holds the flight (run.lsc,
    // `runTool`), before its build.
    let deadline = Instant::now() + Duration::from_secs(300);
    while !read(&dir, "builder.err").contains("lsc run: cache miss") {
        assert!(
            try_reap(&mut builder.0).is_none(),
            "the builder ended first:\n{}",
            read(&dir, "builder.err")
        );
        assert!(Instant::now() < deadline, "the builder never missed:\n{}", read(&dir, "builder.err"));
        std::thread::sleep(Duration::from_millis(5));
    }
    signal("STOP", &builder.0, true);
    let key = flight_key(&dir).expect("the builder made the key's flight file");
    let tags = vec!["waiter".to_string()];
    let mut children = vec![start_run(&dir, "c", "waiter", &[])];
    until_waiting(&dir, &tags, &mut children);
    signal("TERM", &builder.0, false);
    signal("CONT", &builder.0, true);
    let status = wait_bounded(&mut builder.0, "the builder", 300);
    let builder_err = read(&dir, "builder.err");
    assert_eq!(status.code(), Some(143), "{builder_err}");
    let errs = finished(&dir, children, &tags, "c ran\n");
    assert!(
        !errs[0].contains("kept no program"),
        "the stopped build was taken for a failed one: {}",
        errs[0]
    );
    assert!(errs[0].contains("ended without keeping the program, so this run builds"), "{}", errs[0]);
    assert!(run_dir(&dir).join(&key).join("c").exists(), "the waiter kept its build");
}

/// A failure mark written before the waiter first looks is seen: here
/// the holder has failed and written its mark before the waiter starts,
/// and holds the flight while the waiter is refused. The waiter reads the
/// mark at its first refusal and builds at once on the failed-build path
/// (the earlier modified-time mark,
/// read at the waiter's first refused try, missed this one).
#[test]
fn a_mark_written_before_the_waiter_looks_is_still_seen() {
    let _cleanup = Cleanup;
    let dir = workspace("marked-first");
    let key = cold_key(&dir, "a");
    let lock = hold_build_lock(&dir, &key);
    set_flight_state(&lock, b"f");
    let tags = vec!["waiter".to_string()];
    let children = vec![start_run(&dir, "a", "waiter", &[])];
    let errs = finished(&dir, children, &tags, "a ran\n");
    drop(lock);
    assert!(errs[0].contains("the key's last build under the flight kept no program"), "{}", errs[0]);
}

/// After a build that failed, a run that takes the flight at once and
/// builds leaves the mark in place, so a run that comes while it builds
/// builds at once rather than after it, and so does one that comes after
/// it was killed (a later holder that
/// cleared the mark made the runs that waited queue behind each build).
/// The test is the later holder: it takes the flight over the `f` a real
/// failed build left and holds it while the waiter runs.
#[test]
fn a_run_behind_a_later_builder_after_a_failure_builds_at_once() {
    let _cleanup = Cleanup;
    let dir = workspace("behind-failure");
    std::fs::write(dir.join("bad.lsc"), BAD).unwrap();
    let mut first = spawn_grouped(
        lsc_command(&dir, &["run", "bad.lsc"], &[])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(File::create(dir.join("first.err")).unwrap()),
    );
    let status = wait_bounded(&mut first, "the first run", 900);
    assert!(!status.success(), "{}", read(&dir, "first.err"));
    let key = flight_key(&dir).expect("the failed build took the key's flight");
    let path = run_dir(&dir).join(format!("{key}.flight"));
    assert_eq!(std::fs::read(&path).unwrap(), b"f", "the failed build marked the flight");
    let later = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    later.lock().unwrap();
    let mut child = start_run(&dir, "bad", "behind", &[]);
    let status = wait_bounded(&mut child, "the run behind", 900);
    let err = read(&dir, "behind.err");
    drop(later);
    assert!(!status.success(), "it built a program that does not compile:\n{err}");
    assert!(err.contains("the key's last build under the flight kept no program"), "{err}");
}

/// A run whose lease is refused, as while a prune holds the entry's lock,
/// takes no flight: it builds alone and never waits, even with the flight
/// held (run.lsc, `runTool`: a prune may remove the flight file under it).
#[test]
fn a_refused_lease_takes_no_flight_and_never_waits() {
    let _cleanup = Cleanup;
    let dir = workspace("refused-lease");
    let key = cold_key(&dir, "a");
    let lease_lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(run_dir(&dir).join(format!("{key}.lock")))
        .unwrap();
    lease_lock.try_lock().unwrap();
    let _flight = hold_build_lock(&dir, &key);
    let tags = vec!["refused".to_string()];
    let children = vec![start_run(&dir, "a", "refused", &[])];
    let errs = finished(&dir, children, &tags, "a ran\n");
    assert!(errs[0].contains("lsc run: cache miss: the entry's lease could not be taken\n"), "{}", errs[0]);
    assert!(!errs[0].contains(WAITING), "it waited: {}", errs[0]);
}

/// Without `LSC_RUN_CACHE_LOG`, a run that has waited 3 s says so on
/// standard error, and that line is all it adds there.
#[test]
fn a_quiet_run_says_it_waits_after_3_seconds() {
    let _cleanup = Cleanup;
    const SAYS: &str = "lsc run: waiting for another build of the same program (";
    let dir = workspace("says");
    let key = cold_key(&dir, "a");
    let lock = hold_build_lock(&dir, &key);
    let tags = vec!["quiet".to_string()];
    let mut children = vec![start_run(&dir, "a", "quiet", &[("LSC_RUN_CACHE_LOG", "0")])];
    let deadline = Instant::now() + Duration::from_secs(120);
    while !read(&dir, "quiet.err").contains(SAYS) {
        assert!(try_reap(&mut children[0]).is_none(), "it ended first:\n{}", read(&dir, "quiet.err"));
        assert!(Instant::now() < deadline, "it never said it waits:\n{}", read(&dir, "quiet.err"));
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(lock);
    let errs = finished(&dir, children, &tags, "a ran\n");
    let lines: Vec<&str> = errs[0].lines().collect();
    assert_eq!(lines.len(), 1, "{}", errs[0]);
    assert!(lines[0].starts_with(SAYS) && lines[0].ends_with(" s so far)"), "{}", errs[0]);
    assert!(
        !lines[0].contains("(0 s") && !lines[0].contains("(1 s") && !lines[0].contains("(2 s"),
        "{}",
        errs[0]
    );
}

/// `LSC_RUN_CACHE_WAIT_S=0` never waits: with the flight held, the run
/// builds at once without one.
#[test]
fn a_wait_bound_of_0_never_waits() {
    let _cleanup = Cleanup;
    let dir = workspace("bound-0");
    let key = cold_key(&dir, "a");
    let _lock = hold_build_lock(&dir, &key);
    let tags = vec!["no-wait".to_string()];
    let children = vec![start_run(&dir, "a", "no-wait", &[("LSC_RUN_CACHE_WAIT_S", "0")])];
    let errs = finished(&dir, children, &tags, "a ran\n");
    assert!(!errs[0].contains(WAITING), "it waited: {}", errs[0]);
    assert!(errs[0].contains("so the run builds without one"), "{}", errs[0]);
    assert!(held_ms(&errs[0]) < 1000, "{}", errs[0]);
    assert!(!errs[0].contains(WAITED_HIT), "a run that never waited says it waited: {}", errs[0]);
}

/// A program that says it ran, then waits until a file `go` is in its
/// folder (for at most 2 minutes), as a long-running program does.
const D: &str = "fn main[clock, fs.read, log]():\n  log(\"d ran\")\n  let n = 0\n  while n < 6000:\n    info <= fs.info(\"go\")\n    now n = if info is FileInfo: 6000 else: n.add(1, wrap)\n    if n < 6000: await clock.sleepMs(20)\n";

/// The builder ends the flight as soon as its program is kept, before it
/// starts it: a waiter runs the kept program while the builder's program
/// still runs. Two runs wait for the test's flight; once it goes, one
/// builds, and both programs must start before either is let go.
#[test]
fn the_flight_ends_before_the_builders_program_runs() {
    let _cleanup = Cleanup;
    let dir = workspace("ends-early");
    std::fs::write(dir.join("d.lsc"), D).unwrap();
    std::fs::write(dir.join("go"), "").unwrap();
    let key = cold_key(&dir, "d");
    std::fs::remove_file(dir.join("go")).unwrap();
    let lock = hold_build_lock(&dir, &key);
    let tags: Vec<String> = (0..2).map(|i| format!("run{i}")).collect();
    let mut children: Vec<Run> = tags.iter().map(|t| start_run(&dir, "d", t, &[])).collect();
    until_waiting(&dir, &tags, &mut children);
    drop(lock);
    let deadline = Instant::now() + Duration::from_secs(300);
    while !tags.iter().all(|t| read(&dir, &format!("{t}.out")) == "d ran\n") {
        for (child, tag) in children.iter_mut().zip(&tags) {
            assert!(try_reap(child).is_none(), "{tag} ended first:\n{}", read(&dir, &format!("{tag}.err")));
        }
        let shown: Vec<String> = tags.iter().map(|t| read(&dir, &format!("{t}.err"))).collect();
        assert!(Instant::now() < deadline, "both programs never ran at once: {shown:#?}");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::write(dir.join("go"), "").unwrap();
    let errs = finished(&dir, children, &tags, "d ran\n");
    let hits = errs.iter().filter(|e| e.contains(WAITED_HIT)).count();
    assert_eq!(hits, 1, "exactly one run builds: {errs:#?}");
}

/// A program that fails to compile.
const BAD: &str = "fn main[log]():\n  x: int = \"s\"\n  log(\"bad ran\")\n";

/// A build that fails marks the flight, so the run that waited for it
/// builds at once on the failed-build path, rather than as the one that
/// takes over. Two runs wait for the test's flight; once it goes, one
/// builds and fails, and the other says the build it waited for kept no
/// program.
#[test]
fn a_failed_build_marks_the_flight() {
    let _cleanup = Cleanup;
    let dir = workspace("failed");
    std::fs::write(dir.join("bad.lsc"), BAD).unwrap();
    let mut first = spawn_grouped(
        lsc_command(&dir, &["run", "bad.lsc"], &[])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(File::create(dir.join("first.err")).unwrap()),
    );
    let status = wait_bounded(&mut first, "the first run", 900);
    assert!(!status.success(), "{}", read(&dir, "first.err"));
    let key = flight_key(&dir).expect("the failed build took the key's flight");
    let lock = hold_build_lock(&dir, &key);
    let tags: Vec<String> = (0..2).map(|i| format!("bad{i}")).collect();
    let mut children: Vec<Run> = tags.iter().map(|t| start_run(&dir, "bad", t, &[])).collect();
    until_waiting(&dir, &tags, &mut children);
    drop(lock);
    let mut errs = Vec::new();
    for (mut child, tag) in children.into_iter().zip(&tags) {
        let status = wait_bounded(&mut child, tag, 900);
        let err = read(&dir, &format!("{tag}.err"));
        assert!(!status.success(), "{tag} built a program that does not compile:\n{err}");
        errs.push(err);
    }
    let marked =
        errs.iter().filter(|e| e.contains("the key's last build under the flight kept no program")).count();
    let took_over =
        errs.iter().filter(|e| e.contains("ended without keeping the program, so this run builds")).count();
    assert_eq!((marked, took_over), (1, 1), "one fails first and marks the flight: {errs:#?}");
    assert_eq!(std::fs::read(run_dir(&dir).join(format!("{key}.flight"))).unwrap(), b"f", "the mark stays");
}

/// What a test logs when another run holds the key's flight
/// (compiler/lsc/cache.lsc, `cacheFlightFor`; tester.lsc, `testCacheLog`).
const TEST_WAITING: &str = "lsc test: another run is building this entry; waiting for it";

/// `lsc test --timeout 10m <name>.lsc` started in `dir`, its standard
/// output and error in files named by `tag`. A named `.lsc` file is a test
/// whatever its name; these files have `main` and no `it` blocks, so they
/// are program tests, whose build shares the key of `lsc run --dev` (a
/// test file with `it` blocks keys as a `--tests` build instead).
fn start_test(dir: &Path, name: &str, tag: &str) -> Run {
    spawn_grouped(
        lsc_command(dir, &["test", "--timeout", "10m", &format!("{name}.lsc")], &[])
            .stdin(Stdio::null())
            .stdout(File::create(dir.join(format!("{tag}.out"))).unwrap())
            .stderr(File::create(dir.join(format!("{tag}.err"))).unwrap()),
    )
}

/// `start_run` with `lsc run --dev`, whose key `lsc test` shares.
fn start_dev_run(dir: &Path, name: &str, tag: &str) -> Run {
    spawn_grouped(
        lsc_command(dir, &["run", "--dev", &format!("{name}.lsc")], &[])
            .stdin(Stdio::null())
            .stdout(File::create(dir.join(format!("{tag}.out"))).unwrap())
            .stderr(File::create(dir.join(format!("{tag}.err"))).unwrap()),
    )
}

/// Waits for each run of `tags` and checks it succeeded; gives each one's
/// standard output and error together.
fn succeeded(dir: &Path, children: Vec<Run>, tags: &[String]) -> Vec<String> {
    let mut said = Vec::new();
    for (mut child, tag) in children.into_iter().zip(tags) {
        let status = wait_bounded(&mut child, tag, 900);
        let both = read(dir, &format!("{tag}.out")) + &read(dir, &format!("{tag}.err"));
        assert!(status.success(), "{tag}: {status:?}\n{both}");
        said.push(both);
    }
    said
}

/// `lsc test`s that miss one key while another holds its flight wait for
/// it, as `lsc run`s do; once it goes, one of them builds and the others
/// run what it kept.
#[test]
fn concurrent_tests_of_one_key_build_it_once() {
    let _cleanup = Cleanup;
    let dir = workspace("tests-once");
    let key = cold_key_of(&dir, "a", &["run", "--dev"]);
    let lock = hold_build_lock(&dir, &key);
    let tags: Vec<String> = (0..3).map(|i| format!("test{i}")).collect();
    let mut children: Vec<Run> = tags.iter().map(|t| start_test(&dir, "a", t)).collect();
    until_saying(&dir, &tags, &mut children, &[TEST_WAITING]);
    drop(lock);
    let said = succeeded(&dir, children, &tags);
    let hits = said.iter().filter(|s| s.contains(WAITED_HIT)).count();
    assert_eq!(hits, tags.len() - 1, "exactly one test builds: {said:#?}");
    assert!(run_dir(&dir).join(&key).join("a").exists(), "the build is kept under the shared key");
}

/// An `lsc run --dev` and an `lsc test` of one file take one flight: they
/// wait for the same holder, and once it goes, one of them builds and the
/// other runs what it kept.
#[test]
fn a_dev_run_and_a_test_of_one_file_share_the_flight() {
    let _cleanup = Cleanup;
    let dir = workspace("run-and-test");
    let key = cold_key_of(&dir, "a", &["run", "--dev"]);
    let lock = hold_build_lock(&dir, &key);
    let tags = vec!["run".to_string(), "test".to_string()];
    let mut children = vec![start_dev_run(&dir, "a", "run"), start_test(&dir, "a", "test")];
    until_saying(&dir, &tags, &mut children, &[WAITING, TEST_WAITING]);
    drop(lock);
    let said = succeeded(&dir, children, &tags);
    assert!(said[0].starts_with("a ran\n"), "the run ran its program: {said:#?}");
    let hits = said.iter().filter(|s| s.contains(WAITED_HIT)).count();
    assert_eq!(hits, 1, "exactly one of them builds: {said:#?}");
}

/// A test that waits for another's build ends by SIGTERM and builds
/// nothing. From outside, the wait's own stop (it reads lsc test's stop
/// channel, which `watchStops` closes) looks the same as `watchStops`
/// ending lsc while the wait goes on, so compiler/lsc/run_flight.test.lsc
/// checks that the wait itself ends on the closed channel.
#[cfg(target_os = "linux")]
#[test]
fn a_waiting_test_stops_at_once_on_sigterm() {
    let _cleanup = Cleanup;
    let dir = workspace("term-test-waiter");
    let key = cold_key_of(&dir, "a", &["run", "--dev"]);
    let _lock = hold_build_lock(&dir, &key);
    let tags = vec!["waiter".to_string()];
    let mut children = vec![start_test(&dir, "a", "waiter")];
    until_saying(&dir, &tags, &mut children, &[TEST_WAITING]);
    let mut waiter = children.pop().unwrap();
    let sent = Instant::now();
    signal("TERM", &waiter, false);
    let deadline = sent + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = try_reap(&mut waiter) {
            break status;
        }
        assert!(Instant::now() < deadline, "the waiting test ignored SIGTERM:\n{}", read(&dir, "waiter.err"));
        std::thread::sleep(Duration::from_millis(20));
    };
    // lsc test ends by the signal itself (tester.lsc, `endBySignal`): the
    // default action comes back and it sends SIGTERM to itself, so the
    // status is the signal's; it exits 143 only where it outlives that.
    use std::os::unix::process::ExitStatusExt;
    assert!(
        status.signal() == Some(15) || status.code() == Some(143),
        "ended by SIGTERM, got {status:?}: {}",
        read(&dir, "waiter.err")
    );
    assert!(!run_dir(&dir).join(&key).join("a").exists(), "the waiting test built nothing");
}

/// `lsc test`'s twin of `a_failed_build_marks_the_flight`: a test build
/// that fails marks the flight `f` (tester.lsc, `buildNativeTest`), so of
/// two tests that waited for the test's flight, one builds and fails, and
/// the other builds at once on the failed-build path, closing its flight
/// handle unmarked.
#[test]
fn a_failed_test_build_marks_the_flight() {
    let _cleanup = Cleanup;
    let dir = workspace("test-failed");
    std::fs::write(dir.join("bad.lsc"), BAD).unwrap();
    let mut first = start_test(&dir, "bad", "first");
    let status = wait_bounded(&mut first, "the first test", 900);
    assert!(!status.success(), "{}", read(&dir, "first.err"));
    let key = flight_key(&dir).expect("the failed test build took the key's flight");
    let path = run_dir(&dir).join(format!("{key}.flight"));
    assert_eq!(std::fs::read(&path).unwrap(), b"f", "the failed test build marked the flight");
    let lock = hold_build_lock(&dir, &key);
    let tags: Vec<String> = (0..2).map(|i| format!("bad{i}")).collect();
    let mut children: Vec<Run> = tags.iter().map(|t| start_test(&dir, "bad", t)).collect();
    until_saying(&dir, &tags, &mut children, &[TEST_WAITING]);
    drop(lock);
    let mut errs = Vec::new();
    for (mut child, tag) in children.into_iter().zip(&tags) {
        let status = wait_bounded(&mut child, tag, 900);
        let err = read(&dir, &format!("{tag}.out")) + &read(&dir, &format!("{tag}.err"));
        assert!(!status.success(), "{tag} passed a program that does not compile:\n{err}");
        errs.push(err);
    }
    let marked =
        errs.iter().filter(|e| e.contains("the key's last build under the flight kept no program")).count();
    let took_over =
        errs.iter().filter(|e| e.contains("ended without keeping the program, so this test builds")).count();
    assert_eq!((marked, took_over), (1, 1), "one fails first and marks the flight: {errs:#?}");
    assert_eq!(std::fs::read(&path).unwrap(), b"f", "the mark stays");
}

/// `lsc test`'s twin of `a_builder_stopped_by_sigterm_lets_one_waiter_build`:
/// an `lsc test` builder stopped by SIGTERM mid-build leaves the flight
/// unmarked (tester.lsc, `buildNativeTest`: a stop ends it with no mark),
/// so the test that waited builds and keeps the program, and does not take
/// the failed-build path. The builder logs nothing once it holds the
/// flight on a cold cache, so the test sees it hold the flock: a try of
/// the flock is refused. Its group is then frozen with SIGSTOP, as in the
/// `lsc run` twin, and the same race applies: a builder that finishes
/// first fails the test, never passes it wrongly.
#[cfg(target_os = "linux")]
#[test]
fn a_test_builder_stopped_by_sigterm_lets_one_waiter_build() {
    let _cleanup = Cleanup;
    let dir = workspace("test-term-builder");
    std::fs::write(dir.join("c.lsc"), big_program(2000)).unwrap();
    let mut builder = Killed(start_test(&dir, "c", "builder"));
    let deadline = Instant::now() + Duration::from_secs(300);
    let key = loop {
        assert!(
            try_reap(&mut builder.0).is_none(),
            "the builder ended first:\n{}",
            read(&dir, "builder.err")
        );
        assert!(
            Instant::now() < deadline,
            "the builder never took the flight:\n{}",
            read(&dir, "builder.err")
        );
        if let Some(key) = flight_key(&dir) {
            let probe = std::fs::OpenOptions::new()
                .write(true)
                .open(run_dir(&dir).join(format!("{key}.flight")))
                .unwrap();
            if probe.try_lock().is_err() {
                break key;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    signal("STOP", &builder.0, true);
    let tags = vec!["waiter".to_string()];
    let mut children = vec![start_test(&dir, "c", "waiter")];
    until_saying(&dir, &tags, &mut children, &[TEST_WAITING]);
    signal("TERM", &builder.0, false);
    signal("CONT", &builder.0, true);
    let status = wait_bounded(&mut builder.0, "the builder", 300);
    use std::os::unix::process::ExitStatusExt;
    assert!(
        status.signal() == Some(15) || status.code() == Some(143),
        "the builder ended by SIGTERM, got {status:?}: {}",
        read(&dir, "builder.err")
    );
    let errs = succeeded(&dir, children, &tags);
    assert!(
        !errs[0].contains("kept no program"),
        "the stopped build was taken for a failed one: {}",
        errs[0]
    );
    assert!(errs[0].contains("ended without keeping the program, so this test builds"), "{}", errs[0]);
    assert!(run_dir(&dir).join(&key).join("c").exists(), "the waiter kept its build");
}

/// The pids of the live children of `parent`, read from /proc.
#[cfg(target_os = "linux")]
fn children_of(parent: u32) -> Vec<u32> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").unwrap() {
        let name = entry.unwrap().file_name();
        let Some(pid) = name.to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        // The fields after the command's closing parenthesis: state, ppid.
        let Some(rest) = stat.rsplit_once(')').map(|(_, r)| r) else { continue };
        let fields: Vec<&str> = rest.split_whitespace().collect();
        if fields.len() > 1
            && !matches!(fields[0], "Z" | "X")
            && fields[1].parse::<u32>().ok() == Some(parent)
        {
            found.push(pid);
        }
    }
    found
}

/// The process state character of `pid` from `/proc/{pid}/stat`, e.g. `'T'`
/// when stopped by SIGSTOP.
#[cfg(target_os = "linux")]
fn proc_state(pid: u32) -> Option<char> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = stat.rsplit_once(')')?.1;
    rest.split_whitespace().next()?.chars().next()
}

/// Parses a hexadecimal signal bitmask line (`SigIgn:`, `SigCgt:`, `SigBlk:`)
/// from `/proc/{pid}/status` or `/proc/{pid}/task/{tid}/status`.
#[cfg(target_os = "linux")]
fn proc_sig_mask(status: &str, field: &str) -> Option<u64> {
    status.lines().find_map(|line| {
        let hex = line.strip_prefix(field)?.trim();
        u64::from_str_radix(hex, 16).ok()
    })
}

/// True when `pid` will terminate on SIGINT: SIGINT (signal 2, bit 1) is
/// neither caught nor ignored, and at least one thread has it unblocked.
/// Every `lsc` child starts with `lsc_signals_init` catching SIGINT (and
/// blocking it on the main thread) until `lsc build` calls
/// `signals.stop()`, which drops any earlier SIGINT and restores `SIG_DFL`
/// while its delivery thread unblocks SIGINT in `sigsuspend`.
#[cfg(target_os = "linux")]
fn sigint_will_kill(pid: u32) -> bool {
    const SIGINT_BIT: u64 = 1 << (2 - 1);
    let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) else { return false };
    let (Some(ign), Some(cgt)) = (proc_sig_mask(&status, "SigIgn:"), proc_sig_mask(&status, "SigCgt:"))
    else {
        return false;
    };
    if (ign | cgt) & SIGINT_BIT != 0 {
        return false;
    }
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else { return false };
    for entry in tasks.flatten() {
        let Ok(tstatus) = std::fs::read_to_string(entry.path().join("status")) else { continue };
        if proc_sig_mask(&tstatus, "SigBlk:").is_some_and(|blk| blk & SIGINT_BIT == 0) {
            return true;
        }
    }
    false
}

/// An `lsc test` builder whose build child alone gets SIGINT, as Ctrl-C
/// reaches every process in the terminal's group and the child, with the
/// default action, may end before `watchStops` closes `stop`: the builder takes the child's end for a stop, not a failed
/// build, so it leaves the flight unmarked, and the test that waited builds
/// and keeps the program rather than taking the failed-build path. Here
/// the builder itself never gets the signal, so its `stop` stays open,
/// the ordering the review named. The race of test 18 applies: a builder
/// that finishes first fails the test, never passes it wrongly.
#[cfg(target_os = "linux")]
#[test]
fn a_test_build_child_ended_by_sigint_leaves_the_flight_unmarked() {
    let _cleanup = Cleanup;
    let dir = workspace("test-int-child");
    std::fs::write(dir.join("c.lsc"), big_program(2000)).unwrap();
    let mut builder = Killed(start_test(&dir, "c", "builder"));
    let deadline = Instant::now() + Duration::from_secs(300);
    let flight_locked = |key: &str| {
        let probe = std::fs::OpenOptions::new()
            .write(true)
            .open(run_dir(&dir).join(format!("{key}.flight")))
            .unwrap();
        probe.try_lock().is_err()
    };
    let (key, built_by) = loop {
        assert!(
            try_reap(&mut builder.0).is_none(),
            "the builder ended first:\n{}",
            read(&dir, "builder.err")
        );
        assert!(
            Instant::now() < deadline,
            "the builder never took the flight with an interruptible build child:\n{}",
            read(&dir, "builder.err")
        );
        if let Some(key) = flight_key(&dir) {
            let kids = children_of(builder.0.id());
            if flight_locked(&key) && !kids.is_empty() && kids.iter().all(|&p| sigint_will_kill(p)) {
                signal("STOP", &builder.0, true);
                loop {
                    assert!(
                        try_reap(&mut builder.0).is_none(),
                        "the builder ended before SIGSTOP:\n{}",
                        read(&dir, "builder.err")
                    );
                    assert!(
                        Instant::now() < deadline,
                        "the builder did not stop on SIGSTOP:\n{}",
                        read(&dir, "builder.err")
                    );
                    let frozen = children_of(builder.0.id());
                    if proc_state(builder.0.id()) == Some('T')
                        && frozen.iter().all(|&p| proc_state(p) == Some('T'))
                    {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                let frozen = children_of(builder.0.id());
                if flight_locked(&key) && !frozen.is_empty() && frozen.iter().all(|&p| sigint_will_kill(p)) {
                    break (key, frozen);
                }
                signal("CONT", &builder.0, true);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let tags = vec!["waiter".to_string()];
    let mut children = vec![start_test(&dir, "c", "waiter")];
    until_saying(&dir, &tags, &mut children, &[TEST_WAITING]);
    for pid in &built_by {
        let sent = Command::new("kill").args(["-INT", &pid.to_string()]).status().unwrap();
        assert!(sent.success(), "SIGINT to the build child {pid}");
    }
    signal("CONT", &builder.0, true);
    let status = wait_bounded(&mut builder.0, "the builder", 300);
    assert!(!status.success(), "the builder's build was stopped: {}", read(&dir, "builder.err"));
    let errs = succeeded(&dir, children, &tags);
    assert!(
        !errs[0].contains("kept no program"),
        "the interrupted build was taken for a failed one: {}",
        errs[0]
    );
    assert!(errs[0].contains("ended without keeping the program, so this test builds"), "{}", errs[0]);
    assert!(run_dir(&dir).join(&key).join("c").exists(), "the waiter kept its build");
}

/// A program with warnings, so each spelling of its path keeps its own set
/// of them (compiler/lsc/run.lsc, `runWarningSet`).
const WARNED: &str = "fn read_value() -> int: 7\n\nfn main[log](): log(read_value())\n";

/// Two runs of one warned program by a relative and an absolute path wait
/// on the key's flight (its key names files from the program's folder, so
/// both spellings share it); once it goes,
/// one builds and the other takes what it kept, checking once for its own
/// warnings (`runHitFor`), so there is one build, and each run prints its
/// own spelling's warnings.
#[test]
fn two_spellings_waiting_on_one_flight_build_once_and_warn_in_their_own_words() {
    let _cleanup = Cleanup;
    let dir = workspace("spellings");
    std::fs::write(dir.join("w.lsc"), WARNED).unwrap();
    let key = cold_key(&dir, "w");
    let lock = hold_build_lock(&dir, &key);
    let abs = dir.join("w.lsc");
    let abs = abs.to_str().unwrap().to_string();
    let tags: Vec<String> = vec!["rel".to_string(), "abs".to_string()];
    let mut children: Vec<Run> = vec![start_run(&dir, "w", "rel", &[])];
    children.push(spawn_grouped(
        lsc_command(&dir, &["run", &abs], &[])
            .stdin(Stdio::null())
            .stdout(File::create(dir.join("abs.out")).unwrap())
            .stderr(File::create(dir.join("abs.err")).unwrap()),
    ));
    until_waiting(&dir, &tags, &mut children);
    drop(lock);
    let errs = finished(&dir, children, &tags, "7\n");
    let hits = errs.iter().filter(|e| e.contains(WAITED_HIT)).count();
    assert_eq!(hits, 1, "exactly one run builds, and the other waited and took it: {errs:#?}");
    for (err, path) in errs.iter().zip(["w.lsc", abs.as_str()]) {
        let warned: Vec<&str> = err.lines().filter(|line| line.contains(": warning: ")).collect();
        assert!(!warned.is_empty(), "{path}: no warning:\n{err}");
        for line in warned {
            assert!(line.starts_with(&format!("{path}:")), "{path}: another spelling's warning:\n{err}");
        }
    }
}

/// What a waiting `lsc test` logs where the program is kept, but with
/// warnings for other words only (compiler/lsc/tester.lsc).
const TEST_OTHER_WORDS: &str = "the flight: a kept program has warnings for other words only, and lsc test does not check for its own, so this test builds";

/// An `lsc test` of a warned program test by its absolute path, waiting on
/// the key's flight where an `lsc run --dev` by its relative path kept the
/// program (the key names files from the program's folder, so both share
/// it): the entry holds warnings for the
/// relative words only, which the test does not take, so it builds, and
/// says that, never that the run it waited for kept nothing.
#[test]
fn a_test_waiting_on_another_spellings_warned_entry_says_why_it_builds() {
    let _cleanup = Cleanup;
    let dir = workspace("test-other-words");
    std::fs::write(dir.join("w.lsc"), WARNED).unwrap();
    // The run by the relative path keeps the program and its warnings for
    // those words; the entry stays.
    let mut first = start_dev_run(&dir, "w", "first");
    let status = wait_bounded(&mut first, "the first run", 900);
    assert!(status.success(), "{}", read(&dir, "first.err"));
    let mut keys = Vec::new();
    for entry in std::fs::read_dir(run_dir(&dir)).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap().to_string();
        if file.len() == 64 && path.is_dir() && path.join("w").exists() {
            keys.push(file);
        }
    }
    let [key] = &keys[..] else { panic!("one kept entry: {keys:?}") };
    let lock = hold_build_lock(&dir, key);
    let abs = dir.join("w.lsc");
    let tags = vec!["test".to_string()];
    let mut children = vec![spawn_grouped(
        lsc_command(&dir, &["test", "--timeout", "10m", abs.to_str().unwrap()], &[])
            .stdin(Stdio::null())
            .stdout(File::create(dir.join("test.out")).unwrap())
            .stderr(File::create(dir.join("test.err")).unwrap()),
    )];
    until_saying(&dir, &tags, &mut children, &[TEST_WAITING]);
    drop(lock);
    let said = succeeded(&dir, children, &tags);
    assert!(said[0].contains(TEST_OTHER_WORDS), "{}", said[0]);
    assert!(!said[0].contains("ended without keeping the program"), "{}", said[0]);
    assert!(!said[0].contains(WAITED_HIT), "{}", said[0]);
}

/// Concurrent `lsc run` processes sharing one run-cache key under
/// `LSC_RUN_CACHE_WAIT_S=0` (as CI sets it) from folders with different
/// names (so each installs `<key>/<run_name>` with its own `run_name`, as
/// `tests/fs_glob.rs` does) all succeed without `changed after its check`.
#[test]
fn concurrent_runs_with_wait_zero_and_different_names_succeed() {
    let _cleanup = Cleanup;
    let dir = workspace("wait-zero-different-names");
    let count = 8;
    let mut tags = Vec::new();
    let mut children = Vec::new();
    for i in 0..count {
        let sub = dir.join(format!("under-{i}"));
        std::fs::create_dir_all(&sub).unwrap();
        let src = sub.join("main.lsc");
        std::fs::write(&src, A).unwrap();
        let tag = format!("diff-{i}");
        children.push(spawn_grouped(
            lsc_command(&dir, &["run", src.to_str().unwrap()], &[("LSC_RUN_CACHE_WAIT_S", "0")])
                .stdin(Stdio::null())
                .stdout(File::create(dir.join(format!("{tag}.out"))).unwrap())
                .stderr(File::create(dir.join(format!("{tag}.err"))).unwrap()),
        ));
        tags.push(tag);
    }
    let errs = finished(&dir, children, &tags, "a ran\n");
    for (tag, err) in tags.iter().zip(&errs) {
        assert!(!err.contains("changed after its check"), "{tag}:\n{err}");
    }
}

/// Concurrent `lsc run` processes sharing both the same run-cache key and
/// the same `run_name` under `LSC_RUN_CACHE_WAIT_S=0` all succeed without
/// clobbering each other's installed inode or failing `keptAsChecked`.
#[test]
fn concurrent_runs_with_wait_zero_and_same_name_succeed() {
    let _cleanup = Cleanup;
    let dir = workspace("wait-zero-same-name");
    let count = 8;
    let mut tags = Vec::new();
    let mut children = Vec::new();
    for i in 0..count {
        let tag = format!("same-{i}");
        children.push(start_run(&dir, "a", &tag, &[("LSC_RUN_CACHE_WAIT_S", "0")]));
        tags.push(tag);
    }
    let errs = finished(&dir, children, &tags, "a ran\n");
    for (tag, err) in tags.iter().zip(&errs) {
        assert!(!err.contains("changed after its check"), "{tag}:\n{err}");
    }
}

/// Concurrent `lsc run` processes starting with a warm build cache and a cold
/// run cache (`builtEntry`): under default single flight, all runs wait on
/// `<key>.flight` before `builtEntry` runs, exactly one stores the entry
/// from the build cache into `<key>/` and the other `N - 1` take the
/// waited run-cache hit with zero full builds (`cache miss`); under
/// `LSC_RUN_CACHE_WAIT_S=0`, all concurrent runs also succeed with zero
/// `changed after its check` failures.
#[test]
fn concurrent_runs_from_warm_build_cache_succeed() {
    let _cleanup = Cleanup;
    // 1. Deterministic single-flight verification: hold `<key>.flight` with
    //    `lsc/build` warm and `lsc/run` cold. Running relative `main.lsc`
    //    from `seed/` and each `run-<i>/` shares both the build-cache key and
    //    the run-cache key while giving each run its own `run_name` (`seed`,
    //    `run-0`, ...). If `builtEntry` ran before `runFlightCheck`, every
    //    run would hit `builtEntry` immediately and never wait on
    //    `<key>.flight`.
    {
        let dir = workspace("warm-build-single-flight");
        let seed_dir = dir.join("seed");
        std::fs::create_dir_all(&seed_dir).unwrap();
        std::fs::write(seed_dir.join("main.lsc"), A).unwrap();
        // Run once to learn the shared run-cache key for `main.lsc`, then
        // clear the run cache completely so it starts cold.
        let mut first = spawn_grouped(
            lsc_command(&dir, &["run", "main.lsc"], &[])
                .current_dir(&seed_dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(File::create(dir.join("seed.first.err")).unwrap()),
        );
        let status = wait_bounded(&mut first, "seed first run", 300);
        assert!(status.success(), "seed first run: {}", read(&dir, "seed.first.err"));
        let mut key = None;
        for entry in std::fs::read_dir(run_dir(&dir)).unwrap() {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_str().unwrap().to_string();
            if file.len() == 64 && path.is_dir() && path.join("seed").exists() {
                key = Some(file);
            }
        }
        let key = key.expect("seed first run kept an entry");
        std::fs::remove_dir_all(run_dir(&dir)).unwrap();
        std::fs::create_dir_all(run_dir(&dir)).unwrap();
        let built_out = dir.join("built-bin");
        let mut build = spawn_grouped(
            lsc_command(&dir, &["build", "main.lsc", "-o", built_out.to_str().unwrap()], &[])
                .current_dir(&seed_dir)
                .stdin(Stdio::null())
                .stdout(File::create(dir.join("build.out")).unwrap())
                .stderr(File::create(dir.join("build.err")).unwrap()),
        );
        let status = wait_bounded(&mut build, "lsc build", 300);
        assert!(status.success(), "single-flight build: {}", read(&dir, "build.err"));
        assert!(!run_dir(&dir).join(&key).exists(), "run cache key should start cold");
        let lock = hold_build_lock(&dir, &key);
        let count = 4;
        let mut tags = Vec::new();
        let mut children = Vec::new();
        for i in 0..count {
            let sub = dir.join(format!("run-{i}"));
            std::fs::create_dir_all(&sub).unwrap();
            std::fs::write(sub.join("main.lsc"), A).unwrap();
            let tag = format!("warm-sf-{i}");
            children.push(spawn_grouped(
                lsc_command(&dir, &["run", "main.lsc"], &[])
                    .current_dir(&sub)
                    .stdin(Stdio::null())
                    .stdout(File::create(dir.join(format!("{tag}.out"))).unwrap())
                    .stderr(File::create(dir.join(format!("{tag}.err"))).unwrap()),
            ));
            tags.push(tag);
        }
        until_waiting(&dir, &tags, &mut children);
        drop(lock);
        let errs = finished(&dir, children, &tags, "a ran\n");
        let waited_hits = errs.iter().filter(|e| e.contains(WAITED_HIT)).count();
        let cache_hits = errs.iter().filter(|e| e.contains("lsc run: cache hit")).count();
        let cache_misses = errs.iter().filter(|e| e.contains("lsc run: cache miss")).count();
        assert_eq!(
            waited_hits,
            count - 1,
            "expected exactly 1 builtEntry store and N-1 waited hits:\n{errs:#?}"
        );
        assert_eq!(
            cache_hits, count,
            "all runs should be hits (1 via builtEntry, N-1 via flight):\n{errs:#?}"
        );
        assert_eq!(cache_misses, 0, "no run should fall through to a full compile:\n{errs:#?}");
        let stored_names: Vec<_> =
            std::fs::read_dir(run_dir(&dir).join(&key)).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(stored_names.len(), 1, "only one winner stored into <key>/: {stored_names:?}");
        for (tag, err) in tags.iter().zip(&errs) {
            assert!(!err.contains("changed after its check"), "single-flight {tag}:\n{err}");
        }
    }
    // 2. Concurrent warm-build runs under `LSC_RUN_CACHE_WAIT_S=0`.
    {
        let dir = workspace("warm-build-wait-zero");
        let seed_dir = dir.join("seed");
        std::fs::create_dir_all(&seed_dir).unwrap();
        std::fs::write(seed_dir.join("main.lsc"), A).unwrap();
        let built_out = dir.join("built-bin");
        let mut build = spawn_grouped(
            lsc_command(&dir, &["build", "main.lsc", "-o", built_out.to_str().unwrap()], &[])
                .current_dir(&seed_dir)
                .stdin(Stdio::null())
                .stdout(File::create(dir.join("build.out")).unwrap())
                .stderr(File::create(dir.join("build.err")).unwrap()),
        );
        let status = wait_bounded(&mut build, "lsc build", 300);
        assert!(status.success(), "wait-zero build: {}", read(&dir, "build.err"));
        assert!(!run_dir(&dir).exists(), "wait-zero: run cache should start cold");
        let count = 6;
        let mut tags = Vec::new();
        let mut children = Vec::new();
        for i in 0..count {
            let sub = dir.join(format!("run-{i}"));
            std::fs::create_dir_all(&sub).unwrap();
            std::fs::write(sub.join("main.lsc"), A).unwrap();
            let tag = format!("warm-wz-{i}");
            children.push(spawn_grouped(
                lsc_command(&dir, &["run", "main.lsc"], &[("LSC_RUN_CACHE_WAIT_S", "0")])
                    .current_dir(&sub)
                    .stdin(Stdio::null())
                    .stdout(File::create(dir.join(format!("{tag}.out"))).unwrap())
                    .stderr(File::create(dir.join(format!("{tag}.err"))).unwrap()),
            ));
            tags.push(tag);
        }
        let errs = finished(&dir, children, &tags, "a ran\n");
        let cache_hits = errs.iter().filter(|e| e.contains("lsc run: cache hit")).count();
        let cache_misses = errs.iter().filter(|e| e.contains("lsc run: cache miss")).count();
        assert_eq!(cache_hits, count, "wait-zero warm build should hit for every run:\n{errs:#?}");
        assert_eq!(cache_misses, 0, "wait-zero warm build should never miss:\n{errs:#?}");
        for (tag, err) in tags.iter().zip(&errs) {
            assert!(!err.contains("changed after its check"), "wait-zero {tag}:\n{err}");
        }
    }
}

/// Deterministic regression test for `runMiss`, `builtEntry`, and
/// `buildNativeTest` returning their installed identity directly instead of
/// re-reading `<key>.<name>.meta`: `LSC_TEST_RUN_TAMPER=meta-other` (gated on
/// `LSC_TEST_COMPILER`) overwrites and reseals `<key>.<name>.meta` to a
/// different identity right after the install. All three callers still start
/// their own installed binary with zero `changed after its check` failures.
#[test]
fn meta_overwritten_after_install_still_starts_for_run_built_entry_and_test() {
    let _cleanup = Cleanup;
    let compiler = lsc_test_compiler::path();
    let hook = [("LSC_TEST_COMPILER", compiler), ("LSC_TEST_RUN_TAMPER", "meta-other")];
    let assert_meta_overwritten = |dir: &Path, label: &str| {
        let mut saw_other = false;
        for entry in std::fs::read_dir(run_dir(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) == Some("meta") {
                let text = std::fs::read_to_string(&path).unwrap();
                if text.lines().nth(1) == Some("0 0 0 0") {
                    saw_other = true;
                }
            }
        }
        assert!(saw_other, "{label}: expected metaOverwriteTamper to overwrite <key>.<name>.meta");
    };

    // 1. Cold `lsc run` (`runMiss`).
    {
        let dir = workspace("meta-other-run-miss");
        let mut child = start_run(&dir, "a", "miss", &hook);
        let status = wait_bounded(&mut child, "runMiss meta-other", 300);
        let err = read(&dir, "miss.err");
        assert!(status.success(), "runMiss failed:\n{err}");
        assert_eq!(read(&dir, "miss.out"), "a ran\n", "runMiss stdout:\n{err}");
        assert!(!err.contains("changed after its check"), "runMiss:\n{err}");
        assert_meta_overwritten(&dir, "runMiss");
    }

    // 2. Warm `lsc build` + cold `lsc/run` (`builtEntry`).
    {
        let dir = workspace("meta-other-built-entry");
        let built_out = dir.join("built-bin");
        let mut build = spawn_grouped(
            lsc_command(&dir, &["build", "a.lsc", "-o", built_out.to_str().unwrap()], &[])
                .stdin(Stdio::null())
                .stdout(File::create(dir.join("build.out")).unwrap())
                .stderr(File::create(dir.join("build.err")).unwrap()),
        );
        let status = wait_bounded(&mut build, "builtEntry build", 300);
        assert!(status.success(), "builtEntry build:\n{}", read(&dir, "build.err"));
        assert!(!run_dir(&dir).exists(), "builtEntry: run cache should start cold");
        let mut child = start_run(&dir, "a", "built", &hook);
        let status = wait_bounded(&mut child, "builtEntry meta-other", 300);
        let err = read(&dir, "built.err");
        assert!(status.success(), "builtEntry failed:\n{err}");
        assert_eq!(read(&dir, "built.out"), "a ran\n", "builtEntry stdout:\n{err}");
        assert!(err.contains("lsc run: cache hit"), "builtEntry should hit build cache:\n{err}");
        assert!(!err.contains("changed after its check"), "builtEntry:\n{err}");
        assert_meta_overwritten(&dir, "builtEntry");
    }

    // 3. Cold `lsc test` (`buildNativeTest`).
    {
        let dir = workspace("meta-other-build-native-test");
        let mut child = spawn_grouped(
            lsc_command(&dir, &["test", "--timeout", "10m", "a.lsc"], &hook)
                .stdin(Stdio::null())
                .stdout(File::create(dir.join("test.out")).unwrap())
                .stderr(File::create(dir.join("test.err")).unwrap()),
        );
        let status = wait_bounded(&mut child, "buildNativeTest meta-other", 300);
        let out = read(&dir, "test.out");
        let err = read(&dir, "test.err");
        assert!(status.success(), "buildNativeTest failed:\nstdout:\n{out}\nstderr:\n{err}");
        assert!(!out.contains("changed after its check"), "buildNativeTest stdout:\n{out}");
        assert!(!err.contains("changed after its check"), "buildNativeTest stderr:\n{err}");
        assert_meta_overwritten(&dir, "buildNativeTest");
    }
}

/// Two distinct run names (`alpha` and `beta`) sharing the same run-cache key
/// each keep their own `<key>.<name>.meta` and `<key>.<name>.meta.id`, so
/// installing the second never invalidates the first, both subsequent runs
/// hit without rebuilding, and pruning evicts the key folder together with
/// every per-run-name meta and seal file.
#[test]
fn distinct_run_names_under_one_key_both_hit_and_prune_cleans_all_metas() {
    let _cleanup = Cleanup;
    let dir = workspace("distinct-names-per-meta");
    let alpha_dir = dir.join("alpha");
    let beta_dir = dir.join("beta");
    std::fs::create_dir_all(&alpha_dir).unwrap();
    std::fs::create_dir_all(&beta_dir).unwrap();
    std::fs::write(alpha_dir.join("main.lsc"), A).unwrap();
    std::fs::write(beta_dir.join("main.lsc"), A).unwrap();

    let run_in = |sub: &Path, tag: &str, extra: &[(&str, &str)]| -> String {
        let mut child = spawn_grouped(
            lsc_command(&dir, &["run", "main.lsc"], extra)
                .current_dir(sub)
                .stdin(Stdio::null())
                .stdout(File::create(dir.join(format!("{tag}.out"))).unwrap())
                .stderr(File::create(dir.join(format!("{tag}.err"))).unwrap()),
        );
        let status = wait_bounded(&mut child, tag, 300);
        let err = read(&dir, &format!("{tag}.err"));
        assert!(status.success(), "{tag} failed:\n{err}");
        assert_eq!(read(&dir, &format!("{tag}.out")), "a ran\n", "{tag}:\n{err}");
        err
    };

    // 1. Install `alpha` under `<key>/alpha` + `<key>.alpha.meta`.
    let err1 = run_in(&alpha_dir, "alpha-1", &[("LSC_RUN_CACHE_WAIT_S", "0")]);
    assert!(err1.contains("lsc run: cache miss"), "alpha-1:\n{err1}");
    let mut key = None;
    for entry in std::fs::read_dir(run_dir(&dir)).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap().to_string();
        if file.len() == 64 && path.is_dir() && path.join("alpha").exists() {
            key = Some(file);
        }
    }
    let key = key.expect("alpha-1 kept an entry");
    let alpha_meta = run_dir(&dir).join(format!("{key}.alpha.meta"));
    let alpha_seal = run_dir(&dir).join(format!("{key}.alpha.meta.id"));
    assert!(alpha_meta.exists(), "missing {}", alpha_meta.display());
    assert!(alpha_seal.symlink_metadata().is_ok(), "missing {}", alpha_seal.display());

    // 2. Hide `alpha`'s meta temporarily (without touching `<key>/alpha`'s
    //    inode or ctime) so `beta` deterministically installs `<key>/beta`
    //    and `<key>.beta.meta` under the same `<key>`, as happens when two
    //    names build concurrently under `LSC_RUN_CACHE_WAIT_S=0`.
    let saved_alpha_meta = run_dir(&dir).join("saved-alpha-meta");
    std::fs::rename(&alpha_meta, &saved_alpha_meta).unwrap();
    let err2 = run_in(&beta_dir, "beta-1", &[("LSC_RUN_CACHE_WAIT_S", "0")]);
    assert!(err2.contains("lsc run: cache miss"), "beta-1:\n{err2}");
    std::fs::rename(&saved_alpha_meta, &alpha_meta).unwrap();

    let beta_meta = run_dir(&dir).join(format!("{key}.beta.meta"));
    let beta_seal = run_dir(&dir).join(format!("{key}.beta.meta.id"));
    assert!(run_dir(&dir).join(&key).join("alpha").exists(), "alpha binary missing");
    assert!(run_dir(&dir).join(&key).join("beta").exists(), "beta binary missing");
    assert!(beta_meta.exists(), "missing {}", beta_meta.display());
    assert!(beta_seal.symlink_metadata().is_ok(), "missing {}", beta_seal.display());

    // Clear manifests so both subsequent runs exercise the run-cache lookup
    // directly (checking `<key>/<name>` against `<key>.<name>.meta`).
    for entry in std::fs::read_dir(run_dir(&dir)).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if name.ends_with(".manifest") || name.ends_with(".manifest.id") {
            let _ = std::fs::remove_file(&path);
        }
    }

    // 3. Both `alpha` and `beta` must hit their own `<key>/<name>` without
    //    rebuilding: each hit renews only its own `<key>.<name>.meta` inode
    //    (`renew_window: false`) while leaving the other name's meta untouched.
    use std::os::unix::fs::MetadataExt;
    let alpha_ino_before = std::fs::metadata(&alpha_meta).unwrap().ino();
    let beta_ino_before = std::fs::metadata(&beta_meta).unwrap().ino();
    let err3 = run_in(&alpha_dir, "alpha-2", &[]);
    assert!(err3.contains("lsc run: cache hit"), "alpha-2 should hit:\n{err3}");
    assert!(!err3.contains("lsc run: cache miss"), "alpha-2 rebuilt:\n{err3}");
    let alpha_ino_after = std::fs::metadata(&alpha_meta).unwrap().ino();
    let beta_ino_mid = std::fs::metadata(&beta_meta).unwrap().ino();
    assert_ne!(alpha_ino_after, alpha_ino_before, "alpha-2 did not hit/renew alpha.meta");
    assert_eq!(beta_ino_mid, beta_ino_before, "alpha-2 unexpectedly touched beta.meta");

    let err4 = run_in(&beta_dir, "beta-2", &[]);
    assert!(err4.contains("lsc run: cache hit"), "beta-2 should hit:\n{err4}");
    assert!(!err4.contains("lsc run: cache miss"), "beta-2 rebuilt:\n{err4}");
    let alpha_ino_final = std::fs::metadata(&alpha_meta).unwrap().ino();
    let beta_ino_after = std::fs::metadata(&beta_meta).unwrap().ino();
    assert_ne!(beta_ino_after, beta_ino_mid, "beta-2 did not hit/renew beta.meta");
    assert_eq!(alpha_ino_final, alpha_ino_after, "beta-2 unexpectedly touched alpha.meta");

    // 4. Prune by running another program with `LSC_RUN_CACHE_MAX_BYTES=1`:
    //    `<key>/` and all per-run-name meta and seal files must be removed.
    let other_dir = dir.join("other");
    std::fs::create_dir_all(&other_dir).unwrap();
    std::fs::write(other_dir.join("main.lsc"), "fn main[log]():\n  log(\"other\")\n").unwrap();
    let mut other = spawn_grouped(
        lsc_command(&dir, &["run", "main.lsc"], &[("LSC_RUN_CACHE_MAX_BYTES", "1")])
            .current_dir(&other_dir)
            .stdin(Stdio::null())
            .stdout(File::create(dir.join("other.out")).unwrap())
            .stderr(File::create(dir.join("other.err")).unwrap()),
    );
    let status = wait_bounded(&mut other, "prune-other", 300);
    assert!(status.success(), "prune-other:\n{}", read(&dir, "other.err"));
    assert!(!run_dir(&dir).join(&key).exists(), "pruned key folder still present");
    assert!(!alpha_meta.exists(), "pruned alpha meta still present");
    assert!(alpha_seal.symlink_metadata().is_err(), "pruned alpha seal still present");
    assert!(!beta_meta.exists(), "pruned beta meta still present");
    assert!(beta_seal.symlink_metadata().is_err(), "pruned beta seal still present");
}

/// Concurrent same-name `lsc run` processes under `LSC_RUN_CACHE_WAIT_S=0`
/// upgrading an existing legacy entry (`<key>/a` with only legacy `<key>.meta`
/// and `<key>.id`, no `<key>.a.meta`) must all succeed with zero
/// `changed after its check` errors and leave `<key>.a.meta` sealed to the
/// winning `<key>/a` inode so the next run hits immediately.
#[test]
fn concurrent_same_name_upgrade_from_legacy_meta_with_wait_zero_succeeds() {
    let _cleanup = Cleanup;
    let dir = workspace("wait-zero-legacy-upgrade");
    // 1. Seed once to discover `<key>` and create `<key>/a`.
    let mut seed = start_run(&dir, "a", "seed", &[]);
    let status = wait_bounded(&mut seed, "legacy seed", 300);
    assert!(status.success(), "legacy seed:\n{}", read(&dir, "seed.err"));
    let mut key = None;
    for entry in std::fs::read_dir(run_dir(&dir)).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap().to_string();
        if file.len() == 64 && path.is_dir() && path.join("a").exists() {
            key = Some(file);
        }
    }
    let key = key.expect("legacy seed kept <key>/a");
    // Convert `<key>.a.meta` / `.a.meta.id` to legacy `<key>.meta` / `<key>.id`
    // and clear manifests so `<key>/a` exists on disk without `<key>.a.meta`.
    let run = run_dir(&dir);
    std::fs::rename(run.join(format!("{key}.a.meta")), run.join(format!("{key}.meta"))).unwrap();
    std::fs::rename(run.join(format!("{key}.a.meta.id")), run.join(format!("{key}.id"))).unwrap();
    for entry in std::fs::read_dir(run_dir(&dir)).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if name.ends_with(".manifest") || name.ends_with(".manifest.id") {
            let _ = std::fs::remove_file(&path);
        }
    }

    // 2. Launch 8 concurrent same-name runs with `LSC_RUN_CACHE_WAIT_S=0`.
    let count = 8;
    let mut tags = Vec::new();
    let mut children = Vec::new();
    for i in 0..count {
        let tag = format!("legacy-{i}");
        children.push(start_run(&dir, "a", &tag, &[("LSC_RUN_CACHE_WAIT_S", "0")]));
        tags.push(tag);
    }
    let errs = finished(&dir, children, &tags, "a ran\n");
    for (tag, err) in tags.iter().zip(&errs) {
        assert!(!err.contains("changed after its check"), "{tag}:\n{err}");
    }

    // 3. Clear manifests and verify the next run hits `<key>/a` + `<key>.a.meta`.
    for entry in std::fs::read_dir(run_dir(&dir)).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if name.ends_with(".manifest") || name.ends_with(".manifest.id") {
            let _ = std::fs::remove_file(&path);
        }
    }
    let mut after = start_run(&dir, "a", "after", &[]);
    let status = wait_bounded(&mut after, "after legacy upgrade", 300);
    let err = read(&dir, "after.err");
    assert!(status.success(), "after:\n{err}");
    assert_eq!(read(&dir, "after.out"), "a ran\n", "after:\n{err}");
    assert!(err.contains("lsc run: cache hit"), "after should hit upgraded entry:\n{err}");
    assert!(!err.contains("lsc run: cache miss"), "after should not rebuild:\n{err}");
}
