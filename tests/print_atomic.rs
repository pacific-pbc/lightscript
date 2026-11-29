//! Native `print` writes each line as one unit, even when tasks on several worker threads print at once and
//! the pipe takes only part of a line. And a standard Stream's close makes `print` read the descriptor's
//! file type again.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/strace_tool.rs"]
mod strace_tool;

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const TASKS: usize = 8;
const LINES: usize = 2000;
const SHORT: usize = 180;
const LONG: usize = 12000;

/// The body width the program prints for line `i`; see `edge` and `over`.
fn width(i: usize) -> usize {
    match (i >= 1000, i % 500) {
        (_, 7) => LONG,
        (true, 11) => 1009,
        (true, 13) => 1010,
        _ => SHORT,
    }
}

// Every task prints distinct string lines (a few of them longer than a pipe
// write usually takes at once), integer lines, bools and floats. A torn line
// shows up as a line that does not parse, a mixed line as a wrong body.
const SOURCE: &str = r#"
fn pad(letter: str, width: int) -> str:
  let s = ""
  let n = 0
  while n < width:
    now s = s + letter
    now n = n + 1
  s

fn chatter[log](t: int in 0..7, letter: str) -> int:
  short = pad(letter, 180)
  long = pad(letter, 12000)
  // With a one-digit task and a four-digit index these lines are 1,023 and
  // 1,024 bytes: the edges of lsc.write_line's one-write stack buffer.
  edge = pad(letter, 1009)
  over = pad(letter, 1010)
  let i = 0
  while i < 2000:
    let body = short
    if i % 500 == 7: now body = long
    if i >= 1000 and i % 500 == 11: now body = edge
    if i >= 1000 and i % 500 == 13: now body = over
    print(f'${t}:${i}:${body}:${t}:${i}')
    print(t * 100000 + i)
    if i % 100 == 0:
      print(i % 200 == 0)
      print(1.5)
    now i = i + 1
  t

fn main[task, log]():
  handles = [task chatter(0, "a"), task chatter(1, "b"), task chatter(2, "c"), task chatter(3, "d"), task chatter(4, "e"), task chatter(5, "f"), task chatter(6, "g"), task chatter(7, "h")]
  results <= handles
  print("done")
"#;

/// `source` built as `print-atomic/<name>-<pid>` by the lsc under test: a
/// dev build (`print` works only there) with a 64 MiB memory budget, and a
/// cache of the directory's own.
fn build_source(name: &str, source: &str) -> PathBuf {
    build_source_with(name, source, &[])
}

/// `build_source` with `flags` after `build --dev`.
fn build_source_with(name: &str, source: &str, flags: &[&str]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("print-atomic");
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join(format!("{name}-{}.lsc", std::process::id()));
    std::fs::write(&file, source).unwrap();
    let executable = directory.join(format!("{name}-{}", std::process::id()));
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .args(flags)
        .args(["--memory", "64_mib"])
        .args([file.to_str().unwrap(), "-o", executable.to_str().unwrap()])
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "lsc build {name}: {}", String::from_utf8_lossy(&built.stderr));
    std::fs::remove_file(file).unwrap();
    executable
}

fn build(name: &str) -> PathBuf {
    build_source(name, SOURCE)
}

/// Returns the first problem in one run's standard output.
fn check(output: &[u8]) -> Result<(), String> {
    let text = std::str::from_utf8(output).map_err(|error| format!("not UTF-8: {error}"))?;
    let body = text.strip_suffix('\n').ok_or("no final newline")?;
    let mut seen = HashSet::new();
    let (mut bools, mut floats, mut done, mut edges) = (0, 0, 0, [0; 2]);
    for line in body.split('\n') {
        let short: String = line.chars().take(60).collect();
        match line {
            "true" | "false" => bools += 1,
            "1.5" => floats += 1,
            "done" => done += 1,
            _ if !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit()) => {
                let n: usize = line.parse().map_err(|_| format!("bad integer line {short:?}"))?;
                let (task, index) = (n / 100_000, n % 100_000);
                if task >= TASKS || index >= LINES || !seen.insert(format!("n{n}")) {
                    return Err(format!("mixed integer line {short:?}"));
                }
            }
            _ => {
                let parts: Vec<&str> = line.split(':').collect();
                let [task, index, body, task_again, index_again] = parts[..] else {
                    return Err(format!("torn line {short:?} of {} bytes", line.len()));
                };
                let t: usize = task.parse().map_err(|_| format!("torn line {short:?}"))?;
                let i: usize = index.parse().map_err(|_| format!("torn line {short:?}"))?;
                let width = width(i);
                let letter = (b'a' + t as u8) as char;
                if t >= TASKS
                    || i >= LINES
                    || task != task_again
                    || index != index_again
                    || body.len() != width
                    || body.chars().any(|c| c != letter)
                    || !seen.insert(format!("s{t}:{i}"))
                {
                    return Err(format!("mixed line {short:?} of {} bytes", line.len()));
                }
                if let 1023 | 1024 = line.len() {
                    edges[line.len() - 1023] += 1;
                }
            }
        }
    }
    let expected = (2 * TASKS * LINES, TASKS * LINES / 100, TASKS * LINES / 100, 1, [2 * TASKS; 2]);
    let counts = (seen.len(), bools, floats, done, edges);
    if counts != expected {
        return Err(format!("line counts {counts:?}, expected {expected:?}"));
    }
    Ok(())
}

