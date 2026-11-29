//! The native runtime starts its threads when work needs them
//! (runtime/tasks.lsc, `lazyThreads`). Three tests count the threads of a
//! program anywhere /proc is: one that spawns no task, one that wants a
//! worker and an I/O thread at once, and one whose long tasks never wait.
//! One, `two_tasks_that_give_way_at_once_run_on_two_workers`, needs no
//! cgroup and counts no threads: it checks that two tasks spawned together
//! end on two workers. The others run a
//! program in a cgroup that lets the process hold only a few threads (a
//! systemd user scope with `TasksMax=`, its `pids.max`), so a thread start
//! fails with EAGAIN where the host would run out of threads.
//!
//! Linux only; the cgroup tests only where `systemd-run --user --scope`
//! starts a scope whose `pids.max` is the cap, and elsewhere each says why
//! it skipped.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// CPU work on four tasks, so the runtime wants a second worker, then an
/// X25519 public key, whose engine runs on an I/O thread
/// (`lsc_system_call`, runtime/tasks.lsc; compiler/lsc2/lower_crypto.lsc).
/// A file read would not do: lsc2 runs `fs` calls on the task's worker,
/// with no I/O thread. `spun` before the key shows `main` ran its CPU
/// work.
const SOURCE: &str = "fn spin[clock](until: int) -> int:
  let n = 0
  while clock.monoMs() < until:
    now n = n.add(1, saturate)
  n

fn main[task, clock, log]():
  until = clock.monoMs() + 200
  handles = [task spin(until), task spin(until), task spin(until), task spin(until)]
  counts <= handles
  _ <= log.out(f'spun: ${counts.length()}')
  key = crypto.x25519PublicKey(Bytes(size: 32, fill: uint8(9)))
  if key is crypto.CryptoError:
    _ <= log.out(f'key failed: ${key.message}')
  else:
    _ <= log.out(f'key: ${key.length()} bytes')
";

