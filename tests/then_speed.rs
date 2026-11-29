//! Gap 2 (docs/runtime-speed.md, "Nov 12"): a `.then`
//! continuation starts parked on its receiver's task (runtime/tasks.lsc,
//! `lsc_task_spawn_then`), so the pair runs on one worker. The timed test
//! has a binary of its own, so no other test in it runs at the same time.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

mod cpu_limit;

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Rounds of 2,000 task starts and waits (bench/efficiency/spawn.lsc's
/// loop) and of 2,000 tasks each with a waited `.then` (then.lsc's), on 4
/// CPU workers, each kind in a process of its own: the `.then` process
/// takes at most 3 times the spawn process's CPU time, user plus system
/// (`cpu_limit::run_timed`).
///
/// Two tasks per `.then` make 2 a fair ratio. Before the continuation
/// started parked, it took the receiver's place in its worker's next slot,
/// the receiver went to another worker, and the pair crossed threads at
/// each step: on Nov 12 (main 280517eb), with `LSC_CPU_WORKERS=4`, the
/// whole programs took 0.82 s against spawn's 0.20 s on a CI host (4.1)
/// and 0.89 s against 0.23 s on a build host (3.9). With it, 0.39 s and 0.41 s:
/// 2.0 and 1.8. This test on that build host, three runs each: 1.90 to 1.91 with the
/// parked start, 4.09 to 4.30 at main 280517eb (all by the clock).
///
/// The ratio was by the clock until Nov 15, and our CI counted 161 flaky
/// reds in three days: under load the healthy runtime read 5.4 to 6.7 by
/// the clock (8 spinners on the test's 4 CPUs), above the 4.1 of the
/// regression it guards against, because a worker waiting for a CPU counts
/// on the clock. CPU time does not count that wait. Shared hyperthreads
/// and caches still stretch it (`cpu_limit::LOADED_SMT_FACTOR`), and the
/// load changes from one moment to the next, so each round runs the spawn
/// process and then the `.then` process, back to back, and compares the
/// two; the test passes on the first round within 3 and fails only when
/// three rounds in a row are not. Each process runs 400 rounds, so its CPU
/// time is hundreds of ms, well above the kernel's tick, and its start is
/// a small part of it.
///
/// By CPU time the regression reads far above 3, further than by the
/// clock: on a 48-core host (Nov 15, load about 45 to 65 on 48 cores), with
/// `lsc_task_spawn_then`'s parking reverted (`taskSpawnThen` passing no
/// receiver to `spawnStart`) in an lsc2 built from this test's head, nine
/// rounds read 13.2 to 23.3, while the clock's test read 4.9 and 7.8 there.
/// The `.then` process's CPU time is the part that grows (5.7 to 6.9 s
/// against about 0.6 s parked): each step crosses threads and wakes a
/// worker. The head itself read 1.50 and 1.93 there, and 1.55 to 1.93 on
/// an agent host.
#[test]
fn a_then_runs_beside_its_receiver() {
    let source = r#"fn one(n: int) -> int:
  n

fn spawns[task](rounds: int) -> int:
  let i = 0
  let total = 0
  while i < rounds:
    tasks.all:
      h = task one(i)
      v <= h
      now total = total.add(v, saturate)
    now i = i + 1
  total

fn thens[task](rounds: int) -> int:
  let i = 0
  let total = 0
  while i < rounds:
    tasks.all:
      h = task one(i)
      next = h.then.map(v => v.add(1, saturate))
      v <= next
      now total = total.add(v, saturate)
    now i = i + 1
  total

// 400 rounds of 2,000 spawns, or with the argument `then` of 2,000 thens.
fn main[args, task]():
  then = args.list().get(0) == "then"
  let sums = 0
  let round = 0
  while round < 400:
    if then:
      b <= thens(2000)
      now sums = sums.add(b, saturate)
    else:
      a <= spawns(2000)
      now sums = sums.add(a, saturate)
    now round = round + 1
  print(sums)
"#;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("then_speed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("then_speed.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("then_speed");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    // 400 rounds of 0..1999 summed (1,999,000), or of 1..2000 (2,001,000).
    let cpu = |kind: &str, sum: &str| -> Duration {
        let mut cmd = Command::new(&exe);
        cmd.arg(kind).env("LSC_CPU_WORKERS", "4");
        let timed = cpu_limit::run_timed(&mut cmd, Duration::from_secs(120));
        let (out, took) = timed.unwrap_or_else(|e| panic!("{kind}: {e}"));
        assert!(out.status.success(), "{kind}: {:?}: {}", out.status, text(&out.stderr));
        assert_eq!(text(&out.stdout), format!("{sum}\n"), "{kind}");
        took
    };
    let mut rounds = vec![];
    let passed = (0..3).any(|_| {
        let spawn = cpu("spawn", "799600000");
        let then = cpu("then", "800400000");
        let ratio = then.as_secs_f64() / spawn.as_secs_f64().max(1e-3);
        rounds.push(format!("{then:?} against {spawn:?} ({ratio:.2})"));
        ratio <= 3.0
    });
    eprintln!("CPU time of 400 rounds of 2,000 thens against 2,000 spawns: {}", rounds.join("; "));
    assert!(
        passed,
        "a `.then` process took over 3 times a spawn process's CPU time in each of three rounds: {}",
        rounds.join("; ")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
