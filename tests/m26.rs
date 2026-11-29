//! M26 runtime tests: deep and wide recursive values drop, copy and compare
//! under the default `--stack`, with `--memory 512_mib` (the map chain uses
//! `2_gib`). Each test prints its CPU time (user plus system) and wall time;
//! run with `--nocapture` to see them. The bounds hold the CPU time.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::Read;
use std::os::raw::c_long;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const NODE: &str = "struct Node:
  name: str
  children: List<Node>

fn chain(depth: int, leaf: str) -> Node:
  let node = Node(name: leaf, children: [])
  let i = 0
  while i < depth:
    now node = Node(name: \"\", children: [node])
    now i = i + 1
  node
";

const JSON: &str = "struct JsonNull {}
struct JsonBool:
  value: bool
struct JsonItems:
  values: List<Json>

type Json = JsonNull | JsonBool | JsonItems
";

/// Builds `source` with `--memory 512_mib`, runs it, and returns its stdout
/// and the run's CPU time, user plus system (the build is not timed).
fn run(name: &str, source: &str) -> (String, Duration) {
    run_with(name, source, "512_mib")
}

#[repr(C)]
#[derive(Default)]
struct Timeval {
    seconds: c_long,
    #[cfg(target_os = "macos")]
    microseconds: i32,
    #[cfg(not(target_os = "macos"))]
    microseconds: c_long,
}

#[repr(C)]
#[derive(Default)]
struct ResourceUsage {
    user: Timeval,
    system: Timeval,
    other_fields: [c_long; 14],
}

unsafe extern "C" {
    fn wait4(pid: i32, status: *mut i32, options: i32, usage: *mut ResourceUsage) -> i32;
}

fn seconds(time: &Timeval) -> Duration {
    Duration::from_secs(time.seconds as u64) + Duration::from_micros(time.microseconds as u64)
}

#[expect(clippy::zombie_processes, reason = "wait4 reaps the child")]
fn run_with(name: &str, source: &str, memory: &str) -> (String, Duration) {
    let directory = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m26").join(name);
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("main.lsc");
    std::fs::write(&file, source).unwrap();
    let executable = directory.join("main");
    let build = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--memory", memory])
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let start = Instant::now();
    let mut child = Command::new(&executable)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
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
    // A wall-clock bound fails on a loaded CI host (9.04 s for an 8 s bound
    // on lightscript #145). wait4 reaps this child and returns its own CPU
    // time, so the tests that run at the same time do not count.
    // The pointers are aligned, initialized, and valid for the entire call.
    let pid = child.id() as i32;
    let mut status = 0;
    let mut usage = ResourceUsage::default();
    assert_eq!(unsafe { wait4(pid, &mut status, 0, &mut usage) }, pid);
    let wall = start.elapsed();
    let time = seconds(&usage.user) + seconds(&usage.system);
    let status = ExitStatus::from_raw(status);
    let stdout = stdout.join().unwrap();
    let stderr = stderr.join().unwrap();
    assert!(status.success(), "{name}: {status:?}\n{}", String::from_utf8_lossy(&stderr));
    eprintln!("m26 {name}: {time:?} CPU, {wall:?} wall");
    (String::from_utf8(stdout).unwrap(), time)
}

#[test]
fn a_deep_chain_drops_and_its_memory_returns() {
    let one = format!("{NODE}\nfn main[log]():\n  a = chain(1000000, \"x\")\n  print(a.children.length())\n");
    let (out, one_time) = run("drop", &one);
    assert_eq!(out, "1\n");
    // Eight chains of about 80 MB each, one after the other, fit in 512 MB
    // only if each drop returns its memory.
    let rounds = format!(
        "{NODE}\nfn build[log]():\n  a = chain(1000000, \"x\")\n  print(a.children.length())\n\nfn main[log]():\n  build()\n  build()\n  build()\n  build()\n  build()\n  build()\n  build()\n  build()\n"
    );
    let (out, time) = run("drop-rounds", &rounds);
    assert_eq!(out, "1\n".repeat(8));
    assert!(one_time < Duration::from_secs(2), "{one_time:?}");
    assert!(time < Duration::from_secs(8), "{time:?}");
}

#[test]
fn a_copy_is_one_retain_and_a_write_copies_one_level() {
    let source = format!(
        "{NODE}
fn main[log]():
  a = chain(1000000, \"x\")
  let n = 0
  let i = 0
  while i < 1000:
    b = a
    now n = n.add(b.children.length(), saturate)
    now i = i + 1
  print(n)
  mut b = a
  now b.name = \"top\"
  print(a.name == \"\")
  print(a == b)
"
    );
    let (out, time) = run("copy", &source);
    assert_eq!(out, "1000\ntrue\nfalse\n");
    // A deep copy per loop pass would cost about 10^9 buffer copies.
    assert!(time < Duration::from_secs(2), "{time:?}");
}

#[test]
fn deep_chains_compare_without_native_recursion() {
    let source = format!(
        "{NODE}
fn main[log]():
  a = chain(1000000, \"x\")
  print(a == chain(1000000, \"x\"))
  print(a == chain(1000000, \"y\"))
  print(a == a)
  print(a != chain(999999, \"x\"))
"
    );
    let (out, time) = run("equality", &source);
    assert_eq!(out, "true\nfalse\ntrue\ntrue\n");
    assert!(time < Duration::from_secs(4), "{time:?}");
}

/// One map level holds three buffers (the map, 8 entries and 8 index
/// slots), about 600 bytes. Two live 1,000,000-deep chains need `2_gib`.
#[test]
fn a_deep_map_chain_drops_and_compares() {
    let source = "struct Dir:
  entries: Map<str, Dir>

fn dirs(depth: int, leaf: str) -> Dir:
  mut last = Map<str, Dir>()
  now last[leaf] = Dir(entries: Map<str, Dir>())
  let dir = Dir(entries: last)
  let i = 0
  while i < depth:
    mut m = Map<str, Dir>()
    now m[\"d\"] = dir
    now dir = Dir(entries: m)
    now i = i + 1
  dir

fn main[log]():
  a = dirs(1000000, \"x\")
  print(a.entries.length())
  print(a == dirs(1000000, \"x\"))
  print(a == dirs(1000000, \"y\"))
";
    let (out, time) = run_with("map-chain", source, "2_gib");
    assert_eq!(out, "1\ntrue\nfalse\n");
    assert!(time < Duration::from_secs(8), "{time:?}");
}

#[test]
fn a_wide_tree_drops_and_compares_in_one_frame() {
    let source = format!(
        "{NODE}
fn wide(width: int, last: str) -> Node:
  mut kids: List<Node> = []
  let i = 1
  while i < width:
    now kids.push(Node(name: \"\", children: []))
    now i = i + 1
  now kids.push(Node(name: last, children: []))
  Node(name: \"root\", children: kids)

fn main[log]():
  a = wide(1000000, \"x\")
  print(a.children.length())
  print(a == wide(1000000, \"x\"))
  print(a == wide(1000000, \"y\"))
"
    );
    let (out, time) = run("wide", &source);
    assert_eq!(out, "1000000\ntrue\nfalse\n");
    assert!(time < Duration::from_secs(4), "{time:?}");
}

#[test]
fn tasks_build_and_drop_trees_in_parallel() {
    let body = format!(
        "{NODE}
fn work(seed: int) -> int:
  let same = 0
  let i = 0
  while i < 125:
    a = chain(200, \"x\")
    b = chain(200, \"x\")
    if a == b: now same = same.add(1, saturate)
    now i = i + 1
  same.add(seed, saturate)
"
    );
    let parallel = format!(
        "{body}
fn main[task, log]():
  handles = [task work(0), task work(0), task work(0), task work(0), task work(0), task work(0), task work(0), task work(0)]
  results <= handles
  let total = 0
  for value in results:
    now total = total.add(value, saturate)
  print(total)
"
    );
    let serial = format!(
        "{body}
fn main[log]():
  let total = 0
  let i = 0
  while i < 8:
    now total = total.add(work(0), saturate)
    now i = i + 1
  print(total)
"
    );
    let (out, _) = run("tasks", &parallel);
    assert_eq!(out, "1000\n");
    let (out, _) = run("tasks-serial", &serial);
    assert_eq!(out, "1000\n");
}

#[test]
fn shared_substructure_compares_once_per_buffer_pair() {
    let source = format!(
        "{JSON}
fn doubled(leaf: Json) -> Json:
  let x = leaf
  let i = 0
  while i < 50:
    now x = JsonItems(values: [x, x])
    now i = i + 1
  x

fn main[log]():
  x = doubled(JsonNull())
  print(x == x)
  print(x == doubled(JsonNull()))
  print(x == doubled(JsonBool(value: true)))
"
    );
    let (out, time) = run("shared", &source);
    assert_eq!(out, "true\ntrue\nfalse\n");
    // Without the pair set each comparison visits 2^50 nodes.
    assert!(time < Duration::from_secs(1), "{time:?}");
}

#[test]
fn a_channel_dropped_with_a_queued_chain_exits() {
    let source = format!(
        "{NODE}
fn main[task, log]():
  ch = Channel<Node>(capacity: 1)
  _ <= ch.send(chain(1000000, \"x\"))
  print(1)
"
    );
    let (out, _) = run("channel", &source);
    assert_eq!(out, "1\n");
}

#[test]
fn map_writes_drop_replaced_and_removed_chains() {
    let source = format!(
        "{NODE}
fn main[log]():
  mut m = Map<str, Node>()
  now m[\"a\"] = chain(1000000, \"x\")
  now m[\"a\"] = Node(name: \"leaf\", children: [])
  now m[\"b\"] = chain(1000000, \"x\")
  removed = now m.remove(\"b\")
  print(m.length())
  print(removed != null)
"
    );
    let (out, time) = run("map-writes", &source);
    assert_eq!(out, "1\ntrue\n");
    assert!(time < Duration::from_secs(4), "{time:?}");
}

#[test]
fn a_hand_written_equals_decides_equality() {
    let source = "struct Item:
  seq: int
  note: str

  fn hash(self, mut into: Hasher):
    now into.add(self.seq)

  fn equals(self, other: Item) -> bool:
    self.seq == other.seq

struct Box:
  item: Item
  kids: List<Box>

fn main[log]():
  print(Item(seq: 1, note: \"a\") == Item(seq: 1, note: \"b\"))
  print(Item(seq: 1, note: \"a\") == Item(seq: 2, note: \"a\"))
  a = Box(item: Item(seq: 1, note: \"a\"), kids: [Box(item: Item(seq: 2, note: \"c\"), kids: [])])
  b = Box(item: Item(seq: 1, note: \"b\"), kids: [Box(item: Item(seq: 2, note: \"d\"), kids: [])])
  print(a == b)
";
    let (out, _) = run("custom-equals", source);
    assert_eq!(out, "true\nfalse\ntrue\n");
}