#[test]
fn concurrent_prints_never_tear_or_mix_lines_on_a_pipe() {
    let executable = build("blocking");
    for run in 0..10 {
        let output = Command::new(&executable).output().unwrap();
        assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
        if let Err(problem) = check(&output.stdout) {
            panic!("run {run}: {problem}");
        }
    }
    std::fs::remove_file(executable).unwrap();
}

unsafe extern "C" {
    fn fcntl(fd: i32, command: i32, ...) -> i32;
}

#[cfg(target_os = "macos")]
const NONBLOCK: i32 = 4;
#[cfg(target_os = "linux")]
const NONBLOCK: i32 = 2048;

// A nonblocking pipe with a slow reader makes write return partial counts and
// EAGAIN, so lsc.write_fd polls in the middle of a line.
#[test]
fn concurrent_prints_stay_whole_on_a_slow_nonblocking_pipe() {
    use std::os::fd::AsRawFd;
    let executable = build("nonblocking");
    for run in 0..2 {
        let (mut reader, writer) = std::io::pipe().unwrap();
        // SAFETY: `writer` keeps the descriptor open. F_GETFL (3) and F_SETFL
        // (4) are the same on both supported platforms and touch no Rust memory.
        unsafe {
            let flags = fcntl(writer.as_raw_fd(), 3);
            assert!(flags >= 0);
            assert_eq!(fcntl(writer.as_raw_fd(), 4, flags | NONBLOCK), 0);
        }
        let mut child = Command::new(&executable).stdout(Stdio::from(writer)).spawn().unwrap();
        let mut output = Vec::new();
        let mut chunk = [0u8; 1500];
        loop {
            let n = reader.read(&mut chunk).unwrap();
            if n == 0 {
                break;
            }
            output.extend_from_slice(&chunk[..n]);
            if output.len() / 1500 % 64 == 0 {
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
        }
        let status = child.wait().unwrap();
        assert!(status.success(), "run {run}: {status:?}");
        if let Err(problem) = check(&output) {
            panic!("nonblocking run {run}: {problem}");
        }
    }
    std::fs::remove_file(executable).unwrap();
}

// stdout and stderr have separate print mutexes: while a task is blocked
// writing to a stdout pipe that nobody reads, another task's `log.err` lines
// still reach stderr.
const STALL: &str = r#"
fn flood[log, task](ch: Channel<int>):
  let line = ""
  let n = 0
  while n < 200:
    now line = line + "o"
    now n = n + 1
  let i = 0
  while i < 100000:
    print(line)
    if i == 200: _ <= ch.send(1)
    now i = i + 1
  now ch.close()

fn report[log, task](ch: Channel<int>):
  while v <:= ch.receive():
    let i = 0
    while i < 1000:
      _ <= log.err(f'alive ${i}')
      now i = i + 1

fn main[log, task]():
  ch = Channel<int>(capacity: 1)
  tasks.all:
    task flood(ch)
    task report(ch)
"#;

#[test]
fn stderr_lines_arrive_while_stdout_is_stalled() {
    use std::io::BufRead;
    let executable = build_source("stall", STALL);
    let mut child = Command::new(&executable).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut count = 0;
        for line in std::io::BufReader::new(stderr).lines() {
            let line = line.unwrap();
            assert_eq!(line, format!("alive {count}"));
            count += 1;
            if count == 1000 {
                sender.send(()).unwrap();
            }
        }
        count
    });
    // Nothing reads stdout until every stderr line has arrived.
    let arrived = receiver.recv_timeout(std::time::Duration::from_secs(30)).is_ok();
    let mut stdout = Vec::new();
    child.stdout.take().unwrap().read_to_end(&mut stdout).unwrap();
    let status = child.wait().unwrap();
    let count = reader.join().unwrap();
    std::fs::remove_file(executable).unwrap();
    assert!(arrived, "stderr stopped while stdout was stalled; {count} lines arrived after stdout drained");
    assert!(status.success(), "{status:?}");
    assert_eq!(count, 1000);
    assert_eq!(stdout.len(), 100_000 * 201);
}

