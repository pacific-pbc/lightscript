//! The stack page table's writes across a 16 MiB leaf boundary
//! (runtime/tasks.lsc, `stackPagesSet`, which finds each leaf once and
//! writes its entries in an inner loop). A program's own stacks go where the
//! OS puts them, so tests/programs/task-stack-pages.lsc cannot place a
//! live mapping where a wrong walk would land. This test can: a probe
//! added to a copy of runtime/tasks.lsc enters ranges at fixed addresses
//! from 16 TiB up: far above the program's image, which lsc2 links as a
//! static ET_EXEC at 0x400000 (compiler/elf/elf.lsc), and below the heap,
//! stacks and other mappings Linux puts near the top of the address space
//! on x86_64 and arm64 (with a 39-bit arm64 address space nothing can be
//! mapped there at all). It checks that each range and its
//! neighbours have no entry before it enters them. Only entries are
//! written; the table's own pages go where the OS puts them. The probe is
//! added the way tests/compiler_lsc2_signal_stacks.rs adds its own.
//!
//! 1. A 64 KiB range that crosses one boundary and a 40,001,536-byte range
//!    that spans three leaves: each page's entry is the range's end, in
//!    every leaf, and 0 once cleared; the ranges beside them, and the first
//!    pages of each range's first leaf, keep their own entries throughout.
//! 2. The control: with the split taken out of the copy (`stop = end`, so
//!    every page goes through the range's first leaf), the same probe finds
//!    the later leaves' entries missing and the first leaf's first pages
//!    overwritten.
//! 3. The lookups that find no table: an address 64 GiB below the ranges,
//!    under a root slot with no middle table, and a 16 MiB slot beside
//!    them with no leaf, each have entry 0 (`stackPageFind`'s two null
//!    returns after the root; a null root can't be reached once the
//!    runtime's own stacks made a table, as they have before `main`).
#![cfg(target_os = "linux")]

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use shared_lsc2::cpu_limit;

/// The program: `mem.stackBudget()` is the probe's result.
const PROGRAM: &str = "\
fn main[log, mem]():
  _ <= log.out(f'pages ${mem.stackBudget()}')
";

/// The probe, added to the copy of runtime/tasks.lsc, which exports it as
/// `lsc.mem_stack_budget` once the unit's own export of that name is
/// renamed. 0 when every entry is as it should be; else the sum of 1 (a
/// range was refused), 2 and 4 (the 64 KiB range's entries after it was
/// entered, then after it was cleared), 8 and 16 (the same for the 40 MB
/// range), 32 (a neighbour's entries changed), 64 (a lookup with no
/// middle table or no leaf found an entry) and 128 (a range or a neighbour
/// had an entry before the probe entered it: a real mapping is there).
const PROBE: &str = r#"
// tests/stack_pages.rs's probe.

// Whether each page of the `length` bytes at `start` has the entry
// `value`.
fn probeEntries(start: uint64, length: uint64, value: uint64) -> bool:
  let page = start
  end = start.add(length, wrap)
  while page < end:
    if stackPageEnd(page) != value: return false
    now page = page.add(4096, wrap)
  true

// Whether the `length` bytes at `start`, entered as a mapping of their
// own, still have their own entries.
fn probeKept(start: uint64, length: uint64) -> bool:
  probeEntries(start, length, start.add(length, wrap))

// Enters the range of `length` bytes at `start` between neighbours, checks
// it, clears it and checks again. `entered` and `cleared` are the bits for
// its two checks. The neighbours: the first 32 KiB of the range's first
// leaf, where a walk that wrote a later leaf's entries through the first
// leaf lands, and a page just before and just after the range.
fn probeRange(start: uint64, length: uint64, entered: int, cleared: int) -> int:
  leaf = start.bitAnd(18446744073692774400)
  end = start.add(length, wrap)
  empty = (
    probeEntries(leaf, 32768, 0)
    and probeEntries(start.sub(4096, wrap), length.add(8192, wrap), 0)
  )
  if not empty: return 128
  if not stackPagesAdd(leaf, 32768): return 1
  if not stackPagesAdd(start.sub(4096, wrap), 4096): return 1
  if not stackPagesAdd(end, 4096): return 1
  if not stackPagesAdd(start, length): return 1
  let result = 0
  if not probeEntries(start, length, end): now result = result.add(entered, wrap)
  stackPagesSet(start, length, 0)
  if not probeEntries(start, length, 0): now result = result.add(cleared, wrap)
  kept = (
    probeKept(leaf, 32768)
    and probeKept(start.sub(4096, wrap), 4096)
    and probeKept(end, 4096)
  )
  if not kept: now result = result.bitOr(32)
  stackPagesSet(leaf, 32768, 0)
  stackPagesSet(start.sub(4096, wrap), 4096, 0)
  stackPagesSet(end, 4096, 0)
  result

