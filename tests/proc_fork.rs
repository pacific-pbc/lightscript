//! `proc.fork()` (docs/reference.md, "Processes", item 14). fork(2)
//! copies only the thread that calls it, so the runtime forks on its supervisor once every
//! other thread is parked holding no lock (runtime/tasks.lsc, `forkServe`;
//! runtime/processes.lsc, `forkHold`). These tests run native programs on
//! Linux:
//!
//! 1. A stress run: 20 rounds in one process, each of which first runs
//!    four CPU tasks at once, an X25519 key on an I/O thread, a file read,
//!    a file lock taken and let go, a `tied:` child started and waited (the
//!    tie thread), a signal wait (the signal thread, which `signals` in
//!    `main` starts) and a sleep on the readiness thread, with an exit
//!    cleanup filed (no cleanup thread: a `main` that holds `signals` runs
//!    its cleanups at its own exit), then forks. The child counts its threads,
//!    does the same work again on threads of its own, and exits with its
//!    own status; the parent waits for it. No round may hang (the whole run
//!    has 120 s), every child must end 0, and at the end the parent has no
//!    child left (`proc.children`): no zombie.
//! 2. The refusals, each an `IoError` that names its cause: another live
//!    task, a child process not yet reaped, a locked byte range, a
//!    narrowed `proc`, and threads that never settle (the 5 s limit, in a
//!    hook build).
//! 3. A lock the parent holds stays held when the child closes its copy,
//!    and a Unix listener's socket file stays the parent's too.
//! 4. The cleanup thread: in a program whose `main` does not hold
//!    `signals`, a child gets a cleanup thread and pipe of its own, so a
//!    signal to the child runs the child's cleanups and leaves the
//!    parent's alone.
//! 5. The tie: a child whose parent is killed ends too.
//! 6. The checker's rules and the node target's refusal.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// The stress program. `busy` runs four tasks that spin for `ms` ms, then
/// an X25519 key, whose engine runs on an I/O thread, a read of
/// /proc/self/status on the task's worker, a lock on a file in `dir` taken
/// and closed, a `tied:` /bin/true started and waited, a 1 ms wait for a
/// signal, and a 1 ms sleep, which the readiness thread ends: 4 when all
/// of it worked.
const STRESS_SOURCE: &str = "fn spin[clock](until: int) -> int:
  let n = 0
  while clock.monoMs() < until:
    now n = n.add(1, saturate)
  n

