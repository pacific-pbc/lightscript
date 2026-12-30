//! A memory budget is a cap, not a commitment. The runtime
//! reserves `--memory` and `--stack` as address space and touches no page at
//! start, so resident memory follows what the program uses. The limit and its
//! out-of-memory behavior are unchanged.
//!
//! The same binary measures the growable heap's trims (heap.lsc,
//! `trimOps`; no compiler source path is named here, as one would make
//! our CI pick this binary for every change to the compiler, which
//! CI's `checkHeapPicksLazyMemory` refuses): freed blocks under 1 MiB give their pages back
//! after a burst, LSC_HEAP_TRIM=0 turns that off, a pool larger than one
//! trim's gather goes back in parts, a pool that merges nothing is not
//! sorted again each second, a pool past pinned blocks goes back and its
//! parts end, a busy program trims within a minute and a half and keeps
//! huge pages while an idle program's trim ends them, and a loop
//! that remakes one buffer takes no more page faults for it, and a program
//! that reuses the same small sizes bumps no new bytes at each trim.
#[cfg(target_os = "linux")]
#[path = "support/cpus.rs"]
mod cpus;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

/// Build `source` with `lsc build` and the given budget flags. `None` means
/// the build machine cannot hold the budget, and the caller skips.
fn build(name: &str, source: &str, flags: &[&str]) -> Option<PathBuf> {
    let directory = target_tmpdir().join("lazy_memory").join(name);
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("main.lsc");
    std::fs::write(&file, source).unwrap();
    let executable = directory.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .args(flags)
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    if !built.status.success() && stderr.contains("exceeds physical memory") {
        eprintln!("skipping {name}: this machine has less physical memory than {flags:?}: {stderr}");
        return None;
    }
    assert!(built.status.success(), "{name}: {stderr}");
    Some(executable)
}

/// Run `executable` under `/usr/bin/time` and return its output with the
/// peak resident set size in bytes, or `None` when no such tool is present.
fn peak_rss(executable: &Path) -> Option<(Output, u64)> {
    let (flag, label, scale) = if cfg!(target_os = "macos") {
        ("-l", "maximum resident set size", 1)
    } else {
        ("-v", "Maximum resident set size (kbytes):", 1024)
    };
    let output = match Command::new("/usr/bin/time").arg(flag).arg(executable).output() {
        Ok(output) => output,
        Err(error) => {
            eprintln!("skipping the resident memory check: /usr/bin/time {flag} cannot run: {error}");
            return None;
        }
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    let Some(line) = stderr.lines().find(|line| line.contains(label)) else {
        eprintln!(
            "skipping the resident memory check: /usr/bin/time {flag} printed no `{label}` line: {stderr}"
        );
        return None;
    };
    let number = line.split_whitespace().find_map(|word| word.parse::<u64>().ok());
    let bytes = number.unwrap_or_else(|| panic!("no number in {line:?}")) * scale;
    Some((output, bytes))
}

const LIMIT: u64 = 64 * 1024 * 1024;

#[test]
fn a_trivial_program_with_a_2gb_budget_stays_under_64mb_resident() {
    for (name, flags) in [
        ("heap-default", &[][..]),
        ("heap-2gb", &["--memory", "2_gib"][..]),
        ("heap-2gb-stack-1gb", &["--memory", "2_gib", "--stack", "1_gib"]),
    ] {
        let Some(executable) = build(name, "fn main[log]():\n  print(1)\n", flags) else { continue };
        let Some((output, rss)) = peak_rss(&executable) else { return };
        assert!(
            output.status.success(),
            "{name}: {:?}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, b"1\n", "{name}");
        eprintln!("{name}: peak resident set size {rss} bytes");
        assert!(rss < LIMIT, "{name}: peak resident set size {rss} bytes, limit {LIMIT}");
    }
}

/// Fill a `List<int>` with `tryPush` until the 40 MiB budget refuses, then
/// grow it once more with the infallible `push`.
///
/// Capacity doubles: growing from `c` to `2c` elements bumps a fresh `16c +
/// 40`-byte buffer past the merged hole of the earlier ones. Under a `--memory`
/// of 16 MiB or more, a block of 8 KiB or more whose class is under 1 MiB is
/// counted at its size class (up to an eighth more), and the list takes that
/// room as capacity. Each later doubling keeps the extra eighth, so the same 20
/// allocations (4 elements, then 19 doublings) end at 2,359,136 elements (about
/// 18 MiB) instead of the 2,097,152 that the earlier build, which touched every
/// page at start, and every build before the size-class counting printed. The
/// next doubling, about 36 MiB more, doesn't fit the 40 MiB budget. The lazily
/// backed pages are real memory.
const FILL: &str = r#"
fn main[log]():
  mut xs: List<int> = []
  let count = 0
  let more = true
  while more:
    pushed = now xs.tryPush(7)
    if pushed is null:
      now more = false
    else:
      now count = count.add(1, saturate)
  print(count)
  print(xs.length() == count)
  now xs.push(7)
  print("unreachable")
"#;

#[cfg(unix)]
#[test]
fn allocating_near_the_budget_still_fails_at_the_same_size() {
    use std::os::unix::process::ExitStatusExt;

    let executable =
        build("fill-40mb", FILL, &["--memory", "40_mib"]).expect("40 MiB fits on any test machine");
    let output = Command::new(&executable).output().unwrap();
    // The fallible push returns null at the count FILL's comment gives (the
    // same with lazy pages as with touched ones), and the infallible one
    // flushes standard output, then ends the process with SIGKILL, as before.
    // The runtime's one line names the cause before the kill,
    // and (L3.4) the push that ran out.
    assert_eq!(String::from_utf8_lossy(&output.stdout), "2359136\ntrue\n");
    assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "lsc: out of memory: the heap budget (40 MiB) ran out in main ({}:14); build with a larger --memory\n",
            // The file from the program's folder.
            "main.lsc"
        )
    );
    // Pages the program writes do become resident: the final list's
    // 2,359,136 eight-byte elements are about 18 MiB alone, above the 16 MiB
    // floor.
    if let Some((_, rss)) = peak_rss(&executable) {
        eprintln!("fill-40mb: peak resident set size {rss} bytes");
        assert!(rss >= 16 * 1024 * 1024, "peak resident set size {rss} bytes");
    }
}

/// Trims (heap.lsc, `trimOps`): a growable heap merges its
/// freed blocks under 1 MiB, once 64 MiB are freed since the last trim,
/// the process has idled for 10 seconds, and then frees 1 MiB more, and
/// gives the system back each run's whole pages, so the resident size
/// falls after a burst. Before, nothing under 1 MiB was ever given back, and a
/// service stayed at its largest burst (a deploy service at 4.0 GiB, Nov
/// 20). The program makes 150,000 strings of 1,000 bytes through strings
/// that double, about 300 MB resident at the peak, and drops them. Then,
/// for up to 30 seconds, until its resident bytes are under a third of the
/// peak, it remakes and drops a small ring each half second, so it goes on
/// freeing, mostly idle, past the trims' 10-second window and their parts
/// a second apart, as a service between requests does;
/// and last it makes a ring again, from the pages a trim gave back, and
/// checks each string against its seed's, so a block handed out twice, or
/// a run whose header a trim gave back, shows. It prints the resident
/// bytes at the peak and after, and the count of wrong strings. With
/// `tasks`, two tasks each make 100,000 of the strings (each prints its
/// own peak, about 200 MB, as the other may still run), so the scheduler runs the
/// program and its threads' caches give their lists back to the heap's
/// (heap.lsc, `cacheReleaseOps`).
#[cfg(target_os = "linux")]
fn burst_source(tasks: bool) -> String {
    let main = if tasks {
        r#"
fn main[log, mem, task, clock]() -> null | IoError:
  counts: List<int in 0..1000000> = [100000, 100000]
  peaks <= counts.map(n => task burst(n))
  let peak = 0
  for p in peaks:
    now peak = peak.max(p!)
  await churn(peak)!
  after <= mem.resident()
  log(f'peak ${peak} after ${after!.bytes} wrong ${ring(20000, 2)}')
  null
"#
    } else {
        r#"
fn main[log, mem, clock]() -> null | IoError:
  made <= burst(150000)
  peak = made!
  await churn(peak)!
  after <= mem.resident()
  log(f'peak ${peak} after ${after!.bytes} wrong ${ring(20000, 2)}')
  null
"#
    };
    format!("{SIZED}{BURST}{main}{RING}{CHURN}")
}

/// `sized(n, seed)`: a string of `n` bytes from `seed`'s digits, made by
/// doubling, so each leaves a few smaller blocks freed behind it.
#[cfg(target_os = "linux")]
const SIZED: &str = r#"
fn sized(n: int in 0..100000, seed: int) -> str:
  let s = seed.text() + "."
  while s.length() < n:
    now s = s + s
  s.slice(0, n) ?: ""
"#;

/// `burst(count)`: `count` strings of 1,000 bytes, made and dropped; the
/// resident bytes before the drop.
#[cfg(target_os = "linux")]
const BURST: &str = r#"
fn burst[mem](count: int in 0..1000000) -> int | IoError:
  mut ring: List<str> = []
  let i = 0
  while i < count:
    now ring.push(sized(1000, i))
    now i = i + 1
  resident <= mem.resident()
  resident!.bytes
