//! `x <= h` takes the task's result out of its handle, so a change
//! to `x` in place after the wait copies nothing. Before, the handle's
//! result packet kept a reference of its own until the handle's binding
//! ended, and the first `now x[i] = ...` copied the whole value: a memory
//! probe, a 20-million-element list, went from +153 MiB to +313 MiB and took
//! 17 ms for one set. A handle that another binding still holds can be
//! waited again (the checker refuses only a second wait of the same name),
//! so its packet keeps its result, and that second wait reads the value as
//! the task gave it.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("task-result-moved").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `source`'s standard output, built natively with `--dev` and run.
fn run(name: &str, source: &str) -> String {
    let dir = workspace(name);
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "build: {}", String::from_utf8_lossy(&out.stderr));
    let out = Command::new(&exe).output().unwrap();
    assert!(out.status.success(), "run: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// A 4-million-element list (32 MiB) from a task, then one set: the set
/// takes no more than a few MiB (no second list), and the list's first
/// element is the new one.
#[test]
fn a_change_after_a_wait_copies_nothing() {
    let source = "fn big() -> List<int>:
  mut xs: List<int> = []
  for i in 0.until(4_000_000):
    now xs.push(i)
  xs

fn main[mem, task]():
  making = task big()
  mut got <= making
  after_await = mem.taken()
  if got.length() > 0: now got[0] = 7
  grew = mem.taken() - after_await
  print(f'grew ${grew / 1_048_576} MiB; first ${got.get(0) ?: -1}; length ${got.length()}')
";
    assert_eq!(run("moved", source), "grew 0 MiB; first 7; length 4000000\n");
}

/// A handle that a second binding holds keeps its result: the first wait's
/// value is changed in place of a copy, and a wait through the second
/// binding still reads the list as the task gave it.
#[test]
fn a_handle_held_twice_keeps_its_result_for_the_second_wait() {
    let source = "fn small() -> List<int>:
  [1, 2, 3]

fn main[task]():
  making = task small()
  again = making
  mut got <= making
  if got.length() > 0: now got[0] = 7
  other <= again
  print(f'changed ${got.get(0) ?: -1}; second wait ${other.get(0) ?: -1}')
";
    assert_eq!(run("held-twice", source), "changed 7; second wait 1\n");
}

/// A function that waits on its parameter does not
/// take the caller's result. A call passes a Task handle with no reference
/// of its own, so the caller can wait for it, or cancel it, after the call,
/// and gets the task's result each time.
#[test]
fn a_wait_through_a_parameter_leaves_the_callers_result() {
    let source = "fn made() -> str:
  f'made-${40 + 2}-by-a-task-whose-result-two-places-read'

fn first(h: Task<str>) -> str:
  x <= h
  x

fn main[task]():
  t = task made()
  a <= first(t)
  b <= t
  print(f'through the parameter ${a}; then the caller ${b}')
  u = task made()
  c <= first(u)
  r <= u.cancel()
  if r is str: print(f'through the parameter ${c}; then a cancel ${r}')
  else: print(\"the cancel lost the result\")
";
    assert_eq!(
        run("parameter", source),
        "through the parameter made-42-by-a-task-whose-result-two-places-read; \
         then the caller made-42-by-a-task-whose-result-two-places-read\n\
         through the parameter made-42-by-a-task-whose-result-two-places-read; \
         then a cancel made-42-by-a-task-whose-result-two-places-read\n"
    );
}

/// A wait, then a `cancel` through a copy of the handle made after the
/// wait, as tests/compiler_lsc2_n9/frees-new-results.lsc does: the cancel
/// reads the result again, so the wait keeps it (the handle is named
/// twice). A `cancel` of the waited name itself is a second wait, which the
/// checker refuses.
#[test]
fn a_cancel_after_a_wait_still_reads_the_result() {
    let source = "fn made() -> str:
  f'made-${40 + 2}-by-a-task-that-finished'

fn main[task]():
  t = task made()
  got <= t
  h = t
  r <= h.cancel()
  if r is str: print(f'waited ${got}; cancelled ${r}')
  else: print(\"the cancel lost the result\")
";
    assert_eq!(
        run("cancel-after", source),
        "waited made-42-by-a-task-that-finished; cancelled made-42-by-a-task-that-finished\n"
    );
}

/// A struct result that holds a buffer, waited from a new handle: the
/// struct's bytes are copied out of the packet and its list moves, so a
/// change to the list copies nothing.
#[test]
fn a_struct_results_list_moves_too() {
    let source = "struct Big:
  xs: List<int>
  name: str

fn big() -> Big:
  mut xs: List<int> = []
  for i in 0.until(4_000_000):
    now xs.push(i)
  Big(xs: xs, name: f'big-${4}')

fn main[mem, task]():
  mut got <= task big()
  after_await = mem.taken()
  mut xs = got.xs
  if xs.length() > 0: now xs[0] = 7
  now got.xs = xs
  grew = mem.taken() - after_await
  print(f'grew ${grew / 1_048_576} MiB; first ${got.xs.get(0) ?: -1}; ${got.name}')
";
    assert_eq!(run("struct", source), "grew 0 MiB; first 7; big-4\n");
}

/// `[a, b] <= [f(x), g(y)]`: the calls' own handles, which nothing else
/// holds, give their results whole.
#[test]
fn a_grouped_wait_gives_each_result() {
    let source = "fn made(i: int) -> str:
  f'made-${i}-by-one-of-two-tasks'

fn main[task]():
  [a, b] <= [made(1), made(2)]
  print(f'${a} ${b}')
";
    assert_eq!(run("grouped", source), "made-1-by-one-of-two-tasks made-2-by-one-of-two-tasks\n");
}
