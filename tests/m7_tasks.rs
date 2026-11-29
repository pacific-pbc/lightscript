//! Native task ownership, concurrent waits, channels, and parallel maps.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Builds `source` as a dev build with a heap budget of `memory_bytes` and
/// returns the executable.
fn build(source: &str, name: &str, memory_bytes: u64) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m7-tasks");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join(format!("{name}.lsc"));
    std::fs::write(&path, source).unwrap();
    let executable = directory.join(name);
    let memory = memory_bytes.to_string();
    let build = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(&path)
        .args(["--memory", memory.as_str(), "-o"])
        .arg(&executable)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    std::fs::remove_file(path).unwrap();
    executable
}

fn prints(source: &str, expected: &str) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let name = format!("task-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let executable = build(source, &name, 64 * 1024);
    let output = Command::new(&executable).output().unwrap();
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, expected.as_bytes());
    std::fs::remove_file(executable).unwrap();
}

#[test]
fn waited_tasks_reclaim_a_small_stack_budget_before_function_return() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m7-task-reclamation");
    std::fs::create_dir_all(&directory).unwrap();
    let executable = directory.join("task-wait-reclaims");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/programs/task_wait_reclaims.lsc");
    let build = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(source)
        .args(["--stack", "1_mib", "-o"])
        .arg(&executable)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let output = Command::new(&executable).output().unwrap();
    std::fs::remove_file(executable).unwrap();
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, b"5000050000\n");
}

#[test]
fn grouped_calls_all_start_before_the_first_wait() {
    prints(
        r#"
fn send[task](ch: Channel<str>) -> int:
  _ <= ch.send("one")
  _ <= ch.send("two")
  now ch.close()
  2
fn receive[task](ch: Channel<str>) -> str:
  let result = ""
  while value <:= ch.receive():
    now result = result + value
  result
fn main[task, log]():
  ch = Channel<str>(capacity: 1)
  [count, value] <= [send(ch), receive(ch)]
  print(count)
  print(value)
"#,
        "2\nonetwo\n",
    );
}

#[test]
fn list_waits_preserve_order_empty_lists_and_owned_results() {
    prints(
        r#"
fn copy(value: str) -> str: value + "!"
fn main[task, log]():
  let i = 0
  while i < 100:
    handles = [task copy("first"), task copy("second")]
    results <= handles
    if i == 99:
      for result in results: print(result)
    now i = i + 1
  empty: List<Task<str>> = []
  print(empty.await.length())
  handles = [task copy("grouped")]
  [results] <= [handles]
  for result in results: print(result)
"#,
        "first!\nsecond!\n0\ngrouped!\n",
    );
}

#[test]
fn list_waits_leave_returned_task_handles_to_wait_again() {
    prints(
        r#"
fn one() -> int: 1
fn start[task]() -> Task<int>: task one()
fn main[task, log]():
  outer = [task start(), task start()]
  inner <= outer
  results = inner.await
  for result in results: print(result)
"#,
        "1\n1\n",
    );
}

#[test]
fn task_packets_preserve_generic_values_and_source_snapshots() {
    prints(
        r#"
fn copy<T>(value: T) -> T: value
fn main[task, log]():
  mut values = ["original"]
  pending = task copy(values)
  now values.push("new")
  result <= pending
  print(result.length())
  print(result.get(0) ?: "missing")
  print(values.length())
"#,
        "1\noriginal\n2\n",
    );
}

#[test]
fn function_and_await_block_join_children_on_early_returns() {
    prints(
        r#"
fn send[task](ch: Channel<str>):
  _ <= ch.send("child")
fn early[task](ch: Channel<str>) -> str:
  tasks.all:
    task send(ch)
    return "return"
  "unused"
fn main[task, log]():
  ch = Channel<str>(capacity: 1)
  print(early(ch).await)
  value <= ch.receive()
  print(value ?: "missing")
"#,
        "return\nchild\n",
    );
}

#[test]
fn channels_drop_queued_and_rejected_owned_values() {
    prints(
        r#"
fn main[task, log]():
  let i = 0
  while i < 500:
    ch = Channel<str>(capacity: 2)
    _ <= ch.send("queued")
    now ch.close()
    _ <= ch.send("rejected")
    now i = i + 1
  print(i)
"#,
        "500\n",
    );
}

#[test]
fn parallel_maps_preserve_order_captures_and_owned_results() {
    prints(
        r#"
fn main[task, log]():
  let i = 0
  while i < 100:
    prefix = "prefix: "
    values = ["a", "b", "c", "d"]
    append = value => prefix + value
    result = values.parallelMap(append)
    if i == 99:
      for value in result:
        print(value)
      print(values.get(0) ?: "missing")
    now i = i + 1
"#,
        "prefix: a\nprefix: b\nprefix: c\nprefix: d\na\n",
    );
}