"#;

/// `ring(count, salt)`: makes `count` strings and checks each.
#[cfg(target_os = "linux")]
const RING: &str = r#"
// A ring of `count` strings made at `salt`'s size, then each checked
// against its seed's: the count of wrong ones.
fn ring(count: int in 0..1000000, salt: int in 1..9) -> int:
  n = salt * 300
  mut strings: List<str> = []
  let i = 0
  while i < count:
    now strings.push(sized(n, salt.mul(1000000, saturate).add(i, saturate)))
    now i = i + 1
  let wrong = 0
  let j = 0
  for s in strings:
    if s != sized(n, salt.mul(1000000, saturate).add(j, saturate)):
      now wrong = wrong.add(1, saturate)
    now j = j + 1
  wrong
"#;

/// `churn(peak)`: the idle half-second rounds of `burst_source`.
#[cfg(target_os = "linux")]
const CHURN: &str = r#"
// Small rings made and dropped each half second, for up to 30 seconds,
// until the resident bytes are under a third of `peak`.
fn churn[clock, mem](peak: int) -> null | IoError:
  let i = 0
  while i < 60:
    _ = ring(2000, 1)
    await clock.sleepMs(500)
    r <= mem.resident()
    if r!.bytes < peak / 3: return null
    now i = i + 1
  null
"#;

