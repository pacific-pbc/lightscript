//! The friction log's Runtime 3 and 4 as tests: what each repro cost is
//! read from the child's own resource usage (wait4), which other tests on a
//! loaded box do not change, so the bounds count events, not time by the
//! clock.
//!
//! 1. Runtime 4: `json.parse` of a 5.6 MB journal, a call a line from
//!    `main`'s loop, took ~0.5 CPU-s a pass. Each call mapped a stack
//!    segment and faulted in its fresh pages (51,613 minor faults on a build host
//!    before, 3,617 after, with a spare segment), and `jsonByte`'s
//!    stack check read a thread-local at each byte.
//! 2. Runtime 3: 1000 passes of `fs.list` and an `fs.info` of each of 12
//!    names took 1.53 s by the clock. Each call went to an I/O thread and
//!    back (57,503 voluntary context switches on a build host for these 26,000
//!    calls), and `fs.listInfo` was that same list and infos. `fs.info`
//!    now runs on the task's worker, and `fs.listInfo` is one call to an
//!    I/O thread, as `fs.list` is.
//! 3. The same calls from 64 tasks at once, so a segment call's spare has
//!    to outlive the task's suspends.
//! 4. A listing of 20,000 names holds no worker: a task that sleeps beside
//!    it wakes on time, and `within` and `cancel` stop it (the reviewer's
//!    major issue on the second round, which listed on the worker).
//! 5. A listing of a directory that changes while it is read keeps each
//!    name that stays there: /proc's listing left out a process that ran
//!    throughout (a build host, Nov 11 2026).
//!
//! The counts are Linux's: macOS gives them too, but its page reclaims and
//! waits count other things, so there the programs only run and print.
//! node's `fs` and `json` are its own (tests/fs_list_info.rs holds node's
//! `listInfo` to the same entries).
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/traced.rs"]
mod traced;

use std::io::Read;
use std::os::raw::c_long;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

#[repr(C)]
#[derive(Default)]
struct Timeval {
    seconds: c_long,
    #[cfg(target_os = "macos")]
    microseconds: i32,
    #[cfg(not(target_os = "macos"))]
    microseconds: c_long,
}

/// `struct rusage`: the two times, then 14 counters, in the same order on
/// Linux and macOS.
#[repr(C)]
#[derive(Default)]
struct ResourceUsage {
    user: Timeval,
    system: Timeval,
    counters: [c_long; 14],
}

const MINOR_FAULTS: usize = 4;
const VOLUNTARY_SWITCHES: usize = 12;

unsafe extern "C" {
    fn wait4(pid: i32, status: *mut i32, options: i32, usage: *mut ResourceUsage) -> i32;
}

fn seconds(time: &Timeval) -> Duration {
    Duration::from_secs(time.seconds as u64) + Duration::from_micros(time.microseconds as u64)
}

/// What a run of a program cost it: CPU time, user plus system, its minor
/// page faults and its voluntary context switches.
#[derive(Debug)]
struct Cost {
    cpu: Duration,
    minor_faults: c_long,
    voluntary_switches: c_long,
}