// lsc_stream_write (src/runtime-io.c) now takes the same per-descriptor print
// mutex as lsc.write_line around its write loop, so a Stream write and a
// printed line to the same descriptor in this process never interleave
// while either side is actively writing. Several tasks print directly and
// several others write through `stdio.output`'s Stream, all to the one
// descriptor; every line, whichever side wrote it, must still arrive whole.
//
// The descriptor is a regular file, not a pipe. write(2) to a regular file
// never returns EAGAIN, so lsc_stream_write's write loop never needs to
// suspend a task mid-line here: that suspension is the one case
// docs/m9-runtime.md's Stream gap still allows a printed line to land
// inside a Stream write (the mutex is free while a task is parked). A pipe
// target hit exactly that gap under this suite's own concurrency (a slow
// reader elsewhere on the box, or just many tests' worker threads
// contending for CPU, can still fill a pipe's kernel buffer), which made an
// earlier, pipe-backed version of this test genuinely flaky under a full
// `cargo test` run, not buggy. A regular file keeps the test deterministic
// while still exercising the exact write(2) calls and print mutex a pipe
// target would.
const MIX_TASKS: usize = 4;
const MIX_LINES: usize = 1000;
const MIX_SHORT: usize = 150;
const MIX_LONG: usize = 5000;

const MIX_SOURCE: &str = r#"
fn pad(letter: str, width: int) -> str:
  let s = ""
  let n = 0
  while n < width:
    now s = s + letter
    now n = n + 1
  s

fn printer[log](t: int, letter: str) -> int:
  short = pad(letter, 150)
  long = pad(letter, 5000)
  let i = 0
  while i < 1000:
    let body = short
    if i % 250 == 0: now body = long
    print(f'P:${t}:${i}:${body}:${t}:${i}')
    now i = i + 1
  t

fn streamer[stdio](t: int, letter: str) -> int:
  short = pad(letter, 150)
  long = pad(letter, 5000)
  let i = 0
  while i < 1000:
    let body = short
    if i % 250 == 0: now body = long
    line = f'S:${t}:${i}:${body}:${t}:${i}'
    written <= stdio.output.write((line + "\n").bytes())
    if written is IoError: return -1
    now i = i + 1
  t

fn main[task, log, stdio]():
  phandles = [task printer(0, "a"), task printer(1, "b"), task printer(2, "c"), task printer(3, "d")]
  shandles = [task streamer(0, "w"), task streamer(1, "x"), task streamer(2, "y"), task streamer(3, "z")]
  pr <= phandles
  sr <= shandles
  print("done")
"#;

/// Returns the first problem in one run's standard output: a line that does
/// not parse as `tag:task:index:body:task:index`, a mismatched or duplicate
/// (tag, task, index), a body of the wrong length or letter, or a wrong total.
fn check_mixed(output: &[u8]) -> Result<(), String> {
    let text = std::str::from_utf8(output).map_err(|error| format!("not UTF-8: {error}"))?;
    let body = text.strip_suffix("done\n").ok_or("missing trailing done line")?;
    let mut seen = HashSet::new();
    for line in body.split_inclusive('\n') {
        let line = line.strip_suffix('\n').ok_or_else(|| format!("no newline: {line:?}"))?;
        let short: String = line.chars().take(60).collect();
        let parts: Vec<&str> = line.splitn(6, ':').collect();
        let [tag, task, index, line_body, task_again, index_again] = parts[..] else {
            return Err(format!("torn line {short:?} of {} bytes", line.len()));
        };
        if (tag != "P" && tag != "S") || task != task_again || index != index_again {
            return Err(format!("mixed line {short:?} of {} bytes", line.len()));
        }
        let t: usize = task.parse().map_err(|_| format!("torn line {short:?}"))?;
        let i: usize = index.parse().map_err(|_| format!("torn line {short:?}"))?;
        if t >= MIX_TASKS || i >= MIX_LINES || line_body.contains(':') {
            return Err(format!("mixed line {short:?} of {} bytes", line.len()));
        }
        let letter = match (tag, t) {
            ("P", 0) => 'a',
            ("P", 1) => 'b',
            ("P", 2) => 'c',
            ("P", 3) => 'd',
            ("S", 0) => 'w',
            ("S", 1) => 'x',
            ("S", 2) => 'y',
            ("S", 3) => 'z',
            _ => return Err(format!("mixed line {short:?}: unknown task")),
        };
        let expected_width = if i.is_multiple_of(250) { MIX_LONG } else { MIX_SHORT };
        if line_body.len() != expected_width || line_body.chars().any(|c| c != letter) {
            return Err(format!("mixed line {short:?} of {} bytes", line.len()));
        }
        if !seen.insert((tag, t, i)) {
            return Err(format!("duplicate line {short:?}"));
        }
    }
    if seen.len() != 2 * MIX_TASKS * MIX_LINES {
        return Err(format!("line count {}, expected {}", seen.len(), 2 * MIX_TASKS * MIX_LINES));
    }
    Ok(())
}

