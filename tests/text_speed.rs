//! lsc2-perf-json-gen (docs/runtime-speed.md): reading a file as text and
//! splitting it cost lib/json's benchmark ~110 ms of its 922 on a build host on
//! Nov 13, where Rust spends a few. `fs.readTextStrict` read in 4,096-byte
//! chunks (runtime/capabilities.lsc, `lsc.io_read_all`) and checked UTF-8 a
//! byte at a time (runtime/bytes.lsc, `lsc.bytes.valid_utf8`), and
//! `split` called a function at every byte (runtime/strings.lsc,
//! `pieces`). The timed test has a binary of its own, so no other test in
//! it runs at the same time.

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

/// 9 rounds over an 8 MiB file of ASCII lines: `fs.readBytes` (one read
/// sized by fstat), `b.text()` (the UTF-8 check alone), `fs.readTextStrict`
/// (a read and the check), `s.lines()` and `s.split("\n")`. Each is
/// compared with an operation this change leaves alone, by medians, so
/// load slows both sides alike and cancels in the ratio:
///
/// 1. the check takes at most twice the read (`text_vs_read`);
/// 2. a strict text read takes at most 3 times a bytes read (`strict_vs_read`);
/// 3. a split on "\n" takes at most the time of `lines()` (`split_vs_lines`).
///
/// A build host, Nov 13, under other lanes' load (15 to 35): with shipped lsc
/// 6e4ce79f (main 6c7211af's runtime), 8.89, 12.90 and 3.91 (text() 17.0
/// ms, readTextStrict 24.7, split 76.5 against readBytes 1.9 and lines()
/// 19.6); with this change, 0.60, 1.36 and 0.45 (text() 1.4 ms,
/// readTextStrict 3.2, split 5.8).
#[test]
fn reading_and_splitting_text_cost_about_a_pass() {
    let source = r#"// The middle one of `xs` once sorted.
fn median(xs: List<int>) -> int:
  xs.sorted().get(xs.length() / 2) ?: -1

fn main[args, fs, clock, log]() -> null | IoError | Utf8Error:
  path = args.list().get(0) ?: ""
  mut read_ns: List<int> = []
  mut text_ns: List<int> = []
  mut strict_ns: List<int> = []
  mut lines_ns: List<int> = []
  mut split_ns: List<int> = []
  let check = 0
  let round = 0
  while round < 9:
    t0 = clock.monoNs()
    raw <= fs.readBytes(path)!
    t1 = clock.monoNs()
    decoded = raw.text()!
    t2 = clock.monoNs()
    strict <= fs.readTextStrict(path)!
    t3 = clock.monoNs()
    lines = strict.lines()
    t4 = clock.monoNs()
    parts = strict.split("\n")
    t5 = clock.monoNs()
    now check = decoded.length() + strict.length() + lines.length() + parts.length()
    now read_ns.push(t1 - t0)
    now text_ns.push(t2 - t1)
    now strict_ns.push(t3 - t2)
    now lines_ns.push(t4 - t3)
    now split_ns.push(t5 - t4)
    now round = round + 1
  print(check)
  print("read_ns=" + median(read_ns).text())
  print("text_ns=" + median(text_ns).text())
  print("strict_ns=" + median(strict_ns).text())
  print("lines_ns=" + median(lines_ns).text())
  print("split_ns=" + median(split_ns).text())
  null
"#;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("text_speed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // 65,536 lines of 127 ASCII bytes and a line feed: 8 MiB.
    let line = format!(
        "{}\n",
        &"abcdefghijklmnopqrstuvwxyz0123456789{\"key\": [1, 2.5, true, null]} ".repeat(2)[..127]
    );
    let input = dir.join("input.txt");
    std::fs::write(&input, line.repeat(65536)).unwrap();
    let src = dir.join("text_speed.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("text_speed");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let mut cmd = Command::new(&exe);
    cmd.arg(&input);
    let out = run(cmd);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    // 8,388,608 bytes twice, 65,536 lines, and 65,537 pieces (an empty one
    // after the last line feed).
    assert!(stdout.starts_with("16908289\n"), "{stdout}");
    let ns = |key: &str| -> f64 {
        stdout
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|n| n.parse::<i64>().ok())
            .unwrap_or_else(|| panic!("no {key} line: {stdout}")) as f64
    };
    let read = ns("read_ns=");
    let check = ns("text_ns=");
    let strict = ns("strict_ns=");
    let lines = ns("lines_ns=");
    let split = ns("split_ns=");
    eprintln!(
        "8 MiB, medians of 9: readBytes {read} ns, text() {check}, readTextStrict {strict}, lines() {lines}, split {split}"
    );
    let text_vs_read = check / read;
    let strict_vs_read = strict / read;
    let split_vs_lines = split / lines;
    eprintln!(
        "text/read {text_vs_read:.2}, strict/read {strict_vs_read:.2}, split/lines {split_vs_lines:.2}"
    );
    assert!(text_vs_read <= 2.0, "the UTF-8 check took {text_vs_read:.2} times the read, over 2: {stdout}");
    assert!(
        strict_vs_read <= 3.0,
        "a strict text read took {strict_vs_read:.2} times a bytes read, over 3: {stdout}"
    );
    assert!(split_vs_lines <= 1.0, "split(\"\\n\") took {split_vs_lines:.2} times lines(), over 1: {stdout}");
    std::fs::remove_dir_all(&dir).unwrap();
}
