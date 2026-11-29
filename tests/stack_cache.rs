//! The task stacks' mapping cache with a list of each worker's own in front
//! of the shared one (runtime/tasks.lsc, `workerStacks`): stacks go back to
//! be reused, on the worker that freed them or on another, the cache's
//! memory stays bounded, and its accounting comes out even.
//!
//! Each test builds a program and runs it under strace, counting the small
//! anonymous mappings it makes and unmaps: a task's handle (4 KiB) and its
//! first segment (12 KiB) are each one, and the cache keeps those of 64 KiB
//! or less. Thousands of tasks must make no more of them than the tasks
//! that are live at once, the workers' lists and the cache's batches
//! account for: a cache that lost what one thread frees to another thread,
//! or grew without bound, maps a stack a task. strace counts system calls,
//! not lock holds, so each run also sets `LSC_STACK_CACHE_LOG=1` and reads
//! the scheduler's stack-cache line (`logStackCache`): the lock holds the
//! workers took, the keeps the cap refused or sent to the shared lists, the
//! workers' drops, and, with every worker stopped, the cache's bytes, which
//! must equal the shared lists' with nothing reserved. Where strace cannot
//! trace at all (the probe in tests/support/strace_tool.rs), a test says so
//! on standard error and passes, or fails with `LSC_REQUIRE_STRACE=1`; a
//! program that fails under strace fails the test. Linux only.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/strace_tool.rs"]
mod strace_tool;

use std::path::PathBuf;
use std::process::{Command, Stdio};

/// `source` built as a prod program in a directory of the test's own: the
/// executable's path.
fn build(name: &str, source: &str) -> PathBuf {
    build_with(name, source, &[])
}

/// `build`, with `options` (such as `--stack 256_kib`) after the source.
fn build_with(name: &str, source: &str, options: &[&str]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("stack_cache").join(name);
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("main.lsc");
    std::fs::write(&file, source).unwrap();
    let executable = directory.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build"])
        .arg(&file)
        .args(options)
        .arg("-o")
        .arg(&executable)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "{name}: {}", String::from_utf8_lossy(&built.stderr));
    executable
}

/// The scheduler's stack-cache line, `lsc: stack cache cached=<n> ...`.
#[derive(Debug, Default)]
struct Cache {
    cached: u64,
    shared: u64,
    reserved: u64,
    holds: u64,
    shared_keeps: u64,
    refused: u64,
    idle_drops: u64,
    exit_drops: u64,
    outside: u64,
    reserved_peak: u64,
    /// The pages the stack page table marks (runtime/tasks.lsc,
    /// `stackPageEntries`).
    entries: u64,
}

/// What strace saw of a run: its standard output, the count of mmap and
/// munmap calls of 64 KiB or less, the 12 KiB mmaps among them (first
/// segments), and the stack-cache line.
struct Traced {
    stdout: String,
    small_maps: usize,
    small_unmaps: usize,
    segment_maps: usize,
    cache: Cache,
}

/// `program` under `strace -f`, with `workers` workers; None, said on
/// standard error, where strace cannot trace here. The program must exit 0,
/// write its trace and its stack-cache line, whose accounting must come
/// out even.
fn traced(name: &str, program: &PathBuf, workers: &str) -> Option<Traced> {
    traced_with(name, program, workers, &[])
}

