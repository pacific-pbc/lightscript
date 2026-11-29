// `clock.monoNs()`, a monotonic clock in nanoseconds,
// on native and on node; and (S2-13) `clock.monoMs()`, the same clock in
// whole milliseconds. `clock.nowMs()` counts whole milliseconds of the
// wall clock, too coarse to time one run of a 17 ms benchmark.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn node_available() -> bool {
    let found = Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// `tests/golden_node.rs`'s poisoned prelude, put after the runtime-ready
/// marker, as `tests/node_unicode.rs` does.
fn poisoned(script: &std::path::Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let prelude = &source[from..from + source[from..].find("\"#;").expect("POISON_PRELUDE ends")];
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{after}")).unwrap();
    out
}

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsc-clock-mono-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Two readings 30 ms apart: the second is later by at least 30 ms and,
/// on any machine the suite runs on, by less than 30 s. The difference
/// needs no overflow check, because both readings are in `0..2^63-1`.
const PROGRAM: &str = "fn main[clock, log]():
  a = clock.monoNs()
  await clock.sleepMs(30)
  b = clock.monoNs()
  d = b - a
  print(a >= 0)
  print(d >= 30000000)
  print(d < 30000000000)
  kept: int in 0..9223372036854775807 = clock.monoNs()
  print(kept >= b)
";

const EXPECTED: &str = "true\ntrue\ntrue\ntrue\n";

#[test]
fn mono_ns_counts_nanoseconds_natively() {
    let dir = fresh("native");
    let src = dir.join("mono.lsc");
    std::fs::write(&src, PROGRAM).unwrap();
    let exe = dir.join("mono");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let out = Command::new(&exe).output().unwrap();
    assert!(out.status.success(), "native run: {}", text(&out.stderr));
    assert_eq!(text(&out.stdout), EXPECTED);
}

#[test]
fn mono_ns_counts_nanoseconds_on_node() {
    if !node_available() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let dir = fresh("node");
    let src = dir.join("mono.lsc");
    std::fs::write(&src, PROGRAM).unwrap();
    let js = dir.join("mono.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        js.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    for script in [js.clone(), poisoned(&js)] {
        let out = Command::new("node").arg(&script).output().unwrap();
        assert!(out.status.success(), "{}: {}", script.display(), text(&out.stderr));
        assert_eq!(text(&out.stdout), EXPECTED, "{}", script.display());
    }
}

/// S2-13: `clock.monoMs()`, `monoNs`'s clock in whole milliseconds. Two
/// readings 30 ms apart differ by 30 ms to 30 s; a reading lies between
/// the whole milliseconds of the `monoNs` readings around it, so it is
/// the same clock divided by 1,000,000; and its type is
/// `int in 0..9223372036854`, `monoNs`'s range in milliseconds.
const MS_PROGRAM: &str = "fn main[clock, log]():
  a = clock.monoMs()
  await clock.sleepMs(30)
  before = clock.monoNs()
  b = clock.monoMs()
  after = clock.monoNs()
  d = b - a
  print(d >= 30)
  print(d < 30000)
  print(b >= before / 1000000 and b <= after / 1000000)
  kept: int in 0..9223372036854 = clock.monoMs()
  print(kept >= b)
";

#[test]
fn mono_ms_counts_milliseconds_natively() {
    let dir = fresh("ms-native");
    let src = dir.join("mono.lsc");
    std::fs::write(&src, MS_PROGRAM).unwrap();
    let exe = dir.join("mono");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let out = Command::new(&exe).output().unwrap();
    assert!(out.status.success(), "native run: {}", text(&out.stderr));
    assert_eq!(text(&out.stdout), EXPECTED);
}

#[test]
fn mono_ms_counts_milliseconds_on_node() {
    if !node_available() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let dir = fresh("ms-node");
    let src = dir.join("mono.lsc");
    std::fs::write(&src, MS_PROGRAM).unwrap();
    let js = dir.join("mono.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        js.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    for script in [js.clone(), poisoned(&js)] {
        let out = Command::new("node").arg(&script).output().unwrap();
        assert!(out.status.success(), "{}: {}", script.display(), text(&out.stderr));
        assert_eq!(text(&out.stdout), EXPECTED, "{}", script.display());
    }
}

/// monoNs and nowMs time one 300 ms sleep, in whole milliseconds, and
/// agree within 20%. The bounds above pass a clock that counts up to 1000
/// times fast; this checks the rate both ways. On the Mac mini, monoNs at
/// 42 times slow read about 0.7 ms of a 30 ms sleep.
const RATE_PROGRAM: &str = "fn main[clock, log]():
  a = clock.monoNs()
  w = clock.nowMs()
  await clock.sleepMs(300)
  b = clock.monoNs()
  x = clock.nowMs()
  print((b - a) / 1000000)
  print(x.sub(w, wrap))
