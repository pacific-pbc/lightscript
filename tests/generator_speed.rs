//! lsc2-perf-json-gen (docs/runtime-speed.md): a native `for` over a direct
//! call of a generator runs the generator in place (compiler/lsc2/
//! inline.lsc, `fuseGenerators`), where each item was a call of the
//! sequence's `next` through its address that saved and loaded the
//! generator's frame. The timed test has a binary of its own, so no other
//! test in it runs at the same time.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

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

/// 15 alternating rounds of 2,000,000 integers summed through a generator
/// (bench/efficiency/m25-generator.lsc's loop) and through a `while` loop
/// (m25-while.lsc's): the median generator round takes at most 2 times
/// the median `while` round. Load slows both alike and cancels in the
/// ratio; the medians drop a stalled round.
///
/// A build host, Nov 13: 1.33 at load 3 and 1.50 at load 36 with the generator run
/// in place. The whole m25-generator program took 3.6 times m25-while's
/// time with the sequence's `next` called for each item (a CI host).
#[test]
fn a_for_over_a_generator_runs_as_its_loop() {
    let source = r#"fn numbers(limit: int) -> Seq<int>:
  let index = 0
  while index < limit:
    yield index
    now index = index + 1

fn viaGenerator(limit: int) -> int:
  let total = 0
  for value in numbers(limit):
    now total = total.add(value, saturate)
  total

fn viaWhile(limit: int) -> int:
  let total = 0
  let index = 0
  while index < limit:
    now total = total.add(index, saturate)
    now index = index + 1
  total

// The middle one of `xs` once sorted.
fn median(xs: List<int>) -> int:
  xs.sorted().get(xs.length() / 2) ?: -1

fn main[args, clock, log]():
  // The bound is read at run time, so neither loop is folded away.
  limit = args.list().length().add(1, saturate).mul(2000000, saturate)
  mut gen_ns: List<int> = []
  mut while_ns: List<int> = []
  let sums = 0
  let round = 0
  while round < 15:
    t0 = clock.monoNs()
    a = viaGenerator(limit)
    t1 = clock.monoNs()
    b = viaWhile(limit)
    t2 = clock.monoNs()
    now sums = sums.add(a, saturate).add(b, saturate)
    now gen_ns.push(t1 - t0)
    now while_ns.push(t2 - t1)
    now round = round + 1
  print(sums)
  print("generator_median_ns=" + median(gen_ns).text())
  print("while_median_ns=" + median(while_ns).text())
"#;
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("generator_speed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("generator_speed.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("generator_speed");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let out = run(Command::new(&exe));
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    // 30 sums of 0..1,999,999, each 1,999,999,000,000.
    assert!(stdout.starts_with("59999970000000\n"), "{stdout}");
    let ns = |key: &str| -> f64 {
        stdout
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|n| n.parse::<i64>().ok())
            .unwrap_or_else(|| panic!("no {key} line: {stdout}")) as f64
    };
    let generator = ns("generator_median_ns=");
    let plain = ns("while_median_ns=");
    let ratio = generator / plain;
    eprintln!("2,000,000 items: generator {generator} ns, while {plain} ns (medians of 15): {ratio:.2}");
    assert!(ratio <= 2.0, "a generator round took {ratio:.2} times a while round, over 2: {stdout}");
    std::fs::remove_dir_all(&dir).unwrap();
}
