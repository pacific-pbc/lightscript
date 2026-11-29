//! E2 runtime tests: the per-worker allocator cache (see `docs/e2-allocator.md`).
//!
//! `lsc.cache_refill` fills a per-worker size-class cache by bumping fresh
//! arena space, instead of searching and splitting the generic
//! address-ordered free list. These tests exercise the two things that
//! design has to keep true under concurrency: parallel work gives the same
//! answer as its serial equivalent, and memory idle in one worker's cache is
//! still recoverable by another allocation once the arena has no fresh room
//! left.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::process::Command;

/// `source` built as a dev program under a `memory` budget, in a directory
/// of the test's own, `name`: the executable's path.
fn build_with(name: &str, source: &str, memory: &str) -> std::path::PathBuf {
    let directory = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("e2_allocator").join(name);
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("main.lsc");
    std::fs::write(&file, source).unwrap();
    let executable = directory.join("main");
    let build = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--memory", memory])
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    executable
}

fn run_with(name: &str, source: &str, memory: &str) -> String {
    let executable = build_with(name, source, memory);
    let output = Command::new(&executable).output().unwrap();
    assert!(
        output.status.success(),
        "{name}: {:?}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// churn() allocates and drops 20,000 small, cache-eligible strings (one
/// size class, `capacity <= 120` bytes): the same shape as
/// `bench/efficiency/alloc_serial.lsc` and `alloc_parallel.lsc`, scaled
/// down for test speed. Every `task churn()` refills its own worker's cache
/// by bumping fresh arena space; nothing is shared until the handles join.
const CHURN: &str = "fn churn() -> int:
  let i = 0
  let total = 0
  while i < 20000:
    s = i.text()
    now total = total.add(s.length(), saturate)
    now i = i + 1
  total
";

#[test]
fn eight_tasks_churning_small_allocations_match_the_serial_total() {
    let parallel = format!(
        "{CHURN}
fn main[task, log]():
  handles = [task churn(), task churn(), task churn(), task churn(), task churn(), task churn(), task churn(), task churn()]
  results <= handles
  let total = 0
  for value in results:
    now total = total.add(value, saturate)
  print(total)
"
    );
    let serial = format!(
        "{CHURN}
fn main[log]():
  let total = 0
  let round = 0
  while round < 8:
    now total = total.add(churn(), saturate)
    now round = round + 1
  print(total)
"
    );
    let parallel_out = run_with("churn-parallel", &parallel, "64_mib");
    let serial_out = run_with("churn-serial", &serial, "64_mib");
    assert_eq!(parallel_out, serial_out);
    // Sanity: the workload actually ran (not an empty/degenerate total).
    assert!(parallel_out.trim().parse::<i64>().unwrap() > 0);
}

/// `stash()` allocates 2,000 small, cache-eligible strings held live in a
/// list, waits until all eight tasks hold theirs, then drops its list:
/// about 1 MB of arena, which `lsc.drain` puts in the caches of the workers
/// that ran the tasks, out of the generic free list's sight (the lists'
/// own buffers go to that list).
///
/// Then one `Bytes.withCapacity`, past every cache-eligible size
/// class, takes `lsc.alloc_unlocked_reclaiming`: the search fails, and the
/// arena's fresh room, the budget less the stash, is below 700,000 bytes.
/// Only `lsc.cache_reclaim_all` lets it succeed, by merging the caches'
/// blocks back into one free block of about 1 MB.
///
/// The wait makes the stash's peak the same however the tasks interleave
/// Before it, the peak was one task's stash on one worker
/// and up to all eight on many, and a growing `List<int>` took the big
/// allocation. With 2 workers it needed 1,300 KiB, as each doubling bumped
/// past a stash region too small to hold the next. Main e635fc03 failed
/// it at 1.5 MB, and on a build host 4 of 1,600 runs at 1,500 KiB failed under load.
/// Measured on that host with `sysconf` faked to give 1, 2, 3, 4, 8 and 48
/// workers, Oct 12 2026:
/// 1. the stash peaks at 1,032,816 to 1,050,184 bytes (one run a count),
///    and the reclaim leaves one free block within 40 bytes of it;
/// 2. 1,000 KiB fails on every count, and 1,050 KiB passes 59 runs of 60;
///    under load, 1,500 KiB passed all 1,600 runs, and this test's
///    1,500,000 bytes all 600;
/// 3. with `lsc.cache_reclaim_all` made empty, 1,500 KiB fails on 1, 2 and
///    48 workers.
///
/// Each task's packet (its result and operands, 64 bytes) is made as
/// `stashAll` starts the task, while the tasks it started first already
/// stash, so a packet can lie among their blocks. It is freed once both
/// the waiter and the worker that ran the task let go of the task's
/// handle. Until runtime/tasks.lsc's `finishLocked` had the worker let go
/// before the task is done, a worker that the operating system paused
/// after the done let go last, after `stashAll` had returned. The packet
/// then split the freed megabyte into two runs, about 420 and 630 KB, and
/// the 700,000 bytes stopped the program at `main`'s line, with both the
/// Rust lsc and lsc2: 35 to 43 runs in 10,000 with 64 workers on two CPUs
/// (a CI host, Nov 9 2026), and none in 20,000 since.
const STASH: &str ="fn stash(ready: Channel<int>, go: Channel<int>) -> int:
  mut items: List<str> = []
  let i = 0
  while i < 2000:
    now items.push(i.text())
    now i = i + 1
  _ <= ready.send(1)
  signal <= go.receive()
  items.length()

fn stashAll[task]() -> int:
  ready = Channel<int>(capacity: 8)
  go = Channel<int>(capacity: 8)
  handles = [task stash(ready, go), task stash(ready, go), task stash(ready, go), task stash(ready, go), task stash(ready, go), task stash(ready, go), task stash(ready, go), task stash(ready, go)]
  let held = 0
  while held < 8:
    signal <= ready.receive()
    now held = held + 1
  let released = 0
  while released < 8:
    _ <= go.send(1)
    now released = released + 1
  results <= handles
  let total = 0
  for value in results:
    now total = total.add(value, saturate)
  total
";

/// The program the reclaim tests run: the stash, then 700,000 bytes.
fn reclaim_source() -> String {
    format!(
        "{STASH}
fn main[task, log]():
  total <= stashAll()
  big = Bytes.withCapacity(700000)
  print(total)
  print(big.length())
"
    )
}

/// The reclaim program after a warm-up that starts the whole pool, then
/// the threads the process held when the warm-up ended, from
/// /proc/self/status's `Threads:` line (-1 where it can't read it). The
/// scheduler keeps every thread it starts until the program ends, and after
/// the first worker that does not start it starts no other (`startWanted`,
/// runtime/tasks.lsc), so the count shows how many workers started.
/// Workers start only when a task is ready and no worker is idle
/// (`lazyThreads`), and the stash's eight tasks park as they go, so on
/// their own they start a few workers, not 64. So before the stash, the
/// warm-up starts 64 tasks at once that hold their workers without waiting
/// (`hold`): each one beyond the workers already started asks for another,
/// up to the pool's cap (a busy worker leaves the queued tasks to a worker
/// that may still start, `leaveShared`), and the first I/O thread starts
/// just before the second worker (`startWanted`), so 64 workers hold one
/// thread more than 64 workers alone. The supervisor starts a worker for
/// each queued task in one pass (`queuedBeyond`), and a busy worker leaves
/// the queued tasks to a worker on its way (`leaveShared`). Each task
/// spins and reads the count every 2 ms, and
/// all stop once it reaches the first argument or the second argument's
/// milliseconds pass from the warm-up's start; the program prints the
/// count then. Its threads then wait idle, as the eager pool's did, and
/// the stash's tasks wake them. The spinning tasks' packets are freed before the stash
/// starts, so the stash and the 700,000 bytes are as `reclaim_source` has
/// them.
#[cfg(target_os = "linux")]
fn reclaim_threads_source() -> String {
    format!(
        "{STASH}
fn threadCount[fs]() -> int:
  text <= fs.readTextStrict(\"/proc/self/status\")
  if text is IoError: return -1
  for line in text.split(\"\\n\"):
    rest = line.stripPrefix(\"Threads:\")
    if rest is str:
      n = int.parse(rest.trim())
      if n is int: return n
  -1

// Holds its worker, never waiting, until the process holds `want` threads
// or `deadline` passes, reading the count every 2 ms: the last count read.
fn hold[fs, clock](want: int, deadline: int) -> int:
  let seen = -1
  while seen < want and clock.monoMs() < deadline:
    next = clock.monoMs().add(2, saturate)
    while clock.monoMs() < next:
      pass
    now seen <= threadCount()
  seen

// 64 holding tasks at once, until the process holds `want` threads or
// `limit_ms` pass: the threads it holds.
fn warmPool[task, fs, clock](want: int, limit_ms: int) -> int:
  deadline = clock.monoMs().add(limit_ms, saturate)
  mut handles: List<Task<int>> = []
  let i = 0
  while i < 64:
    now handles.push(task hold(want, deadline))
    now i = i + 1
  for h in handles:
    _ <= h
  seen <= threadCount()
  seen

fn main[task, log, fs, clock, args]():
  a = args.list()
  want = int.parse(a.get(0) ?: \"\")
  limit_ms = int.parse(a.get(1) ?: \"\")
  let threads = -1
  if want is int and limit_ms is int:
    now threads <= warmPool(want, limit_ms)
  total <= stashAll()
  big = Bytes.withCapacity(700000)
  print(total)
  print(big.length())
  print(threads)
"
    )
}

/// `executable` under `taskset -c cpus` with `workers` CPU workers, warming
/// its pool for up to `limit_ms` until it holds `want` threads: its output,
/// and the thread count it printed after the reclaim's two lines (None where its stdout is not
/// `16000`, `0` and a count).
#[cfg(target_os = "linux")]
fn reclaim_threads_run(
    executable: &std::path::Path,
    cpus: &str,
    workers: &str,
    want: i64,
    limit_ms: u32,
) -> (std::process::Output, Option<i64>) {
    let output = Command::new("taskset")
        .args(["-c", cpus])
        .arg(executable)
        .args([want.to_string(), limit_ms.to_string()])
        .env("LSC_CPU_WORKERS", workers)
        .env_remove("LSC_CPU_WORKERS_LOG")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let threads = stdout
        .strip_prefix("16000\n0\n")
        .and_then(|rest| rest.strip_suffix('\n'))
        .and_then(|n| n.parse().ok());
    let threads = if output.status.success() { threads } else { None };
    (output, threads)
}

#[test]
fn a_large_allocation_reclaims_memory_idle_in_other_workers_caches() {
    let out = run_with("reclaim", &reclaim_source(), "1500000");
    assert_eq!(out, "16000\n0\n");
}

/// The first two CPUs this process may run on, as a `taskset -c` list,
/// from /proc/self/status's `Cpus_allowed_list` (such as `0-63` or
/// `0,2,4-7`); None where `taskset` is not on PATH or there are fewer.
#[cfg(target_os = "linux")]
fn two_cpus() -> Option<String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    if !std::env::split_paths(&path).any(|dir| dir.join("taskset").is_file()) {
        return None;
    }
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let list = status.lines().find_map(|line| line.strip_prefix("Cpus_allowed_list:"))?.trim();
    let mut cpus = Vec::new();
    for part in list.split(',') {
        let (first, last) = match part.split_once('-') {
            Some((first, last)) => (first.parse::<usize>().ok()?, last.parse::<usize>().ok()?),
            None => (part.parse::<usize>().ok()?, part.parse::<usize>().ok()?),
        };
        cpus.extend((first..=last).take(2 - cpus.len().min(2)));
        if cpus.len() >= 2 {
            return Some(format!("{},{}", cpus[0], cpus[1]));
        }
    }
    None
}

/// The reclaim program 400 times with 64 workers on two CPUs, where
/// the operating system pauses workers at any point, as a loaded host
/// does. Before `finishLocked` (runtime/tasks.lsc) about 1 run in 250
/// stopped, so 400 runs fail in most rounds; since, none in 20,000.
/// Skipped where `taskset` is not on PATH.
///
/// A scheduler that can't start a thread runs on with the workers
/// that did start, so a host short of threads would pass this without the
/// contention; and workers start only when work needs them (`lazyThreads`,
/// runtime/tasks.lsc), so the stash alone would start a few. Each run
/// first warms its pool to its cap and prints the threads it then holds
/// (`reclaim_threads_source`). A run with one worker, which warms for
/// 200 ms, gives the count of the main thread and one worker: with a cap
/// of one no I/O thread starts, as the program makes no blocking call
/// before it counts. Every run with 64 must reach exactly 64 more within
/// 5,000 ms of warm-up (a loaded host takes longer), before the stash
/// starts: the other 63 workers and the I/O thread that starts with the
/// second. The first run that falls short ends the test. About 70 ms a
/// run, 27 to 30 s the test (a build host under build-slot, 8 CPUs, 5-minute
/// load about 70 to 100, Nov 14).
#[cfg(target_os = "linux")]
#[test]
fn the_reclaim_holds_with_64_workers_on_two_cpus() {
    let Some(cpus) = two_cpus() else {
        eprintln!("no taskset on PATH, or fewer than 2 CPUs: skipped");
        return;
    };
    let executable = build_with("reclaim-two-cpus", &reclaim_threads_source(), "1500000");
    let (output, one) = reclaim_threads_run(&executable, &cpus, "1", 1_000_000, 200);
    let one = match one {
        Some(count) if count > 0 => count,
        _ => panic!(
            "one worker: {:?}\n{}{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    };
    let all = one + 64;
    let runs = 400;
    let mut failed = Vec::new();
    for run in 0..runs {
        let (output, threads) = reclaim_threads_run(&executable, &cpus, "64", all, 5000);
        if threads != Some(all) {
            failed.push(format!(
                "run {run}: {:?}, {threads:?} threads where 64 workers and their I/O thread make {all}\n{}{}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ));
            if threads.is_some_and(|count| count < all) {
                break;
            }
        }
    }
    assert!(failed.is_empty(), "runs that failed: {}; the first:\n{}", failed.len(), failed[0]);
}

/// A review follow-up: the map runtime's `map_writable` and `eq_refs` (then `src/runtime-maps.c`,
/// now `writable` and `references` in `runtime/maps.lsc`) compared the
/// refcount word for an exact value without masking off the
/// allocator's provenance bit (bit 63 - see `lsc.unique` in
/// `runtime/sequences.lsc`). Search-first refill (this file's other tests) makes a
/// generic-provenance buffer common, so every map mutation misread a
/// uniquely-held map as shared and copied the whole map instead of mutating
/// it in place.
///
/// `make_hole` builds and drops a 200,000-element list, leaving one large
/// hole in the generic free list. `Map<int, int>`'s own backing buffer
/// exceeds the per-worker cache's 120-byte classes almost immediately, so
/// every later doubling reuses (and re-tags with the provenance bit) a slice
/// of that same hole instead of bumping fresh arena space, the same shape as
/// a repro (a large free, then a map workload). Measured on
/// this machine: 87015adb (unmasked) takes about 4.0s for this workload; the
/// masked fix takes about 0.08s. 1s is a wide, one-way margin between them.
const MAP_AFTER_FREE: &str = "fn make_hole():
  mut hole: List<int> = []
  let i = 0
  while i < 200000:
    now hole.push(i)
    now i = i + 1

fn main[log]():
  make_hole()
  mut m = Map<int, int>()
  let i = 0
  while i < 20000:
    now m[i] = i
    now i = i + 1
  let total = 0
  now i = 0
  while i < 20000:
    now total = total.add(m.get(i) ?: 0, saturate)
    now i = i + 1
  print(total)
";

#[test]
fn map_workload_after_a_large_free_stays_fast() {
    let directory =
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("e2_allocator").join("map-after-free");
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("main.lsc");
    std::fs::write(&file, MAP_AFTER_FREE).unwrap();
    let executable = directory.join("main");
    let build = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--memory", "64_mib"])
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let start = std::time::Instant::now();
    let output = Command::new(&executable).output().unwrap();
    let elapsed = start.elapsed();
    assert!(
        output.status.success(),
        "map_workload_after_a_large_free_stays_fast: {:?}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "199990000\n");
    assert!(
        elapsed.as_secs_f64() < 1.0,
        "map workload after a large free took {:.3}s: writable/references in \
         runtime/maps.lsc must mask the allocator's provenance bit (bit 63) \
         before checking the refcount - see docs/e2-allocator.md. 87015adb took \
         about 4.0s on this machine, the fix about 0.08s",
        elapsed.as_secs_f64()
    );
}