";

#[test]
fn mono_ns_counts_at_the_rate_of_the_wall_clock_natively() {
    let dir = fresh("rate");
    let src = dir.join("rate.lsc");
    std::fs::write(&src, RATE_PROGRAM).unwrap();
    let exe = dir.join("rate");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let out = Command::new(&exe).output().unwrap();
    assert!(out.status.success(), "native run: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    let read: Vec<i64> = stdout.lines().map(|line| line.parse().unwrap()).collect();
    let [mono, wall] = read[..] else { panic!("two readings: {stdout}") };
    assert!(wall >= 300, "nowMs counted {wall} ms of a 300 ms sleep");
    assert!(
        (mono - wall).abs() * 5 <= wall,
        "monoNs counted {mono} ms where nowMs counted {wall} ms: more than 20% apart"
    );
}

#[test]
fn mono_ns_needs_the_clock_capability() {
    let dir = fresh("no-cap");
    for op in ["monoNs", "monoMs"] {
        let src = dir.join("nocap.lsc");
        std::fs::write(&src, format!("fn main[log]():\n  print(clock.{op}() >= 0)\n")).unwrap();
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(!out.status.success(), "`clock.{op}()` without `clock` was accepted");
        let stderr = text(&out.stderr);
        assert!(
            !stderr.contains("unknown capability operation"),
            "the refusal must be the missing capability: {stderr}"
        );
        assert!(stderr.contains("clock"), "the refusal must name `clock`: {stderr}");
    }
}

/// Within one boot on one host, every native
/// process reads the same `clock.monoNs()` origin, so a reading one
/// process writes down means the same instant to another. `parent <self>`
/// sleeps a second, reads the clock, runs `<self> child`, which reads it at
/// once and prints its reading, then reads it again: `a`, the child's `b`
/// and `c`, one per line. A clock whose origin was each process's start
/// fails it: the parent's `a` would be at least a second, the young
/// child's `b` a few milliseconds.
const SHARED_PROGRAM: &str = "fn main[args, clock, proc, log]() -> null | IoError:
  words = args.list()
  if (words.get(0) ?: \"\") == \"child\":
    print(clock.monoNs())
    return null
  me = words.get(1) ?: \"\"
  await clock.sleepMs(1000)
  a = clock.monoNs()
  ran <= proc.output(me, args: [\"child\"], timeout_ms: 10000)
  c = clock.monoNs()
  out = ran!
  b = out.stdout.text() catch \"not text\"
  print(a)
  print(b.trim())
  print(c)
  print(out.status)
  null
";

/// CLOCK_MONOTONIC as this test process reads it, in nanoseconds.
#[cfg(target_os = "linux")]
fn own_monotonic_ns() -> i64 {
    #[repr(C)]
    struct Timespec {
        seconds: i64,
        nanoseconds: i64,
    }
    unsafe extern "C" {
        fn clock_gettime(clock: i32, time: *mut Timespec) -> i32;
    }
    let mut time = Timespec { seconds: 0, nanoseconds: 0 };
    // SAFETY: clock_gettime(2) fills the struct it is given; CLOCK_MONOTONIC
    // is 1 on x86_64 and arm64 alike.
    assert_eq!(unsafe { clock_gettime(1, &mut time) }, 0);
    time.seconds * 1_000_000_000 + time.nanoseconds
}

#[test]
fn mono_ns_has_one_origin_for_every_process_natively() {
    let dir = fresh("shared");
    let src = dir.join("shared.lsc");
    std::fs::write(&src, SHARED_PROGRAM).unwrap();
    let exe = dir.join("shared");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    #[cfg(target_os = "linux")]
    let before = own_monotonic_ns();
    let out = Command::new(&exe).args(["parent", exe.to_str().unwrap()]).output().unwrap();
    #[cfg(target_os = "linux")]
    let after = own_monotonic_ns();
    assert!(out.status.success(), "native run: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    let read: Vec<i64> = stdout
        .lines()
        .map(|line| line.parse().unwrap_or_else(|_| panic!("{line:?} in {stdout:?}")))
        .collect();
    let [a, b, c, status] = read[..] else { panic!("four lines: {stdout}") };
    assert_eq!(status, 0, "the child's status: {stdout}");
    assert!(a >= 1_000_000_000, "the parent read after a second's sleep: {stdout}");
    assert!(a <= b && b <= c, "the parent's readings bracket the child's: {stdout}");
    assert!(c - a < 10_000_000_000, "the three readings lie within 10 s: {stdout}");
    // A third process, this test, reads the same clock around the run.
    #[cfg(target_os = "linux")]
    assert!(
        before <= a && c <= after,
        "this test's CLOCK_MONOTONIC brackets them: {before} {stdout} {after}"
    );
}