fn threadCount[fs]() -> int:
  text <= fs.readTextStrict(\"/proc/self/status\")
  if text is IoError: return -1
  for line in text.split(\"\\n\"):
    rest = line.stripPrefix(\"Threads:\")
    if rest is str:
      n = int.parse(rest.trim())
      if n is int: return n
  -1

fn busy[task, clock, fs, proc, signals](ms: int, dir: str) -> int:
  until = clock.monoMs().add(ms, saturate)
  handles = [task spin(until), task spin(until), task spin(until), task spin(until)]
  counts <= handles
  key = crypto.x25519PublicKey(Bytes(size: 32, fill: uint8(9)))
  if key is crypto.CryptoError: return -1
  status <= fs.readTextStrict(\"/proc/self/status\")
  if status is IoError: return -2
  lock <= fs.lock(dir + \"/busy.lock\", timeout_ms: 1000)
  if lock is IoError: return -3
  now lock.close()
  started <= proc.start(\"/bin/true\", args: [], tied: true)
  if started is IoError: return -4
  ended <= started.wait()
  if ended is IoError: return -5
  _ <= signals.next(timeout_ms: 1)
  await clock.sleepMs(1)
  counts.length()

fn main[task, clock, fs, proc, signals, log, args]() -> int in 0..255:
  rounds = int.parse(args.list().get(0) ?: \"\") catch 20
  dir = args.list().get(1) ?: \".\"
  cleanup = fs.removeOnExit(dir + \"/gone\")
  if cleanup is IoError: return 1
  let i = 0
  while i < rounds:
    before <= busy(20, dir)
    if before != 4:
      log(f'parent work failed: ${before}')
      return 1
    parent_threads <= threadCount()
    forked <= proc.fork()
    if forked is IoError:
      log(f'fork failed: ${forked.message}')
      return 1
    if forked is null:
      first <= threadCount()
      done <= busy(10, dir)
      log(f'child ${i}: threads ${first}, work ${done}')
      return if done == 4: 0 else: 3
    status <= forked.wait()
    if status is IoError:
      log(f'wait failed: ${status.message}')
      return 1
    log(f'round ${i}: parent threads ${parent_threads}, child ended ${status}')
    if status != 0: return 1
    now i = i + 1
  kids <= proc.children(proc.selfPid())
  if kids is IoError:
    log(f'children failed: ${kids.message}')
    return 1
  log(f'children left: ${kids.length()}')
  0
";

/// The refusals: a fork while another task lives, while a started child
/// runs, while a file's byte range is locked, and under a narrowed `proc`. Each prints its member's name and
/// its message.
const REFUSED_SOURCE: &str = "fn nap[clock]() -> int:
  await clock.sleepMs(300)
  1

fn shown(e: IoError) -> str:
  if e is InvalidError: return f'InvalidError: ${e.message}'
  if e is SandboxError: return f'SandboxError: ${e.message}'
  f'other: ${e.message}'

fn narrowed[proc]() -> str:
  forked <= proc.fork()
  if forked is IoError: return shown(forked)
  if forked is null: return \"null\"
  \"process\"

fn main[task, clock, proc, fs, log, args]() -> int in 0..255:
  h = task nap()
  forked <= proc.fork()
  _ <= h
  if forked is IoError: log(f'task: ${shown(forked)}') else: return 9
  started <= proc.start(\"/bin/sleep\", args: [\"1\"])
  if started is IoError: return 1
  again <= proc.fork()
  if again is IoError: log(f'child: ${shown(again)}') else: return 9
  _ <= started.wait()
  file <= fs.open(args.list().get(0) ?: \"\", write: true, create: true, noFollow: false)
  if file is IoError: return 1
  got <= file.lock(0, 1, shared: false)
  if got is IoError: return 1
  ranged <= proc.fork()
  if ranged is IoError: log(f'range: ${shown(ranged)}') else: return 9
  _ <= file.unlock(0, 1)
  under <= narrowed[proc.only(\"/bin/true\")]()
  log(f'narrowed: ${under}')
  0
";

/// The cleanup thread across the fork. `main` holds no `signals`, so a
/// program that files a cleanup starts the cleanup thread at its start,
/// which ends the program on SIGHUP,
/// SIGINT or SIGTERM after running its cleanups. The parent files the
/// removal of parent.txt and forks; the child files the removal of
/// child.txt, writes it, and sleeps. The parent sends the child SIGHUP and
/// waits: the child's own cleanup thread must have run the child's cleanup
/// and left the parent's alone.
/// The settle limit: in a `--test-clock-hook` build with
/// LSC_TEST_FORK_UNSETTLED set, the supervisor takes the threads as never
/// settling (runtime/tasks.lsc, `forkUnsettledHook`), so the fork waits
/// out its 5 s and is refused. The program then goes on: it prints the
/// refusal and how many children it has, and exits 0.
const UNSETTLED_SOURCE: &str = "fn main[proc, log]() -> int in 0..255:
  forked <= proc.fork()
  if forked is null: return 8
  if forked is TimedOutError:
    log(f'TimedOutError: ${forked.message}')
  elif forked is IoError:
    log(f'other: ${forked.message}')
    return 1
  else:
    return 9
  kids <= proc.children(proc.selfPid())
  if kids is IoError: return 1
  log(f'children: ${kids.length()}')
  0
";

const CLEANUP_SOURCE: &str = "fn main[fs, proc, clock, log, args]() -> int in 0..255:
  dir = args.list().get(0) ?: \".\"
  mine = dir + \"/parent.txt\"
  theirs = dir + \"/child.txt\"
  wrote <= fs.writeText(mine, \"parent\")
  if wrote is IoError: return 1
  kept = fs.removeOnExit(mine)
  if kept is IoError: return 1
  forked <= proc.fork()
  if forked is IoError:
    log(f'fork failed: ${forked.message}')
    return 2
  if forked is null:
    own = fs.removeOnExit(theirs)
    if own is IoError: return 3
    made <= fs.writeText(theirs, \"child\")
    if made is IoError: return 3
    await clock.sleepMs(60000)
    return 4
  let waited = 0
  while waited < 10000:
    there <= fs.exists(theirs)
    if there is bool:
      if there: break
    await clock.sleepMs(10)
    now waited = waited + 10
  sent = proc.sendSignal(forked, \"hup\")
  if sent is IoError: return 5
  status <= forked.wait()
  if status is IoError: return 6
  child_left <= fs.exists(theirs)
  parent_left <= fs.exists(mine)
  let removed = \"no\"
  if child_left is bool:
    if not child_left: now removed = \"yes\"
  let kept_too = \"no\"
  if parent_left is bool:
    if parent_left: now kept_too = \"yes\"
  log(f'child ended ${status}; child file removed: ${removed}; parent file kept: ${kept_too}')
  0
";

/// The tie: the parent prints its child's pid and waits for it; the child
/// sleeps for a minute.
const TIED_SOURCE: &str = "fn main[clock, proc, log]() -> int in 0..255:
  forked <= proc.fork()
  if forked is IoError:
    log(f'fork failed: ${forked.message}')
    return 1
  if forked is null:
    await clock.sleepMs(60000)
    return 0
  log(f'child ${forked.pid}')
  _ <= forked.wait()
  0
";

/// A lock across the fork: the parent holds `fs.lock`'s lock, the child
/// closes its copy and exits, and the parent then tries the lock through a
/// second open of the file, which finds it still held.
const LOCK_SOURCE: &str = "fn main[fs, proc, log, args]() -> int in 0..255:
  path = args.list().get(0) ?: \"\"
  held <= fs.lock(path, timeout_ms: 1000)
  if held is IoError: return 1
  forked <= proc.fork()
  if forked is IoError: return 2
  if forked is null:
    now held.close()
    return 0
  status <= forked.wait()
  if status is IoError: return 3
  if status != 0: return 5
  other <= fs.tryLock(path)
  if other is IoError: return 4
  log(if other is null: \"the parent still holds the lock\" else: \"the child let the lock go\")
  0
";

/// A Unix listener across the fork: the child closes its copy and exits;
/// the socket file must still be there for the parent, which removes it
/// with its own close (runtime/streams.lsc, `unlinkClosed`).
const LISTENER_SOURCE: &str = "fn main[fs, listen, proc, log, args]() -> int in 0..255:
  path = args.list().get(0) ?: \"\"
  l <= listen.unix(path)
  if l is IoError: return 1
  forked <= proc.fork()
  if forked is IoError: return 2
  if forked is null:
    now l.close()
    return 0
  status <= forked.wait()
  if status is IoError: return 3
  if status != 0: return 5
  kept <= fs.exists(path)
  now l.close()
  gone <= fs.exists(path)
  log(f'after the child: ${kept is bool and kept}; after the parent: ${gone is bool and gone}')
  0
";

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc-fork")
        .join(std::process::id().to_string())
        .join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// `source` built by the lsc under test in `dir`.
fn build(dir: &Path, source: &str) -> PathBuf {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let built = lsc(dir, &["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(built.status.success(), "lsc build: {}", String::from_utf8_lossy(&built.stderr));
    exe
}

/// As `build`, a dev build with the test-only `--test-clock-hook`, so the
/// program reads the runtime's `LSC_TEST_*` hooks.
fn build_hooked(dir: &Path, source: &str) -> PathBuf {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let built = lsc(
        dir,
        &["build", "--dev", "--test-clock-hook", src.to_str().unwrap(), "-o", exe.to_str().unwrap()],
    );
    assert!(built.status.success(), "lsc build: {}", String::from_utf8_lossy(&built.stderr));
    exe
}

fn shown(out: &Output) -> String {
    format!(
        "{:?}\nstdout:\n{}stderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// The program's output, or a failure once `limit` passes: the run is
/// killed then, so a deadlock fails the test rather than hanging it.
fn run_within(command: &mut Command, limit: Duration) -> Output {
    let mut child =
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > limit {
            child.kill().unwrap();
            let out = child.wait_with_output().unwrap();
            panic!("the run did not end within {limit:?}: a deadlock?\n{}", shown(&out));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

/// 20 forks in one process, each after parallel tasks, an I/O thread's
/// call, a file read, a lock, a tied child, a signal wait and a sleep, with
/// the signal thread running, each child doing the same on
/// threads of its own: no hang, every child ends 0, its thread count is
/// that of the threads it started itself, and no child is left.
#[cfg(target_os = "linux")]
#[test]
fn twenty_forks_after_parallel_work_end_cleanly() {
    let dir = scratch("stress");
    let exe = build(&dir, STRESS_SOURCE);
    let mut command = Command::new(&exe);
    command.arg("20").arg(&dir).env("LSC_CPU_WORKERS", "4");
    let out = run_within(&mut command, Duration::from_secs(120));
    assert!(out.status.success(), "{}", shown(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut children = 0;
    let mut rounds = 0;
    let (mut child_threads, mut parent_threads) = (Vec::new(), Vec::new());
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("child ") {
            // "child <i>: threads <n>, work 4": the supervisor, the worker
            // the forking task resumed on, the signal thread the child
            // starts again for itself, and at most the I/O thread
            // its first read may have started; the parent's other workers
            // and helper threads did not come along.
            let threads: u32 =
                rest.split("threads ").nth(1).unwrap().split(',').next().unwrap().parse().unwrap();
            assert!((2..=5).contains(&threads), "a child began with {threads} threads\n{}", shown(&out));
            assert!(rest.ends_with("work 4"), "{}", shown(&out));
            child_threads.push(threads);
            children += 1;
        } else if let Some(rest) = line.strip_prefix("round ") {
            assert!(rest.ends_with("child ended 0"), "{}", shown(&out));
            let threads: u32 =
                rest.split("parent threads ").nth(1).unwrap().split(',').next().unwrap().parse().unwrap();
            assert!(threads >= 4, "the parent held only {threads} threads before its fork\n{}", shown(&out));
            parent_threads.push(threads);
            rounds += 1;
        }
    }
    assert_eq!((children, rounds), (20, 20), "{}", shown(&out));
    let (most, fewest) = (child_threads.iter().max(), parent_threads.iter().min());
    assert!(most < fewest, "a child began with as many threads as its parent\n{}", shown(&out));
    assert!(stdout.ends_with("children left: 0\n"), "{}", shown(&out));
    // For the PR's record (`--nocapture`).
    eprintln!("20 forks: child threads {child_threads:?}, parent threads before them {parent_threads:?}");
}

/// Each refusal is an `IoError` that names its cause, and no child is
/// made.
#[cfg(target_os = "linux")]
#[test]
fn a_fork_with_another_task_or_child_or_a_narrowed_proc_is_refused() {
    let dir = scratch("refused");
    let exe = build(&dir, REFUSED_SOURCE);
    let out = run_within(Command::new(&exe).arg(dir.join("ranges")), Duration::from_secs(60));
    assert!(out.status.success(), "{}", shown(&out));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "task: InvalidError: proc.fork: another task is live; the forking task must be the program's only one\n\
         child: InvalidError: proc.fork: a child process this program started has not been reaped; wait for it first\n\
         range: InvalidError: proc.fork: a file's byte range is locked (`FileHandle.lock`), which the child would not hold\n\
         narrowed: SandboxError: permission denied\n",
        "{}",
        shown(&out)
    );
}

/// Threads that never settle: the fork waits out `forkPatience`'s 5 s and
/// is refused with `TimedOutError`, no child is made, and the program goes
/// on to exit 0.
#[cfg(target_os = "linux")]
#[test]
fn a_fork_whose_threads_never_settle_times_out() {
    let dir = scratch("unsettled");
    let exe = build_hooked(&dir, UNSETTLED_SOURCE);
    let start = Instant::now();
    let out = run_within(Command::new(&exe).env("LSC_TEST_FORK_UNSETTLED", "1"), Duration::from_secs(60));
    let took = start.elapsed();
    assert!(out.status.success(), "{}", shown(&out));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "TimedOutError: proc.fork: the runtime's threads did not settle within 5 s\n\
         children: 0\n",
        "{}",
        shown(&out)
    );
    assert!(took >= Duration::from_secs(5), "refused after {took:?}, before the 5 s limit\n{}", shown(&out));
}

/// A `FileLock` the parent held stays the parent's when the child closes
/// its copy: the one flock lock both copies share is not unlocked.
#[cfg(target_os = "linux")]
#[test]
fn a_childs_close_leaves_the_parents_lock_held() {
    let dir = scratch("lock");
    let exe = build(&dir, LOCK_SOURCE);
    let path = dir.join("held.lock");
    let out = run_within(Command::new(&exe).arg(&path), Duration::from_secs(60));
    assert!(out.status.success(), "{}", shown(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "the parent still holds the lock\n", "{}", shown(&out));
}

/// A Unix listener the parent bound keeps its socket file when the child
/// closes its copy: only the process that bound it removes the path. A
/// forked build server child (compiler/lsc/server.lsc) used to remove its
/// parent's socket this way as it returned.
#[cfg(target_os = "linux")]
#[test]
fn a_childs_close_leaves_the_parents_socket_file() {
    let dir = scratch("listener");
    let exe = build(&dir, LISTENER_SOURCE);
    let path = dir.join("l.sock");
    let out = run_within(Command::new(&exe).arg(&path), Duration::from_secs(60));
    assert!(out.status.success(), "{}", shown(&out));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "after the child: true; after the parent: false\n",
        "{}",
        shown(&out)
    );
}

/// A forked child's cleanups are its own: a SIGHUP to the child, which the
/// child's own cleanup thread takes, removes the child's file and not the
/// parent's, and the child does not sleep out its minute (status 4). The
/// parent's cleanup then runs at the parent's own exit.
#[cfg(target_os = "linux")]
#[test]
fn a_forked_childs_cleanups_are_its_own() {
    let dir = scratch("cleanup");
    let exe = build(&dir, CLEANUP_SOURCE);
    let out = run_within(Command::new(&exe).arg(&dir), Duration::from_secs(60));
    assert!(out.status.success(), "{}", shown(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let expected = "; child file removed: yes; parent file kept: yes\n";
    assert!(stdout.contains(expected), "{}", shown(&out));
    let slept = stdout.contains("child ended 4;");
    assert!(!slept, "the child slept out its minute\n{}", shown(&out));
    let parent_file = dir.join("parent.txt");
    assert!(!parent_file.exists(), "the parent's cleanup did not run at its exit\n{}", shown(&out));
}

/// The child is tied to its parent: once the parent is killed, the child
/// ends too (PR_SET_PDEATHSIG), and does not sleep out its minute.
#[cfg(target_os = "linux")]
#[test]
fn a_forked_child_ends_with_its_parent() {
    use std::io::{BufRead, BufReader};
    let exe = build(&scratch("tied"), TIED_SOURCE);
    let mut parent = Command::new(&exe).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(parent.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let shown_pid = line.trim().strip_prefix("child ").unwrap_or_else(|| panic!("no pid: {line:?}"));
    let pid: u32 = shown_pid.parse().unwrap();
    assert!(Path::new(&format!("/proc/{pid}")).exists(), "the child {pid} is not running");
    parent.kill().unwrap();
    parent.wait().unwrap();
    let start = Instant::now();
    // Gone, or a zombie until its new parent reaps it.
    let ended = || match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => true,
        Ok(stat) => stat.rsplit(')').next().unwrap_or("").trim_start().starts_with('Z'),
    };
    while !ended() {
        assert!(start.elapsed() < Duration::from_secs(10), "the child {pid} outlived its parent by 10 s");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `proc.fork()` needs `proc`, takes no operand, and waits; the node
/// target refuses it when it builds.
#[test]
fn fork_needs_proc_takes_nothing_waits_and_is_native_only() {
    let dir = scratch("check");
    let refused = [
        ("fn main[log]():\n  r <= proc.fork()\n", "`proc.fork` needs `proc`; `main` does not hold it"),
        ("fn main[proc]():\n  r <= proc.fork(1)\n", "takes 0 arguments"),
    ];
    for (n, (source, expected)) in refused.iter().enumerate() {
        let src = dir.join(format!("refused{n}.lsc"));
        std::fs::write(&src, source).unwrap();
        let out = lsc(&dir, &["check", src.to_str().unwrap()]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let as_expected = !out.status.success() && stderr.contains(expected);
        assert!(as_expected, "{source}\nexpected {expected}\n{stderr}");
    }
    let src = dir.join("node.lsc");
    let node = "fn main[proc]() -> int in 0..255:\n  r <= proc.fork()\n  if r is IoError: 1 else: 0\n";
    std::fs::write(&src, node).unwrap();
    let script = dir.join("node.mjs");
    let (src, script) = (src.to_str().unwrap(), script.to_str().unwrap());
    let out = lsc(&dir, &["build", "--target", "node", "--main", src, "-o", script]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the node build succeeded");
    assert!(stderr.contains("`proc.fork` is native only: node cannot fork its own process"), "{stderr}");
}