@export("lsc.mem_stack_budget")
fn probe() -> int:
  // 0x1000_0000_0000, 16 TiB: a 64 GiB boundary (a middle table's
  // reach), far above the program's image (a static ET_EXEC at 0x400000,
  // compiler/elf/elf.lsc) and below its heap, stacks and other mappings,
  // which Linux puts near the top of the address space (111 TiB and up
  // with 32 bits of mmap randomisation). The probe writes
  // only entries there, and checks first that they are 0.
  base = uint64(17592186044416)
  leaf = uint64(16777216)
  // 32 KiB on each side of the boundary between the second and third
  // leaves; then from 64 KiB into the sixth leaf, through the eighth.
  across = probeRange(base.add(leaf.mul(2, wrap), wrap).sub(32768, wrap), 65536, 2, 4)
  long = probeRange(base.add(leaf.mul(5, wrap), wrap).add(65536, wrap), 40001536, 8, 16)
  // 64 GiB below the base, a root slot with no middle table; 1 GiB above
  // it, a slot of the base's middle table with no leaf.
  let missing = 0
  if stackPageEnd(base.sub(68719476736, wrap)) != 0: now missing = 64
  if stackPageEnd(base.add(1073741824, wrap)) != 0: now missing = 64
  across.bitOr(long).bitOr(missing)
"#;

/// The split, as runtime/tasks.lsc's `stackPagesSet` has it, and the
/// control's walk without it.
const SPLIT: &str = "stop = if end < span: end else: span";
const NO_SPLIT: &str = "stop = end";

/// A run takes a few milliseconds.
const RUN_LIMIT: Duration = Duration::from_secs(30);

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("stack-pages")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// `text` with its one `from` made `to`.
fn replaced_once(name: &str, text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{name} has no single `{from}`");
    text.replacen(from, to, 1)
}

/// lsc2 at `bin/lsc2` in a home under `directory` (`runtime_home`,
/// tests/support/patched_runtime.rs) whose runtime/ is a copy of this
/// checkout's, with the probe in tasks.lsc and, where `split` is false,
/// `stackPagesSet` without its split.
fn compiler(directory: &Path, split: bool) -> PathBuf {
    patched_runtime::runtime_home(&directory.join("home"), |runtime| {
        let tasks = runtime.join("tasks.lsc");
        let mut text = std::fs::read_to_string(&tasks).unwrap();
        text = replaced_once(
            "tasks.lsc",
            &text,
            "@export(\"lsc.mem_stack_budget\")",
            "@export(\"lsc.test.mem_stack_budget\")",
        );
        if !split {
            text = replaced_once("tasks.lsc", &text, SPLIT, NO_SPLIT);
        }
        text.push_str(PROBE);
        std::fs::write(&tasks, text).unwrap();
    })
}

/// The program's output, built by `compiler` in `directory`.
fn run(compiler: &Path, directory: &Path) -> Output {
    let source = directory.join("main.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let out = directory.join("main");
    let mut command = Command::new(compiler);
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .args(["build"])
        .arg(&source)
        .arg("-o")
        .arg(&out);
    let built = cpu_limit::run(&mut command, Duration::from_secs(600)).unwrap();
    assert!(built.status.success(), "lsc2 build: {}", String::from_utf8_lossy(&built.stderr));
    cpu_limit::run(Command::new(&out).stdin(Stdio::null()), RUN_LIMIT).unwrap()
}

#[test]
fn entries_across_a_leaf_boundary_go_to_each_leaf() {
    let directory = scratch("split");
    let output = run(&compiler(&directory, true), &directory);
    assert!(
        output.status.success() && output.stdout == b"pages 0\n",
        "{:?}, stdout {:?}, stderr {:?}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn without_the_split_the_probe_finds_the_wrong_leaf_written() {
    let directory = scratch("control");
    let output = run(&compiler(&directory, false), &directory);
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    // The later leaves' entries missing (2 and 8), and the first leaf's
    // first pages overwritten (32); the clears zero what was written (4
    // and 16 stay off).
    assert_eq!(output.stdout, b"pages 42\n", "{}", String::from_utf8_lossy(&output.stdout));
}
