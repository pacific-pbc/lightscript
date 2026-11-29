//! `mem.freshStart()` (docs/reference.md, the `mem` table; heap.lsc,
//! `freshStartOps`): the heap gives back the pages of its freed blocks
//! where it can, then forgets them, so the next blocks come from new
//! memory. Live blocks are never touched.
//!
//! 1. A live structure of 20,000 strings stays intact through churn,
//!    three calls and more churn, and the blocks made after a call are new
//!    ones: `mem.taken()` grows by them, where a program that makes no
//!    call takes the freed ones again (Linux, where the heap trims).
//! 2. Four tasks churn and check their own live strings while a fifth
//!    calls it 200 times: it holds the heap's lock, so no block is ever
//!    half listed or half taken, and no task's strings change.
//! 3. Under `--memory` it does nothing: the program takes the same memory
//!    as with no call.
//! 4. On node it does nothing.
//! 5. A program that starts no task keeps its live data. On Linux every
//!    program runs on the scheduler, so the call still takes the heap's
//!    lock (units.lsc, `schedulesEveryProgram`); no target that trims
//!    builds the call without the lock.
//! 6. Large blocks (over the heap's 1 MiB large-block line) live across
//!    the call stay mapped and intact; only the freed ones the heap kept
//!    for reuse are unmapped: `mem.kept()` reads above 0 before the call
//!    and 0 after.
//! 7. More freed blocks than one gather (`trimGatherBlocks()`, 262,144),
//!    the first 500,000 on the lists pinned between live ones: the call's
//!    passes reach past them to the runs behind and give their pages
//!    back, so `mem.resident()` falls, under LSC_HEAP_TRIM=0, which stops
//!    the heap's own trims but not the call's.

mod cpu_limit;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cpu_limit::CheckedOutput;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const MIB: u64 = 1 << 20;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused, so no test removes
/// anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("mem_fresh_start")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `lsc` in `dir`, with a cache of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// The program, with each `FRESH` line a call of `mem.freshStart()`, or
/// (`fresh` false) a read of `mem.taken()` in its place: the control.
fn source(program: &str, fresh: bool) -> String {
    let call = if fresh { "_ = mem.freshStart()" } else { "_ = mem.taken()" };
    program.replace("FRESH", call)
}

/// Builds `program` in a new folder with `flags`, runs it, and gives its
/// standard output, which it checks exited 0.
fn run(name: &str, program: &str, flags: &[&str]) -> String {
    run_with(name, program, flags, &[])
}

/// `run`, with `envs` set for the program's run.
fn run_with(name: &str, program: &str, flags: &[&str], envs: &[(&str, &str)]) -> String {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), program).unwrap();
    let mut args = vec!["build"];
    args.extend_from_slice(flags);
    args.extend_from_slice(&["main.lsc", "-o", "main"]);
    let out = lsc(&dir, &args);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    let ran = Command::new(dir.join("main")).envs(envs.iter().copied()).checked_output();
    let stdout = text(&ran.stdout);
    assert!(ran.status.success(), "{stdout}{}", text(&ran.stderr));
    stdout
}

/// Makes 20,000 live strings, churns, calls (`FRESH`) and reads
/// `mem.taken()` around one more round of churn, calls twice more between
/// rounds, then counts the live strings that no longer read as made.
const LIVE: &str = r#"// `live`: strings of 10 to 1,000 bytes, each one's text from its index.
fn liveText(seed: int, i: int) -> str:
  f'live-${seed}-${i}-'.repeat(i % 40 + 1)

fn makeLive(seed: int, n: int) -> List<str>:
  mut out: List<str> = []
  let i = 0
  while i < n:
    now out.push(liveText(seed, i))
    now i = i.add(1, saturate)
  out

// The strings of `live` that no longer read as made.
fn broken(seed: int, live: List<str>) -> int:
  let bad = 0
  let i = 0
  while i < live.length():
    if (live.get(i) ?: "") != liveText(seed, i): now bad = bad.add(1, saturate)
    now i = i.add(1, saturate)
  bad

