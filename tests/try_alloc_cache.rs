//! `rt.tryAlloc`'s cached front (compiler/lsc2/heap.lsc, `cachedAlloc` with
//! `chunk` false): a small block a program frees is the next `tryAlloc`'s
//! of its size, from the thread's cache, with no lock and no new memory.
//! Before it, each `tryAlloc` took the heap's lock and a block of new
//! memory, rotating through the bytes the thread's cache held until the
//! cache gave its lists back, so `mem.taken()` grew by those bytes. A
//! request the cache cannot serve still gets the locked part's answer, and
//! `LSC_TRY_ALLOC_CACHE=off` puts the locked part back in a program already
//! built.

#![cfg(unix)]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

/// 20,000 rounds of a 100-byte `Bytes.tryWithCapacity`, each dropped at the
/// end of its round; then the rounds that got null, the growth of
/// `mem.taken()` over the rounds, and whether a 1 TiB try, which no cache
/// serves, got null.
const ROUNDS: &str = r#"fn main[log, mem]():
  warm = Bytes.tryWithCapacity(100)
  print(warm is null)
  before = mem.taken()
  let missed = 0
  let i = 0
  while i < 20000:
    b = Bytes.tryWithCapacity(100)
    if b is null:
      now missed = missed + 1
    now i = i + 1
  print(missed)
  print(mem.taken() - before)
  huge = Bytes.tryWithCapacity(1099511627776)
  print(huge is null)
"#;

/// `ROUNDS` built, with `memory` as its `--memory` budget where given.
fn build(memory: Option<&str>) -> PathBuf {
    let name = match memory {
        Some(budget) => format!("budget-{budget}"),
        None => "default".to_string(),
    };
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("try_alloc_cache").join(name);
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("main.lsc");
    std::fs::write(&file, ROUNDS).unwrap();
    let executable = directory.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_RUN_CACHE", "off")
        .env_remove("LSC_RUN_CACHE_LOG")
        .args(["build", "--dev"])
        .args(memory.map(|budget| vec!["--memory", budget]).unwrap_or_default())
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    executable
}

/// The lines `ROUNDS` prints, run with `LSC_TRY_ALLOC_CACHE` at `switch`
/// (unset for `None`): the growth, and the rest checked here.
fn grown(executable: &PathBuf, switch: Option<&str>) -> i64 {
    let mut command = Command::new(executable);
    command.env_remove("LSC_TRY_ALLOC_CACHE");
    if let Some(value) = switch {
        command.env("LSC_TRY_ALLOC_CACHE", value);
    }
    let output = command.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{switch:?}: {:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty(), "{switch:?}: {}", String::from_utf8_lossy(&output.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 4, "{switch:?}: {stdout}");
    assert_eq!((lines[0], lines[1], lines[3]), ("false", "0", "true"), "{switch:?}: {stdout}");
    lines[2].parse().unwrap()
}

#[test]
fn a_freed_small_block_is_the_next_try_allocs_and_off_puts_the_lock_back() {
    let executable = build(None);
    // On: every round after the first takes the block the round before
    // freed, so the heap takes next to no new memory.
    let on = grown(&executable, None);
    assert!(on < 16384, "on: mem.taken() grew {on} bytes over 20,000 rounds");
    // A value other than `off` leaves it on.
    let other = grown(&executable, Some("0"));
    assert!(other < 16384, "LSC_TRY_ALLOC_CACHE=0: mem.taken() grew {other} bytes");
    // Off: each round takes the lock and a new block, as before the front.
    let off = grown(&executable, Some("off"));
    assert!(off > 65536, "off: mem.taken() grew only {off} bytes, as if the cache still served");
}

/// Under a `--memory` budget of 16 MiB or more threads cache too, and the
/// heap does not trim, so the program links `lsc.environment_value` for
/// the front's switch alone (compiler/lsc2/heap.lsc, `tryCacheSwitched`):
/// `off` still puts the locked part back.
#[test]
fn under_a_64_mib_budget_the_front_serves_and_off_still_turns_it_off() {
    let executable = build(Some("64_mib"));
    let on = grown(&executable, None);
    assert!(on < 16384, "64 MiB, on: mem.taken() grew {on} bytes over 20,000 rounds");
    let off = grown(&executable, Some("off"));
    assert!(off > 65536, "64 MiB, off: mem.taken() grew only {off} bytes, as if the cache still served");
}
