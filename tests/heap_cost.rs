//! A large allocation and its free cost about the same however many free
//! blocks the heap holds. A program's heap is the program heap lsc
//! generates (compiler/lsc/heap.lsc): each block size below 1 MiB has a
//! free list of its own, and a block of 1 MiB or more is a mapping of its
//! own, so a 1 MiB block's allocation passes none of the small free
//! blocks. The test was written for runtime/heap.lsc's allocator, which
//! the Rust lsc's programs used; lsc links it still, but it allocates no
//! program's blocks until lsc links runtime/'s allocator (N10). Before its
//! address tree it walked its address-ordered free list from the head on
//! each allocation and each free, so the cost grew with the free blocks:
//! lsc's `--check` of 4,000 small functions, whose live ranges sit among
//! freed maps, took 47 s, and 1.6 s with the tree. The timed test has a
//! binary of its own, so no other test in it runs at the same time.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// Runs `cmd` and fails after 300 seconds.
fn run(mut cmd: Command) -> Output {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(300)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 300 seconds");
        }
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The program makes free blocks: pairs of 200-byte `Bytes`, the second of
/// each pair dropped, so no two free blocks touch. Then it times 21 batches
/// of 1,000 rounds, each round one 1 MiB `Bytes` made and dropped, first
/// with 500 such free blocks, then with 8,000. No free block fits 1 MiB, so
/// a list walked from its head passes each of them twice a round. The
/// median batch with 8,000 may take at most 4 times the median with 500;
/// load on the box slows both alike.
///
/// On a build host (Oct 13 2026, three runs), 1,000 rounds took 122 to 174 µs with
/// 500 free blocks and 149 to 223 µs with 8,000 (ratios of 1.09 to 1.29).
/// With the runtime before the tree (main at 4a6444e3, two runs), they took
/// 2.14 and 2.17 ms with 500 and 48.3 and 48.9 ms with 8,000 (ratios of
/// 22.6 and 22.5).
#[test]
fn an_allocation_costs_the_same_among_8000_free_blocks_as_among_500() {
    let source = r#"// The middle one of `xs` once sorted, or -1 for an empty list.
fn median(xs: List<int>) -> int:
  xs.sorted().get(xs.length() / 2) ?: -1

// 21 batches of 1,000 rounds: each batch's time in nanoseconds.
fn batches[clock]() -> List<int>:
  mut times: List<int> = []
  let b = 0
  while b < 21:
    let total = 0
    t0 = clock.monoNs()
    let r = 0
    while r < 1000:
      block = Bytes.withCapacity(1048576)
      now total = total.add(block.length(), saturate)
      now r = r + 1
    t1 = clock.monoNs()
    now times.push((t1 - t0).add(total, saturate))
    now b = b + 1
  times

fn main[clock, log]():
  // 8,000 pairs of blocks, each made before any goes, so no later block
  // fills a freed one.
  mut kept: List<Bytes> = []
  let i = 0
  while i < 16000:
    now kept.push(Bytes.withCapacity(200))
    now i = i + 1
  // The second block of each of the first 500 pairs goes.
  now i = 1
  while i < 1000:
    if i < kept.length(): now kept[i] = Bytes.withCapacity(0)
    now i = i + 2
  few = median(batches())
  // Then that of each other pair.
  while i < 16000:
    if i < kept.length(): now kept[i] = Bytes.withCapacity(0)
    now i = i + 2
  many = median(batches())
  log("kept=" + kept.length().text())
  log("few_ns=" + few.text())
  log("many_ns=" + many.text())
"#;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("heap_cost-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("cost.lsc");
    std::fs::write(&src, source).unwrap();
    let native = dir.join("cost");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--memory", "256_mib", src.to_str().unwrap(), "-o", native.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    let out = run(Command::new(&native));
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{}{stdout}", text(&out.stderr));
    assert!(stdout.starts_with("kept=16000\n"), "{stdout}");
    let ns = |key: &str| -> f64 {
        stdout
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("no {key} line: {stdout}"))
    };
    let few = ns("few_ns=");
    let many = ns("many_ns=");
    let ratio = many / few;
    eprintln!(
        "1,000 rounds take {few} ns among 500 free blocks and {many} ns among 8,000 (medians of 21): {ratio:.2}"
    );
    assert!(ratio <= 4.0, "1,000 rounds took {ratio:.2} times as long among 8,000 free blocks as among 500");
    std::fs::remove_dir_all(&dir).ok();
}