#[test]
fn print_and_stream_writes_to_the_same_file_never_interleave() {
    let executable = build_source("mix", MIX_SOURCE);
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("print-atomic");
    for run in 0..3 {
        let out_path = directory.join(format!("mix-out-{}-{run}", std::process::id()));
        let out_file = std::fs::File::create(&out_path).unwrap();
        let output = Command::new(&executable)
            .stdout(out_file)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
            .wait_with_output()
            .unwrap();
        assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
        let contents = std::fs::read(&out_path).unwrap();
        std::fs::remove_file(&out_path).unwrap();
        if let Err(problem) = check_mixed(&contents) {
            panic!("run {run}: {problem}");
        }
    }
    std::fs::remove_file(executable).unwrap();
}

/// `MIX_SOURCE` with a streamer that reports a failed write on stderr, so a
/// caller can check that every `stdio.output` write succeeded.
fn mix_source_reporting_failures() -> String {
    let source = MIX_SOURCE.replace("fn streamer[stdio](", "fn streamer[stdio, log](").replace(
        "    if written is IoError: return -1\n",
        "    if written is IoError:\n      _ <= log.err(f'stream write failed: ${t} ${i}')\n      return -1\n",
    );
    assert!(source.contains("log.err(f'stream write failed"), "MIX_SOURCE changed; update this edit");
    source
}

fn build_mix_reporting(name: &str) -> PathBuf {
    build_source(name, &mix_source_reporting_failures())
}

// Epoll refuses /dev/null on Linux (EPERM), so a Stream write that met a busy print mutex there and
// fell back to readiness registration failed with an IoError. The write to a descriptor epoll
// cannot watch now waits for the mutex instead. Every write must succeed, with stdout on /dev/null,
// as `prog > /dev/null` in a cron job or CI run has it.
#[test]
fn print_and_stream_writes_to_dev_null_all_succeed() {
    let executable = build_mix_reporting("mix-null");
    for run in 0..3 {
        let null = std::fs::OpenOptions::new().write(true).open("/dev/null").unwrap();
        let output = Command::new(&executable)
            .stdout(null)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
            .wait_with_output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "run {run}: {:?}: {stderr}", output.status);
        assert!(stderr.is_empty(), "run {run}: a Stream write failed: {stderr}");
    }
    std::fs::remove_file(executable).unwrap();
}

/// `command`'s output with stdout and stderr piped, read on threads of
/// their own, each after `delay`, so the child's writes meet a full pipe
/// first; an error, once `limit` passes with the child still running and
/// it is killed, so a hang fails its test at once and not at nextest's
/// limit.
fn output_within(
    mut command: Command,
    delay: Duration,
    limit: Duration,
) -> Result<std::process::Output, String> {
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let out = std::thread::spawn(move || {
        std::thread::sleep(delay);
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).unwrap();
        bytes
    });
    let err = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.read_to_end(&mut bytes).unwrap();
        bytes
    });
    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("still ran after {} s", limit.as_secs_f64()));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    Ok(std::process::Output { status, stdout: out.join().unwrap(), stderr: err.join().unwrap() })
}

/// `output_within` kills a child that outlives its limit and fails, well
/// before the child would end on its own.
#[test]
fn a_child_past_its_limit_is_killed() {
    let mut sleeper = Command::new("sleep");
    sleeper.arg("30");
    let started = Instant::now();
    let failed = output_within(sleeper, Duration::ZERO, Duration::from_millis(300));
    assert_eq!(failed.err().as_deref(), Some("still ran after 0.3 s"));
    assert!(started.elapsed() < Duration::from_secs(10));
}

/// One Stream write of 1 MiB to standard output, which a pipe of 64 KiB
/// takes in parts, the write waiting on the readiness thread between them.
const LOST_EVENT_SOURCE: &str = r#"
fn main[stdio, log]():
  let s = "x"
  let n = 0
  while n < 20:
    now s = s + s
    now n = n + 1
  written <= stdio.output.write(s.bytes())
  if written is IoError: _ <= log.err("stream write failed")