/// Whether `LSC_CPU_WORKERS` is the cargo runner's share of a pick: the
/// value it names in `PICK_SHARED_WORKERS` (tests/support/pick_jobs.rs,
/// `RUNNER_SET`), not one the run gave.
fn runner_shared_workers() -> bool {
    let runner = std::env::var_os("PICK_SHARED_WORKERS").filter(|value| !value.is_empty());
    runner.is_some() && runner == std::env::var_os("LSC_CPU_WORKERS")
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("runtime-small-calls")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Builds `source` as `directory`/main (a prod build), runs it there, and
/// returns its stdout and what the run cost (the build is not counted).
#[expect(clippy::zombie_processes, reason = "wait4 reaps the child")]
fn run_counted(directory: &Path, source: &str) -> (String, Cost) {
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    let build = Command::new(lsc_test_compiler::path())
        .current_dir(directory)
        .args(["build", "main.lsc", "-o", "main"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let mut command = Command::new(directory.join("main"));
    command.current_dir(directory).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if cfg!(target_os = "linux") {
        // A call on a path opens and stats each directory from the root
        // (runtime/io.lsc, `resolve` and `parentOf`), so its cost grows
        // with the path's depth. `fs.makeTempDir` goes where TMPDIR says,
        // which on the build hosts' lanes is 8 directories deep, and there
        // the listing program measured twice the CPU it does in /tmp (0.96
        // s against 0.48 s, load 170). The bounds are for /tmp's depth.
        command.env("TMPDIR", "/tmp");
    }
    if runner_shared_workers() {
        // The bounds are for the runtime's default workers, one per CPU up
        // to `workersCeiling`'s 64, so PICK_JOBS goes too.
        // Under a pick the cargo runner gives this binary a share of it
        // as `LSC_CPU_WORKERS`, 2 when the tests fill the pick
        // (.cargo/config.toml; tests/support/pick_jobs.rs). On 2 workers
        // the 64 tasks of `CONCURRENT_PROGRAM` share 8 spare segments,
        // and it took 3,445 to 4,467 faults against 825 to 1,631 on 12
        // to 48 (a build host, Nov 9 2026), so it failed the main-tests
        // check at 5,502. A value the run set itself still holds.
        command.env_remove("LSC_CPU_WORKERS").env_remove("PICK_JOBS");
    }
    let mut child = command.spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let stdout = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).unwrap();
        bytes
    });
    let stderr = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.read_to_end(&mut bytes).unwrap();
        bytes
    });
    let pid = child.id() as i32;
    let mut status = 0;
    let mut usage = ResourceUsage::default();
    // The pointers are aligned, initialized, and valid for the entire call.
    assert_eq!(unsafe { wait4(pid, &mut status, 0, &mut usage) }, pid);
    let status = ExitStatus::from_raw(status);
    let stdout = stdout.join().unwrap();
    let stderr = stderr.join().unwrap();
    assert!(status.success(), "{status:?}\n{}", String::from_utf8_lossy(&stderr));
    let cost = Cost {
        cpu: seconds(&usage.user) + seconds(&usage.system),
        minor_faults: usage.counters[MINOR_FAULTS],
        voluntary_switches: usage.counters[VOLUNTARY_SWITCHES],
    };
    (String::from_utf8(stdout).unwrap(), cost)
}

const JOURNAL_PROGRAM: &str = r#"import lsc/json

fn main[fs, log]() -> null | IoError:
  text <= fs.readTextStrict("journal.jsonl")
  if text is IoError: return text
  let parsed = 0
  for line in text.split("\n"):
    doc = json.parse(line)
    if doc is json.Doc: now parsed = parsed.add(1, saturate)
  log(f'parsed ${parsed} lines')
  null
"#;

/// Runtime 4: a journal of 16,000 lines, 5.6 MB, each parsed with its own
/// `json.parse` call from `main`'s loop, as the supervisor replayed one.
#[test]
fn a_journal_parses_a_line_a_call_without_a_segment_each() {
    let directory = scratch("journal");
    let words = "hello world ".repeat(20);
    let journal: String = (0..16_000)
        .map(|n| {
            format!(
                "{{\"id\": \"msg_{n:06}\", \"role\": \"assistant\", \"text\": \"{words}\", \"at\": {}, \"tags\": [\"a\", \"b\", \"c\"], \"n\": {n}}}\n",
                1_793_668_402_938u64 + n
            )
        })
        .collect();
    assert!(journal.len() > 5_000_000, "{} bytes", journal.len());
    std::fs::write(directory.join("journal.jsonl"), &journal).unwrap();
    let (out, cost) = run_counted(&directory, JOURNAL_PROGRAM);
    assert_eq!(out, "parsed 16000 lines\n");
    eprintln!("journal: {cost:?} ({} bytes)", journal.len());
    if cfg!(target_os = "linux") {
        // A segment mapped for each call faults in at least one fresh page
        // a line; reading and splitting the journal takes about 2,800.
        assert!(cost.minor_faults < 16_000, "{cost:?}: a stack segment for each call?");
        assert!(cost.cpu < Duration::from_millis(350), "{cost:?}: was ~0.5 s of CPU before");
    }
}

