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
//! 11.9. `BOUND`, 13, sits about a quarter over the quiet run: a part that
//! grows with the square of the size fails once it is about a thirteenth of the
//! smaller run's time, some 35% of the larger's, and the walk's 24.7 is nearly
//! twice it. CPU time, not the clock: at load 100 on the Mac, 8 times the bytes
//! took 21 times as long by the clock and 7 times by CPU time
//! (tests/cpu_limit/mod.rs, `run_timed`). `perf` counts would be steadier
//! still, but PR and CI hosts refuse them (`perf_event_paranoid` 4).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "cpu_limit/mod.rs"]
mod cpu_limit;

#[path = "support/scratch_dirs.rs"]
mod scratch_dirs;

use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// The smaller program's steps: a `step<k>` and a `read<k>` for each k, so
/// `2 * SMALL + 1` functions with `main`.
const SMALL: usize = 500;

/// The larger program has this many times as many.
const FACTOR: usize = 8;

/// The most times the smaller program's CPU time the larger may take.
const BOUND: f64 = 13.0;

/// Each check's CPU limit: the larger takes about 5 s alone.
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
/// cache, after it checks clean.
fn checked(dir: &Path) -> Duration {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .args(["check", "--dev", "main.lsc"])
        .current_dir(dir)
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_TIMINGS_LOG", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off");
    let (output, cpu) = cpu_limit::run_timed(&mut command, LIMIT).unwrap();
    assert!(
        output.status.success(),
        "the generated program does not check clean:\n{}",
        String::from_utf8_lossy(&output.stderr)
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
    // Again, alternating the sizes, so a burst of load counts against both.
    let mut best = [times[0].0, times[1].0];
    for (i, (_, dir)) in times.iter().enumerate() {
        best[i] = best[i].min(checked(dir));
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