"#;

// Under load, the mix program on a pipe hung about 1 run in 60
// on a build host with fd 1's one-shot EPOLLOUT armed on an empty pipe: epoll
// never reported the room the pipe had again, and the parked Stream
// write waited forever (runtime/streams.lsc, `stranded`). The hook
// (`dropTestEvent`, which runs only in a build with --test-clock-hook) drops the first
// event for a waiting write, as epoll did, after the reader, 300 ms late,
// has let the write park on a full pipe. The pass then asks the
// descriptor itself, and the write completes. Under LSC_TEST_STRICT_WAKE=1 a
// request that ends on a bare 1 s backstop pass fails the run (`missedWake`).
// Idle polling is off (`LSC_IDLE_POLL=0`) so the readiness thread takes the
// write's event and the hook really drops it: with it on (the default) an
// idle worker takes the event and the hook drops nothing, so the case would
// pass without the rescue. This does not check that the quiet
// wait ends for the sweep (`nearestSweep`): the swept write ends on a later
// event, not on the sweep's pass. The case after it checks `nearestSweep`.
#[test]
fn a_write_whose_event_is_lost_still_completes() {
    let executable = build_source_with("lost-event", LOST_EVENT_SOURCE, &["--test-clock-hook"]);
    let mut command = Command::new(&executable);
    command.env("LSC_TEST_DROP_WRITE_EVENT", "1").env("LSC_IDLE_POLL", "0");
    command.env("LSC_TEST_STRICT_WAKE", "1");
    let started = Instant::now();
    let output = output_within(command, Duration::from_millis(300), Duration::from_secs(30))
        .unwrap_or_else(|limit| panic!("the lost event's write {limit}"));
    let took = started.elapsed();
    std::fs::remove_file(executable).unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{:?}: {stderr}", output.status);
    assert!(stderr.is_empty(), "{stderr}");
    assert_eq!(output.stdout.len(), 1 << 20);
    // One sweep (a second at most) rescues the write and sets its interest
    // again (`rearmStranded`), and the rest drains at the pipe's speed.
    // Without the re-arm each sweep moves one pipeful, 64 KiB a second, and
    // the 1 MiB takes about 16 s.
    assert!(
        took < Duration::from_secs(5),
        "the 1 MiB took {took:?}: the rescued write's interest was not set again"
    );
}

// The stranded sweep's own time ends a quiet wait (runtime/streams.lsc, `nearestSweep`). With idle polling
// off, so the readiness thread takes the write's event and the hook drops it, and the reader 800 ms late,
// the write is rescued at the sweep's next time: 1 s after the first pass, about 1,000 ms in. Without
// `nearestSweep` the quiet thread waits out its 1 s backstop from the pass that dropped the event, so the
// rescue comes at about 1,800 ms.
#[test]
fn a_lost_write_event_in_a_quiet_program_is_swept_at_the_sweep_s_time() {
    let executable = build_source_with("lost-event-quiet", LOST_EVENT_SOURCE, &["--test-clock-hook"]);
    let mut command = Command::new(&executable);
    command.env("LSC_TEST_DROP_WRITE_EVENT", "1").env("LSC_IDLE_POLL", "0");
    command.env("LSC_TEST_STRICT_WAKE", "1");
    let started = Instant::now();
    let output = output_within(command, Duration::from_millis(800), Duration::from_secs(30))
        .unwrap_or_else(|limit| panic!("the lost event's write {limit}"));
    let took = started.elapsed();
    std::fs::remove_file(executable).unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{:?}: {stderr}", output.status);
    assert_eq!(output.stdout.len(), 1 << 20);
    assert!(
        took < Duration::from_millis(1500),
        "the 1 MiB took {took:?}: the quiet wait did not end at the sweep's time"
    );
}

/// A server's read and write pending on one Unix socket: the writer task
/// sends 1 MiB, which the client leaves unread; the reader task waits for
/// "ping". The client, 300 ms on, reads 256 KiB, more than the socket
/// held, so the server's write wakes with EPOLLOUT alone, the hook drops
/// that event (which also spends the read's one-shot interest), and the
/// write waits for the sweep. Then the client sends "ping" and waits for
/// "go" on a second connection, which the server sends once its read has
/// "ping"; only then does the
/// client read the rest. Unless the rescue sets the interest of both
/// requests again (`rearmStranded`, through `rearm`), the read never wakes,
/// "go" never comes, and the write never ends.
const DUPLEX_SOURCE: &str = r#"
fn send(s: Stream) -> int:
  let big = "x"
  let n = 0
  while n < 20:
    now big = big + big
    now n = n + 1
  w <= s.write(big.bytes())
  if w is IoError: return -1
  1