#[test]
fn spawned_calls_own_capability_prefixes_across_suspension() {
    prints(
        r#"
fn restricted[fs.read, task](gate: Channel<int>) -> str | IoError:
  ignored <= gate.receive()
  result <= fs.readTextStrict("/outside-the-task-restriction")
  result
fn main[fs, task, log]():
  gate = Channel<int>(capacity: 1)
  h = task restricted[fs.under("/" + "tmp"), task](gate)
  discard = "reuse released prefix storage"
  now gate.close()
  result <= h
  if result:
    | is IoError: print(result.message)
    | else: print("unexpected success")
"#,
        "permission denied\n",
    );
}

#[test]
fn task_blocks_join_on_continue_and_break() {
    prints(
        r#"
fn send[task](ch: Channel<int>, value: int):
  _ <= ch.send(value)
fn main[task, log]():
  ch = Channel<int>(capacity: 4)
  let i = 0
  while i < 10:
    tasks.all:
      task send(ch, i)
      if i == 3:
        break
      now i = i + 1
      continue
  now ch.close()
  let total = 0
  while value <:= ch.receive():
    now total = total.add(value, saturate)
  print(total)
"#,
        "6\n",
    );
}

#[test]
fn grouped_waits_bubble_after_all_calls_start_and_join_before_return() {
    prints(
        r#"
error struct Failed:
  message: str
fn send[task](ch: Channel<str>) -> str:
  _ <= ch.send("sent")
  "ignored"
fn fail[task](ch: Channel<str>) -> str | Failed:
  value <= ch.receive()
  Failed(message: value ?: "missing")
fn grouped[task](ch: Channel<str>) -> str | Failed:
  [a, b] <= [fail(ch)!, send(ch)]
  a + b
fn main[task, log]():
  ch = Channel<str>(capacity: 1)
  result <= grouped(ch)
  if result:
    | is Failed: print(result.message)
    | else: print("unexpected success")
"#,
        "sent\n",
    );
}

/// `task(stack: n)`'s first segment comes out of the `--stack` budget, as
/// every segment does: a 2 MiB first stack does not fit a 1 MiB budget,
/// where a 64 KiB one runs.
#[test]
fn a_task_stack_is_counted_against_the_stack_budget() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m7-task-stack");
    std::fs::create_dir_all(&directory).unwrap();
    let run = |bytes: u64, call: &str, name: &str| {
        let source = directory.join(format!("stack-{name}-{bytes}.lsc"));
        std::fs::write(
            &source,
            format!(
                "fn one() -> int:\n  1\n\nfn main[clock, log, task]():\n  h = task(stack: {bytes}) {call}\n  x <= h\n  print(x)\n"
            ),
        )
        .unwrap();
        let executable = directory.join(format!("stack-{name}-{bytes}-{}", std::process::id()));
        let build = Command::new(lsc_test_compiler::path())
            .args(["build", "--dev"])
            .arg(&source)
            .args(["--stack", "1_mib", "-o"])
            .arg(&executable)
            .output()
            .unwrap();
        assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
        let output = Command::new(&executable).output().unwrap();
        std::fs::remove_file(executable).unwrap();
        output
    };
    // In `task(stack: n) within(ms: t, f(x))` the task that runs `f(x)`
    // takes `n`; the task that waits for it starts on 8 KiB.
    for (call, name) in [("one()", "plain"), ("within(ms: 60000, one())", "within")] {
        let fits = run(65536, call, name);
        assert!(
            fits.status.success(),
            "{name}: {:?}: {}",
            fits.status,
            String::from_utf8_lossy(&fits.stderr)
        );
        assert_eq!(fits.stdout, b"1\n", "{name}");
        let spent = run(2097152, call, name);
        assert!(!spent.status.success(), "{name}: a 2 MiB first stack ran in a 1 MiB budget");
        assert!(spent.stdout.is_empty(), "{name}: {}", String::from_utf8_lossy(&spent.stdout));
    }
}

