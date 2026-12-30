//! A release of a block that is already free, or already waiting to be
//! freed, stops the program instead of wrapping its count
//! (runtime/heap.lsc, `release`, `releaseInto` and `releasedBefore`).
//!
//! No build reaches runtime/heap.lsc's release, release_into or drain
//! today: compiler/lsc/units.lsc wants only `lsc.init` from the heap unit,
//! programs release through the helpers compiler/lsc/heap.lsc emits, and
//! runtime/tests can't name `rt.*` or `@extern` (runtime_check.lsc). So
//! the test builds with stage 1 in a home of its own
//! (tests/support/patched_runtime.rs, `runtime_home`) whose runtime/ is
//! this checkout's with two test-only changes:
//!
//! - runtime/heap.lsc gets tests/runtime_heap_release_check/harness.lsc
//!   spliced in just before `lsc.release`, the function under test. It
//!   exports `lsc.heap_release_check`, whose cases call the heap's own
//!   alloc, release, release_into and drop callbacks.
//! - runtime/bytes.lsc's `Bytes.withCapacity(n)` calls that export for `n`
//!   from -7003 to -7000, so a program reaches the cases with one call.
//!
//! Both splices fail closed: an anchor found other than exactly once fails
//! the test with the anchor named. It never skips.
//!
//! Cases 1 to 3 release a block a second time: a plain freed block; a child
//! released again from its parent's drop callback while it waits on the
//! drain's pending list; and a block in the free tree whose count word
//! holds the free marker and a height of 1 or more (`update`). Each must
//! stop with "lsc: heap: a block was released twice". Without the check
//! each count wraps and the program goes on to print `case returned`.
//! Case 0 must not stop: a static block released again and again, and
//! counts above 1 counted down to their last release.
#![cfg(target_os = "linux")]

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc.rs"]
mod shared_lsc;

use patched_runtime::runtime_home;
use shared_lsc::HOST_TARGET;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

/// The test entry, spliced into the home's runtime/heap.lsc.
const HARNESS: &str = include_str!("runtime_heap_release_check/harness.lsc");

/// Where the entry goes: just before the function under test.
const HEAP_ANCHOR: &str = "@export(\"lsc.release\")\nfn release(buffer: Addr):\n";

/// `Bytes.withCapacity`'s head, which gets a call to the entry.
const BYTES_ANCHOR: &str = "@export(\"lsc.bytes.with_capacity\")\nfn withCapacity(capacity: int) -> Span:\n";
const BYTES_EXTERN: &str = "@extern(\"lsc.heap_release_check\")\nfn heapReleaseCheck(code: int)\n\n";
const BYTES_CALL: &str = "  if capacity <= -7000 and capacity >= -7003: heapReleaseCheck(capacity)\n";

/// The line runtime/heap.lsc's check writes as it stops.
const STOP_LINE: &str = "lsc: heap: a block was released twice";

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("runtime-heap-release-check")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `anchor` in runtime/`file` of the home, found exactly once, with
/// `before` put in front of it and `after` behind it. Anything else fails
/// the test: a test that ran on a runtime it did not change would prove
/// nothing.
fn splice(runtime: &Path, file: &str, anchor: &str, before: &str, after: &str) {
    let path = runtime.join(file);
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("runtime/{file} can't be read: {error}"));
    let found = source.matches(anchor).count();
    assert_eq!(
        found, 1,
        "runtime/{file} has the anchor {anchor:?} {found} times, not once: the test's splice \
         no longer applies, so update tests/runtime_heap_release_check.rs with the change"
    );
    let changed = source.replacen(anchor, &format!("{before}{anchor}{after}"), 1);
    assert!(
        changed.contains(before) && changed.contains(after) && changed != source,
        "runtime/{file}: the splice at {anchor:?} did not apply"
    );
    std::fs::write(&path, changed).unwrap();
}

/// Stage 1 in a home whose runtime carries the test entry, made once for
/// all the cases.
fn compiler() -> &'static Path {
    static COMPILER: OnceLock<PathBuf> = OnceLock::new();
    COMPILER.get_or_init(|| {
        runtime_home(&scratch("home"), |runtime| {
            splice(runtime, "heap.lsc", HEAP_ANCHOR, &format!("{HARNESS}\n"), "");
            splice(runtime, "bytes.lsc", BYTES_ANCHOR, BYTES_EXTERN, BYTES_CALL);
        })
    })
}

/// A program that runs case `which` through `Bytes.withCapacity`, built
/// with the home's compiler and run.
fn run_case(which: u8) -> Output {
    let name = format!("case{which}");
    let dir = scratch(&name);
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(
        &src,
        format!(
            "fn main[log]():\n  log(\"case begins\")\n  got = Bytes.withCapacity(-700{which})\n  \
             log(\"case returned \" + got.length().text())\n"
        ),
    )
    .unwrap();
    let exe = dir.join(&name);
    let built = Command::new(compiler())
        .args(["--target", HOST_TARGET])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .current_dir(&dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "build {name}: {}", text(&built.stderr));
    let out = Command::new(&exe).current_dir(&dir).output().unwrap();
    let stdout = text(&out.stdout);
    let stderr = text(&out.stderr);
    assert!(
        stdout.contains("case begins"),
        "case {which} never started: {:?}\nstdout: {stdout}\nstderr: {stderr}",
        out.status
    );
    assert!(
        !stderr.contains("setup failed"),
        "case {which}: the block was not in the state the case tests, so it proves nothing: \
         {:?}\nstdout: {stdout}\nstderr: {stderr}",
        out.status
    );
    out
}

/// Case `which` reaches its second release, and the release stops the
/// program with the check's line before the case can return.
fn second_release_stops(which: u8) {
    let out = run_case(which);
    let stdout = text(&out.stdout);
    let stderr = text(&out.stderr);
    let reached = format!("heap release check: case {which} second release");
    assert!(
        stderr.contains(&reached),
        "case {which} never reached its second release: {:?}\nstdout: {stdout}\nstderr: {stderr}",
        out.status
    );
    assert!(
        !stdout.contains("case returned") && !out.status.success(),
        "case {which}: the second release did not stop the program, so the count wrapped: \
         {:?}\nstdout: {stdout}\nstderr: {stderr}",
        out.status
    );
    assert!(
        stderr.contains(STOP_LINE),
        "case {which} stopped without {STOP_LINE:?}: {:?}\nstdout: {stdout}\nstderr: {stderr}",
        out.status
    );
}

#[test]
fn a_freed_block_released_again_stops() {
    second_release_stops(1);
}

#[test]
fn a_pending_block_released_again_from_a_drop_callback_stops() {
    second_release_stops(2);
}

#[test]
fn a_free_tree_node_with_a_height_released_again_stops() {
    second_release_stops(3);
}

#[test]
fn static_blocks_and_counts_above_one_do_not_stop() {
    let out = run_case(0);
    let stdout = text(&out.stdout);
    let stderr = text(&out.stderr);
    assert!(
        out.status.success()
            && stderr.contains("heap release check: case 0 done")
            && stdout.contains("case returned 0")
            && !stderr.contains(STOP_LINE),
        "case 0 stopped or did not finish: {:?}\nstdout: {stdout}\nstderr: {stderr}",
        out.status
    );
}