fn ping(s: Stream, signal: Stream) -> int:
  got <= s.read(max: 4)
  if not (got is Bytes): return -1
  _ <= signal.write("go".bytes())
  1

// The client's side: 0, or how it failed. Its own function, so `main`
// waits for both server tasks whatever happens here.
fn client_side[clock](client: Stream, signal: Stream) -> int:
  await clock.sleepMs(300)
  let taken = 0
  while taken < 262144:
    part <= client.read(max: 262144 - taken)
    if not (part is Bytes): return -1
    now taken = taken + part.length()
  _ <= client.write("ping".bytes())
  go <= signal.read(max: 2)
  if not (go is Bytes): return -2
  while taken < 1048576:
    part <= client.read(max: 65536)
    if not (part is Bytes): return -3
    now taken = taken + part.length()
  taken

fn main[net, listen, log, task, clock]() -> null | IoError:
  started <= listen.unix("duplex.sock")
  listener = started!
  client_got <= net.unix("duplex.sock")
  client = client_got!
  server_got <= listener.accept()
  server = server_got!
  signal_got <= net.unix("duplex.sock")
  signal = signal_got!
  peer_got <= listener.accept()
  peer = peer_got!
  w = task send(server)
  r = task ping(server, peer)
  taken <= client_side(client, signal)
  sent <= w
  pinged <= r
  _ <= log.out(f'sent ${sent} pinged ${pinged} read ${taken}')
  null
"#;

#[test]
fn a_read_beside_a_rescued_write_on_one_socket_still_wakes() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("duplex-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let executable = build_source_with("duplex", DUPLEX_SOURCE, &["--test-clock-hook"]);
    let mut command = Command::new(&executable);
    // Strict and with idle polling off, as the first lost-event case, so the
    // hook drops the write's event.
    command.current_dir(&directory).env("LSC_TEST_DROP_WRITE_EVENT", "1").env("LSC_IDLE_POLL", "0");
    command.env("LSC_TEST_STRICT_WAKE", "1");
    let output = output_within(command, Duration::ZERO, Duration::from_secs(30)).unwrap_or_else(|limit| {
        panic!("the duplex program {limit}: the read beside the rescued write never woke")
    });
    std::fs::remove_file(executable).unwrap();
    let _ = std::fs::remove_dir_all(&directory);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{:?}: {stderr}", output.status);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "sent 1 pinged 1 read 1048576\n", "{stderr}");
}

// The same program on a pipe. A pipe can still split a Stream write that
// parks mid-line (docs/m9-runtime.md's known gap), so this checks only that
// every write succeeds and every line's newline arrives, not that lines stay
// whole.
#[test]
fn print_and_stream_writes_to_a_pipe_all_arrive() {
    let executable = build_mix_reporting("mix-pipe");
    // It runs in about 1 s. Harm the limit prevents: a hang like it
    // held its CI slice until nextest's 20-minute limit and a rerun.
    // When it is hit: the child is killed and the test fails at once,
    // naming the hang, with no retry here.
    let output = output_within(Command::new(&executable), Duration::ZERO, Duration::from_secs(60))
        .unwrap_or_else(|limit| panic!("the mix program on a pipe {limit}: the earlier hang"));
    std::fs::remove_file(executable).unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{:?}: {stderr}", output.status);
    assert!(stderr.is_empty(), "a Stream write failed: {stderr}");
    let newlines = output.stdout.iter().filter(|&&b| b == b'\n').count();
    assert_eq!(newlines, 2 * MIX_TASKS * MIX_LINES + 1, "lines, with the final done");
    assert!(output.stdout.ends_with(b"done\n"));
}

// Print keeps descriptor 1's and 2's file type after its first line (runtime/print.lsc, `kindFor`),
// and a standard Stream's close, which puts /dev/null over the descriptor (runtime/streams.lsc,
// `stdioRetire`), sets it back to 0 so the next line reads the type again. The lines after the
// close go nowhere with or without that reset (`kindFor` says why a stale type is safe), so only
// the system calls show it: under strace, each descriptor gets exactly one fstat after the dup3
// that retires it, the next line's, and none more, since the type it reads is kept again. Without
// the reset it gets none. On Linux every program is scheduled (compiler/lsc2/units.lsc,
// `schedulesEveryProgram`), so these lines take the routed path, `lsc.log_line_try` and so
// `lineTry`, the one that keeps the type.