/// Runs a burst build, with LSC_HEAP_TRIM=0 where `trims` is false, and
/// returns the resident bytes it printed at its peak and after.
#[cfg(target_os = "linux")]
fn peak_and_after(name: &str, executable: &Path, trims: bool) -> (u64, u64) {
    let mut command = Command::new(executable);
    if !trims {
        command.env("LSC_HEAP_TRIM", "0");
    }
    let output = command.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{name}: {:?}: {stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let words: Vec<&str> = stdout.split_whitespace().collect();
    match words[..] {
        ["peak", peak, "after", after, "wrong", "0"] => (peak.parse().unwrap(), after.parse().unwrap()),
        _ => panic!("{name}: unexpected output {stdout:?}"),
    }
}

/// Linux only: the trims give pages back with madvise there, and are off
/// on macOS (heap.lsc, `systemCalls`). Each build runs with trims and with
/// LSC_HEAP_TRIM=0 at once, so the test takes the kill switch's run, 30
/// seconds.
#[cfg(target_os = "linux")]
#[test]
fn a_burst_of_small_blocks_is_given_back_once_freed() {
    let runs: Vec<_> = [("trim-burst", false), ("trim-burst-tasks", true)]
        .into_iter()
        .flat_map(|(name, tasks)| {
            let executable =
                build(name, &burst_source(tasks), &[]).expect("a growable heap has no budget to refuse");
            [true, false].map(|trims| {
                let executable = executable.clone();
                (name, trims, std::thread::spawn(move || peak_and_after(name, &executable, trims)))
            })
        })
        .collect();
    for (name, trims, run) in runs {
        let (peak, after) = run.join().unwrap();
        eprintln!("{name}, trims {trims}: resident {peak} bytes at the peak, {after} after");
        if trims {
            assert!(after < peak / 2, "{name}: resident {peak} bytes at the peak, {after} after the drop");
        } else {
            // The kill switch: the freed blocks stay resident, as before
            // trims.
            assert!(
                after > peak / 4 * 3,
                "{name}, LSC_HEAP_TRIM=0: resident {peak} bytes at the peak, {after} after the drop"
            );
        }
    }
}

/// 400,000 strings of 300 and 700 bytes in turn, so each size's freed
/// blocks lie between the other's: more blocks than one trim gathers
/// (heap.lsc, `trimGatherBlocks`, 262,144), so the pool goes back in parts
/// a second apart, each taking a share of every list and counting its
/// progress on the list after the one the last counted (`trimSlotOffset`).
/// Then the idle churn of `burst_source`.
#[cfg(target_os = "linux")]
fn interleaved_source() -> String {
    format!(
        "{SIZED}{}{RING}{CHURN}",
        r#"
fn burst[mem](count: int in 0..1000000) -> int | IoError:
  mut ring: List<str> = []
  let small = true
  let i = 0
  while i < count:
    n = if small: 300 else: 700
    now ring.push(sized(n, i))
    now small = not small
    now i = i + 1
  resident <= mem.resident()
  resident!.bytes

fn main[log, mem, clock]() -> null | IoError:
  made <= burst(400000)
  peak = made!
  await churn(peak)!
  after <= mem.resident()
  log(f'peak ${peak} after ${after!.bytes} wrong ${ring(20000, 2)}')
  null
"#
    )
}

#[cfg(target_os = "linux")]
#[test]
fn a_pool_larger_than_one_gather_of_two_sizes_goes_back() {
    let executable = build("trim-interleaved", &interleaved_source(), &[])
        .expect("a growable heap has no budget to refuse");
    let (peak, after) = peak_and_after("trim-interleaved", &executable, true);
    eprintln!("trim-interleaved: resident {peak} bytes at the peak, {after} after");
    assert!(after < peak / 2, "trim-interleaved: resident {peak} bytes at the peak, {after} after the drop");
}

/// 300,000 strings of 512 bytes, each followed by one of 24, all freed
/// at once (a leak report's shape, Nov 22: kg.search's load of a 4 KiB vector
/// and short strings a row kept 1.66 GiB after 80 s idle). Each size's list
/// alone holds more blocks than one trim gathers (heap.lsc,
/// `trimGatherBlocks`, 262,144), and no block of either size lies beside
/// another of its own: a trim must gather both sizes at once for any run
/// to reach a span it gives back. Then idle half-second rounds until the
/// resident bytes are under a tenth of the peak, or 30 seconds.
#[cfg(target_os = "linux")]
fn mixed_pairs_source() -> String {
    format!(
        "{SIZED}{}{RING}",
        r#"
fn burst[mem](count: int in 0..1000000) -> int | IoError:
  mut ring: List<str> = []
  let i = 0
  while i < count:
    now ring.push(sized(512, i))
    now ring.push(sized(24, i))
    now i = i + 1
  resident <= mem.resident()
  resident!.bytes

fn tenth[clock, mem](peak: int) -> null | IoError:
  let i = 0
  while i < 60:
    _ = ring(2000, 1)
    await clock.sleepMs(500)
    r <= mem.resident()
    if r!.bytes < peak / 10: return null
    now i = i + 1
  null

fn main[log, mem, clock]() -> null | IoError:
  made <= burst(300000)
  peak = made!
  await tenth(peak)!
  after <= mem.resident()
  log(f'peak ${peak} after ${after!.bytes} wrong ${ring(20000, 2)}')
  null
"#
    )
}

/// The leak report's pass line: the pool back under a tenth of its peak within
/// the idle rounds. Before the trims gathered a share of each list, the
/// first trim gathered only the 24-byte list, merged none of it, and the
/// pool stayed whole (a PR build host, Nov 22: 1.74 GB kept of 1.74 GB at
/// 420,000 pairs of 4 KiB and 24 bytes).
#[cfg(target_os = "linux")]
#[test]
fn a_pool_of_two_sizes_each_past_one_gather_goes_back() {
    let executable = build("trim-mixed-pairs", &mixed_pairs_source(), &[])
        .expect("a growable heap has no budget to refuse");
    let (peak, after) = peak_and_after("trim-mixed-pairs", &executable, true);
    eprintln!("trim-mixed-pairs: resident {peak} bytes at the peak, {after} after");
    assert!(after < peak / 10, "trim-mixed-pairs: resident {peak} bytes at the peak, {after} after the drop");
}

/// The pool of `mixed_pairs_source`, then 30 s of half-second sleeps that
/// free nothing but what `mem.resident` reads: the parts after the first
/// come only from the idle workers' asks (runtime/tasks.lsc, `workerMain`;
/// heap.lsc, `trimIdleHelper`). Before them, each part waited on the
/// program's frees, and the leak report's idle repro kept 4.24 GB of 4.77 GB
/// after 80 s, at 2.3 million freed blocks (a PR build host, Nov 22).
#[cfg(target_os = "linux")]
fn idle_pairs_source() -> String {
    mixed_pairs_source().replace("    _ = ring(2000, 1)\n", "")
}

#[cfg(target_os = "linux")]
#[test]
fn a_pool_of_two_sizes_goes_back_while_the_program_sleeps() {
    let source = idle_pairs_source();
    assert_ne!(source, mixed_pairs_source(), "the idle rounds free nothing of their own");
    let executable = build("trim-idle-pairs", &source, &[]).expect("a growable heap has no budget to refuse");
    let (peak, after) = peak_and_after("trim-idle-pairs", &executable, true);
    eprintln!("trim-idle-pairs: resident {peak} bytes at the peak, {after} after");
    assert!(
        after < peak / 10,
        "trim-idle-pairs: resident {peak} bytes at the peak, {after} after the idle rounds"
    );
}

/// The leak report's kg shape: 383,764 rows of six strings each, a body
/// and five fields in 2 to 7 sizes each, about 2.3 million blocks in 25
/// lists of different counts, dropped at once; then light periodic work,
/// 200 KB made and freed each 15 s, as a service's kg probe idles. The lines it
/// prints: the resident bytes held, then after each 15 s round.
#[cfg(target_os = "linux")]
fn kg_rows_source() -> String {
    r#"
fn fill[mem](rows: int in 0..1000000) -> int | IoError:
  mut kept: List<str> = []
  let i = 0
  while i < rows:
    now kept.push("b".repeat(200 + (i % 7) * 100))
    now kept.push("s".repeat(16 + (i % 5) * 8))
    now kept.push("m".repeat(40 + (i % 3) * 24))
    now kept.push("l".repeat(120 + (i % 4) * 40))
    now kept.push("t".repeat(24))
    now kept.push("u".repeat(300 + (i % 6) * 100))
    now i = i + 1
  resident <= mem.resident()
  resident!.bytes

fn main[log, mem, clock]() -> null | IoError:
  filled <= fill(383764)
  held = filled!
  let line = f'held ${held}'
  let round = 0
  while round < 9:
    await clock.sleepMs(15000)
    _ = "y".repeat(200000).length()
    r <= mem.resident()
    now line = line + f' ${r!.bytes}'
    now round = round + 1
  log(line)
  null
"#
    .to_string()
}

/// The kg shape's freed rows back under a tenth of what they held within 120 s
/// (8 rounds) of light work, and still under it at 135 s. On a quiet host each
/// part gives back about 35 MB, about 1.4 s apart, so the pool is back in 60 to
/// 90 s; under our CI's load the parts came a wake apart, about 96 MB each 15
/// s, back only at 105 s, which a 90 s bar failed four times on Nov 22. This
/// program holds about 657 MB. On main the whole pool stayed, and on the heads
/// before the trim change's second round, 1.44 to 1.58 GB of the leak-sized
/// shape's 1.65, so the bar still catches either. Parts that ended on a miss
/// left 0.72 GiB of a service's 1.68 (dc3cda98) and 1.51 GB of the leak-sized
/// shape's 1.65 (Nov 22).
#[cfg(target_os = "linux")]
#[test]
fn a_dropped_table_of_many_sizes_goes_back_under_light_work() {
    let executable =
        build("trim-kg-rows", &kg_rows_source(), &[]).expect("a growable heap has no budget to refuse");
    let output = Command::new(&executable).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{:?}: {stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let words: Vec<&str> = stdout.split_whitespace().collect();
    assert_eq!(words.len(), 11, "trim-kg-rows: unexpected output {stdout:?}");
    assert_eq!(words[0], "held", "trim-kg-rows: unexpected output {stdout:?}");
    let numbers: Vec<u64> = words[1..].iter().map(|w| w.parse().unwrap()).collect();
    let held = numbers[0];
    eprintln!("trim-kg-rows: held {held}, after each 15 s round {:?}", &numbers[1..]);
    assert!(numbers[8] < held / 10, "trim-kg-rows: {} of {held} resident after 120 s", numbers[8]);
    assert!(numbers[9] < held / 10, "trim-kg-rows: {} of {held} resident after 135 s", numbers[9]);
}

/// 600,000 strings of 300 bytes, of which every other one stays: the
/// 300,000 freed blocks, more than one trim gathers, each lie between two
/// kept ones, so a trim gives nearly nothing back. Then 30 seconds of idle
/// half-second rounds, each timed: a round takes about 2 ms, and one over
/// 20 ms is one in which a release paid a trim's sort, about 40 ms for a
/// full gather of these blocks. Busy parts that merge away fewer than
/// 16,384 blocks (or half the share) of the list they count double the
/// next part's window, up to 64 s (heap.lsc, `trimProgressBlocks`,
/// `trimBackoffMost`).
/// Built with that wait taken out, as before it, a capped trim came back
/// each second and a half: 20 of the 60 rounds took over 40 ms, against 2
/// over 20 ms with it and none over 5 ms with LSC_HEAP_TRIM=0 (a PR build
/// host, Nov 20).
#[cfg(target_os = "linux")]
fn pinned_source() -> String {
    format!(
        "{SIZED}{}{RING}",
        r#"
fn pinned(count: int in 0..1000000) -> List<str>:
  mut all: List<str> = []
  let i = 0
  while i < count:
    now all.push(sized(300, i))
    now i = i + 1
  mut kept: List<str> = []
  let keep = false
  for s in all:
    if keep: now kept.push(s)
    now keep = not keep
  kept

fn main[log, clock]():
  kept = pinned(600000)
  let slow = 0
  let i = 0
  while i < 60:
    start = clock.monoMs()
    _ = ring(2000, 1)
    if clock.monoMs() - start > 20: now slow = slow.add(1, saturate)
    await clock.sleepMs(500)
    now i = i + 1
  log(f'kept ${kept.length()} slow ${slow} wrong ${ring(20000, 2)}')
"#
    )
}

#[cfg(target_os = "linux")]
#[test]
fn a_pool_that_gives_nothing_back_is_not_sorted_each_second() {
    let executable =
        build("trim-pinned", &pinned_source(), &[]).expect("a growable heap has no budget to refuse");
    let output = Command::new(&executable).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{:?}: {stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let words: Vec<&str> = stdout.split_whitespace().collect();
    let slow: u64 = match words[..] {
        ["kept", "300000", "slow", slow, "wrong", "0"] => slow.parse().unwrap(),
        _ => panic!("trim-pinned: unexpected output {stdout:?}"),
    };
    eprintln!("trim-pinned: {slow} of 60 rounds over 20 ms");
    assert!(slow <= 10, "trim-pinned: {slow} of 60 rounds over 20 ms");
}

/// `pinned_source`'s pool of 300,000 freed blocks pinned between kept
/// ones, then 90 s of half-second sleeps with no work at all: the CPU
/// ticks (/proc/self/stat's utime and stime, 1/100 s) the process spends
/// in its first 30 s asleep and in the 60 s after, which are its trims'
/// sorts, made at an idle worker's ask. Its parts form no new run, so they
/// back off (heap.lsc, `trimBackoffMost`): a part at about 10, 12, 16 and
/// 24 s, then 40 and 72 s, four in the first window and two in the second.
/// Before, an idle part went on each second whatever it merged, a sort of
/// up to 262,144 blocks under the heap's lock a second, indefinitely: 20
/// and then 60. Each part's CPU grows with
/// the host's load (29 ticks for the first 30 s on a quiet host, 79 to 97
/// in our CI, Nov 22), so the tests compare the two windows of one run,
/// not ticks with a bound.
#[cfg(target_os = "linux")]
fn pinned_idle_source() -> String {
    format!(
        "{SIZED}{}",
        r#"
fn pinned(count: int in 0..1000000) -> List<str>:
  mut all: List<str> = []
  let i = 0
  while i < count:
    now all.push(sized(300, i))
    now i = i + 1
  mut kept: List<str> = []
  let keep = false
  for s in all:
    if keep: now kept.push(s)
    now keep = not keep
  kept

fn ticks[fs]() -> int:
  stat <= fs.readTextLossy("/proc/self/stat")
  text = stat catch ""
  rest = text.split(") ").get(1) ?: ""
  fields = rest.split(" ")
  user = int.parse(fields.get(11) ?: "") catch 0
  system = int.parse(fields.get(12) ?: "") catch 0
  user.add(system, saturate)

fn main[log, clock, fs]():
  kept = pinned(600000)
  before <= ticks()
  let i = 0
  let middle = 0
  while i < 180:
    await clock.sleepMs(500)
    now i = i + 1
    if i == 60:
      read <= ticks()
      now middle = read
  after <= ticks()
  first = middle.sub(before, saturate)
  second = after.sub(middle, saturate)
  log(f'kept ${kept.length()} ticks ${first} ${second}')
"#
    )
}

/// `pinned_idle_source` with light work in each half-second round: 2,000
/// 64-byte strings made side by side and dropped, 2,000 blocks of 112
/// bytes, 224 KB, so about 450 KB a second, under what an idle ask allows
/// between two asks (heap.lsc, `trimCatchUpBytes`, 1 MiB). Their fresh
/// frees form small new runs each part; an idle part counts as progress
/// only where its new runs give back more than 1 MiB, so the pinned
/// pool's parts still back off. Its
/// earlier form passed at acef9064 too (30 ticks against 9 over 30 s):
/// this shape doesn't make that head sort each second. heap.test.lsc's
/// pin of the run's KiB proves the fix.
#[cfg(target_os = "linux")]
fn pinned_light_source() -> String {
    pinned_idle_source()
        .replace("    await clock.sleepMs(500)\n", "    await clock.sleepMs(500)\n    _ = light()\n")
        + r#"
fn light() -> int:
  mut made: List<str> = []
  let i = 0
  while i < 2000:
    now made.push("w".repeat(64))
    now i = i + 1
  made.length()
"#
}

/// The CPU ticks `pinned_idle_source`'s program spends in its first 30 s
/// asleep and in the 60 s after, with trims on or, where `trims` is false,
/// LSC_HEAP_TRIM=0.
#[cfg(target_os = "linux")]
fn idle_ticks(executable: &Path, trims: bool) -> (u64, u64) {
    let mut command = Command::new(executable);
    if !trims {
        command.env("LSC_HEAP_TRIM", "0");
    }
    let output = command.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "trims {trims}: {:?}: {stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    match stdout.split_whitespace().collect::<Vec<_>>()[..] {
        ["kept", "300000", "ticks", first, second] => (first.parse().unwrap(), second.parse().unwrap()),
        _ => panic!("trim-pinned-idle: unexpected output {stdout:?}"),
    }
}

/// `executable`'s trims' extra CPU in each window: its ticks with trims on,
/// less those of a run with trims off at the same time, so that both see the
/// same load. The second window is twice as long as the first, so its ticks
/// must be no more than twice the first's: the parts' rate must not rise.
/// Backing off, the parts thin out (4 parts in the first window, 2 in the
/// second): 4,441 passing CI runs of the two tests that use this over 60 hours
/// (Nov 22 to 24 2026) sat at 0.44 times the first's ticks at the median and
/// 0.97 at most. Going on each second, the second window has three times the
/// parts: with no backoff (`trimBackoffMost` 0), 12 runs on a PR build host
/// under 8 busy loops and 6 runs at once took 2.47 to 3.29 times the first's
/// ticks. The bound was the first's ticks, not twice: a loaded CI host's parts
/// cost more, and unevenly, and 15 CI runs of Nov 23 and 24 failed it at 1.02
/// to 1.24 times with the parts still backing off. Twice the first's ticks sits
/// between the two.
#[cfg(target_os = "linux")]
fn assert_parts_thin_out(name: &str, executable: &Path) {
    let runs = [true, false].map(|trims| {
        let executable = executable.to_path_buf();
        std::thread::spawn(move || idle_ticks(&executable, trims))
    });
    let [on, off] = runs.map(|run| run.join().unwrap());
    let first = on.0.saturating_sub(off.0);
    let second = on.1.saturating_sub(off.1);
    eprintln!(
        "{name}: ticks with trims {on:?}, without {off:?}: {first} in the first 30 s, {second} in the 60 s after"
    );
    assert!(
        second <= first * 2,
        "{name}: trims took {second} ticks in the 60 s after the first 30, more than twice the {first} in them (with trims {on:?}, without {off:?})"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_pinned_pool_beside_light_work_is_not_sorted_each_second() {
    let source = pinned_light_source();
    assert_ne!(source, pinned_idle_source(), "each round does light work");
    let executable =
        build("trim-pinned-light", &source, &[]).expect("a growable heap has no budget to refuse");
    assert_parts_thin_out("trim-pinned-light", &executable);
}

#[cfg(target_os = "linux")]
#[test]
fn a_pinned_pool_in_an_idle_program_is_not_sorted_each_second() {
    let executable = build("trim-pinned-idle", &pinned_idle_source(), &[])
        .expect("a growable heap has no budget to refuse");
    assert_parts_thin_out("trim-pinned-idle", &executable);
}

/// `pinned_source`'s pool, its strings in eight sizes, 300 to 748 bytes,
/// in turn, so eight lists each hold more than their share of a gather
/// and none merges: the parts back off, a doubling of the window for each
/// miss in a row (`trimBackoffMost`), not one sort per list. Each
/// part is a sort under the heap's lock, and now comes at an idle
/// worker's ask too (`trimIdleOps`), so the bound on slow rounds is
/// `pinned_source`'s.
#[cfg(target_os = "linux")]
fn pinned_sizes_source() -> String {
    pinned_source().replace("now all.push(sized(300, i))", "now all.push(sized(300 + (i / 2 % 8) * 64, i))")
}

#[cfg(target_os = "linux")]
#[test]
fn a_pool_pinned_in_eight_sizes_is_not_sorted_each_second() {
    let source = pinned_sizes_source();
    assert_ne!(source, pinned_source(), "the pool is in eight sizes");
    let executable =
        build("trim-pinned-sizes", &source, &[]).expect("a growable heap has no budget to refuse");
    let output = Command::new(&executable).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{:?}: {stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let words: Vec<&str> = stdout.split_whitespace().collect();
    let slow: u64 = match words[..] {
        ["kept", "300000", "slow", slow, "wrong", "0"] => slow.parse().unwrap(),
        _ => panic!("trim-pinned-sizes: unexpected output {stdout:?}"),
    };
    eprintln!("trim-pinned-sizes: {slow} of 60 rounds over 20 ms");
    assert!(slow <= 10, "trim-pinned-sizes: {slow} of 60 rounds over 20 ms");
}

/// First, 24 of the same half-second rounds on a fresh heap with no pool,
/// timed, as a baseline of the host's own stalls (the test skips its timing
/// bound where 4 or more are slow: its output line says so, and
/// .config/nextest.toml shows it at the run's end).
///
/// The mix reviews 506270 and 507748 asked for, in turn: a burst of
/// 1,000-byte strings that goes back (so its runs stay listed, given back,
/// as single blocks); 300,000 freed 300-byte blocks each between two kept
/// ones, more than one trim gathers, which merge nothing; and a second pool
/// of 60,000 freed 2,000-byte strings, which merges. Then idle half-second
/// rounds, each making and dropping a ring of 2,000 300-byte strings and
/// a spray of 40,000 64-byte strings side by side, as a service's requests
/// keep freeing: until half the second pool has gone back (up to 80), then
/// 40 more, each timed, where a round over the fastest by 100 ms or more is
/// one that a stuck trim cost (the mutant that never ends the parts: 20 of
/// the 40 rounds of 180 to 270 ms). The bound was 20 ms, the trim's sort
/// of about 40 ms, until Nov 21 2026: a loaded host's rounds of 20 to 50 ms
/// failed it in 90 runs a day with the pool back, in both of a run's two
/// programs.
///
/// The second pool goes back only where each part counts its progress on
/// the list after the one the last counted (heap.lsc, `trimSlotOffset`):
/// counting the first capped list each time, every part would count the
/// pinned 300-byte list. And the parts slow once the pool is back only
/// where a busy part that merges away fewer than 16,384 blocks (or half
/// the share) of the list it counted doubles the next part's window
/// (`trimProgressBlocks`, `trimBackoffMost`). Ending them on a
/// part that gave back no bytes, the pool's runs, which go back again each
/// part, keep a capped part coming each second and a half; ending them on
/// one that merged fewer than 16,384 blocks of any list, the spray's
/// 40,000 do.
#[cfg(target_os = "linux")]
fn mixed_source() -> String {
    format!(
        "{SIZED}{BURST}{}{RING}{CHURN}",
        r#"
fn pinned(count: int in 0..1000000) -> List<str>:
  mut all: List<str> = []
  let i = 0
  while i < count:
    now all.push(sized(300, i))
    now i = i + 1
  mut kept: List<str> = []
  let keep = false
  for s in all:
    if keep: now kept.push(s)
    now keep = not keep
  kept

fn pool[mem](count: int in 0..1000000) -> int | IoError:
  mut strings: List<str> = []
  let i = 0
  while i < count:
    now strings.push(sized(2000, i))
    now i = i + 1
  resident <= mem.resident()
  resident!.bytes

// `count` strings of 64 bytes, made side by side and dropped together.
fn spray(count: int in 0..1000000) -> int:
  mut strings: List<str> = []
  let i = 0
  while i < count:
    now strings.push(sized(64, i))
    now i = i + 1
  strings.length()

fn main[log, mem, clock]() -> null | IoError:
  // The host's own stalls first, on a fresh heap with no pool: the same
  // rounds as the timed ones below, each after the same sleep, with no
  // trim's sort in them.
  mut quiet: List<int> = []
  let b = 0
  while b < 24:
    await clock.sleepMs(500)
    bstart = clock.monoMs()
    _ = ring(2000, 1)
    _ = spray(40000)
    now quiet.push(clock.monoMs() - bstart)
    now b = b + 1
  let bfastest = 1000000
  for t in quiet:
    if t < bfastest: now bfastest = t
  let bslow = 0
  for t in quiet:
    if t >= bfastest.add(100, saturate): now bslow = bslow.add(1, saturate)
  made <= burst(100000)
  first = made!
  await churn(first)!
  kept = pinned(600000)
  base <= mem.resident()
  before = base!.bytes
  pooled <= pool(60000)
  peak = pooled!
  half = before.add(peak.sub(before, saturate) / 2, saturate)
  // Rounds until half the second pool has gone back, up to 40 seconds.
  let fell = -1
  let i = 0
  while i < 80 and fell < 0:
    _ = ring(2000, 1)
    _ = spray(40000)
    await clock.sleepMs(500)
    r <= mem.resident()
    if r!.bytes < half: now fell = i
    now i = i + 1
  // Then 20 seconds more, each round timed.
  mut took: List<int> = []
  let j = 0
  while j < 40:
    start = clock.monoMs()
    _ = ring(2000, 1)
    _ = spray(40000)
    now took.push(clock.monoMs() - start)
    await clock.sleepMs(500)
    now j = j + 1
  let fastest = 1000000
  for t in took:
    if t < fastest: now fastest = t
  let slow = 0
  for t in took:
    if t >= fastest.add(100, saturate): now slow = slow.add(1, saturate)
  after <= mem.resident()
  let times = ""
  for t in took:
    now times = f'${times}${t},'
  log(
    f'kept ${kept.length()} before ${before} peak ${peak} fell ${fell} after ${after!.bytes} fastest ${fastest} slow ${slow} quiet ${bslow} wrong ${ring(20000, 2)} times ${times}'
  )
  null
"#
    )
}

#[cfg(target_os = "linux")]
#[test]
fn a_pool_past_pinned_blocks_goes_back_and_the_parts_end() {
    let executable =
        build("trim-mixed", &mixed_source(), &[]).expect("a growable heap has no budget to refuse");
    // The count of slow rounds is the one check a host's stall can fail: it
    // failed and then passed alone at the same commit in 89 runs in the 24
    // hours to 3:06 PM ET Nov 21 2026 (our CI's quarantine mail), with the
    // pool back each time. A stall begun after the baseline rounds is not seen by
    // them, so a failing count is read once more: a heap that slows its own
    // rounds does it in both programs, a stall seldom lands in both.
    // Cost: another 60 s program, only after a failing first one.
    let first = mixed_run(&executable);
    let Some(first) = first else { return };
    eprintln!("trim-mixed: {first}; running it once more");
    if let Some(second) = mixed_run(&executable) {
        panic!("trim-mixed: {first}; and again: {second}");
    }
}

/// One run of the mixed program: its own checks panic at once, and a count
/// of slow rounds past the bound returns what it saw.
#[cfg(target_os = "linux")]
fn mixed_run(executable: &Path) -> Option<String> {
    let output = Command::new(executable).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{:?}: {stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let words: Vec<&str> = stdout.split_whitespace().collect();
    let round_times;
    let (before, peak, fell, after, slow, base): (u64, u64, i64, u64, u64, u64) = match words[..] {
        [
            "kept",
            "300000",
            "before",
            before,
            "peak",
            peak,
            "fell",
            fell,
            "after",
            after,
            "fastest",
            fastest,
            "slow",
            slow,
            "quiet",
            base,
            "wrong",
            "0",
            "times",
            times,
        ] => {
            eprintln!("trim-mixed: the fastest timed round took {fastest} ms");
            round_times = times;
            (
                before.parse().unwrap(),
                peak.parse().unwrap(),
                fell.parse().unwrap(),
                after.parse().unwrap(),
                slow.parse().unwrap(),
                base.parse().unwrap(),
            )
        }
        _ => panic!("trim-mixed: unexpected output {stdout:?}"),
    };
    eprintln!(
        "trim-mixed: resident {before} bytes before the second pool, {peak} at its peak, half back by round {fell}, {after} at the end; {slow} of the 40 rounds after 100 ms or more over the fastest; {base} of the 24 rounds at the start, before any pool, were as slow"
    );
    assert!(peak > before, "trim-mixed: the second pool added nothing: {before} before, {peak} at its peak");
    assert!(
        fell >= 0 && after < before + (peak - before) / 2,
        "trim-mixed: less than half the second pool went back: {before} before, {peak} at its peak, {after} at the end"
    );
    // The same rounds before any pool (24 of them, so 4 is the 6 of 40's rate):
    // where a sixth or more of those are slow already, the host stalls the
    // process at the bound's rate or more, and the count says nothing about the
    // heap: two CI runners had 35 of this test's 54 failures in the 429 runs of
    // Nov 21 2026 that held it, with 9 to 16 rounds 20 ms or more over the
    // fastest (the earlier bound) and the pool back.
    if base >= 4 {
        eprintln!(
            "trim-mixed: {base} of the 24 rounds before the pool were slow: this host stalls, so its {slow} of 40 is not asserted"
        );
        return None;
    }
    if slow > 6 {
        return Some(format!(
            "{slow} of the 40 rounds after the pool went back took 100 ms or more over the fastest ({base} of 24 before it); the 40 round times in ms: {round_times}"
        ));
    }
    None
}

/// A burst, then rounds with no sleep, busy all the while, for up to 90
/// seconds until the resident bytes are under a third of the peak: a busy
/// program trims once 60 seconds have passed since its countdown first ran
/// out (heap.lsc, `trimBusyMs`), as a service that never idles needs. That
/// trim, within five minutes of the countdown's end, keeps huge pages
/// (heap.lsc, `hugeBusyKeepMs`): it prints the count of its large mappings
/// and of those MADV_NOHUGEPAGE marks, none.
#[cfg(target_os = "linux")]
fn busy_source() -> String {
    format!(
        "{SIZED}{BURST}{}{RING}{NOHUGE}",
        r#"
fn main[log, mem, clock, fs]() -> null | IoError:
  made <= burst(100000)
  peak = made!
  start = clock.monoMs()
  let after = peak
  while clock.monoMs() - start < 90000 and after >= peak / 3:
    _ = ring(2000, 1)
    r <= mem.resident()
    now after = r!.bytes
  took = clock.monoMs() - start
  marks <= hugeMarks()
  log(f'peak ${peak} after ${after} seconds ${took / 1000} large ${marks} wrong ${ring(20000, 2)}')
  null
"#
    )
}

/// `hugeMarks()`: the count of the process's mappings of 16 MiB or more,
/// and of those MADV_NOHUGEPAGE marks (`nh` in their VmFlags, which
/// heap.lsc's `hugeOffOps` sets on every mapping when a trim ends huge
/// pages), as "<all> <marked>", or "-1 -1" where /proc/self/smaps can't be
/// read. Smaller mappings are left out: Linux 6.7 and later mark a thread's
/// stack (MAP_STACK, 8 MiB) `nh` of its own.
#[cfg(target_os = "linux")]
const NOHUGE: &str = r#"
fn hugeMarks[fs]() -> str:
  text = fs.readTextStrict("/proc/self/smaps").await catch return "-1 -1"
  let big = false
  let all = 0
  let marked = 0
  for line in text.split("\n"):
    ends = (line.split(" ").get(0) ?: "").split("-")
    if ends.length() == 2:
      lo = int.parse(ends.get(0) ?: "", radix: 16) catch -1
      hi = int.parse(ends.get(1) ?: "", radix: 16) catch -1
      now big = lo >= 0 and hi.sub(lo, saturate) >= 16777216
      if big: now all = all.add(1, saturate)
    elif big and line.startsWith("VmFlags:") and (line + " ").contains(" nh "):
      now marked = marked.add(1, saturate)
  f'${all} ${marked}'
"#;

/// Whether the kernel has transparent huge pages, which MADV_NOHUGEPAGE
/// needs to mark a mapping.
#[cfg(target_os = "linux")]
fn kernel_has_huge_pages() -> bool {
    Path::new("/sys/kernel/mm/transparent_hugepage/enabled").exists()
}

#[cfg(target_os = "linux")]
#[test]
fn a_busy_program_gives_a_burst_back_within_a_minute_and_a_half() {
    let executable =
        build("trim-busy", &busy_source(), &[]).expect("a growable heap has no budget to refuse");
    let output = Command::new(&executable).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{:?}: {stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let words: Vec<&str> = stdout.split_whitespace().collect();
    let (peak, after, seconds, large, marked): (u64, u64, u64, i64, i64) = match words[..] {
        ["peak", peak, "after", after, "seconds", seconds, "large", large, marked, "wrong", "0"] => (
            peak.parse().unwrap(),
            after.parse().unwrap(),
            seconds.parse().unwrap(),
            large.parse().unwrap(),
            marked.parse().unwrap(),
        ),
        _ => panic!("trim-busy: unexpected output {stdout:?}"),
    };
    eprintln!("trim-busy: resident {peak} bytes at the peak, {after} after {seconds} s busy");
    eprintln!("trim-busy: {marked} of {large} mappings of 16 MiB or more marked nohugepage");
    assert!(after < peak / 2, "trim-busy: resident {peak} bytes at the peak, {after} after {seconds} s busy");
    // The trim gave the burst back and left huge pages on: no large
    // mapping of the process is marked MADV_NOHUGEPAGE, so khugepaged and
    // new faults may still back the heap's other ranges with 2 MiB pages.
    assert!(large > 0, "trim-busy: no mapping of 16 MiB or more read (smaps unreadable or empty)");
    assert!(marked == 0, "trim-busy: a busy trim marked {marked} of {large} large mappings nohugepage");
}

/// Spinning shells pinned to one CPU, killed when dropped.
#[cfg(target_os = "linux")]
struct Spinners(Vec<std::process::Child>);

#[cfg(target_os = "linux")]
impl Drop for Spinners {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// `executable` pinned to one CPU beside `spinning` shells that spin on
/// it, so it gets a share of that core (a third beside two), as on a
/// loaded CI host, for its
/// whole run, or, with `shared_for`, only for that long from its start:
/// its output and the CPU, or None, having said `CHECKED NOTHING` on
/// standard error, where `taskset` can't pin it (`name` names the test in
/// the line).
#[cfg(target_os = "linux")]
fn on_a_shared_cpu(
    name: &str,
    executable: &Path,
    spinning: usize,
    shared_for: Option<std::time::Duration>,
) -> Option<(Output, String)> {
    // The first CPU this process may run on (tests/support/cpus.rs).
    let Some(cpu) = cpus::first_cpus(1) else {
        eprintln!("{name}: CHECKED NOTHING: /proc/self/status has no Cpus_allowed_list");
        return None;
    };
    let pinned = cpus::pinned(Some(&cpu), "true").status();
    if !matches!(pinned, Ok(status) if status.success()) {
        eprintln!("{name}: CHECKED NOTHING: taskset can't pin to CPU {cpu} ({pinned:?})");
        return None;
    }
    // Each child goes into `Spinners` as it is spawned, so a failed spawn
    // still kills those before it.
    let mut spinners = Spinners(Vec::new());
    for _ in 0..spinning {
        let child = cpus::pinned(Some(&cpu), "sh")
            .args(["-c", "while :; do :; done"])
            .spawn()
            .expect("taskset runs a spinning shell");
        spinners.0.push(child);
    }
    let mut command = cpus::pinned(Some(&cpu), executable);
    let output = match shared_for {
        None => command.output().unwrap(),
        Some(time) => {
            let child = command
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            std::thread::sleep(time);
            drop(spinners);
            child.wait_with_output().unwrap()
        }
    };
    assert!(
        output.status.success(),
        "{name}: {:?}: {}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Some((output, cpu))
}

/// `busy_source`'s program on a shared CPU (`on_a_shared_cpu`): by CPU
/// share alone each window reads as idle (under half a core), and an idle
/// window's trim ends huge pages for the whole process (heap.lsc,
/// `hugeOffOps`). It was runnable, not idle, so its trims must keep huge
/// pages (`trimWaitShift`), and still give the burst back. Where
/// `taskset` can't pin it, or the kernel has no transparent huge pages, it
/// says `CHECKED NOTHING` for what it can't check
/// (.config/nextest.toml shows the line on a pass).
#[cfg(target_os = "linux")]
#[test]
fn a_starved_busy_program_keeps_huge_pages() {
    starved_busy_program_keeps_huge_pages("trim-starved", 2);
}

/// `a_starved_busy_program_keeps_huge_pages` beside one spinning shell, a
/// fair two-way share: about half its window running and half waiting, so
/// by its CPU share and by its wait alone it could read as neither busy
/// nor starved; its runnable time, both, reads as starved (heap.lsc,
/// `trimWaitShift`), or its CPU share as busy, and either keeps huge pages.
#[cfg(target_os = "linux")]
#[test]
fn a_busy_program_at_a_two_way_share_keeps_huge_pages() {
    starved_busy_program_keeps_huge_pages("trim-two-way", 1);
}

/// `busy_source`'s program on a CPU shared with `spinning` shells
/// (`on_a_shared_cpu`): its trims give the burst back and keep huge pages.
#[cfg(target_os = "linux")]
fn starved_busy_program_keeps_huge_pages(name: &str, spinning: usize) {
    let executable = build(name, &busy_source(), &[]).expect("a growable heap has no budget to refuse");
    let Some((output, cpu)) = on_a_shared_cpu(name, &executable, spinning, None) else { return };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let words: Vec<&str> = stdout.split_whitespace().collect();
    let (peak, after, seconds, large, marked): (u64, u64, u64, i64, i64) = match words[..] {
        ["peak", peak, "after", after, "seconds", seconds, "large", large, marked, "wrong", "0"] => (
            peak.parse().unwrap(),
            after.parse().unwrap(),
            seconds.parse().unwrap(),
            large.parse().unwrap(),
            marked.parse().unwrap(),
        ),
        _ => panic!("{name}: unexpected output {stdout:?}"),
    };
    eprintln!("{name}: resident {peak} bytes at the peak, {after} after {seconds} s on a shared CPU {cpu}");
    eprintln!("{name}: {marked} of {large} mappings of 16 MiB or more marked nohugepage");
    assert!(after < peak / 2, "{name}: resident {peak} bytes at the peak, {after} after {seconds} s");
    assert!(large > 0, "{name}: no mapping of 16 MiB or more read (smaps unreadable or empty)");
    if !kernel_has_huge_pages() {
        eprintln!("{name}: CHECKED NOTHING of huge pages: the kernel has no transparent huge pages");
        return;
    }
    assert!(
        marked == 0,
        "{name}: a starved busy program's trim marked {marked} of {large} large mappings nohugepage"
    );
}

/// The idle twin of `a_starved_busy_program_keeps_huge_pages`:
/// `idle_huge_source`'s program on a shared CPU. Between its half-second
/// rounds it sleeps, and gives the CPU up itself, so it is runnable for a
/// small part of its window (`trimWaitShift`), its own trims' sorts not
/// counted (the runnable time is read again after each trim's work,
/// `trimOps`): it still reads as idle, and its trim ends huge pages, as
/// when it runs alone.
#[cfg(target_os = "linux")]
#[test]
fn an_idle_program_on_a_shared_cpu_still_ends_huge_pages() {
    let executable =
        build("trim-idle-shared", &idle_huge_source(), &[]).expect("a growable heap has no budget to refuse");
    let Some((output, cpu)) = on_a_shared_cpu("trim-idle-shared", &executable, 2, None) else { return };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let words: Vec<&str> = stdout.split_whitespace().collect();
    let (peak, after, large, marked): (u64, u64, i64, i64) = match words[..] {
        ["peak", peak, "after", after, "large", large, marked, "wrong", "0"] => {
            (peak.parse().unwrap(), after.parse().unwrap(), large.parse().unwrap(), marked.parse().unwrap())
        }
        _ => panic!("trim-idle-shared: unexpected output {stdout:?}"),
    };
    eprintln!("trim-idle-shared: resident {peak} bytes at the peak, {after} after, on a shared CPU {cpu}");
    eprintln!("trim-idle-shared: {marked} of {large} mappings of 16 MiB or more marked nohugepage");
    assert!(after < peak / 2, "trim-idle-shared: resident {peak} bytes at the peak, {after} after the drop");
    assert!(large > 0, "trim-idle-shared: no mapping of 16 MiB or more read (smaps unreadable or empty)");
    if !kernel_has_huge_pages() {
        eprintln!(
            "trim-idle-shared: CHECKED NOTHING of huge pages: the kernel has no transparent huge pages"
        );
        return;
    }
    assert!(
        marked > 0,
        "trim-idle-shared: an idle trim on a shared CPU marked none of {large} large mappings nohugepage"
    );
}

/// `interleaved_source`'s pool, 400,000 blocks, about 1.5 of the
/// 262,144 one trim gathers (heap.lsc, `trimGatherBlocks`), so it goes
/// back in two parts; then idle half-second rounds until the resident
/// bytes are under a tenth of the peak, which takes both parts, or 30
/// seconds. It prints the milliseconds from the drop to there.
#[cfg(target_os = "linux")]
fn paced_pool_source() -> String {
    format!(
        "{SIZED}{}{RING}",
        r#"
fn burst[mem](count: int in 0..1000000) -> int | IoError:
  mut ring: List<str> = []
  let small = true
  let i = 0
  while i < count:
    n = if small: 300 else: 700
    now ring.push(sized(n, i))
    now small = not small
    now i = i + 1
  resident <= mem.resident()
  resident!.bytes

fn main[log, mem, clock]() -> null | IoError:
  made <= burst(400000)
  peak = made!
  start = clock.monoMs()
  let after = peak
  let i = 0
  while i < 60 and after >= peak / 10:
    _ = ring(2000, 1)
    await clock.sleepMs(500)
    r <= mem.resident()
    now after = r!.bytes
    now i = i + 1
  log(f'peak ${peak} after ${after} millis ${clock.monoMs() - start} wrong ${ring(20000, 2)}')
  null
"#
    )
}

/// `paced_pool_source`'s pool on a shared CPU: idle, its first part goes
/// back at a window's end, about 10 s after the drop, and its second
/// a catch-up window later, at the idle pace (heap.lsc, `trimCatchUpMs`,
/// 1 s), so under a tenth of the peak by about 11 s. A catch-up window
/// read as busy by its CPU share (its runnable time decides only huge
/// pages, `trimWaitShift`) puts the second part at the busy pace
/// (`trimBusyCatchUpMs`, 10 s), about 20 s; read as busy from the start, the first part waits 60 s
/// (`trimBusyMs`), past the 30 s cap. So it must be under a tenth by 16 s.
#[cfg(target_os = "linux")]
#[test]
fn a_pool_goes_back_in_parts_at_the_idle_pace_on_a_shared_cpu() {
    let executable = build("trim-paced-shared", &paced_pool_source(), &[])
        .expect("a growable heap has no budget to refuse");
    let Some((output, cpu)) = on_a_shared_cpu("trim-paced-shared", &executable, 2, None) else { return };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let words: Vec<&str> = stdout.split_whitespace().collect();
    let (peak, after, millis): (u64, u64, u64) = match words[..] {
        ["peak", peak, "after", after, "millis", millis, "wrong", "0"] => {
            (peak.parse().unwrap(), after.parse().unwrap(), millis.parse().unwrap())
        }
        _ => panic!("trim-paced-shared: unexpected output {stdout:?}"),
    };
    eprintln!(
        "trim-paced-shared: resident {peak} bytes at the peak, {after} after {millis} ms, on a shared CPU {cpu}"
    );
    assert!(
        after < peak / 10,
        "trim-paced-shared: resident {peak} bytes at the peak, {after} after {millis} ms"
    );
    assert!(
        millis < 16000,
        "trim-paced-shared: under a tenth of the peak only after {millis} ms, past the idle pace"
    );
}

/// The burst of `burst_source`, then its idle half-second rounds: an
/// idle window's trim ends huge pages for the whole process (heap.lsc,
/// `hugeOffOps`), so khugepaged does not fill back up the 2 MiB ranges it
/// gave back part of; it prints the count of its large mappings and of
/// those MADV_NOHUGEPAGE marks.
#[cfg(target_os = "linux")]
fn idle_huge_source() -> String {
    format!(
        "{SIZED}{BURST}{}{RING}{CHURN}{NOHUGE}",
        r#"
fn main[log, mem, clock, fs]() -> null | IoError:
  made <= burst(150000)
  peak = made!
  await churn(peak)!
  after <= mem.resident()
  marks <= hugeMarks()
  log(f'peak ${peak} after ${after!.bytes} large ${marks} wrong ${ring(20000, 2)}')
  null
"#
    )
}

#[cfg(target_os = "linux")]
#[test]
fn an_idle_programs_trim_ends_huge_pages() {
    let executable =
        build("trim-idle-huge", &idle_huge_source(), &[]).expect("a growable heap has no budget to refuse");
    let output = Command::new(&executable).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{:?}: {stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let words: Vec<&str> = stdout.split_whitespace().collect();
    let (peak, after, large, marked): (u64, u64, i64, i64) = match words[..] {
        ["peak", peak, "after", after, "large", large, marked, "wrong", "0"] => {
            (peak.parse().unwrap(), after.parse().unwrap(), large.parse().unwrap(), marked.parse().unwrap())
        }
        _ => panic!("trim-idle-huge: unexpected output {stdout:?}"),
    };
    eprintln!("trim-idle-huge: resident {peak} bytes at the peak, {after} after");
    eprintln!("trim-idle-huge: {marked} of {large} mappings of 16 MiB or more marked nohugepage");
    assert!(after < peak / 2, "trim-idle-huge: resident {peak} bytes at the peak, {after} after the drop");
    assert!(large > 0, "trim-idle-huge: no mapping of 16 MiB or more read (smaps unreadable or empty)");
    if kernel_has_huge_pages() {
        assert!(marked > 0, "trim-idle-huge: an idle trim marked none of {large} large mappings nohugepage");
    }
}

/// `idle_huge_source`'s burst on a shared CPU (`on_a_shared_cpu`) for its
/// first 2.5 seconds, busy until 1.5 seconds have passed, then its idle
/// half-second rounds with the CPU to itself, as a program that bursts on a
/// loaded CI host and then idles. Its first trim window starts during the
/// burst, so the kernel preempted it often in that window, but it was
/// runnable for only a second or so of it, under half (heap.lsc,
/// `trimWaitShift`), so its trim ends huge pages. Where the window's
/// preemptions decided, the trim kept them: an idle program that then
/// frees too little to trim again would keep them for good
/// (`an_idle_programs_trim_ends_huge_pages` marked none on 2 CI runs,
/// Dec 18).
#[cfg(target_os = "linux")]
fn preempted_burst_source() -> String {
    format!(
        "{SIZED}{BURST}{}{RING}{CHURN}{NOHUGE}",
        r#"
fn main[log, mem, clock, fs]() -> null | IoError:
  start = clock.monoMs()
  made <= burst(150000)
  peak = made!
  while clock.monoMs() - start < 1500:
    _ = ring(2000, 1)
  await churn(peak)!
  after <= mem.resident()
  marks <= hugeMarks()
  log(f'peak ${peak} after ${after!.bytes} large ${marks} wrong ${ring(20000, 2)}')
  null
"#
    )
}

#[cfg(target_os = "linux")]
#[test]
fn a_program_idle_after_a_preempted_burst_still_ends_huge_pages() {
    let executable = build("trim-preempted-burst", &preempted_burst_source(), &[])
        .expect("a growable heap has no budget to refuse");
    let shared = Some(std::time::Duration::from_millis(2500));
    let Some((output, cpu)) = on_a_shared_cpu("trim-preempted-burst", &executable, 2, shared) else { return };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let words: Vec<&str> = stdout.split_whitespace().collect();
    let (peak, after, large, marked): (u64, u64, i64, i64) = match words[..] {
        ["peak", peak, "after", after, "large", large, marked, "wrong", "0"] => {
            (peak.parse().unwrap(), after.parse().unwrap(), large.parse().unwrap(), marked.parse().unwrap())
        }
        _ => panic!("trim-preempted-burst: unexpected output {stdout:?}"),
    };
    eprintln!(
        "trim-preempted-burst: resident {peak} bytes at the peak, {after} after, its burst on a shared CPU {cpu}"
    );
    eprintln!("trim-preempted-burst: {marked} of {large} mappings of 16 MiB or more marked nohugepage");
    assert!(
        after < peak / 2,
        "trim-preempted-burst: resident {peak} bytes at the peak, {after} after the drop"
    );
    assert!(large > 0, "trim-preempted-burst: no mapping of 16 MiB or more read (smaps unreadable or empty)");
    if !kernel_has_huge_pages() {
        eprintln!(
            "trim-preempted-burst: CHECKED NOTHING of huge pages: the kernel has no transparent huge pages"
        );
        return;
    }
    assert!(
        marked > 0,
        "trim-preempted-burst: an idle trim after a preempted burst marked none of {large} large mappings nohugepage"
    );
}

/// One 200,000-byte string made and dropped again and again for 12
/// seconds, busy all the while: a busy program does not trim within 60
/// seconds of its countdown first running out (heap.lsc, `trimBusyMs`), so
/// the loop's pages are never given back for the next round to fault in
/// again.
#[cfg(target_os = "linux")]
const HOT_LOOP: &str = r#"
fn sized(n: int in 0..1000000, seed: int) -> str:
  let s = seed.text() + "."
  while s.length() < n:
    now s = s + s
  s.slice(0, n) ?: ""

fn main[log, clock]():
  start = clock.monoMs()
  let rounds = 0
  while clock.monoMs() - start < 12000:
    s = sized(200000, rounds)
    if s.length() == 200000: now rounds = rounds.add(1, saturate)
  log(f'rounds ${rounds > 0}')
"#;

/// The minor page faults of a run of `executable`, from /usr/bin/time, with
/// LSC_HEAP_TRIM=0 where `trims` is false; `None` where no such tool runs.
#[cfg(target_os = "linux")]
fn minor_faults(executable: &Path, trims: bool) -> Option<u64> {
    let mut command = Command::new("/usr/bin/time");
    command.arg("-f").arg("minor %R").arg(executable);
    if !trims {
        command.env("LSC_HEAP_TRIM", "0");
    }
    let output = match command.output() {
        Ok(output) => output,
        Err(error) => {
            eprintln!("skipping the page fault check: /usr/bin/time cannot run: {error}");
            return None;
        }
    };
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "rounds true\n");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = stderr.lines().find_map(|line| line.strip_prefix("minor "))?;
    Some(line.trim().parse().unwrap())
}

#[cfg(target_os = "linux")]
#[test]
fn a_loop_that_remakes_one_buffer_takes_no_more_page_faults() {
    let executable = build("trim-hot-loop", HOT_LOOP, &[]).expect("a growable heap has no budget to refuse");
    let on = {
        let executable = executable.clone();
        std::thread::spawn(move || minor_faults(&executable, true))
    };
    let off = minor_faults(&executable, false);
    let (Some(on), Some(off)) = (on.join().unwrap(), off) else { return };
    eprintln!("trim-hot-loop: {on} minor page faults with trims, {off} with LSC_HEAP_TRIM=0");
    assert!(on <= off + 1000, "{on} minor page faults with trims, {off} with LSC_HEAP_TRIM=0");
}

/// Rounds that make and free the same two small sizes, with a few
/// kept between the freed ones, so the freed blocks form runs too small to
/// give a 64 KiB span back, and an idle pause after each 28 rounds (about
/// 95 MB freed), so a trim runs between them: five after the count's base. A trim that
/// merged those runs gave nothing back, and took the blocks off the lists
/// of their sizes, so each next round bumped new bytes: `mem.taken()` grew
/// 3,455 KiB over eight such cycles with trims on, and 0 with
/// LSC_HEAP_TRIM=0 (lsc built from main 9e4a3dd1, a PR build host, Nov 21). Now
/// a trim lists such runs back block by block (heap.lsc, `trimKeptOps`):
/// 377 KiB over the same eight cycles.
#[cfg(target_os = "linux")]
fn same_sizes_source() -> String {
    r#"
fn round(r: int in 0..100000, mut ring: List<str>) -> int:
  let made = 0
  mut batch: List<str> = []
  let i = 0
  while i < 20000:
    n = if i % 2 == 0: 100 else: 200
    s = "x".repeat(n)
    if i % 64 == 0:
      slot = (r * 313 + i / 64) % 1000
      if slot < ring.length(): now ring[slot] = s
    now batch.push(s)
    now made = made + 1
    now i = i + 1
  made

fn main[log, mem, clock]():
  mut ring: List<str> = []
  let k = 0
  while k < 1000:
    now ring.push("r".repeat(150))
    now k = k + 1
  let r = 0
  let base = 0
  while r < 168:
    _ = round(r, mut ring)
    now r = r + 1
    if r % 28 == 0:
      await clock.sleepMs(10500)
      if r == 28: now base = mem.taken()
  log(f'grown ${mem.taken().sub(base, saturate)}')
"#
    .to_string()
}

/// The bytes `same_sizes_source`'s program grew after its first idle
/// pause (a trim, unless `trims` is false), with LSC_HEAP_TRIM=0 where
/// `trims` is false.
#[cfg(target_os = "linux")]
fn grown_after_trims(executable: &Path, trims: bool) -> u64 {
    let mut command = Command::new(executable);
    if !trims {
        command.env("LSC_HEAP_TRIM", "0");
    }
    let output = command.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "trims {trims}: {:?}: {stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    match stdout.split_whitespace().collect::<Vec<_>>()[..] {
        ["grown", bytes] => bytes.parse().unwrap(),
        _ => panic!("unexpected output {stdout:?}"),
    }
}

/// A large drop given back in parts, then one round of the program's own:
/// 64,000 strings of 1,000 bytes made and dropped, 64,000 blocks of 1,040
/// bytes, 63.5 MiB freed, which takes the countdown a trim left (64 MiB,
/// heap.lsc, `trimFloorBytes`) to under 1 MiB without running it out, and
/// which is under one gather. Then 12 s asleep, past the trims' 10 s
/// window: the idle asks must leave that round's blocks alone, as the
/// program's next round would take them again. The line it prints: the
/// resident bytes after the round, then after the sleep. It guards the
/// shape of a review finding (the asks' count of the
/// lists, "more than one gather", written back after a part's trim, so a
/// later idle pause trims a round's frees), but it passes at acef9064 too
/// (56.1 MB before and after the sleep): this shape doesn't reach the
/// stale word. heap.test.lsc's pin of `trimIdle`'s write-back proves the
/// fix.
#[cfg(target_os = "linux")]
fn round_after_drop_source() -> String {
    r#"
fn dropped() -> int:
  mut pool: List<str> = []
  let i = 0
  while i < 400000:
    now pool.push("p".repeat(if i % 2 == 0: 300 else: 700))
    now i = i + 1
  pool.length()

fn round() -> int:
  mut made: List<str> = []
  let i = 0
  while i < 64000:
    now made.push("c".repeat(1000))
    now i = i + 1
  made.length()

fn main[log, mem, clock]() -> null | IoError:
  _ = dropped()
  await clock.sleepMs(30000)
  _ = round()
  before <= mem.resident()
  await clock.sleepMs(12000)
  after <= mem.resident()
  log(f'round ${before!.bytes} slept ${after!.bytes}')
  null
"#
    .to_string()
}

#[cfg(target_os = "linux")]
#[test]
fn an_idle_pause_after_a_large_drop_keeps_a_rounds_frees() {
    let executable = build("trim-round-after-drop", &round_after_drop_source(), &[])
        .expect("a growable heap has no budget to refuse");
    let output = Command::new(&executable).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{:?}: {stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let (before, after): (u64, u64) = match stdout.split_whitespace().collect::<Vec<_>>()[..] {
        ["round", before, "slept", after] => (before.parse().unwrap(), after.parse().unwrap()),
        _ => panic!("trim-round-after-drop: unexpected output {stdout:?}"),
    };
    eprintln!("trim-round-after-drop: resident {before} bytes after the round, {after} after the sleep");
    assert!(
        after + 8 * 1024 * 1024 >= before,
        "trim-round-after-drop: an idle pause gave back a round's frees: {before} bytes after the round, {after} after the sleep"
    );
}

/// Linux only, as the trims are. Both runs go at once, about 65 seconds.
#[cfg(target_os = "linux")]
#[test]
fn a_program_reusing_the_same_sizes_bumps_no_new_bytes_at_each_trim() {
    let executable =
        build("trim-same-sizes", &same_sizes_source(), &[]).expect("a growable heap has no budget to refuse");
    let runs = [true, false].map(|trims| {
        let executable = executable.clone();
        (trims, std::thread::spawn(move || grown_after_trims(&executable, trims)))
    });
    for (trims, run) in runs {
        let grown = run.join().unwrap();
        eprintln!("trims {trims}: mem.taken() grew {grown} bytes after the first idle pause");
        assert!(
            grown < 1024 * 1024,
            "trims {trims}: mem.taken() grew {grown} bytes over the five idle pauses after its base"
        );
    }
}

/// A list's first blocks freed between live ones, with older blocks freed side
/// by side behind them (tests/programs/heap-merge-front-interleaved.lsc has
/// the same shape). A capped merge before a new chunk gathers only the lists'
/// first blocks, which merge with nothing; with no fallback the rounds then
/// took new chunks while the pool behind waited: 24,525,440 bytes taken over
/// the rounds, against 2,667,424 before that change. Since a later change a
/// plain build whose lists hold `reclaimFallbackBlocks()` (524,288) blocks or
/// fewer gathers and sorts them all, so the rounds reuse the pool. This runs
/// the plain build only: a checked build's quarantine keeps it near 30 MB
/// either way.
fn interleaved_fronts_source() -> String {
    r#"// `n` bytes made from `seed`, through strings that double and are dropped.
fn sized(n: int, seed: int) -> str:
  let s = seed.text() + "."
  while s.length() < n:
    now s = s + s
  s.slice(0, n) ?: ""

struct Fronts:
  pool_wrong: int
  taken: int
  wrong: int

// str `k` of 72 bytes: one block, cut from `big`, so that strings made
// one after another lie side by side with no temporary between them.
fn cut(big: str, k: int) -> str:
  at = k % 1000
  big.slice(at, at.add(72, saturate)) ?: ""

fn fronts[mem](
  pool_n: int in 0..1000000
  run_n: int in 0..1000000
  ring_n: int in 1..10000
  rounds: int in 0..61
) -> Fronts:
  big = sized(1200, 7)
  let mut pool: List<str> = []
  let i = 0
  while i < pool_n:
    now pool.push(cut(big, i))
    now i = i + 1
  mut kept: List<str> = []
  let mut gone: List<str> = []
  let k = 0
  while k < run_n:
    s = cut(big, k.add(1000000, saturate))
    if k % 2 == 0: now kept.push(s) else: now gone.push(s)
    now k = k + 1
  let pool_wrong = 0
  let j = 0
  for s in pool:
    if s != cut(big, j): now pool_wrong = pool_wrong.add(1, saturate)
    now j = j.add(1, saturate)
  // The pool first, then the run's other half, so the run's blocks lead
  // each list.
  now pool = []
  now gone = []
  start = mem.taken()
  mut ring: List<str> = []
  let wrong = 0
  let round = 0
  while round < rounds:
    step = round.mul(17, saturate) % 31
    n = step.mul(240, saturate).add(1000, saturate)
    base = round.mul(10000, saturate).add(5000000, saturate)
    let m = 0
    while m < ring_n:
      s = sized(n, base.add(m, saturate))
      if ring.length() < ring_n: now ring.push(s) elif m < ring.length(): now ring[m] = s
      now m = m + 1
    let q = 0
    for s in ring:
      if s != sized(n, base.add(q, saturate)): now wrong = wrong.add(1, saturate)
      now q = q.add(1, saturate)
    now round = round + 1
  let kept_wrong = 0
  let r = 0
  for s in kept:
    if s != cut(big, r.mul(2, saturate).add(1000000, saturate)):
      now kept_wrong = kept_wrong.add(1, saturate)
    now r = r.add(1, saturate)
  Fronts(
    pool_wrong: pool_wrong
    taken: mem.taken().sub(start, saturate)
    wrong: wrong.add(kept_wrong, saturate)
  )


fn main[log, mem]():
  got = fronts(200000, 300000, 1000, 30)
  log(f'taken ${got.taken} wrong ${got.pool_wrong.add(got.wrong, saturate)}')
"#
    .to_string()
}

#[cfg(target_os = "linux")]
#[test]
fn fronts_freed_between_live_ones_leave_the_pool_behind_them_to_reuse() {
    let executable = build("merge-fronts-interleaved", &interleaved_fronts_source(), &[])
        .expect("a growable heap has no budget to refuse");
    let output = Command::new(&executable).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "merge-fronts-interleaved: {stdout}");
    let mut words = stdout.split_whitespace();
    let taken: u64 = words.nth(1).and_then(|w| w.parse().ok()).expect("taken <bytes>");
    let wrong: u64 = words.nth(1).and_then(|w| w.parse().ok()).expect("wrong <count>");
    eprintln!("merge-fronts-interleaved: {taken} bytes taken over the rounds");
    assert_eq!(wrong, 0, "merge-fronts-interleaved: a block handed out twice");
    assert!(
        taken < 8 * 1048576,
        "merge-fronts-interleaved: {taken} bytes taken over the rounds, against 2,667,424 before that change"
    );
}