/// `traced`, with the environment variables `extra` set as well.
fn traced_with(name: &str, program: &PathBuf, workers: &str, extra: &[(&str, &str)]) -> Option<Traced> {
    let Some(strace) =
        strace_tool::usable(&["-f", "-qq", "-e", "trace=mmap,munmap", "-o", "/dev/null"], "for stack_cache")
    else {
        eprintln!("strace cannot trace here, so {name}'s mappings and stack-cache line are not checked");
        return None;
    };
    let log = program.with_file_name(format!("{name}.strace"));
    let _ = std::fs::remove_file(&log);
    let output = Command::new(strace)
        .args(["-f", "-qq", "-e", "trace=mmap,munmap", "-o"])
        .arg(&log)
        .arg(program)
        .env("LSC_CPU_WORKERS", workers)
        .env("LSC_STACK_CACHE_LOG", "1")
        .envs(extra.iter().copied())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{name} failed under strace: {:?}\n{stderr}", output.status);
    assert!(log.is_file(), "{name}: strace wrote no trace");
    let text = std::fs::read_to_string(&log).unwrap();
    let mut small_maps = 0;
    let mut small_unmaps = 0;
    let mut segment_maps = 0;
    for line in text.lines() {
        // `<pid> mmap(NULL, 12288, PROT_READ|PROT_WRITE, ...) = 0x...` and
        // `<pid> munmap(0x..., 12288) = 0`.
        if let Some(at) = line.find("mmap(NULL, ") {
            let rest = &line[at + "mmap(NULL, ".len()..];
            let bytes: u64 = rest.split(',').next().unwrap().trim().parse().unwrap_or(u64::MAX);
            if bytes <= 65536 && line.contains("MAP_ANONYMOUS") && !line.contains("= -1") {
                small_maps += 1;
                if bytes == 12288 {
                    segment_maps += 1;
                }
            }
        } else if let Some(at) = line.find("munmap(") {
            let rest = &line[at + "munmap(".len()..];
            let bytes: u64 = rest
                .split(',')
                .nth(1)
                .and_then(|b| b.split(')').next())
                .map(|b| b.trim().parse().unwrap_or(u64::MAX))
                .unwrap_or(u64::MAX);
            if bytes <= 65536 {
                small_unmaps += 1;
            }
        }
    }
    let cache = cache_line(name, &stderr);
    eprintln!("{name}: {} small mmaps, {} small munmaps, {cache:?}", small_maps, small_unmaps);
    Some(Traced {
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        small_maps,
        small_unmaps,
        segment_maps,
        cache,
    })
}

/// The stack-cache line of `stderr`, checked: with every worker stopped,
/// the cap counts the shared lists' bytes and nothing else, so a credit or
/// a kept byte that leaked shows here; and each worker that kept a mapping
/// gave it back as it stopped.
fn cache_line(name: &str, stderr: &str) -> Cache {
    let line = stderr
        .lines()
        .find_map(|line| line.strip_prefix("lsc: stack cache "))
        .unwrap_or_else(|| panic!("{name}: no `lsc: stack cache` line: {stderr}"));
    let mut cache = Cache::default();
    for word in line.split(' ') {
        let (key, value) = word.split_once('=').unwrap_or_else(|| panic!("{name}: `{word}` in `{line}`"));
        let value: u64 = value.parse().unwrap_or_else(|_| panic!("{name}: `{word}` in `{line}`"));
        match key {
            "cached" => cache.cached = value,
            "shared" => cache.shared = value,
            "reserved" => cache.reserved = value,
            "holds" => cache.holds = value,
            "shared-keeps" => cache.shared_keeps = value,
            "refused" => cache.refused = value,
            "idle-drops" => cache.idle_drops = value,
            "exit-drops" => cache.exit_drops = value,
            "outside" => cache.outside = value,
            "reserved-peak" => cache.reserved_peak = value,
            "entries" => cache.entries = value,
            _ => panic!("{name}: unknown `{key}` in `{line}`"),
        }
    }
    assert_eq!(cache.reserved, 0, "{name}: workers still reserve bytes after they stopped: {line}");
    assert_eq!(cache.cached, cache.shared, "{name}: the cap counts bytes no list holds: {line}");
    assert!(cache.cached <= 16 * 1024 * 1024, "{name}: past the 16 MiB cap: {line}");
    assert!(cache.exit_drops >= 1, "{name}: no worker gave its mappings back as it stopped: {line}");
    cache
}

