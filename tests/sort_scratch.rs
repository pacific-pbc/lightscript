//! `sorted`, `sortedBy` and `sortedWith` allocate their merge's scratch
//! buffers only once the in-order pass finds a pair out of order
//! (compiler/lsc2/lower_order.lsc, `sortScratch`): a list already in order
//! takes the heap bytes of its copy (and, for `sortedBy`, its keys) and no
//! scratch. A run prints the same either way, so this reads `mem.taken()`
//! around one sort of a 300,000-int list (2.4 MB). Blocks of 1 MiB or more
//! come from the operating system and show in `mem.taken()`, and a freed
//! one is kept and reused without adding to it, so each sort runs in a
//! program of its own: its heap holds no freed block of an earlier sort
//! that a scratch could take unseen. The reversed `sortedWith`, which does
//! take a scratch, shows the reading sees one.

#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

/// A program that builds the list, then prints the heap bytes `sort` takes
/// and the result's length.
fn program(sort: &str) -> String {
    format!(
        "fn main[log, mem]():\n  mut xs: List<int> = []\n  let i = 0\n  while i < 300000:\n    now xs.push(i)\n    now i = i + 1\n  before = mem.taken()\n  out = {sort}\n  after = mem.taken()\n  _ <= log.out(f'${{after.sub(before, saturate)}} ${{out.length()}}')\n"
    )
}

/// The heap bytes `sort` took, run in its own program.
fn taken(base: &std::path::Path, name: &str, sort: &str) -> u64 {
    let src = base.join(format!("{name}.lsc"));
    std::fs::write(&src, program(sort)).unwrap();
    let exe = base.join(name);
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build {name}: {}", String::from_utf8_lossy(&built.stderr));
    let out = Command::new(&exe).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{name}: {:?}: {stdout}{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let n: Vec<u64> = stdout.split_whitespace().map(|w| w.parse().unwrap()).collect();
    assert_eq!(n.get(1), Some(&300_000), "{name}: {stdout}");
    n[0]
}

#[test]
fn a_sort_of_a_list_in_order_takes_no_scratch() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("sort_scratch-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let list = 2_400_000u64;
    // In order: the copy alone, and for sortedBy its keys too; a scratch
    // would add a list's bytes again for each buffer.
    let sorted = taken(&base, "sorted", "xs.sorted()");
    assert!(sorted < list + list / 2, "sorted took a scratch: {sorted}");
    let by = taken(&base, "by", "xs.sortedBy((x) => x)");
    assert!(by < 2 * list + list / 2, "sortedBy took a scratch: {by}");
    let with = taken(&base, "with", "xs.sortedWith((x, y) => x.sub(y, saturate))");
    assert!(with < list + list / 2, "sortedWith took a scratch: {with}");
    // Out of order: the copy and its scratch.
    let down = taken(&base, "down", "xs.sortedWith((x, y) => y.sub(x, saturate))");
    assert!(down >= 2 * list, "a reversed sort took no scratch, so the reading can't see one: {down}");
    std::fs::remove_dir_all(&base).unwrap();
}