const LISTING_PROGRAM: &str = r#"fn main[fs, log]() -> null | IoError:
  dir <= fs.makeTempDir("lsc-small-calls-")
  if dir is IoError: return dir
  let i = 0
  while i < 12:
    await fs.writeText(dir + "/f" + i.text(), "x")!
    now i = i + 1
  let infos = 0
  let round = 0
  while round < 1000:
    names <= fs.list(dir)
    for name in names!:
      info <= fs.info(dir + "/" + name)
      if info is FileInfo: now infos = infos.add(1, saturate)
    now round = round + 1
  let entries = 0
  now round = 0
  while round < 1000:
    listed <= fs.listInfo(dir)
    now entries = entries.add(listed!.length(), saturate)
    now round = round + 1
  _ <= fs.removeTree(dir)
  log(f'${infos} infos, ${entries} entries')
  null
"#;

/// Runtime 3: 1000 passes of `fs.list` and an `fs.info` of each of 12
/// names, then 1000 of `fs.listInfo`.
#[test]
fn small_fs_calls_stay_on_the_tasks_worker() {
    let directory = scratch("listing");
    let (out, cost) = run_counted(&directory, LISTING_PROGRAM);
    assert_eq!(out, "12000 infos, 12000 entries\n");
    eprintln!("listing: {cost:?}");
    // Under a tracer each call it stops for is two more switches and
    // kernel time (tests/support/traced.rs).
    if cfg!(target_os = "linux") && traced::traced() {
        eprintln!("not counting the listing's switches and CPU time: a tracer follows this process");
    } else if cfg!(target_os = "linux") {
        // A hand-off to an I/O thread and back is two waits a call: the
        // worker's while the I/O thread lists, and the I/O thread's after.
        // Here neither the 12,000 infos nor the 2,000 listings of this
        // 12-name folder hand off (fs.list and fs.listInfo of a small
        // folder run on the worker), so about 10 switches are left; the
        // 1,000 fs.listInfo calls alone were 2,000 more, and all 26,000
        // calls handed off before.
        assert!(cost.voluntary_switches < 1_000, "{cost:?}: a small listing on an I/O thread?");
        assert!(cost.cpu < Duration::from_millis(900), "{cost:?}: was 1.3 s of CPU before");
    }
}

const OPENING_PROGRAM: &str = r#"fn narrowed[fs.read](dir: str) -> int:
  let opened = 0
  let round = 0
  while round < 1000:
    file <= fs.open(dir + "/f2", noFollow: false)
    if file is FileHandle:
      now opened = opened.add(1, saturate)
      f = file
      now f.close()
    held <= fs.openDir(dir + "/sub", write: false)
    if held is DirHandle:
      now opened = opened.add(1, saturate)
      d = held
      now d.close()
    now round = round + 1
  opened

