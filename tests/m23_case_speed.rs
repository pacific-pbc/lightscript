//! `lower()` and `upper()` fold all-ASCII text byte by
//! byte, natively (`changeCase` in `runtime/strings.lsc`) and on node
//! (`$uniCase` in `compiler/lsc2/carried/jsgen-runtime-unicode.js`), without the Unicode
//! tables. The timed test has a binary of its own, so no other test in it
//! runs at the same time. Its results are checked against the full mapping
//! in `tests/m23_strings.rs` and `tests/node_unicode.rs`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/traced.rs"]
mod traced;

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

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

/// 2,000 `lower()` and 2,000 `upper()` calls on one 4 KiB ASCII text, each
/// timed by `clock.monoNs()`: the median call takes at most a set multiple
/// of the median of 200 hand folds of that text (a lowercase over `bytes()`
/// into a new `Bytes`), timed in the same run with a fold after every tenth
/// pair, and the 2,000 calls of each take under 10 s. Load on the box slows
/// all three alike and cancels in the ratio, and a stall or a GC pause
/// moves one time of the 2,000 or the 200, not the median (a ratio of sums
/// failed at one 130 ms stall in a call: forge lightscript #11's review).
/// The 10 s ceiling is a backstop in case the fold itself slows down. It
/// was 1 s, until the lsc release follower's Mac run at load 135 to 180
/// (Oct 9 2026, main 3137066) took 1.05 s and 1.27 s natively, with each
/// fold at 650 µs, 25 times the box's: there each clock read waits for the
/// I/O thread. The ratio passed (0.81 and 0.98).
///
/// On ci-bridge-1 (Oct 9 2026, four runs), the median call took 0.75 to
/// 0.78 folds natively (19.4 to 20.0 µs, a fold 25.0 to 26.4 µs) and
/// 0.0041 on node (15.4 µs, a fold 3.7 to 3.8 ms); with the Unicode tables
/// (the runtime before forge #7, two runs), 7.9 to 8.6 natively and 0.165
/// to 0.173 on node. The bounds, 3 natively and 0.03 on node, are 3.8 and
/// 7.3 times the fast path's highest ratio, and the tables' lowest ratio is
/// 2.6 and 5.5 times the bound. One 150 ms busy wait inside one timed
/// `lower()` call took the ratio of its sums to 3.6 natively and left its
/// median ratio at 0.75. Natively each `clock.monoNs()` read runs on an
/// I/O thread, so two reads back to back are 12.0 to 12.8 µs apart (200 ns
/// on node), and each timed op carries about that much. On node, a fold
/// is slow beside the fast path, which calls V8's own `toLowerCase`,
/// because each `Bytes` push there builds a new value.
#[test]
fn ascii_case_skips_the_tables() {
    let source = r#"// `text` in lowercase by hand: each of its bytes into a new `Bytes`,
// with `A` to `Z` moved to `a` to `z`.
fn fold(text: str) -> Bytes:
  b = text.bytes()
  mut out = Bytes.withCapacity(b.length())
  let i = 0
  while i < b.length():
    c = b[i]
    if c >= 65 and c <= 90:
      now out.push(c.bitOr(32))
    else:
      now out.push(c)
    now i = i + 1
  out

// The middle one of `xs` once sorted (the upper middle one for an even
// count), or -1 for an empty list.
fn median(xs: List<int>) -> int:
  xs.sorted().get(xs.length() / 2) ?: -1

fn main[clock, log]():
  let text = ""
  let k = 0
  while k < 64:
    now text = text + "The Quick Brown Fox Jumps Over The Lazy Dog, 0123456789 [@`{}].\n"
    now k = k + 1
  print(fold(text).hex() == text.lower().bytes().hex())
  // What one `clock.monoNs()` read adds: two reads back to back, 2,000
  // times.
  mut reads: List<int> = []
  let j = 0
  while j < 2000:
    r0 = clock.monoNs()
    r1 = clock.monoNs()
    now reads.push(r1 - r0)
    now j = j + 1
  let total = 0
  let lower_ns = 0
  let upper_ns = 0
  let fold_ns = 0
  mut lowers: List<int> = []
  mut uppers: List<int> = []
  mut folds: List<int> = []
  let i = 0
  while i < 2000:
    t0 = clock.monoNs()
    now total = total.add(text.lower().length(), saturate)
    t1 = clock.monoNs()
    now total = total.add(text.upper().length(), saturate)
    t2 = clock.monoNs()
    now lower_ns = lower_ns.add(t1 - t0, saturate)
    now upper_ns = upper_ns.add(t2 - t1, saturate)
    now lowers.push(t1 - t0)
    now uppers.push(t2 - t1)
    if i % 10 == 9:
      t3 = clock.monoNs()
      now total = total.add(fold(text).length(), saturate)
      t4 = clock.monoNs()
      now fold_ns = fold_ns.add(t4 - t3, saturate)
      now folds.push(t4 - t3)
    now i = i + 1
  print(total)
  print("lower_ns=" + lower_ns.text())
  print("upper_ns=" + upper_ns.text())
  print("fold_ns=" + fold_ns.text())
  print("lower_median_ns=" + median(lowers).text())
  print("upper_median_ns=" + median(uppers).text())
  print("fold_median_ns=" + median(folds).text())
  print("read_median_ns=" + median(reads).text())
"#;
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("m23_case_speed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("speed.lsc");
    std::fs::write(&src, source).unwrap();
    let native = dir.join("speed");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    // (target, the most folds a call may take, its output).
    let mut runs = vec![("native", 3.0, run(Command::new(&native)))];
    if node_available() {
        let node = dir.join("speed.mjs");
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            "node",
            "--main",
            src.to_str().unwrap(),
            "-o",
            node.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "node build: {}", text(&out.stderr));
        let mut cmd = Command::new("node");
        cmd.arg(&node);
        runs.push(("node", 0.03, run(cmd)));
    } else {
        eprintln!("skipping the node run: node is not installed");
    }
    // Every time is printed, and the slow ones all fail together.
    let mut slow = Vec::new();
    for (label, most, out) in runs {
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{label}: {}", text(&out.stderr));
        // The fold gives `lower()`'s bytes; then 2 x 2,000 calls and 200
        // folds of 4,096 bytes each.
        assert!(stdout.starts_with("true\n17203200\n"), "{label}: {stdout}");
        let ns = |key: &str| -> i64 {
            stdout
                .lines()
                .find_map(|line| line.strip_prefix(key))
                .and_then(|n| n.parse().ok())
                .unwrap_or_else(|| panic!("{label}: no {key} line: {stdout}"))
        };
        let fold = ns("fold_median_ns=");
        let folds = ns("fold_ns=");
        eprintln!("{label}: a fold takes {fold} ns (median of 200); the 200 take {folds} ns");
        let read = ns("read_median_ns=");
        eprintln!("{label}: two clock reads back to back are {read} ns apart (median of 2,000)");
        // A native read runs on the task's worker, not an I/O thread: 450 ns
        // on a CI host, where the I/O thread took 9.4 us. Under a
        // tracer a read took 17 us on another host (tests/support/traced.rs).
        if label == "native" && read >= 2_000 && traced::traced() {
            eprintln!("{label}: not checking the clock reads' 2 us: a tracer follows this process");
        } else if label == "native" && read >= 2_000 {
            slow.push(format!("{label}: two clock reads are {read} ns apart, over 2 us"));
        }
        for call in ["lower", "upper"] {
            let median = ns(&format!("{call}_median_ns="));
            let took = ns(&format!("{call}_ns="));
            let ratio = median as f64 / fold as f64;
            // The ratio of the sums, which one stall can move, is printed only.
            let sums = (took as f64 / 2000.0) / (folds as f64 / 200.0);
            eprintln!(
                "{label}: {call}() takes {median} ns (median of 2,000), {ratio:.4} folds; \
                 the 2,000 take {took} ns, {sums:.4} folds a call"
            );
            if !(0..10_000_000_000).contains(&took) {
                slow.push(format!("{label}: {call}_ns={took}, over the 10 s ceiling for 2,000 calls"));
            }
            if fold <= 0 || ratio > most {
                slow.push(format!("{label}: {call}() takes {median} ns, {ratio:.4} folds, over {most}"));
            }
        }
    }
    assert!(slow.is_empty(), "{}", slow.join("\n"));
}