/// bench/efficiency/then's shape, 20,000 times: the worker that runs `main`
/// starts every task and frees about half of the stacks, and the worker
/// that runs the tasks frees the rest. What the second frees must come
/// back to the first through the shared lists (`workerStackSettle`,
/// `workerStackRefill`), or the first maps 2 stacks an iteration: 40,000.
/// Each worker takes the stack lock about once a batch of 8 of the 80,000
/// mappings taken and kept, not once a mapping.
#[cfg(target_os = "linux")]
#[test]
fn stacks_freed_on_one_worker_are_reused_on_another() {
    let program = build(
        "then",
        "fn one(n: int) -> int:
  n

fn main[task, log]():
  let i = 0
  let total = 0
  while i < 20000:
    tasks.all:
      h = task one(i)
      next = h.then.map(v => v.add(1, saturate))
      v <= next
      now total = total.add(v, saturate)
    now i = i + 1
  _ <= log.out(total)
",
    );
    let Some(run) = traced("then", &program, "2") else { return };
    assert_eq!(run.stdout, "200010000\n");
    // A few dozen at most: the live tasks' stacks, each worker's list (16)
    // and a batch in flight (8) for each of the 2 lengths, and the page
    // tables (32 KiB each).
    assert!(run.small_maps <= 200, "then made {} small mappings for 40,000 tasks", run.small_maps);
    assert!(run.small_unmaps <= 200, "then unmapped {} small mappings", run.small_unmaps);
    assert!(
        run.cache.holds <= 80_000 / 8 + 100,
        "then took the stack lock {} times: {:?}",
        run.cache.holds,
        run.cache
    );
    assert_eq!(run.cache.refused, 0, "{:?}", run.cache);
    // The root task's stacks are taken before any worker runs, on the
    // thread with no worker, through the shared lists.
    assert!(run.cache.outside >= 1, "no keep or take on a thread with no worker: {:?}", run.cache);
}

/// 8 tasks on 4 workers, each starting and waiting for 2,500 tasks of its
/// own: 20,000 tasks, all four workers starting and freeing stacks at
/// once. The cache must reuse them and keep its memory bounded: the stacks
/// made are bounded by the tasks live at once and the workers' lists, not
/// by the 20,000.
#[cfg(target_os = "linux")]
#[test]
fn thousands_of_tasks_on_several_workers_reuse_a_bounded_set_of_stacks() {
    let program = build(
        "churn",
        "fn leaf(n: int) -> int:
  n

fn churn[task](rounds: int) -> int:
  let i = 0
  let total = 0
  while i < rounds:
    tasks.all:
      h = task leaf(i)
      v <= h
      now total = total.add(v, saturate)
    now i = i + 1
  total

fn main[task, log]():
  handles = [
    task churn(2500)
    task churn(2500)
    task churn(2500)
    task churn(2500)
    task churn(2500)
    task churn(2500)
    task churn(2500)
    task churn(2500)
  ]
  results <= handles
  let total = 0
  for value in results:
    now total = total.add(value, saturate)
  _ <= log.out(total)
",
    );
    let Some(run) = traced("churn", &program, "4") else { return };
    assert_eq!(run.stdout, "24990000\n");
    assert!(run.small_maps <= 400, "churn made {} small mappings for 20,000 tasks", run.small_maps);
    assert!(run.small_unmaps <= 400, "churn unmapped {} small mappings", run.small_unmaps);
    assert_eq!(run.cache.refused, 0, "{:?}", run.cache);
}

/// A worker whose list is full by bytes, not by count: three tasks with a
/// 60 KiB first stack (64 KiB mappings), one with 48 KiB (52 KiB) and
/// their four 4 KiB handles: 260 KiB in 8 mappings, past the 256 KiB a
/// worker's lists hold, so they fill by bytes, not by count: one of the
/// eight keeps finds no room and settles, with most of the 16 places
/// free. Then 20,000
/// default tasks there each take a handle and a 12 KiB first segment,
/// which the full list holds none of. The list must make room
/// (`workerStackMakeRoom`) and refill, or take from the shared lists,
/// before mapping one: at ddd24219 it kept each freed segment in the shared
/// lists and mapped a fresh one for every task, 20,001 mmaps and 18,658
/// munmaps once the shared lists reached the cap (an agent host, Nov 14 2026). A
/// take also walks past the list's large mappings to find a 12 KiB one
/// (`workerStackFind`).
#[cfg(target_os = "linux")]
#[test]
fn a_worker_full_of_large_stacks_still_reuses_small_ones() {
    let program = build(
        "sized",
        "fn leaf(n: int) -> int:
  n

fn main[task, log]():
  mut hs: List<Task<int>> = []
  let k = 0
  while k < 3:
    now hs.push(task(stack: 61440) leaf(k))
    now k = k + 1
  now hs.push(task(stack: 49152) leaf(k))
  let sized = 0
  for value in hs.await:
    now sized = sized.add(value, saturate)
  let i = 0
  let total = 0
  while i < 20000:
    tasks.all:
      h = task leaf(i)
      v <= h
      now total = total.add(v, saturate)
    now i = i + 1
  _ <= log.out(sized)
  _ <= log.out(total)
",
    );
    let Some(run) = traced("sized", &program, "1") else { return };
    assert_eq!(run.stdout, "6\n199990000\n");
    assert!(run.segment_maps <= 50, "sized mapped {} first segments for 20,000 tasks", run.segment_maps);
    assert!(run.small_unmaps <= 50, "sized unmapped {} small mappings", run.small_unmaps);
    assert!(run.cache.holds <= 2_000, "sized took the stack lock {} times: {:?}", run.cache.holds, run.cache);
}