fn main[fs, log]() -> null | IoError:
  dir <= fs.makeTempDir("lsc-small-calls-")
  if dir is IoError: return dir
  let i = 0
  while i < 12:
    await fs.writeText(dir + "/f" + i.text(), "x")!
    now i = i + 1
  _ <= fs.makeDir(dir + "/sub", mode: 0o700)
  let opened = 0
  let stated = 0
  let round = 0
  while round < 500:
    let n = 0
    while n < 12:
      file <= fs.open(dir + "/f" + n.text(), noFollow: false)
      if file is FileHandle:
        now opened = opened.add(1, saturate)
        f = file
        now f.close()
      now n = n + 1
    held <= fs.openDir(dir, write: false)
    if held is DirHandle:
      d = held
      now n = 0
      while n < 12:
        file <= d.open("f" + n.text())
        if file is FileHandle:
          now opened = opened.add(1, saturate)
          f = file
          now f.close()
        info <= d.infoAt("f" + n.text())
        if info is FileInfo: now stated = stated.add(1, saturate)
        now n = n + 1
      sub <= d.openDir("sub")
      if sub is DirHandle:
        s = sub
        now opened = opened.add(1, saturate)
        now s.close()
      now d.close()
    now round = round + 1
  now round = 0
  while round < 1000:
    file <= fs.open(dir + "/f1", noFollow: false)
    if file is FileHandle:
      f = file
      closed <= now f.close()
      if closed is null: now opened = opened.add(1, saturate)
    now round = round + 1
  now round = 0
  while round < 1000:
    held <= fs.openDir(dir, write: false)
    if held is DirHandle:
      now opened = opened.add(1, saturate)
      d = held
      sub <= d.openDir("sub")
      if sub is DirHandle:
        now opened = opened.add(1, saturate)
        s = sub
        now s.close()
      now d.close()
    now round = round + 1
  under <= narrowed[fs.read.under(dir)](dir)
  now opened = opened.add(under, saturate)
  let written = 0
  now round = 0
  while round < 200:
    file <= fs.open(dir + "/f0", write: true, create: false)
    if file is FileHandle:
      now written = written.add(1, saturate)
      f = file
      now f.close()
    now round = round + 1
  _ <= fs.removeTree(dir)
  log(f'${opened} opened, ${stated} stated, ${written} written')
  null
"#;

/// An open that only reads, of a file or a
/// directory, `d.infoAt`, and the close of a handle that does not write,
/// waited or not, run on the task's worker (runtime/files.lsc,
/// `workerCall`), as `fs.info` does. A cached `lsc run` opens each source
/// the manifest lists to check that it can still be read
/// (compiler/lsc/run_manifest.lsc, `readableNow`), and `d.infoAt`s each
/// name of each folder it lists: a Claude hook's hit spent about 6 ms of
/// its 12.8 handing each open and close to an I/O thread and back. The
/// program makes, each closed: 500 rounds of 12 `fs.open`s, an
/// `fs.openDir`, 12 `d.open`s and 12 `d.infoAt`s in it and a `d.openDir`;
/// 1,000 `fs.open`s closed with a waited close (`closed <= now f.close()`);
/// 1,000 `fs.openDir`s with a `d.openDir` in each; 1,000 `fs.open`s and
/// 1,000 `fs.openDir`s under an `fs.read.under` narrowing (the checked
/// walk); then 200 opens for writing, which stay on the I/O threads.
#[test]
fn reading_opens_and_closes_stay_on_the_tasks_worker() {
    let directory = scratch("opening");
    let (out, cost) = run_counted(&directory, OPENING_PROGRAM);
    assert_eq!(out, "17500 opened, 6000 stated, 200 written\n");
    eprintln!("opening: {cost:?}");
    if cfg!(target_os = "linux") && traced::traced() {
        eprintln!("not counting the opens' switches: a tracer follows this process");
    } else if cfg!(target_os = "linux") {
        // Each hand-off is two waits. On the I/O threads the 18,000 reading
        // opens, their closes and the 6,000 `d.infoAt`s are 42,000
        // hand-offs; on the worker, none. The 200 opens for writing and
        // their closes are 400, which stay (849 to 948 switches in all at
        // an earlier round). Each group alone back on the I/O threads would pass
        // 2,500: the 6,000 `d.infoAt`s, the 1,500 `fs.openDir` opens or the
        // 1,500 `d.openDir` opens (`dirOpenPath`, `dirOpenDir`), the 1,000
        // waited closes, or the 2,000 narrowed opens (`fileOpen` and
        // `dirOpenPath` when capped).
        assert!(
            cost.voluntary_switches < 2_500,
            "{cost:?}: reading opens, closes or d.infoAt on an I/O thread?"
        );
        assert!(cost.voluntary_switches >= 400, "{cost:?}: the writing opens on the worker?");
    }
}

