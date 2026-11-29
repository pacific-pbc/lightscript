//! A request for more bytes than any heap holds is refused, never served a
//! small block (compiler/lsc2/heap.lsc, `largestRequest`).
//!
//! `alloc` and `tryAlloc` round a request up with its header, `bytes + 55`
//! to a multiple of 16. Before the fix, a request within 55 of 2^64 wrapped
//! there to a size of 48 or less: the lock-free front (`cachedAlloc`) or
//! the locked part (`allocOps`) then served it a block of 48 bytes or
//! less, and the caller wrote past it. Now the front tests the bytes before rounding, and
//! the locked part serves any request over 2^62 as one of exactly 2^62,
//! which no heap or budget holds: `tryAlloc` gives 0, and `alloc` stops the
//! program as out of memory (the reserve, far smaller, is not spent).
//!
//! No program reaches such a size through the language: `Bytes`' calls cap
//! it at 2^31 - 1, and sizes are proven at least 0. So the test builds with
//! a home whose runtime/bytes.lsc passes `Bytes.tryWithCapacity(n)` and
//! `Bytes.withCapacity(n)` to the heap as `n.to(uint64, wrap)` for any `n`
//! but 0 (tests/support/patched_runtime.rs). A negative `n` is then a
//! request near 2^64, the shape a runtime caller's wrapped conversion of a
//! negative int would take.
#![cfg(target_os = "linux")]

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use patched_runtime::{Change, patched_lsc};
use shared_lsc2::HOST_TARGET;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// `tryWithCapacity`'s two guards, which the patch takes out.
const TRY_GUARDS: &str = "  if capacity <= 0: return (true, none())\n  if capacity.to(uint64, wrap) > 2147483647: return (false, none())\n";

/// `withCapacity`'s guards, which the patch opens to any `n` but 0.
const WITH_GUARDS: &str = "  if capacity > 0:\n    if capacity.to(uint64, wrap) <= 2147483647:\n";
const WITH_OPEN: &str = "  if capacity != 0:\n    if true:\n";

/// Three requests whose rounding wraps (2^64 - 1, 2^64 - 8 and 2^64 - 55),
/// one just past it (2^64 - 56), and one of 2^63: each tried, with a small
/// one first and between so the thread's cache holds the 48-byte block that
/// 2^64 - 1's wrapped size matches. Each line says whether it got null.
const TRY: &str = "fn main[log]():
  for n in [-1, -8, -55, -56, -9223372036854775808]:
    warm = Bytes.tryWithCapacity(8)
    _ <= log.out(n.text() + \" \" + (if warm is null: \"warm-null\" else: \"warm\"))
    got = Bytes.tryWithCapacity(n)
    _ <= log.out(n.text() + \" \" + (if got is null: \"null\" else: \"served\"))
";

/// One infallible request near 2^64: it must stop the program, never
/// print `served`.
const WITH: &str = "fn main[log]():
  _ <= log.out(\"started\")
  got = Bytes.withCapacity(-8)
  _ <= log.out(\"served \" + got.length().text())
";

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("alloc-largest-request")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `source` built with `compiler` and `flags` in `dir`, then run.
fn run(dir: &Path, compiler: &Path, name: &str, source: &str, flags: &[&str]) -> Output {
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let exe = dir.join(name);
    let built = Command::new(compiler)
        // stage 1 reads `--memory` before `--target`.
        .args(flags)
        .args(["--target", HOST_TARGET])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "build {name} {flags:?}: {}", text(&built.stderr));
    Command::new(&exe).current_dir(dir).output().unwrap()
}

#[test]
fn a_request_near_two_to_the_64_is_refused_not_served_small() {
    let dir = scratch("try");
    let compiler = patched_lsc(
        &dir,
        &[
            &Change { file: "bytes.lsc", old: TRY_GUARDS, new: "" },
            &Change { file: "bytes.lsc", old: WITH_GUARDS, new: WITH_OPEN },
        ],
    );
    // The default heap and a 64 MiB budget, under which a thread's cache
    // fronts the heap and caps the bytes (`cachedAlloc`); and an 8 MiB
    // budget, under `threadCachesFrom()`'s 16 MiB, where nothing fronts the
    // locked part and `allocOps` caps them itself (`clamp`).
    for flags in [&[][..], &["--memory", "64_mib"][..], &["--memory", "8_mib"][..]] {
        let out = run(&dir, &compiler, "try", TRY, flags);
        assert!(out.status.success(), "{flags:?}: {:?}: {}", out.status, text(&out.stderr));
        let got = text(&out.stdout);
        let want: String = ["-1", "-8", "-55", "-56", "-9223372036854775808"]
            .iter()
            .map(|n| format!("{n} warm\n{n} null\n"))
            .collect();
        assert_eq!(got, want, "{flags:?}: a request near 2^64 was served:\n{got}");

        let out = run(&dir, &compiler, "with", WITH, flags);
        let said = text(&out.stdout);
        assert!(!said.contains("served"), "{flags:?}: withCapacity(-8) was served: {said}");
        assert!(!out.status.success(), "{flags:?}: withCapacity(-8) exited 0: {said}");
        assert!(
            text(&out.stderr).contains("out of memory"),
            "{flags:?}: no out-of-memory line: {:?}: {}",
            out.status,
            text(&out.stderr)
        );
    }
}
