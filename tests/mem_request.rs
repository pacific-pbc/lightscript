//! `mem.request(n) -> Budget | OutOfMemory` asks for room for n more bytes
//! now. Under `--memory` it maps them and raises the budget by n; without a
//! cap it maps the room unless the heap has it. Where the OS refuses, the
//! program hears `OutOfMemory` at the request's line and goes on. Node
//! runs `mem` too (tests/programs/mem-request-growable.lsc runs on both
//! targets; tests/node_capabilities.rs checks node's numbers).
#![cfg(unix)]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Command, Output};

fn workspace(name: &str, source: &str) -> (PathBuf, PathBuf) {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mem_request").join(name);
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("main.lsc");
    std::fs::write(&file, source).unwrap();
    (directory, file)
}

fn lsc() -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command.env("LSC_DIAGNOSTICS_LOG", "off").env("LSC_RUN_CACHE", "off").env_remove("LSC_RUN_CACHE_LOG");
    command
}

/// `source` built as a dev program, with `--memory memory` when given.
fn build(name: &str, source: &str, memory: Option<&str>) -> PathBuf {
    let (directory, file) = workspace(name, source);
    let executable = directory.join("main");
    let mut command = lsc();
    command.args(["build", "--dev"]);
    if let Some(memory) = memory {
        command.args(["--memory", memory]);
    }
    let built = command.arg(&file).arg("-o").arg(&executable).output().unwrap();
    assert!(built.status.success(), "{name}: {}", String::from_utf8_lossy(&built.stderr));
    executable
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The run went on to its end: status 0, the lines `expected`, and
/// nothing on standard error.
fn finished(output: &Output, expected: &str) {
    assert!(output.status.success(), "{:?}: {}", output.status, text(&output.stderr));
    assert_eq!(text(&output.stdout), expected);
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
}

/// A 3 MiB buffer in a 1 MiB budget: only a request makes room for it.
const BIG_BUFFER: &str = r#"fn main[log, mem]():
  if __ASK__:
    granted = mem.request(4194304)
    if granted is OutOfMemory: print(granted.message)
  kept = Bytes(size: 3145728, fill: 7)
  print(kept.length())
  print(mem.budget())
"#;

#[test]
fn a_request_raises_the_budget_and_its_room_holds_the_allocation() {
    let asked = build("asked", &BIG_BUFFER.replace("__ASK__", "true"), Some("1_mib"));
    finished(&Command::new(asked).output().unwrap(), "3145728\n5242880\n");
    // The same program without the request stops, as before: the reserve
    // under a 1 MiB cap is 64 KiB, too small for the buffer.
    let unasked = build("unasked", &BIG_BUFFER.replace("__ASK__", "false"), Some("1_mib"));
    let output = Command::new(unasked).output().unwrap();
    assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
    // L3.4: the line names the place, `main` and the line of its `fn`, as
    // the buffer is made in the runtime (docs/reference.md, `mem`, item 8),
    // its file from the program's folder.
    let want = "lsc: out of memory: the heap budget (1 MiB) ran out in main (main.lsc:1)".to_string();
    assert_eq!(text(&output.stderr), want + "; build with a larger --memory\n");
}

/// 63 MiB requested in a 1 MiB budget, then a 62 MiB buffer, then a 3 MiB
/// one, which passes the 64 MiB budget.
const RAISED: &str = r#"fn main[log, mem]():
  granted = mem.request(66060288)
  if granted is OutOfMemory: print(granted.message)
  first = Bytes(size: 65011712, fill: 7)
  print(first.length())
  second = Bytes(size: 3145728, fill: 7)
  print(second.length())
"#;

/// A request raises the budget, not the first reserve, which lsc maps
/// before `main` from the build's budget (runtime/heap.lsc, `mapReserve`):
/// 64 KiB under `--memory 1_mib`, too small for the 3 MiB buffer, so the
/// program stops there, under lsc2 too (compiler/lsc2/heap.lsc,
/// `reserveSizeOps`), rather than spend a reserve sized from the raised
/// budget and hold more than the budget and lsc's reserve.
#[test]
fn a_request_raises_the_budget_but_not_the_first_reserve() {
    let output = Command::new(build("raised", RAISED, Some("1_mib"))).output().unwrap();
    assert_eq!(text(&output.stdout), "65011712\n");
    assert_eq!(output.status.signal(), Some(9), "{:?}: {}", output.status, text(&output.stderr));
}

/// Many requests, each followed by allocations that fill most of its
/// room, so each retires the last one's rest: the count of bytes used never
/// passes the budget, and the budget grows by exactly each request.
#[test]
fn requests_in_turn_keep_the_count_within_the_budget() {
    let source = r#"fn main[log, mem]():
  start = mem.budget()
  mut kept: List<Bytes> = []
  let round = 0
  let within = true
  while round < 40:
    granted = mem.request(262144)
    if granted is OutOfMemory: print(granted.message)
    now kept.push(Bytes(size: 200000, fill: 1))
    if mem.taken() > mem.budget(): now within = false
    now round = round + 1
  print(within)
  print(mem.budget() - start)
  print(kept.length())
"#;
    let executable = build("in-turn", source, Some("1_mib"));
    finished(&Command::new(executable).output().unwrap(), "true\n10485760\n40\n");
}

/// A request larger than the address space (2^60 bytes; Linux and macOS both refuse it): `OutOfMemory` with
/// the system's message, under a cap and without one, and the budget does not move.
#[test]
fn a_request_the_os_refuses_gives_out_of_memory_and_the_program_goes_on() {
    let source = r#"fn main[log, mem]():
  before = mem.budget()
  refused = mem.request(1152921504606846976)
  if refused is OutOfMemory: print(refused.message)
  print(mem.budget() == before)
  granted = mem.request(65536)
  if granted is Budget: print(granted.bytes)
"#;
    let expected = "out of memory: the system refused the request\ntrue\n65536\n";
    for memory in [Some("1_mib"), None] {
        let name = if memory.is_some() { "refused-capped" } else { "refused-growable" };
        let executable = build(name, source, memory);
        finished(&Command::new(executable).output().unwrap(), expected);
    }
}

/// Once a capped heap has spent its emergency reserve
/// and cannot take it back, a request gives `OutOfMemory` with the
/// reserve's message; after the program frees memory, it is granted.
#[test]
fn a_short_heap_refuses_requests_until_memory_is_freed() {
    let source = r#"fn main[log, mem]():
  let mut kept: List<Bytes> = []
  let going = true
  let rounds = 0
  while going and rounds < 100000:
    mut block = Bytes.withCapacity(1048576)
    now block.push(1)
    now kept.push(block)
    probe = Bytes.tryWithCapacity(16)
    if probe is null:
      now going = false
    now rounds = rounds + 1
  short = mem.request(16)
  if short is OutOfMemory: print(short.message)
  now kept = []
  again = mem.request(16)
  if again is Budget: print(again.bytes)
"#;
    let executable = build("short", source, Some("64_mib"));
    finished(&Command::new(executable).output().unwrap(), "out of memory: the heap's reserve is spent\n16\n");
}

/// The growable default under an address-space limit (`ulimit -v`, which
/// Linux enforces and macOS does not): a request past the limit gives
/// `OutOfMemory` and maps nothing; a smaller one is granted, and its room
/// holds an allocation of its size.
///
/// The limit counts every mapping, and the scheduler's threads map 8 MiB of stack each (runtime/linux.lsc,
/// `threadStackBytes`): up to one CPU worker per CPU, capped by the cgroup's CPU quota, and up to four I/O
/// threads (runtime/tasks.lsc, `workerCount`), each started when work needs it (`startWanted`). Before they
/// were started on demand they all started as `main` began, on a 96-CPU host about 800 MiB of the limit's
/// 976 MiB, so whether the 256 MiB request fit depended on whether it came before the last stacks were
/// mapped: it failed under load on three CI hosts and passed when rerun alone (our CI, Nov 8 and 9 2026).
/// Two workers, as tests/support/pick_jobs.rs gives the programs of the tests that load it under a
/// reservation, hold the threads to 6 stacks on any host, in either order.
#[cfg(target_os = "linux")]
#[test]
fn the_default_heap_reports_an_address_space_limit_at_the_request() {
    let source = r#"fn main[log, mem]():
  refused = mem.request(2147483648)
  if refused is OutOfMemory: print(refused.message)
  granted = mem.request(268435456)
  if granted is Budget: print(granted.bytes)
  kept = Bytes(size: 268435456, fill: 1)
  print(kept.length())
"#;
    let executable = build("ulimit", source, None);
    let output = Command::new("sh")
        .arg("-c")
        .arg("ulimit -v 1000000; exec \"$0\"")
        .arg(&executable)
        .env("LSC_CPU_WORKERS", "2")
        .output()
        .unwrap();
    finished(&output, "out of memory: the system refused the request\n268435456\n268435456\n");
}

/// Tasks that share a `mem.split` draw from one count, taken with
/// compare-and-swap, so together they never take more than its size, on
/// as many threads as the scheduler runs. Each of 64 tasks asks for 100
/// bytes of a 1,000-byte split: exactly 10 are granted.
#[test]
fn tasks_that_share_a_split_never_take_more_than_its_size() {
    let source = r#"fn grab[mem](n: int) -> bool:
  if n < 0: return false
  r = mem.request(n)
  r is Budget

fn crowd[mem, task]() -> int:
  mut handles: List<Task<bool>> = []
  let i = 0
  while i < 64:
    now handles.push(task grab(100))
    now i = i + 1
  let granted = 0
  for h in handles:
    got <= h
    if got: now granted = granted.add(1, saturate)
  print(mem.taken())
  granted

fn main[log, mem, task]():
  print(crowd[mem.split(1000), task]().await)
"#;
    let executable = build("split-crowd", source, None);
    finished(&Command::new(executable).output().unwrap(), "1000\n10\n");
}