const CONCURRENT_PROGRAM: &str = r#"fn lists[fs.read](dir: str) -> int:
  let entries = 0
  let round = 0
  while round < 50:
    listed <= fs.listInfo(dir)
    if listed is List<DirEntry>: now entries = entries.add(listed.length(), saturate)
    names <= fs.list(dir)
    if names is List<str>: now entries = entries.add(names.length(), saturate)
    now round = round + 1
  entries

fn main[fs, log, task]() -> null | IoError:
  dir <= fs.makeTempDir("lsc-small-calls-")
  if dir is IoError: return dir
  let i = 0
  while i < 12:
    await fs.writeText(dir + "/f" + i.text(), "x")!
    now i = i + 1
  mut handles: List<Task<int>> = []
  now i = 0
  while i < 64:
    now handles.push(task lists(dir))
    now i = i + 1
  let entries = 0
  for handle in handles:
    listed <= handle
    now entries = entries.add(listed, saturate)
  _ <= fs.removeTree(dir)
  log(f'${entries} entries')
  null
"#;

/// Runtime 3's calls from 64 tasks at once: 50 rounds each of
/// `fs.listInfo` and `fs.list` of 12 names. `fs.listInfo`'s frame takes a
/// stack segment of its own (30 KiB), and the first build of these calls
/// mapped a fresh one for most of them, since the yield before each `<=`
/// call dropped the task's spare; munmap's TLB shootdowns across the
/// workers made that slower than the I/O thread it replaced. Each worker
/// now keeps its spares across its tasks' suspends.
#[test]
fn small_fs_calls_from_many_tasks_reuse_their_segments() {
    let directory = scratch("concurrent");
    let (out, cost) = run_counted(&directory, CONCURRENT_PROGRAM);
    assert_eq!(out, "76800 entries\n");
    eprintln!("concurrent: {cost:?}");
    if cfg!(target_os = "linux") {
        // A mapped segment faults in at least one fresh page, 3,200
        // `fs.listInfo` calls here. A segment for each call measured
        // 6,900 to 7,100 faults on a build host; reuse measured 941 to 2,877, the
        // top of that range under a load average of 150 to 250, so the
        // bound sits between the two.
        assert!(cost.minor_faults < 4_500, "{cost:?}: a stack segment for each call?");
    }
}

const LARGE_PROGRAM: &str = r#"fn sleeper[clock](rounds: int) -> int:
  let worst = 0
  let round = 0
  while round < rounds:
    start = clock.monoMs()
    await clock.sleepMs(2)
    late = clock.monoMs() - start - 2
    if late > worst: now worst = late
    now round = round + 1
  worst

fn lists[fs.read](dir: str, rounds: int) -> int:
  let entries = 0
  let round = 0
  while round < rounds:
    listed <= fs.listInfo(dir)
    if listed is List<DirEntry>: now entries = entries.add(listed.length(), saturate)
    now round = round + 1
  entries

fn listed[fs.read](dir: str) -> int:
  entries <= fs.listInfo(dir)
  if entries is IoError: return -1
  entries.length()

fn named[fs.read](dir: str) -> int:
  names <= fs.list(dir)
  if names is IoError: return -1
  names.length()

// `big`'s entries, from `fs.listInfo`, or from `fs.list` when `how` is
// "list"; through `fs.read.under(root)` unless `root` is "".
fn counted[fs.read](how: str, root: str) -> int:
  if root == "":
    if how == "list":
      a <= named("big")
      return a
    b <= listed("big")
    return b
  if how == "list":
    c <= named[fs.read.under(root)]("big")
    return c
  d <= listed[fs.read.under(root)]("big")
  d