/// 96 workers, each running a task that starts 8 tasks at once and waits
/// for them, 40 times: many workers keep, take, settle and refill at once,
/// and the accounting comes out even (`cache_line`). However the scheduler
/// spreads them, the workers' kept bytes and credit never pass the pool,
/// half the 16 MiB cap (`workerStackPool`), while they run
/// (`reserved-peak`). Whether they reach it, whether a keep then goes to
/// the shared lists and whether the cap refuses one depend on how many
/// workers hold credit at once, so this test asserts none of them:
/// `the_pool_and_the_cap_bound_one_worker` reaches each deterministically.
#[cfg(target_os = "linux")]
#[test]
fn many_workers_stay_within_the_pool() {
    let program = build(
        "workers",
        "fn leaf(n: int) -> int:
  n

fn busy[task](rounds: int) -> int:
  let total = 0
  let i = 0
  while i < rounds:
    mut hs: List<Task<int>> = []
    let k = 0
    while k < 8:
      now hs.push(task leaf(k))
      now k = k + 1
    for value in hs.await:
      now total = total.add(value, saturate)
    now i = i + 1
  total

fn main[task, log]():
  mut hs: List<Task<int>> = []
  let k = 0
  while k < 96:
    now hs.push(task busy(40))
    now k = k + 1
  let total = 0
  for value in hs.await:
    now total = total.add(value, saturate)
  _ <= log.out(total)
",
    );
    let Some(run) = traced("workers", &program, "96") else { return };
    assert_eq!(run.stdout, "107520\n");
    let pool = 8 * 1024 * 1024;
    assert!(run.cache.reserved_peak <= pool, "the workers reserved past the pool: {:?}", run.cache);
}

/// The program `count` tasks with a first stack of `stack` bytes, all live
/// at once, each waiting until a gate closes, then all ending: their
/// mappings come back together, more of them than the cap holds. Its
/// output: the sum of 0 to `count` - 1.
fn gated(count: u32, stack: u32) -> String {
    format!(
        "// Waits until `gate` closes: `n`.
fn held(gate: Channel<int in 0..1>, n: int) -> int:
  let total = n
  while v <:= gate.receive():
    now total = total.add(v, saturate)
  total

fn main[task, log]():
  gate = Channel<int in 0..1>(capacity: 1)
  mut hs: List<Task<int>> = []
  let k = 0
  while k < {count}:
    now hs.push(task(stack: {stack}) held(gate, k))
    now k = k + 1
  now gate.close()
  let total = 0
  for value in hs.await:
    now total = total.add(value, saturate)
  _ <= log.out(total)
"
    )
}