// `rounds` lists of `n` strings, each made and dropped.
fn churn(rounds: int, n: int) -> int:
  let total = 0
  let r = 0
  while r < rounds:
    mut junk: List<str> = []
    let i = 0
    while i < n:
      now junk.push(f'junk-${r}-${i}-'.repeat(i % 30 + 1))
      now i = i.add(1, saturate)
    now total = total.add(junk.length(), saturate)
    now r = r.add(1, saturate)
  total

fn main[mem, log]():
  live = makeLive(1, 20000)
  _ = churn(10, 50000)
  before = mem.taken()
  FRESH
  after = mem.taken()
  _ = churn(1, 50000)
  grown = mem.taken()
  FRESH
  _ = churn(10, 50000)
  FRESH
  _ = churn(10, 50000)
  _ <= log.out(f'bad ${broken(1, live)}')
  _ <= log.out(f'taken ${before} ${after} ${grown}')
"#;

/// The `taken <before> <after> <grown>` line's growth over the round of
/// churn made after the first call.
fn growth(stdout: &str) -> u64 {
    let line = stdout.lines().find(|l| l.starts_with("taken ")).unwrap_or_else(|| panic!("{stdout}"));
    let n: Vec<u64> = line.split(' ').skip(1).map(|x| x.parse().unwrap()).collect();
    assert_eq!(n.len(), 3, "{line}");
    n[2].saturating_sub(n[1])
}

#[cfg(target_os = "linux")]
#[test]
fn live_blocks_stay_and_freed_ones_are_forgotten() {
    let called = run("live", &source(LIVE, true), &[]);
    assert!(called.contains("bad 0\n"), "{called}");
    let control = run("live-control", &source(LIVE, false), &[]);
    assert!(control.contains("bad 0\n"), "{control}");
    // One round of churn holds about 14 MiB at its end. After the call
    // its blocks are new; without one, the round takes the freed blocks
    // of the rounds before it.
    let (with, without) = (growth(&called), growth(&control));
    assert!(
        with >= 4 * MIB && with > without + 2 * MIB,
        "after the call {with}, without {without}\n{called}{control}"
    );
}

/// Four tasks churn and check their own live strings, 40 rounds each,
/// while a fifth calls `FRESH` 200 times, 2 ms apart.
const TASKS: &str = r#"// `live`: strings of 10 to 1,000 bytes, each one's text from its index.
fn liveText(seed: int, i: int) -> str:
  f'live-${seed}-${i}-'.repeat(i % 40 + 1)

fn makeLive(seed: int, n: int) -> List<str>:
  mut out: List<str> = []
  let i = 0
  while i < n:
    now out.push(liveText(seed, i))
    now i = i.add(1, saturate)
  out

// The strings of `live` that no longer read as made.
fn broken(seed: int, live: List<str>) -> int:
  let bad = 0
  let i = 0
  while i < live.length():
    if (live.get(i) ?: "") != liveText(seed, i): now bad = bad.add(1, saturate)
    now i = i.add(1, saturate)
  bad

// `rounds` lists of `n` strings, each made and dropped.
fn churn(rounds: int, n: int) -> int:
  let total = 0
  let r = 0
  while r < rounds:
    mut junk: List<str> = []
    let i = 0
    while i < n:
      now junk.push(f'junk-${r}-${i}-'.repeat(i % 30 + 1))
      now i = i.add(1, saturate)
    now total = total.add(junk.length(), saturate)
    now r = r.add(1, saturate)
  total

// A task's own live strings, checked after each round of churn while
// other tasks churn and another forgets the heap's freed blocks.
fn worker(seed: int) -> int:
  live = makeLive(seed, 5000)
  let bad = 0
  let r = 0
  while r < 40:
    _ = churn(1, 20000)
    now bad = bad.add(broken(seed, live), saturate)
    now r = r.add(1, saturate)
  bad

fn resetter[mem, clock](times: int) -> int:
  let k = 0
  while k < times:
    FRESH
    await clock.sleepMs(2)
    now k = k.add(1, saturate)
  times