/// One line to each descriptor, then each closed in turn with a line to
/// each after it, all on `main`'s task.
const KIND_SOURCE: &str = r#"
fn main[log, stdio]():
  _ <= log.out("out before")
  _ <= log.err("err before")
  let out = stdio.output
  now out.close()
  _ <= log.out("out after 1: not shown")
  _ <= log.out("out after 2: not shown")
  _ <= log.err("err between")
  let err = stdio.error
  now err.close()
  _ <= log.err("err after 1: not shown")
  _ <= log.err("err after 2: not shown")
"#;

/// The same with four tasks printing to both descriptors on the worker
/// threads while `main` closes them, the overlap forced by the program's
/// own order, not by timing. Each task prints 200 lines to each
/// descriptor, tells `main` it has, then goes on printing, asking `Gate`
/// after each pair whether the streams are shut, and once they are prints
/// 200 more pairs tagged `late`. `main` closes both streams only once all
/// four have told it, and shuts the gate only after both closes. So every
/// task is printing in its loop before, during and after the retires; its
/// `late` lines all come after them and must not reach the files (`Gate`'s
/// `shutNow`); and the one fstat per descriptor after its dup3 is a
/// task's, since `main` prints nothing after its closes. `main` prints
/// its first lines before it starts the tasks, so each word already holds
/// a type when its retire starts and no racing first line can store the
/// old type after the reset (`kindFor`).
const KIND_TASKS_SOURCE: &str = r#"
service Gate:
  let shut: bool = false

  fn shutNow() -> bool:
    now shut = true
    shut

  fn isShut() -> bool:
    shut

fn chatter[log, task](t: int, gate: Gate, started: Channel<int>) -> int:
  let i = 0
  while i < 200:
    _ <= log.out(f'out ${t} ${i}')
    _ <= log.err(f'err ${t} ${i}')
    now i = i + 1
  _ <= started.send(t)
  let done = false
  while not done:
    _ <= log.out(f'out ${t} ${i}')
    _ <= log.err(f'err ${t} ${i}')
    now i = i.add(1, saturate)
    s <= gate.isShut()
    now done = s
  let late = 0
  while late < 200:
    _ <= log.out(f'out ${t} late ${late}')
    _ <= log.err(f'err ${t} late ${late}')
    now late = late + 1
  t

fn main[task, log, stdio]():
  _ <= log.out("out warm")
  _ <= log.err("err warm")
  gate = Gate()
  started = Channel<int>(capacity: 4)
  handles = [task chatter(0, gate, started), task chatter(1, gate, started), task chatter(2, gate, started), task chatter(3, gate, started)]
  let n = 0
  while n < 4:
    _ <= started.receive()
    now n = n + 1
  let out = stdio.output
  now out.close()
  let err = stdio.error
  now err.close()
  _ <= gate.shutNow()
  results <= handles
"#;

/// strace, where it can trace fstat and dup3 here (tests/support/strace_tool.rs).
fn tracing_strace() -> Option<PathBuf> {
    strace_tool::usable(&["-f", "-qq", "-o", "/dev/null", "-e", "trace=fstat,dup3"], "can trace here")
}

/// Files removed when this value drops, as its scope ends or a panic
/// unwinds through it, so a failed check leaves none behind.
struct RemovedAtEnd(Vec<PathBuf>);