/// One worker and a 256 KiB cap (`LSC_STACK_CACHE_KIB`), so a 128 KiB
/// pool: 64 tasks, all live (a gate holds them), then all ending, give
/// back 64 first segments of 12 KiB and 64 handles of 4 KiB, 1 MiB. On one
/// worker, with no sleep and no other thread running tasks, the order is
/// fixed: the worker's first keep reserves a batch, 128 KiB
/// (`workerStackGrant`), the whole pool; once that credit is spent, the
/// pool grants no more, so each keep goes to the shared lists
/// (`shared-keeps`) until the cap is full, and then the cap refuses each
/// (`refused`), and the OS takes the mapping back. At least 768 KiB of the
/// 1 MiB finds no room, 64 or more mappings of at most 12 KiB.
///
/// `shared-keeps` counts only keeps the shared lists took: each adds at
/// least 4 KiB to them, and in this test nothing takes from them after the
/// tasks start, so 4 KiB a keep is within `shared` at the end. And each
/// mapping given back is kept by the worker, kept in the shared lists or
/// refused, once: the 64 tasks' handles and first segments, 128, plus at
/// most `outside` more (2 here: the keeps and takes of the thread with no
/// worker, which mapped the first task's stack). A count that also took refused keeps
/// (about 118 here) fails both bounds. The exact counts are not pinned:
/// every run on our build hosts gave `refused=106`, and a reviewer's hand
/// trace gave 104, a difference whose cause this test does not fix.
#[cfg(target_os = "linux")]
#[test]
fn the_pool_and_the_cap_bound_one_worker() {
    let program = build("pool", &gated(64, 8192));
    let Some(run) = traced_with("pool", &program, "1", &[("LSC_STACK_CACHE_KIB", "256")]) else { return };
    assert_eq!(run.stdout, "2016\n");
    let cap = 256 * 1024;
    let pool = cap / 2;
    assert!(
        run.cache.reserved_peak <= pool && run.cache.reserved_peak > pool - 16 * 1024,
        "the worker's credit did not fill the pool, or passed it: {:?}",
        run.cache
    );
    assert!(run.cache.shared_keeps >= 1, "no keep went to the shared lists: {:?}", run.cache);
    assert!(
        run.cache.shared_keeps * 4096 <= run.cache.shared,
        "shared-keeps counts more keeps than the shared lists hold: {:?}",
        run.cache
    );
    assert!(
        run.cache.shared_keeps + run.cache.refused <= 128 + run.cache.outside,
        "more keeps went to the shared lists or were refused than mappings were given back: {:?}",
        run.cache
    );
    assert!(run.cache.refused >= 64, "the cap refused {} keeps of 1 MiB: {:?}", run.cache.refused, run.cache);
    assert!(run.cache.cached <= cap, "past the 256 KiB cap: {:?}", run.cache);
    assert!(
        run.small_unmaps as u64 >= run.cache.refused,
        "a refused mapping was not unmapped: {:?}",
        run.cache
    );
}

/// The default 16 MiB cap, reached: 300 tasks with a 60 KiB first stack
/// (64 KiB mappings) and their 4 KiB handles, all live, then all ending on
/// one worker, give back 300 x 68 KiB = 20,400 KiB, 19.9 MiB. The cap keeps
/// them up to 16 MiB, the worker's lists and credit included, and refuses
/// the rest, which the OS takes: about 3.9 MiB, 40 or more mappings of at
/// most 64 KiB. At the end the cache is within 320 KiB of 16 MiB (the
/// worker's credit, at most 256 KiB, and one 64 KiB mapping's room); the
/// assertion allows 512 KiB.
#[cfg(target_os = "linux")]
#[test]
fn a_cache_at_its_cap_refuses_keeps() {
    let program = build("full", &gated(300, 61440));
    let Some(run) = traced("full", &program, "1") else { return };
    assert_eq!(run.stdout, "44850\n");
    let cap = 16 * 1024 * 1024;
    assert!(
        run.cache.refused >= 40,
        "the cap refused {} keeps of 19.9 MiB: {:?}",
        run.cache.refused,
        run.cache
    );
    assert!(
        run.cache.cached >= cap - 512 * 1024,
        "the cache refused keeps before it was full: {:?}",
        run.cache
    );
    assert!(
        run.small_unmaps as u64 >= run.cache.refused,
        "a refused mapping was not unmapped: {:?}",
        run.cache
    );
}