/// A program that spawns no task and makes no call that needs an I/O
/// thread: it prints its own `Threads:` line from /proc/self/status, which
/// it reads on its worker (lsc2 runs `fs` calls there).
const EMPTY_SOURCE: &str = "fn main[fs, log]():
  text <= fs.readTextStrict(\"/proc/self/status\")
  if text is IoError:
    _ <= log.out(f'no status: ${text.message}')
  else:
    for line in text.split(\"\\n\"):
      if line.startsWith(\"Threads:\"):
        _ <= log.out(line)
";

/// A task that wants a second worker and, at once, a call that wants an
/// I/O thread: `main` spawns two spinning tasks while it holds the only
/// worker. The first goes to its worker's next slot; spawning the second
/// moves the first to the shared queue (`makeNext`), and finding no worker
/// asleep, that asks for a second worker (`wakeShared`, `wantWorker`).
/// Then `main` makes an X25519 key, whose engine runs on an I/O thread, so
/// its call asks for one (`wantIo`), possibly before the supervisor has
/// served the worker request. Then it prints its `Threads:` line.
const BOTH_SOURCE: &str = "fn spin[clock](until: int) -> int:
  let n = 0
  while clock.monoMs() < until:
    now n = n.add(1, saturate)
  n

fn main[task, clock, fs, log]():
  until = clock.monoMs() + 20
  h = task spin(until)
  g = task spin(until)
  key = crypto.x25519PublicKey(Bytes(size: 32, fill: uint8(9)))
  _ <= h
  _ <= g
  text <= fs.readTextStrict(\"/proc/self/status\")
  if text is IoError:
    _ <= log.out(f'no status: ${text.message}')
  else:
    _ <= log.out(f'key: ${key is Bytes}')
    for line in text.split(\"\\n\"):
      if line.startsWith(\"Threads:\"):
        _ <= log.out(line)
";

/// Long tasks that never wait: `main` spawns as many as its first argument
/// says, each spinning and reading the process's `Threads:` count every
/// 2 ms until it reaches the second argument or 10 s pass, then prints the
/// count. Each task holds its worker, so the count reaches the target only
/// if every task gets a worker of its own.
const LONG_SOURCE: &str = "fn threadCount[fs]() -> int:
  text <= fs.readTextStrict(\"/proc/self/status\")
  if text is IoError: return -1
  for line in text.split(\"\\n\"):
    rest = line.stripPrefix(\"Threads:\")
    if rest is str:
      n = int.parse(rest.trim())
      if n is int: return n
  -1

fn hold[fs, clock](want: int, deadline: int) -> int:
  let seen = -1
  while seen < want and clock.monoMs() < deadline:
    next = clock.monoMs().add(2, saturate)
    while clock.monoMs() < next:
      pass
    now seen <= threadCount()
  seen

fn main[task, fs, clock, log, args]():
  a = args.list()
  tasks = int.parse(a.get(0) ?: \"\") catch 0
  want = int.parse(a.get(1) ?: \"\") catch 0
  deadline = clock.monoMs().add(10000, saturate)
  mut handles: List<Task<int>> = []
  let i = 0
  while i < tasks.clamp(0, 1024):
    now handles.push(task hold(want, deadline))
    now i = i + 1
  for h in handles:
    _ <= h
  seen <= threadCount()
  _ <= log.out(f'Threads: ${seen}')
";

/// Two tasks that give way within their first millisecond, spawned
/// together on a fresh pool: each reads /proc/thread-self/status on every
/// pass (an `fs` call runs on the task's worker, and the task gives way
/// for it), first until the other has started too (a rendezvous of two
/// channels, polled with `tryReceive` so neither task parks and frees its
/// worker, given up after 10 s), then for 100 ms, and returns the thread
/// it ended on. Without the rendezvous, a host that paused the second
/// worker could let one task end first, and the idle worker then took
/// the other from the shared queue. `main` prints whether both ended on
/// one, or that they never met.
const TWO_SOURCE: &str = "fn threadId[fs]() -> int:
  text <= fs.readTextStrict(\"/proc/thread-self/status\")
  if text is IoError: return -1
  for line in text.split(\"\\n\"):
    rest = line.stripPrefix(\"Pid:\")
    if rest is str:
      n = int.parse(rest.trim())
      if n is int: return n
  -1

fn busy[fs, clock](ms: int in 0..10000, mine: Channel<int>, theirs: Channel<int>) -> int:
  let id <= threadId()
  _ <= mine.trySend(1)
  give_up = clock.monoMs().add(10000, saturate)
  let met = false
  while not met and clock.monoMs() < give_up:
    got <= theirs.tryReceive()
    if got is int:
      now met = true
    else:
      now id <= threadId()
  if not met: return -2
  until = clock.monoMs().add(ms, saturate)
  while clock.monoMs() < until:
    now id <= threadId()
  id

fn main[task, fs, clock, log]():
  to_a = Channel<int>(capacity: 1)
  to_b = Channel<int>(capacity: 1)
  a = task busy(100, to_b, to_a)
  b = task busy(100, to_a, to_b)
  x <= a
  y <= b
  _ <= log.out(
    if x == -2 or y == -2: \"never met\" elif x == y: \"one worker\" else: \"two workers\"
  )
";

/// A command that runs what its arguments name in a transient systemd
/// scope of its own, a cgroup whose `pids.max` is `tasks`: the threads of
/// every process in it, the program's main thread included.
fn in_scope(tasks: u32) -> Command {
    let mut command = Command::new("systemd-run");
    command.args(["--user", "--scope", "--quiet", "--collect", "-p", &format!("TasksMax={tasks}"), "--"]);
    command
}

/// Whether a scope with `TasksMax=3` holds its cap as `pids.max` here,
/// read from inside it; else why not.
fn scopes_cap_threads() -> Result<(), String> {
    let read_max = "group=$(sed -n 's/^0:://p' /proc/self/cgroup); cat \"/sys/fs/cgroup$group/pids.max\"";
    let out = in_scope(3)
        .args(["/bin/sh", "-c", read_max])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("`systemd-run` does not start here: {error}"))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() {
        return Err(format!(
            "`systemd-run --user --scope` cannot start a scope here: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    if text != "3" {
        return Err(format!("a scope's pids.max is {text:?}, not its TasksMax"));
    }
    Ok(())
}

/// A directory of the test `name`'s own, for its source, program and
/// cache, as the tests run at once.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lazy-threads")
        .join(std::process::id().to_string())
        .join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `source` built by the lsc under test in `dir`.
fn build(dir: &Path, source: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "lsc build: {}", String::from_utf8_lossy(&built.stderr));
    exe
}

/// The program in a scope of `tasks` threads, with room for four workers.
fn run_capped(exe: &Path, tasks: u32) -> Output {
    in_scope(tasks)
        .arg(exe)
        .env("LSC_CPU_WORKERS", "4")
        .env_remove("LSC_CPU_WORKERS_LOG")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn shown(out: &Output) -> String {
    format!(
        "{:?}\nstdout:\n{}stderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// A review finding: a program that spawns no task runs on
/// the main thread and the root task's worker, 2 threads, however many
/// CPUs the host has; the eager start held a worker per CPU and four I/O
/// threads besides (69 on a 64-CPU host). No cgroup needed, so this runs
/// wherever cargo's tests run on Linux.
#[cfg(target_os = "linux")]
#[test]
fn a_program_that_spawns_no_task_runs_on_two_threads() {
    let exe = build(&scratch("empty"), EMPTY_SOURCE);
    let out = Command::new(&exe).env_remove("LSC_CPU_WORKERS").stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "{}", shown(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let threads: Vec<&str> = stdout.split_whitespace().collect();
    assert_eq!(threads, ["Threads:", "2"], "{}", shown(&out));
}

/// A review finding: with two workers allowed, a worker
/// request and an I/O request that the supervisor sees together start one
/// I/O thread, not two: the I/O thread that starts before the second
/// worker serves the one call that waits, so the I/O request is checked
/// again (`startWanted`). The program holds the main thread, two workers
/// and one I/O thread: 4. Whether both requests meet in one pass depends
/// on timing, so it runs 20 times; a run where they don't also holds 4.
#[cfg(target_os = "linux")]
#[test]
fn a_worker_and_an_io_request_together_start_one_io_thread() {
    let exe = build(&scratch("both"), BOTH_SOURCE);
    for run in 0..20 {
        let out = Command::new(&exe).env("LSC_CPU_WORKERS", "2").stdin(Stdio::null()).output().unwrap();
        assert!(out.status.success(), "run {run}: {}", shown(&out));
        let stdout = String::from_utf8_lossy(&out.stdout);
        let words: Vec<&str> = stdout.split_whitespace().collect();
        assert_eq!(words, ["key:", "true", "Threads:", "4"], "run {run}: {}", shown(&out));
    }
}

/// The lead's ruling (Nov 14): 16 tasks that never wait, on a pool of 16
/// workers, each get a worker of their own, as on the eager pool: the main
/// thread, 16 workers and the I/O thread that starts before the second worker,
/// 18 threads. Before a later change, a
/// started task stayed on its worker, and the preemption tick makes a busy
/// worker yield while the shared queue holds a task, so before `leaveShared`
/// (runtime/tasks.lsc) the busy workers took the queued tasks in turn and no
/// other worker was asked for: such runs held 9 to 11 threads after 10 s (a
/// build host), and 8 tasks on 8 workers 7. Three runs, each within the
/// program's 10 s.
#[cfg(target_os = "linux")]
#[test]
fn long_tasks_that_never_wait_each_get_a_worker() {
    let exe = build(&scratch("long"), LONG_SOURCE);
    for run in 0..3 {
        let out = Command::new(&exe)
            .args(["16", "18"])
            .env("LSC_CPU_WORKERS", "16")
            .env_remove("LSC_CPU_WORKERS_LOG")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(out.status.success(), "run {run}: {}", shown(&out));
        assert_eq!(String::from_utf8_lossy(&out.stdout), "Threads: 18\n", "run {run}: {}", shown(&out));
    }
}

/// A review finding: with room for two threads beside the main thread, the
/// eager start took one worker and one I/O thread, so CPU work and then a
/// call that needs an I/O thread both finished. The lazy start must keep
/// that: the first I/O thread starts before a second worker (`startWanted`), so the four
/// tasks' wish for more workers can't use up the I/O thread's room and
/// stop the program at the key with `lsc: cannot start a thread`.
#[cfg(target_os = "linux")]
#[test]
fn cpu_work_then_a_key_finishes_with_room_for_two_threads() {
    if let Err(why) = scopes_cap_threads() {
        eprintln!("{why}; skipped");
        return;
    }
    let exe = build(&scratch("room-for-two"), SOURCE);
    let out = run_capped(&exe, 3);
    assert!(out.status.success(), "{}", shown(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "spun: 4\nkey: 32 bytes\n", "{}", shown(&out));
}

/// With room for one thread beside the main thread, the eager start
/// stopped the program before `main` ran, as no I/O thread started. Now
/// `main` runs its CPU work on its one worker, and the program stops at
/// its first call that needs an I/O thread, the key, with the same line
/// and exit status 1 (docs/upgrading/next, the lazy pool's behaviour entry).
#[cfg(target_os = "linux")]
#[test]
fn with_room_for_one_thread_main_runs_until_it_needs_an_io_thread() {
    if let Err(why) = scopes_cap_threads() {
        eprintln!("{why}; skipped");
        return;
    }
    let exe = build(&scratch("room-for-one"), SOURCE);
    let out = run_capped(&exe, 2);
    assert_eq!(out.status.code(), Some(1), "{}", shown(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "spun: 4\n", "{}", shown(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.starts_with("lsc: cannot start a thread: "), "{}", shown(&out));
    assert!(stderr.trim_end().ends_with("EAGAIN"), "{}", shown(&out));
}

/// A review finding: two tasks spawned together on a fresh pool, each
/// giving way within its first millisecond, run on two workers. The first
/// waits in the shared queue for the second worker, asked for when the
/// second was spawned; the second runs on `main`'s worker and gives way.
/// Before, that worker, busy for under 1 ms, took the first task too
/// (`leaveShared`, runtime/tasks.lsc), and as a started task stays on its
/// worker, both shared it while the second worker found nothing: 16 to 20
/// of 40 runs on one worker (a build host, Nov 14), and 1 run in about 20 of
/// e2_allocator's reclaim test held 65 threads, not 66. A sleeping worker
/// that `wakeShared` woke counts as on its way too. 40 runs.
#[cfg(target_os = "linux")]
#[test]
fn two_tasks_that_give_way_at_once_run_on_two_workers() {
    let exe = build(&scratch("two"), TWO_SOURCE);
    for run in 0..40 {
        let out = Command::new(&exe).env("LSC_CPU_WORKERS", "4").stdin(Stdio::null()).output().unwrap();
        assert!(out.status.success(), "run {run}: {}", shown(&out));
        assert_eq!(String::from_utf8_lossy(&out.stdout), "two workers\n", "run {run}: {}", shown(&out));
    }
}