fn main[fs.read, clock, task, args, log]() -> null | IoError:
  mode = args.list().get(0) ?: ""
  if mode == "order":
    names <= fs.list("big")
    if names is IoError: return names
    for name in names: log(name)
    return null
  if mode == "late":
    s = task sleeper(100)
    mut handles: List<Task<int>> = []
    let i = 0
    while i < 4:
      now handles.push(task lists("big", 4))
      now i = i + 1
    worst <= s
    let entries = 0
    for handle in handles:
      n <= handle
      now entries = entries.add(n, saturate)
    log(f'${entries} entries, late ${worst} ms')
    return null
  how = args.list().get(1) ?: "listInfo"
  root = args.list().get(2) ?: ""
  r <= within(ms: 1, counted(how, root))
  if r is int: log(f'within: ${r}')
  else: log("within: TimedOut")
  h = task counted(how, root)
  // 1 ms by the scheduler's deadline, as `within`'s: a timed receive
  // that nothing sends to. `clock.sleepMs(1)` ends at the readiness
  // thread's next pass, every 10 ms, so it took 10 to 13 ms on a CI host,
  // where this listing took 9 to 10.5 ms.
  quiet = Channel<int>(capacity: 1)
  _ <= quiet.receive(timeout_ms: 1)
  c <= h.cancel()
  if c is int: log(f'cancel: ${c}')
  else: log("cancel: Cancelled")
  null
"#;

/// The names of the 20,000 files `big` holds: different lengths, made in
/// an order that is not theirs.
fn big_names() -> Vec<String> {
    (0..20_000u64).map(|n| format!("n{:x}", n.wrapping_mul(2_654_435_761) % 1_000_003)).collect()
}