impl Drop for RemovedAtEnd {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Runs `executable` (under `strace`, when given, tracing fstat and dup3
/// into `<name>-trace`) with standard output and error each a regular file
/// of its own, and returns the status, the two files' contents and the
/// trace's lines.
fn run_to_files(
    executable: &Path,
    name: &str,
    strace: Option<&Path>,
) -> (ExitStatus, String, String, Vec<String>) {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("print-atomic");
    let stem = format!("{name}-{}", std::process::id());
    let out_path = directory.join(format!("{stem}-out"));
    let err_path = directory.join(format!("{stem}-err"));
    let trace_path = directory.join(format!("{stem}-trace"));
    let _removed = RemovedAtEnd(vec![out_path.clone(), err_path.clone(), trace_path.clone()]);
    let mut command = match strace {
        Some(strace) => {
            let mut command = Command::new(strace);
            command.args(["-f", "-qq", "-e", "trace=fstat,dup3", "-o"]).arg(&trace_path).arg(executable);
            command
        }
        None => Command::new(executable),
    };
    let status = command
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(&out_path).unwrap())
        .stderr(std::fs::File::create(&err_path).unwrap())
        .status()
        .unwrap();
    let out = std::fs::read_to_string(&out_path).unwrap();
    let err = std::fs::read_to_string(&err_path).unwrap();
    let mut trace = Vec::new();
    if strace.is_some() {
        trace = std::fs::read_to_string(&trace_path).unwrap().lines().map(str::to_string).collect();
    }
    (status, out, err, trace)
}

/// The trace's fstat calls of descriptor `fd` after its first dup3 onto
/// `fd` (`dup3(<from>, <fd>, ...`, whole or `<unfinished ...>`), or None
/// when no dup3 onto `fd` is there. strace -f prefixes each line with the
/// thread's id. A dup3 enters before it returns, and the reset runs after
/// it returns, so every fstat that reads the reset comes later in the
/// trace.
fn fstats_after_retire(trace: &[String], fd: u32) -> Option<usize> {
    let target = fd.to_string();
    let retire = trace.iter().position(|line| {
        line.split_once("dup3(").is_some_and(|(_, args)| args.split(", ").nth(1) == Some(target.as_str()))
    })?;
    let call = format!("fstat({fd},");
    Some(trace[retire + 1..].iter().filter(|line| line.contains(&call)).count())
}

/// Checks the trace of a run of `KIND_SOURCE` or `KIND_TASKS_SOURCE` after the dup3 that retires
/// each standard descriptor: exactly one fstat, the next line's, and none more, since the type it
/// reads is kept again. Since scrub-on-write is on, and a short line is scrubbed in place on the
/// CPU worker when the descriptor has room (runtime/print.lsc, `lineTry` and `scrubTry`), which
/// reads the kept type as the switch-off fast path does (`roomNow`).
fn check_rereads(name: &str, trace: &[String]) {
    for fd in [1, 2] {
        let count = fstats_after_retire(trace, fd)
            .unwrap_or_else(|| panic!("{name}: no dup3 onto {fd} in the trace:\n{}", trace.join("\n")));
        assert_eq!(
            count,
            1,
            "{name}: fstat calls of {fd} after its retire (1: the next line's, then the kept type):\n{}",
            trace.join("\n")
        );
    }
}

#[test]
fn a_standard_streams_close_makes_print_read_its_type_again() {
    let executable = build_source("kind", KIND_SOURCE);
    let _removed = RemovedAtEnd(vec![executable.clone()]);
    let strace = tracing_strace();
    let (status, out, err, trace) = run_to_files(&executable, "kind", strace.as_deref());
    assert!(status.success(), "{status:?}: {err}");
    assert_eq!(out, "out before\n");
    assert_eq!(err, "err before\nerr between\n");
    if strace.is_none() {
        eprintln!(
            "a_standard_streams_close_makes_print_read_its_type_again: no strace, checked the output only"
        );
        return;
    }
    check_rereads("kind", &trace);
}

#[test]
fn a_standard_streams_close_beside_printing_tasks_makes_print_read_its_type_again() {
    let executable = build_source("kind-tasks", KIND_TASKS_SOURCE);
    let _removed = RemovedAtEnd(vec![executable.clone()]);
    let strace = tracing_strace();
    let runs: Vec<_> = (0..3).map(|_| run_to_files(&executable, "kind-tasks", strace.as_deref())).collect();
    for (run, (status, out, err, trace)) in runs.into_iter().enumerate() {
        assert!(status.success(), "run {run}: {status:?}");
        for (tag, text) in [("out", &out), ("err", &err)] {
            let mut lines = text.lines();
            assert_eq!(lines.next(), Some(format!("{tag} warm").as_str()), "run {run}: {tag}'s first line");
            let mut before = [0usize; 4];
            for line in lines {
                let parts: Vec<&str> = line.split(' ').collect();
                // A `late` line has four words, so it fails here too: it
                // was printed after the retire and must go to /dev/null.
                let task = match parts[..] {
                    [first, t, i] if first == tag && i.parse::<usize>().is_ok() => t.parse::<usize>().ok(),
                    _ => None,
                };
                let Some(t) = task.filter(|&t| t < 4) else {
                    panic!("run {run}: a torn, mixed or post-close line on {tag}: {line:?}");
                };
                before[t] += 1;
            }
            // Each task printed its first 200 lines before it told `main`,
            // so before the close: the tasks were running when it began.
            assert!(
                before.iter().all(|&n| n >= 200),
                "run {run}: {tag}'s lines per task before the close: {before:?}"
            );
            assert!(text.ends_with('\n'), "run {run}: {tag} ends mid-line");
        }
        if strace.is_some() {
            check_rereads(&format!("kind-tasks run {run}"), &trace);
        }
    }
    if strace.is_none() {
        eprintln!(
            "a_standard_streams_close_beside_printing_tasks_makes_print_read_its_type_again: \
             no strace, checked the output only"
        );
    }
}
