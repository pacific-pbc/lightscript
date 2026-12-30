//! `lsc check` takes about linear time in a program's size: it type-checks
//! a generated program of `SMALL` steps (a `step<k>` and its `read<k>`
//! each, with `main`) and one of `FACTOR` (8) times as many, and fails when
//! the larger takes more than `BOUND` times the CPU time.
//!
//! The harm it prevents: an earlier change walked every node of the program
//! for each missing-wait diagnostic, probes included, so `lsc check` grew
//! with the program's size squared. Nothing caught it until CI's
//! type-check shards ran past their CPU budgets and main went red; it was
//! reverted and re-landed with no walk.
//!
//! The program: each `step<k>` spawns four tasks on `read<k>`, a function
//! of the program's own that waits, then waits on them, maps over a list
//! with a closure and builds a struct; `main`, first in the file, waits on
//! each step, so each call is checked before its callee. A spawn's probe of
//! `read<k>(...)` is a missing-wait diagnostic that the check drops, the
//! case that walk ran for. The program checks clean.
//!
//! Measured on a build host (Nov 22, 2026, `LSC_CHECK_CACHE`
//! off), the ratio of CPU times, user plus system, of `lsc check --dev` at 4000
//! steps to 500, each the lower of two runs, in 10 rounds with 20 rounds at
//! once on 8 cores (2.5 runnable threads per core): the re-land, main's
//! check code, 9.4 to 11.6 times; the walk 24.7 to 31.6 times. At 4 times the
//! size the two came within 1.2 times of a bound between them (4.2 to 5.0
//! against 6.8 to 8.7), too close under load, so the test takes 8. Once
//! `resolveClosureAliases` read an index of each closure's nodes in place of
//! every node typed so far, the same rounds gave 8.1 to 9.1 times
//! against main's 8.6 to 10.5 before it, and a quiet run 9.3 to 10.5 against
//! 11.9. `BOUND` was 13 then, about a quarter over the quiet run: a part that
//! grows with the square of the size fails once it is about a thirteenth of the
//! smaller run's time, some 35% of the larger's, and the walk's 24.7 is nearly
//! twice it. CPU time, not the clock: at load 100 on the Mac, 8 times the bytes
//! took 21 times as long by the clock and 7 times by CPU time
//! (tests/cpu_limit/mod.rs, `run_timed`). `perf` counts would be steadier
//! still, but PR and CI hosts refuse them (`perf_event_paranoid` 4).
//!
//! Dec 3, 2026: our CI quarantined this test after it failed on three CI
//! runs, two of them at 13.4 times (0.49 s against 6.5 s, and 0.53 s
//! against 7.1 s), and passed alone each time. Those ran with the check's
//! default workers, one per CPU. The test now pins one job and counts lsc's
//! child (`checked`). Measured that way on a quiet build host (7
//! alternating rounds, user plus system CPU time): main f75cd816 took 0.37
//! to 0.39 s at 500 steps and 3.69 to 3.96 s at 4000, 9.6 to 10.7 times a
//! round and 10.0 times by the lowest of each. Wall time at one job gave
//! main of Nov 28 (08895d26) 9.1 to 9.6 times, so the check stayed linear.
//! The test takes the lowest of 3 runs of each size, not 2, and `BOUND` is
//! 14, 40% over the quiet 10.0 and still well under the walk's 24.7. Before
//! this, on PR hosts `run_timed` missed the CPU of the child `lsc check`
//! starts and read as little as 0.1 times, so the test could not fail there;
//! CI's runs set `LSC_TEST_COMPILER`, which runs the check in-process.
//!
//! Dec 4, 2026: CI quarantined it again after three main runs read 14.0 to
//! 14.2 times and passed alone. There the smaller program took 0.45 to 0.49 s,
//! as on a quiet build host, but the larger took 6.4 to 6.9 s, 1.4 to 1.5
//! times its quiet 4.6 s: a loaded CI host slows the larger program's check
//! more, as its working set is 8 times the size. The check stayed linear:
//! on quiet build hosts, three runs each, main 91f0069e gave 9.8 to 10.2
//! times and main of Dec 3 (a35ab58c) 10.0 to 11.1. The walk, re-applied
//! to this test's own tree and measured as the test runs now (one job,
//! in-process, lowest of 3) on one quiet build host, read 28.3 to 29.5
//! times in three runs, against 10.0 to 10.5 for the tree without it (the
//! 24.7 to 31.6 above was under load, at default workers, lowest of 2).
//! `BOUND` is now 18, about 1.8 times the quiet ratio and about 36% under
//! the walk's lowest.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "cpu_limit/mod.rs"]
mod cpu_limit;

#[path = "support/scratch_dirs.rs"]
mod scratch_dirs;

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// The smaller program's steps: a `step<k>` and a `read<k>` for each k, so
/// `2 * SMALL + 1` functions with `main`.
const SMALL: usize = 500;

/// The larger program has this many times as many.
const FACTOR: usize = 8;

/// The most times the smaller program's CPU time the larger may take.
const BOUND: f64 = 18.0;