/// The program built natively, its node script, and `big` beside them.
fn large_setup(name: &str) -> (PathBuf, Vec<String>) {
    let directory = scratch(name);
    let names = big_names();
    let big = directory.join("big");
    std::fs::create_dir_all(&big).unwrap();
    for name in &names {
        std::fs::write(big.join(name), "").unwrap();
    }
    std::fs::write(directory.join("main.lsc"), LARGE_PROGRAM).unwrap();
    let build = Command::new(lsc_test_compiler::path())
        .current_dir(&directory)
        .args(["build", "main.lsc", "-o", "main"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    (directory, names)
}

/// Whether node runs here, and its script of LARGE_PROGRAM if so.
fn large_node(directory: &Path) -> Option<PathBuf> {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    if !found {
        return None;
    }
    let script = directory.join("program.mjs");
    let build = Command::new(lsc_test_compiler::path())
        .current_dir(directory)
        .args(["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    Some(script)
}

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn sched_getaffinity(pid: i32, size: usize, mask: *mut u64) -> i32;
    fn sched_setaffinity(pid: i32, size: usize, mask: *const u64) -> i32;
}

/// `command`'s output, on one CPU on Linux, the first this process may run
/// on, so the program has one worker and every task shares it, as the
/// reviewer's sleeping task shared one with a listing.
fn one_worker(mut command: Command) -> String {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        let mut mask = [0u64; 128];
        // The pointer is valid for 1,024 bytes.
        assert!(unsafe { sched_getaffinity(0, 1024, mask.as_mut_ptr()) } >= 0);
        let word = mask.iter().position(|bits| *bits != 0).unwrap();
        let mut one = [0u64; 128];
        one[word] = 1u64 << mask[word].trailing_zeros();
        // sched_setaffinity is a system call, safe between fork and exec.
        unsafe {
            command.pre_exec(move || {
                if sched_setaffinity(0, 1024, one.as_ptr()) == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            });
        }
    }
    let output = command.stdin(Stdio::null()).output().unwrap();
    assert!(
        output.status.success(),
        "{:?}\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// `fs.list` sorts once, after it reads the directory: by bytes, as
/// before, natively and on node. Each name went in by insertion, which
/// took 3.6 s for these 20,000.
#[test]
fn a_large_listing_is_sorted_once() {
    let (directory, mut names) = large_setup("large-order");
    names.sort();
    let want: String = names.iter().map(|name| format!("{name}\n")).collect();
    let mut native = Command::new(directory.join("main"));
    native.current_dir(&directory).arg("order");
    assert!(one_worker(native) == want, "native's names are not sorted by bytes");
    if let Some(script) = large_node(&directory) {
        let mut node = Command::new("node");
        node.current_dir(&directory).arg(&script).arg("order");
        assert!(one_worker(node) == want, "node's names are not sorted by bytes");
    }
}

/// The reviewer's case on the second round: a task that sleeps 2 ms at a
/// time beside 4 tasks that `fs.listInfo` 20,000 names, all on one worker.
/// A listing goes to an I/O thread, so the sleeper wakes on time: 17-27 ms
/// late at worst on a build host before these changes, 4.1-5.4 s with the listing
/// on the worker (and sorted by insertion). The bound leaves a loaded box
/// room.
#[test]
fn a_large_listing_holds_no_worker() {
    let (directory, _) = large_setup("large-late");
    let mut native = Command::new(directory.join("main"));
    native.current_dir(&directory).arg("late");
    let out = one_worker(native);
    eprintln!("native: {out}");
    let worst: u64 = out.trim().rsplit("late ").next().unwrap().trim_end_matches(" ms").parse().unwrap();
    assert!(out.starts_with("320000 entries, "), "{out}");
    if cfg!(target_os = "linux") {
        assert!(worst < 1_500, "{out}: the sleeper waited for a listing on its worker?");
    }
}

/// `within(ms: 1, ...)` of a listing of 20,000 names gives TimedOut, and
/// `h.cancel()` 1 ms after its start gives Cancelled, natively and on
/// node, for `fs.listInfo` and `fs.list`, on the root `fs` and through
/// `fs.read.under`: the listing's task stops at its check after the call.
/// With the listing run in place on the worker the waiter shared, both
/// gave the count. On node a narrowed listing runs in one turn of the
/// event loop, and its call ended in that turn, so both gave the count
/// there too (review 3 of the time-perf batch; `fs.list` did at
/// 97eb94d0 as well).
///
/// The cancel's 1 ms is a timed receive, which waits for the scheduler's
/// deadline, as `within` does. It was `clock.sleepMs(1)`, which ends at
/// the readiness thread's next pass, up to 10 ms late, and on a fast host
/// (two hosts we measured) native `fs.list` of the 20,000 names had ended
/// by then on every try. The waiter is parked, not ready, when the
/// listing's call starts, so a listing moved onto the worker runs in
/// place (`systemCallWorker`): with that change, every native try on
/// that CI host gave the count. A waiter already ready at the call makes it a
/// worker call that parks the listing's task while the worker lists, so
/// the waiter's stop lands on it: a 30 ms spin before the call did that,
/// and passed with the listing on the worker.
#[test]
fn within_and_cancel_stop_a_large_listing() {
    let (directory, _) = large_setup("large-stop");
    let root = directory.to_str().unwrap();
    let node = large_node(&directory);
    for how in ["listInfo", "list"] {
        for under in ["", root] {
            let case = format!("{how} under {under:?}");
            stops_in_a_try(&format!("native, {case}"), || {
                let mut native = Command::new(directory.join("main"));
                native.current_dir(&directory).args(["stop", how, under]);
                native
            });
            if let Some(script) = &node {
                stops_in_a_try(&format!("node, {case}"), || {
                    let mut node = Command::new("node");
                    node.current_dir(&directory).arg(script).args(["stop", how, under]);
                    node
                });
            }
        }
    }
}

const CHANGING_PROGRAM: &str = r#"// How many of `rounds` listings of `changing`, by `how`, lacked one of
// the 1,000 `s` names that stay there while the test adds and removes
// others.
fn short[fs.read](how: str, rounds: int) -> int | IoError:
  let lacking = 0
  let round = 0
  while round < rounds:
    let stayed = 0
    if how == "list":
      names <= fs.list("changing")
      if names is IoError: return names
      now stayed = names.filter(n => n.startsWith("s")).length()
    else:
      entries <= fs.listInfo("changing")
      if entries is IoError: return entries
      now stayed = entries.filter(e => e.name.startsWith("s")).length()
    if stayed != 1000: now lacking = lacking.add(1, saturate)
    now round = round + 1
  lacking

fn main[fs.read, args, log]() -> null | IoError:
  how = args.list().get(0) ?: "list"
  n <= short(how, 300)
  if n is IoError: return n
  log(f'${how}: ${n} of 300 short')
  null
"#;

/// `fs.list` and `fs.listInfo` read a directory once, so a name that stays
/// in it while others come and go is in every listing, as readdir(3)
/// promises. They counted the entries, then read the directory again and
/// kept that many: a name added between the two reads pushed out the last
/// one in the directory's order. On a build host (Nov 11 2026) /proc's listing,
/// which is in pid order, so left out the PR runner's user manager, the highest of
/// its pids once the pids had wrapped, and the PR sandbox refused jobs
/// (under hidepid). Here a thread adds 2,000 names
/// and removes them again, over and over, beside 1,000 that stay, while the
/// program lists 300 times. A file system that lists new names last (as
/// tmpfs does since Linux 6.6) never showed the old bug, but nothing shows
/// a name short.
#[test]
fn a_listing_keeps_each_name_that_stays_while_others_come_and_go() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let directory = scratch("changing");
    let changing = directory.join("changing");
    std::fs::create_dir_all(&changing).unwrap();
    for n in 0..1_000u32 {
        std::fs::write(changing.join(format!("s{:x}", n.wrapping_mul(2_654_435_761))), "").unwrap();
    }
    std::fs::write(directory.join("main.lsc"), CHANGING_PROGRAM).unwrap();
    let build = Command::new(lsc_test_compiler::path())
        .current_dir(&directory)
        .args(["build", "main.lsc", "-o", "main"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    for how in ["list", "listInfo"] {
        let stop = Arc::new(AtomicBool::new(false));
        let churn = {
            let stop = stop.clone();
            let changing = changing.clone();
            std::thread::spawn(move || {
                let mut rounds = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    for n in 0..2_000u32 {
                        std::fs::write(changing.join(format!("g{n}")), "").unwrap();
                    }
                    for n in 0..2_000u32 {
                        std::fs::remove_file(changing.join(format!("g{n}"))).unwrap();
                    }
                    rounds += 1;
                }
                rounds
            })
        };
        let output = Command::new(directory.join("main"))
            .current_dir(&directory)
            .arg(how)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        stop.store(true, Ordering::Relaxed);
        let rounds = churn.join().unwrap();
        assert!(output.status.success(), "{:?}\n{}", output.status, String::from_utf8_lossy(&output.stderr));
        let out = String::from_utf8(output.stdout).unwrap();
        eprintln!("{}: {rounds} rounds of 2,000 names added and removed meanwhile", out.trim());
        assert_eq!(out, format!("{how}: 0 of 300 short\n"), "{rounds} rounds of names added and removed");
    }
}

/// Runs `command`'s stop case on one worker until both waits stop the
/// listing, at most 20 times. On a loaded host the waiter can wake later
/// than its 1 ms, past the listing's end, so a try can give the count
/// without anything being wrong (2 of 3 runs on a CI host).
/// A listing run in place on the worker the waiter shares gives the count
/// on every try, so it still fails here.
fn stops_in_a_try(case: &str, command: impl Fn() -> Command) {
    let want = "within: TimedOut\ncancel: Cancelled\n";
    let mut tries = Vec::new();
    for _ in 0..20 {
        let out = one_worker(command());
        if out == want {
            return;
        }
        tries.push(out);
    }
    panic!("{case}: no try of 20 gave {want:?}; they gave {tries:?}");
}