/// Workers that run nothing for longer than `idleSpares` (50 ms) give their
/// mappings and credit back (`dropWorkerStacks`): 2,000 tasks, a 300 ms
/// sleep in which every worker idles, then 2,000 more. The second burst
/// takes back from the shared lists what the first left, and at the end the
/// accounting comes out even (`cache_line`).
#[cfg(target_os = "linux")]
#[test]
fn idle_workers_give_their_stacks_back() {
    let program = build(
        "idle",
        "fn leaf(n: int) -> int:
  n

fn burst[task](count: int) -> int:
  let i = 0
  let total = 0
  while i < count:
    tasks.all:
      h = task leaf(i)
      v <= h
      now total = total.add(v, saturate)
    now i = i + 1
  total

fn main[task, clock, log]():
  first <= burst(2000)
  await clock.sleepMs(300)
  second <= burst(2000)
  _ <= log.out(first.add(second, saturate))
",
    );
    let Some(run) = traced("idle", &program, "2") else { return };
    assert_eq!(run.stdout, "3998000\n");
    assert!(run.cache.idle_drops >= 1, "no worker gave its stacks back while idle: {:?}", run.cache);
    assert!(run.small_maps <= 100, "idle made {} small mappings for 4,000 tasks", run.small_maps);
}

/// A task's handle that the processes unit holds for a child the
/// task started (runtime/processes.lsc, `taskHold`) goes back to the stacks
/// when the child is reaped after the task has ended and been let go, its
/// last reference (runtime/tasks.lsc, `taskRelease`). The processes unit's
/// own `rt.release` freed it into the heap instead, so the stacks never got
/// it back. Here each task starts a child that sleeps 10 ms and ends at
/// once, and `startBatch` lets go of the handles as it returns, so each
/// child's reap holds the last reference. In a stack arena of 256 KiB, the
/// 2,000 handles, 320 bytes each, then filled it: the program stopped with
/// "the stack budget (256 KiB) ran out". With dynamic stacks each kept its
/// 4 KiB mapping: resident memory grew 4 MiB between the 1,000th child and
/// the 2,000th, where now it grows about 0.1 MiB.
#[cfg(target_os = "linux")]
#[test]
fn a_childs_held_task_handle_goes_back_to_the_stacks() {
    let source = "fn startOne[proc]() -> Process | IoError:
  started <= proc.start(\"/bin/sleep\", args: [\"0.01\"])
  started

fn startBatch[proc, task]() -> List<Process>:
  mut hs: List<Task<Process | IoError>> = []
  let k = 0
  while k < 8:
    now hs.push(task startOne())
    now k = k + 1
  mut ps: List<Process> = []
  for h in hs:
    p <= h
    if p is Process: now ps.push(p)
  ps

fn resident[fs, log]():
  status <= fs.readTextStrict(\"/proc/self/status\") catch \"\"
  for line in status.split(\"\\n\"):
    if line.startsWith(\"VmRSS:\"):
      _ <= log.out(line)

fn main[proc, task, fs, log]():
  let i = 0
  while i < 2000:
    ps <= startBatch()
    for p in ps:
      _ <= p.wait()
    now i = i.add(8, saturate)
    if i == 1000: await resident()
  await resident()
  _ <= log.out(\"done\")
";
    let run = |program: &PathBuf| {
        let output = Command::new(program).env("LSC_CPU_WORKERS", "2").stdin(Stdio::null()).output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(
            output.status.success() && stdout.ends_with("done\n"),
            "{}: {:?}\n{stdout}{stderr}",
            program.display(),
            output.status
        );
        stdout
    };
    run(&build_with("held-arena", source, &["--stack", "256_kib"]));
    let stdout = run(&build("held-dynamic", source));
    let resident: Vec<u64> = stdout
        .lines()
        .filter_map(|line| line.strip_prefix("VmRSS:"))
        .map(|kb| kb.trim().trim_end_matches("kB").trim().parse().unwrap())
        .collect();
    assert_eq!(resident.len(), 2, "two VmRSS lines: {stdout}");
    assert!(
        resident[1] < resident[0] + 1024,
        "resident memory grew {} KiB over 1,000 children's held handles: {stdout}",
        resident[1].saturating_sub(resident[0])
    );
}

/// A stack mapping unmapped back to the OS leaves no page-table entry
/// behind, now that a kept mapping keeps its entries while it waits
/// (runtime/tasks.lsc, `stackKeepsPages`; Nov 27 2026). With the
/// cap at its least (LSC_STACK_CACHE_KIB=64), thousands of tasks on two
/// workers refuse keeps, so `stackFreeList` unmaps mapping after mapping:
/// each must clear its entries first, or the page table would mark tens of
/// thousands of pages no mapping holds, and a heap block the OS maps there
/// later would be taken for a stack block. At exit, with the workers
/// stopped, the pages marked are at most the shared lists' bytes (kept
/// mappings keep theirs) and a few live mappings', and at least the shared
/// lists' bytes, since every mapping kept there keeps its pages. And since
/// the OS often hands an unmapped range to the next mapping, a stale entry
/// tends to show on a new stack mapping, which the runtime refuses to take
/// (`stackAllocateRange` stops the program): with the clear before the
/// unmap removed, this test fails there. With LSC_STACK_KEEP_PAGES=off, the
/// kill switch, kept mappings hold no entries, so the pages marked are only
/// the few live mappings'. No strace: the line is all it reads.
#[test]
fn a_mapping_unmapped_to_the_os_leaves_no_page_entry() {
    let program = build(
        "unmapped",
        "fn leaf(n: int) -> int:
  n

fn churn[task](rounds: int) -> int:
  let i = 0
  let total = 0
  while i < rounds:
    tasks.all:
      h = task leaf(i)
      next = h.then.map(v => v.add(1, saturate))
      v <= next
      now total = total.add(v, saturate)
    now i = i + 1
  total

fn main[task, log]():
  handles = [task churn(3000), task churn(3000), task churn(3000), task churn(3000)]
  results <= handles
  let total = 0
  for value in results:
    now total = total.add(value, saturate)
  _ <= log.out(total)
",
    );
    // At the least cap the cache refuses keeps, so `stackFreeList` unmaps
    // mapping after mapping; at 1 MiB the shared lists hold far more than
    // the slack at exit, so the switch's effect on the pages marked shows
    // whichever way it goes.
    for (cap, keep) in [("64", "on"), ("64", "off"), ("1024", "on"), ("1024", "off")] {
        let output = Command::new(&program)
            .env("LSC_CPU_WORKERS", "2")
            .env("LSC_STACK_CACHE_LOG", "1")
            .env("LSC_STACK_CACHE_KIB", cap)
            .env("LSC_STACK_KEEP_PAGES", keep)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let what = format!("cap {cap} KiB, keep {keep}");
        assert!(output.status.success(), "{what}: {:?}\n{stderr}", output.status);
        assert_eq!(String::from_utf8_lossy(&output.stdout), "18006000\n", "{what}");
        let cache = cache_line("unmapped", &stderr);
        // A few live mappings at exit: main's task, the waiting ones.
        let slack = 64 * 1024;
        if cap == "64" {
            assert!(cache.refused > 0, "{what}: the cap refused no keep, so nothing was unmapped: {cache:?}");
            if keep == "on" {
                assert!(
                    cache.entries * 4096 <= cache.shared + slack,
                    "{what}: {} pages marked, past the shared lists' {} bytes and {slack} more: an unmapped mapping kept its entries: {cache:?}",
                    cache.entries,
                    cache.shared
                );
            }
            continue;
        }
        // The decisive run: the shared lists hold more than the slack, so
        // kept mappings that keep their entries, or don't, can't be told
        // apart by chance.
        assert!(
            cache.shared > 2 * slack,
            "{what}: the shared lists hold {} bytes at exit, too few to tell the switch's effect: {cache:?}",
            cache.shared
        );
        if keep == "on" {
            assert!(
                cache.entries * 4096 >= cache.shared,
                "{what}: {} pages marked, fewer than the shared lists' {} bytes: a kept mapping lost its entries: {cache:?}",
                cache.entries,
                cache.shared
            );
            assert!(
                cache.entries * 4096 <= cache.shared + slack,
                "{what}: {} pages marked, past the shared lists' {} bytes and {slack} more: {cache:?}",
                cache.entries,
                cache.shared
            );
        } else {
            assert!(
                cache.entries * 4096 <= slack,
                "{what}: {} pages marked, past {slack} bytes of live mappings: kept mappings kept their entries, so the switch did nothing: {cache:?}",
                cache.entries
            );
        }
    }
}