/// Each size is checked this many times, alternating, and its lowest CPU
/// time counts: the larger takes about 3.7 to 5 s of CPU a run at one job
/// on a quiet PR host, so 3 runs add about 4 to 5 s over 2 and keep a loaded
/// CI host's bursts out of the ratio.
const RUNS: usize = 3;

/// Each check's CPU limit: the larger takes about 3.7 to 5 s at one job alone.
const LIMIT: Duration = Duration::from_secs(60);

/// A program of `n` steps, each spawning four tasks on its own `read`.
fn program(n: usize) -> String {
    let mut out = String::from("struct Box:\n  v: int\n\nfn main[fs, task]():\n  let t = 0\n");
    for k in 0..n {
        out.push_str(&format!("  now t = t.add(step{k}(1).await, saturate)\n"));
    }
    out.push_str("  print(t)\n");
    for k in (0..n).rev() {
        out.push_str(&format!(
            "\nfn step{k}[fs, task](x: int) -> int:\n  h = task read{k}(\"/\")\n  h2 = task read{k}(\"/a\")\n  \
             h3 = task read{k}(\"/b\")\n  h4 = task read{k}(\"/c\")\n  _ <= h2\n  _ <= h3\n  _ <= h4\n  a <= h\n  \
             c <= read{k}(\"/tmp\")\n  xs = [a, c].map(y => y.add(1, saturate))\n  box = Box(v: xs.get(0) ?: 0)\n  \
             if box.v > 3:\n    return box.v.add(x, saturate)\n  x.add(a, saturate)\n\nfn read{k}[fs](p: str) -> int:\n  \
             found <= fs.exists(p)\n  if found is IoError: return {k}\n  if found: {k} else: 0\n"
        ));
    }
    out
}

/// The CPU time of `lsc check --dev` on `dir`'s main.lsc, with no check
/// cache, after it checks clean. One job and one CPU worker (`LSC_JOBS=1`,
/// `LSC_CPU_WORKERS=1`), so the time is the check's own work and not the
/// overhead of up to 64 workers, which grows with the host's cores and its
/// load. `LSC_CHILD_WAIT=on`: started as `lsc`
/// without `LSC_TEST_COMPILER`, lsc runs `check` in a child and returns
/// once the child writes its status, without reaping it, so `wait4` would
/// miss the child's CPU (compiler/lsc/front.lsc, `childWaitOn`). Where lsc
/// wraps the check (`LSC_TEST_COMPILER` unset), the test also fails when it
/// reads under a tenth of the wall time as CPU time, so an uncounted child
/// can't make it pass with nothing measured.
fn checked(dir: &Path) -> Duration {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .args(["check", "--dev", "main.lsc"])
        .current_dir(dir)
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_JOBS", "1")
        .env("LSC_CPU_WORKERS", "1")
        .env("LSC_CHILD_WAIT", "on")
        .env("LSC_TIMINGS_LOG", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off");
    let started = Instant::now();
    let (output, cpu) = cpu_limit::run_timed(&mut command, LIMIT).unwrap();
    let wall = started.elapsed();
    assert!(
        output.status.success(),
        "the generated program does not check clean:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Only where lsc wraps the check (`LSC_TEST_COMPILER` unset): set, it runs in
    // the process itself, and a loaded host can read low CPU for real work.
    let wrapped = std::env::var_os("LSC_TEST_COMPILER").is_none_or(|named| named.is_empty());
    assert!(
        !wrapped || cpu >= wall / 10,
        "read {cpu:?} of CPU time for a check that took {wall:?} by the clock: the check's work ran \
         somewhere this test does not count (lsc's child, with LSC_CHILD_WAIT ignored?)"
    );
    cpu
}

#[test]
fn lsc_check_takes_about_linear_time_in_the_program_s_size() {
    let root = scratch_dirs::fresh(&std::env::temp_dir(), "lsc-check-scaling");
    let mut times = Vec::new();
    for n in [SMALL, SMALL * FACTOR] {
        let dir = root.join(n.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("main.lsc"), program(n)).unwrap();
        times.push((checked(&dir), dir));
    }
    // Again, alternating the sizes, so a burst of load counts against both;
    // each size's lowest of `RUNS` counts.
    let mut best = [times[0].0, times[1].0];
    for _ in 1..RUNS {
        for (i, (_, dir)) in times.iter().enumerate() {
            best[i] = best[i].min(checked(dir));
        }
    }
    let [small, large] = best;
    let ratio = large.as_secs_f64() / small.max(Duration::from_millis(1)).as_secs_f64();
    eprintln!(
        "lsc check: {small:?} of CPU time for {SMALL} steps, {large:?} for {} steps ({ratio:.1} times)",
        SMALL * FACTOR
    );
    assert!(
        ratio <= BOUND,
        "lsc check took {ratio:.1} times the CPU time for {FACTOR} times the program ({large:?} against \
         {small:?}), over {BOUND}: something in the check grows faster than the program (an earlier change walked \
         the program for each missing-wait diagnostic; 25 to 32 times here)"
    );
}