/// Builds `source` with a heap budget of `memory_bytes`, runs it with one
/// CPU worker and returns its standard output.
fn run_on_one_worker(source: &str, name: &str, memory_bytes: u64) -> String {
    let executable = build(source, &format!("{name}-{}", std::process::id()), memory_bytes);
    let output = Command::new(&executable).env("LSC_CPU_WORKERS", "1").output().unwrap();
    std::fs::remove_file(executable).unwrap();
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Hosted preemption : with one CPU worker, a task in a loop that never waits gives way at a loop
/// head once a task waits for its worker. `main` sleeps while `spin` starts on the one worker; when
/// the sleep ends, `main` prints before `spin` is done, which it could not before: tasks then gave
/// way only at their waits. `spin`'s counted `while` checks for the tick at its head once a trip
/// (compiler/lsc2/lower_tasks.lsc, `safePoint`; a trip is two or four passes,
/// compiler/codegen/unroll_counted.lsc).
#[test]
fn a_loop_that_never_waits_gives_way_to_a_waiting_task_on_one_worker() {
    let source = r#"
fn spin[log](rounds: int) -> int:
  let x = 88172645463325252
  let i = 0
  while i < rounds:
    now x = x.bitXor(x.shiftLeft(13, wrap))
    now x = x.bitXor(x.shiftRight(7))
    now x = x.bitXor(x.shiftLeft(17, wrap))
    now i = i + 1
  print("spin done")
  x

fn main[task, clock, log]():
  h = task spin(300000000)
  await clock.sleepMs(50)
  print("main")
  x <= h
  print(x != 0)
"#;
    assert_eq!(run_on_one_worker(source, "task-preempt", 64 * 1024), "main\nspin done\ntrue\n");
}

/// Lane 6 L6.4: a loop inside `cpu.noYield:` has no safe point, so
/// with one CPU worker its task does not give way: `main`'s sleep ends
/// while `spin` is inside the block, and `main` prints only once the block
/// is done. The loop after the block, the same loop outside it, gives way
/// as in the test above, so `main` prints before `spin` is done.
#[test]
fn a_loop_inside_cpu_no_yield_does_not_give_way_on_one_worker() {
    let source = r#"
fn spin[log, cpu.noYield](rounds: int) -> int:
  let x = 88172645463325252
  let i = 0
  cpu.noYield:
    while i < rounds:
      now x = x.bitXor(x.shiftLeft(13, wrap))
      now x = x.bitXor(x.shiftRight(7))
      now x = x.bitXor(x.shiftLeft(17, wrap))
      now i = i + 1
  print("block done")
  let j = 0
  while j < rounds:
    now x = x.bitXor(x.shiftLeft(13, wrap))
    now x = x.bitXor(x.shiftRight(7))
    now x = x.bitXor(x.shiftLeft(17, wrap))
    now j = j + 1
  print("spin done")
  x

fn main[task, clock, log, cpu]():
  h = task spin(300000000)
  await clock.sleepMs(50)
  print("main")
  x <= h
  print(x != 0)
"#;
    assert_eq!(run_on_one_worker(source, "task-no-yield", 64 * 1024), "block done\nmain\nspin done\ntrue\n");
}

/// The same for a `for` over a list and for a `while` that is not counted
/// (its bound changes): each checks at its head on every pass. `main` builds the list before it starts the task.
#[test]
fn a_for_loop_and_an_uncounted_while_give_way_on_one_worker() {
    let source = r#"
fn walk[log](xs: List<int>) -> int:
  let x = 88172645463325252
  let round = 0
  for v in xs:
    now x = x.bitXor(v)
    now x = x.bitXor(x.shiftLeft(13, wrap))
    now x = x.bitXor(x.shiftRight(7))
    now x = x.bitXor(x.shiftLeft(17, wrap))
    now x = x.bitXor(x.shiftLeft(13, wrap))
    now x = x.bitXor(x.shiftRight(7))
    now x = x.bitXor(x.shiftLeft(17, wrap))
  print("walk done")
  x

fn shrink[log](rounds: int) -> int:
  let x = 88172645463325252
  let i = 0
  let n = rounds
  while i < n:
    now x = x.bitXor(x.shiftLeft(13, wrap))
    now x = x.bitXor(x.shiftRight(7))
    now n = n - 1
    now i = i + 1
  print("shrink done")
  x

fn main[task, clock, log]():
  mut xs: List<int> = []
  let i = 0
  while i < 30000000:
    now xs.push(i)
    now i = i + 1
  h = task walk(xs)
  await clock.sleepMs(20)
  print("main")
  x <= h
  print(x != 0)
  s = task shrink(600000000)
  await clock.sleepMs(20)
  print("main")
  y <= s
  print(y != 0)
"#;
    assert_eq!(
        run_on_one_worker(source, "task-preempt-for", 1 << 30),
        "main\nwalk done\ntrue\nmain\nshrink done\ntrue\n"
    );
}