fn main[mem, log, task, clock]():
  [a, b, c, d, r] <= [task worker(1), task worker(2), task worker(3), task worker(4), task resetter(200)]
  _ <= log.out(f'bad ${a.add(b, saturate).add(c, saturate).add(d, saturate)} resets ${r}')
"#;

#[test]
fn other_tasks_allocating_meanwhile_keep_their_blocks() {
    let stdout = run("tasks", &source(TASKS, true), &[]);
    assert!(stdout.contains("bad 0 resets 200\n"), "{stdout}");
}

#[test]
fn under_a_memory_budget_it_does_nothing() {
    let called = run("budget", &source(LIVE, true), &["--memory", "512_mib"]);
    assert!(called.contains("bad 0\n"), "{called}");
    let control = run("budget-control", &source(LIVE, false), &["--memory", "512_mib"]);
    // A call that acted would make the round after it take new blocks.
    let (with, without) = (growth(&called), growth(&control));
    assert!(with.abs_diff(without) <= MIB, "after the call {with}, without {without}\n{called}{control}");
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

#[test]
fn on_node_it_does_nothing() {
    if !node_available() {
        eprintln!("mem_fresh_start: no node here; skipped");
        return;
    }
    let dir = fresh("node");
    let program = "fn main[mem, log]():\n  _ = mem.freshStart()\n  _ <= log.out(\"ok\")\n";
    std::fs::write(dir.join("main.lsc"), program).unwrap();
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let ran = Command::new("node").arg(dir.join("main.mjs")).checked_output();
    let stdout = text(&ran.stdout);
    assert!(ran.status.success(), "{stdout}{}", text(&ran.stderr));
    assert_eq!(stdout, "ok\n");
}

/// A program that starts no task (it still runs on the scheduler, so the
/// call takes the heap's lock) with three large strings live across the
/// calls, each over the 1 MiB large-block
/// line, while large strings are made and dropped around them, so the
/// heap keeps freed large blocks for reuse, which the call unmaps. Each
/// live one must still read as made, and so must the small live ones.
const LARGE: &str = r#"fn bigText(seed: int, mib: int) -> str:
  f'big-${seed}-'.repeat(mib.mul(131072, saturate))

fn liveText(seed: int, i: int) -> str:
  f'live-${seed}-${i}-'.repeat(i % 40 + 1)

fn makeLive(seed: int, n: int) -> List<str>:
  mut out: List<str> = []
  let i = 0
  while i < n:
    now out.push(liveText(seed, i))
    now i = i.add(1, saturate)
  out

fn broken(seed: int, live: List<str>) -> int:
  let bad = 0
  let i = 0
  while i < live.length():
    if (live.get(i) ?: "") != liveText(seed, i): now bad = bad.add(1, saturate)
    now i = i.add(1, saturate)
  bad

// Large strings made and dropped: freed large blocks the heap keeps.
fn bigChurn(rounds: int) -> int:
  let total = 0
  let r = 0
  while r < rounds:
    junk = [bigText(r.add(100, saturate), 2), bigText(r.add(200, saturate), 4), bigText(r.add(300, saturate), 3)]
    now total = total.add(junk.length(), saturate)
    now r = r.add(1, saturate)
  total

fn main[mem, log]():
  big = [bigText(1, 2), bigText(2, 8), bigText(3, 5)]
  small = makeLive(7, 5000)
  _ = bigChurn(6)
  FRESH
  _ = bigChurn(6)
  FRESH
  more = [bigText(4, 3)]
  _ = bigChurn(3)
  kept_before = mem.kept()
  FRESH
  kept_after = mem.kept()
  let bad = broken(7, small)
  if (big.get(0) ?: "") != bigText(1, 2): now bad = bad.add(1, saturate)
  if (big.get(1) ?: "") != bigText(2, 8): now bad = bad.add(1, saturate)
  if (big.get(2) ?: "") != bigText(3, 5): now bad = bad.add(1, saturate)
  if (more.get(0) ?: "") != bigText(4, 3): now bad = bad.add(1, saturate)
  _ <= log.out(f'bad ${bad}')
  _ <= log.out(f'kept ${kept_before} ${kept_after}')
"#;

#[cfg(target_os = "linux")]
#[test]
fn large_live_blocks_stay_mapped_across_the_call() {
    let stdout = run("large", &source(LARGE, true), &[]);
    assert!(stdout.starts_with("bad 0\n"), "{stdout}");
    let line = stdout.lines().find(|l| l.starts_with("kept ")).unwrap_or_else(|| panic!("{stdout}"));
    let n: Vec<u64> = line.split(' ').skip(1).map(|x| x.parse().unwrap()).collect();
    assert!(n[0] > 0 && n[1] == 0, "mem.kept() before and after the call: {line}");
}

/// 1,500,000 strings of 64 bytes (112-byte blocks) made and dropped
/// first; then 1,000,000 more, every second one kept live. Those reuse
/// 1,000,000 of the freed blocks, so about 500,000 freed blocks of 112
/// bytes, about 53 MiB, lie behind the 500,000 pinned ones, which each lie
/// between live blocks and give no page back and are the lists' first. The
/// call's first passes gather only those; each drops what it gathered, so
/// the later passes reach the runs behind. `fell` is the resident bytes
/// the call gave back, `kept` the bytes of the large blocks the heap kept
/// just before it (the lists' arrays, which the call unmaps too), `bad`
/// the live strings that no longer read as made.
const DEEP: &str = r#"fn text() -> str:
  "abcdefgh".repeat(8)

fn makeDrop(n: int) -> int:
  mut xs: List<str> = []
  let i = 0
  while i < n:
    now xs.push(text())
    now i = i.add(1, saturate)
  xs.length()

fn makePinned(n: int) -> List<str>:
  mut all: List<str> = []
  let i = 0
  while i < n:
    now all.push(text())
    now i = i.add(1, saturate)
  mut keep: List<str> = []
  let j = 1
  while j < n:
    now keep.push(all.get(j) ?: "")
    now j = j.add(2, saturate)
  keep

fn main[mem, log]():
  _ = makeDrop(1500000)
  keep = makePinned(1000000)
  kept_before = mem.kept()
  before <= mem.resident()
  FRESH
  after <= mem.resident()
  let fell = 0
  if before is ResidentMemory and after is ResidentMemory:
    now fell = before.bytes.sub(after.bytes, saturate)
  let bad = 0
  for s in keep:
    if s != text(): now bad = bad.add(1, saturate)
  _ <= log.out(f'fell ${fell} bad ${bad} live ${keep.length()} kept ${kept_before}')
"#;

/// The `fell <bytes> bad <n> live <n> kept <bytes>` line's numbers.
fn deep_line(stdout: &str) -> (u64, u64, u64, u64) {
    let line = stdout.lines().find(|l| l.starts_with("fell ")).unwrap_or_else(|| panic!("{stdout}"));
    let w: Vec<&str> = line.split(' ').collect();
    (w[1].parse().unwrap(), w[3].parse().unwrap(), w[5].parse().unwrap(), w[7].parse().unwrap())
}

#[cfg(target_os = "linux")]
#[test]
fn passes_reach_past_pinned_blocks_and_give_pages_back() {
    let off = [("LSC_HEAP_TRIM", "0")];
    let called = run_with("deep", &source(DEEP, true), &[], &off);
    let control = run_with("deep-control", &source(DEEP, false), &[], &off);
    let ((fell, bad, live, kept), (control_fell, _, _, _)) = (deep_line(&called), deep_line(&control));
    assert_eq!((bad, live), (0, 500_000), "{called}");
    // What the passes gave back, less the kept large blocks the call also
    // unmaps: the about 53 MiB of freed blocks behind the pinned ones, in
    // runs whose whole pages go back.
    let passes = fell.saturating_sub(kept);
    eprintln!(
        "mem_fresh_start: resident fell by {fell} ({passes} past the {kept} kept) with the call, {control_fell} without"
    );
    assert!(
        passes >= 32 * MIB && control_fell < 16 * MIB,
        "the passes gave back {passes} ({fell} less {kept} kept) with the call, {control_fell} fell without\n{called}{control}"
    );
}
