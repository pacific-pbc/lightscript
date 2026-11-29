//! A runtime unit may hold a thread-local of any name. lsc2 lays out every
//! thread-local a program has (compiler/codegen/ops.lsc, `tlsImage`), on
//! arm64 macOS as elsewhere: a thread's block is a page of its mapping
//! (runtime/darwin.lsc, `threadCreate`), the main thread's is sized to the
//! program's image, and no code reads a thread-local at a fixed offset off
//! bare metal (compiler/lsc2/bare.lsc, `bareThreadOffset`). The Rust lsc
//! placed four names in a fixed arm64 macOS block, and `lsc2 --check-unit`
//! refused any other until a follow-up.
//!
//! Here runtime/worker.lsc keeps its worker slot under a fifth name,
//! `lsc.test.fifth_slot`: the unit checks for arm64 macOS, and a program
//! whose tasks run on several workers, each claiming its slot through it,
//! builds and runs for the host and builds for arm64 macOS (a Mach-O file).

#![cfg(target_os = "linux")]

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use shared_lsc2::HOST_TARGET;

const SLOT: &str = "rt.threadLocal(int, \"lsc.worker_slot\", 0)";
const FIFTH: &str = "rt.threadLocal(int, \"lsc.test.fifth_slot\", 0)";

/// Eight tasks, each filling and summing a list of its own: each allocates
/// on its worker's arena, which `lsc.worker_slot_get` names.
const PROGRAM: &str = "fn filled(seed: int) -> int:
  mut xs: List<int> = []
  let i = 0
  while i < 20000:
    now xs.push(i.add(seed, wrap))
    now i = i.add(1, wrap)
  let sum = 0
  for x in xs:
    now sum = sum.add(x, wrap)
  sum

fn main[task]():
  handles = [for k in [0, 1, 2, 3, 4, 5, 6, 7]: task filled(k)]
  results <= handles
  let total = 0
  for r in results:
    now total = total.add(r, wrap)
  print(total)
";

fn fresh(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("thread-locals-unlisted").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// Stage 1 in a home under `dir` whose runtime/worker.lsc keeps its slot
/// under the fifth name.
fn fifth_home(dir: &Path) -> PathBuf {
    patched_runtime::runtime_home(&dir.join("home"), |runtime| {
        let path = runtime.join("worker.lsc");
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches(SLOT).count(), 1, "runtime/worker.lsc has `{SLOT}` once");
        std::fs::write(&path, text.replace(SLOT, FIFTH)).unwrap();
    })
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// `compiler`, run in `dir` with its own cache, with `args`.
fn run(compiler: &Path, dir: &Path, args: &[&str]) -> Output {
    Command::new(compiler)
        .current_dir(dir)
        .stdin(Stdio::null())
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn a_fifth_thread_local_checks_builds_and_runs() {
    let dir = fresh("fifth");
    let compiler = fifth_home(&dir);
    let worker = "runtime/worker.lsc";

    // The unit checks for arm64 macOS: no fixed block refuses the name.
    let checked = run(&compiler, &dir.join("home"), &["--check-unit", "--target", "arm64-macos", worker]);
    assert!(
        checked.status.success() && said(&checked) == format!("{worker}: passes\n"),
        "lsc2 --check-unit --target arm64-macos: {}",
        said(&checked)
    );

    let source = dir.join("main.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let source = source.to_str().unwrap();

    // For the host: it builds, and every task's sum comes back.
    let program = dir.join("main");
    let built = run(
        &compiler,
        &dir,
        &["--dev", "--scheduled", "--target", HOST_TARGET, source, "-o", program.to_str().unwrap()],
    );
    assert!(built.status.success(), "lsc2 --target {HOST_TARGET}: {}", said(&built));
    let ran = Command::new(&program).stdin(Stdio::null()).output().unwrap();
    assert!(ran.status.success(), "{}: {}", program.display(), said(&ran));
    // Each task's sum is 0 + 1 + ... + 19999 plus 20000 times its seed.
    let want: i64 = (0..8).map(|k: i64| 199_990_000 + 20_000 * k).sum();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), format!("{want}\n"));

    // For arm64 macOS: it builds, to a 64-bit Mach-O file.
    let mach = dir.join("main-macos");
    let built = run(
        &compiler,
        &dir,
        &["--dev", "--scheduled", "--target", "arm64-macos", source, "-o", mach.to_str().unwrap()],
    );
    assert!(built.status.success(), "lsc2 --target arm64-macos: {}", said(&built));
    let head = std::fs::read(&mach).unwrap();
    assert_eq!(
        head.get(..4),
        Some(&[0xcf, 0xfa, 0xed, 0xfe][..]),
        "{} is no 64-bit Mach-O file",
        mach.display()
    );
}
