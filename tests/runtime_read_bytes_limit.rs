//! `fs.readBytes` at the edges of the largest `Bytes`.
//!
//! runtime/io.lsc's `readAll` takes a first buffer from the file's
//! st_size (`readAllFirst`), doubles it while a growing file fills it, no
//! further than the largest `Bytes` (`readAllGrown`), and once a buffer of
//! the largest `Bytes` is full reads one byte more (`spare`): none is the
//! end, and one is a file past the limit, a `TooLargeError` (`over`), whose
//! buffer is released and whose descriptor is closed. The real limit,
//! 2147483647 bytes, takes 2 GiB to reach by growing, so the test builds
//! its program with an lsc2 home whose runtime/io.lsc is a copy with a
//! limit of `LIMIT` bytes (`patched_io`), as
//! tests/runtime_worker_close_guard.rs builds its own. The copy also
//! refuses any buffer of `readAll`'s past the limit, as an allocation that
//! fails (`limitedAlloc`): a buffer past the largest `Bytes` is the bug
//! the limit is there to stop, and the copy makes it show.
//!
//! The program reads, in order, the files its `names` file lists:
//!
//! 1. `exact`, a regular file of exactly `LIMIT` bytes: one buffer of
//!    `LIMIT` with no spare byte, and the end at the one-byte probe;
//! 2. `capped-fifo`, a FIFO of `LIMIT - 1000` bytes, whose st_size is 0:
//!    4096, then 8192, then the cap, `LIMIT`, and the end before it fills;
//! 3. `full-fifo`, a FIFO of exactly `LIMIT` bytes: the same growth, then
//!    the end at the probe;
//! 4. `over-size`, a regular file of `LIMIT + 1` bytes: refused by its
//!    st_size, before any buffer;
//! 5. `over-fifo`, a FIFO of `LIMIT + 1` bytes: grown to the cap, then
//!    refused by the probe's byte.
//!
//! Each read's bytes are written to `<name>.out`, which must be the file's
//! bytes, and the process's descriptors after the reads must be the ones
//! before, each snapshot one that was read whole (`descriptors_kept`).
//! Under --checked-heap, successful reads leave the same live-block count
//! as the run with no listed files; the growth refusal leaves the same
//! count as the st_size refusal. FIFO writers never block
//! (`feed_fifo`), so a program that fails early can't hang the test.
#![cfg(target_os = "linux")]

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

#[path = "support/no_cores.rs"]
mod no_cores;

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use no_cores::{CORE_PATTERN, no_cores};
use shared_lsc2::cpu_limit;

/// The largest `Bytes` in the test's copy of runtime/io.lsc. The
/// 10,000-byte limit makes a FIFO buffer grow from 4,096 to 8,192 bytes,
/// then to the capped 10,000 bytes.
const LIMIT: usize = 10_000;

const PROGRAM: &str = r#"// fs.readBytes at the edges of the largest Bytes, in a build whose
// runtime/io.lsc has a smaller one (tests/runtime_read_bytes_limit.rs).
// Reads each file that `names` lists, one a line, writes what it read to
// `<name>.out`, then prints the process's descriptors before and after
// the reads, for the test to compare.

fn kindOf(e: IoError) -> str:
  if e:
    | is TooLargeError: "tooLarge"
    | else: "other"

// The descriptors open now, one `<number>=<target>` each, or the IoError
// that kept them from being read. Exclude the temporary descriptor used
// to inspect /proc/self/fd from the snapshot: when its link is read it
// points at that folder, or is closed already (a NotFoundError). After
// that one exclusion, any IoError fails the snapshot and every
// successfully read target stays in it.
fn descriptors[fs.read]() -> str | IoError:
  names <= fs.list("/proc/self/fd")
  if names is IoError: return names
  mut out: List<str> = []
  let listing = false
  for name in names:
    led <= fs.readLink("/proc/self/fd/" + name)
    if led is NotFoundError and not listing:
      now listing = true
    else:
      if led is IoError: return led
      if led.endsWith("/fd") and not listing:
        now listing = true
      else:
        now out.push(name + "=" + led)
  out.join(" ")

fn readOne[fs](name: str) -> str:
  got <= fs.readBytes(name)
  if got is IoError: return name + " " + kindOf(got) + ": " + got.message
  wrote <= fs.writeBytes(name + ".out", got)
  if wrote is IoError: return name + " unwritten: " + wrote.message
  name + " read " + got.length().text()

fn main[fs, log]() -> null | IoError:
  listed <= fs.readTextStrict("names")
  if listed is IoError: return listed
  // A first listing makes whatever descriptors the runtime keeps.
  _ <= descriptors()
  before <= descriptors()
  if before is IoError: return before
  for name in listed.split("\n"):
    if name != "":
      line <= readOne(name)
      _ <= log.out(line)
  after <= descriptors()
  if after is IoError: return after
  _ <= log.out(f'before ${before}')
  _ <= log.out(f'after ${after}')
  null
"#;

/// The test's `bytesMax` and the allocation `readAll` takes its buffers
/// with in the copy.
const SMALL_MAX: &str = "fn bytesMax() -> int:
  10000

// The test's check on readAll's buffers: one past the largest Bytes is
// refused, as an allocation that fails (tests/runtime_read_bytes_limit.rs).
fn limitedAlloc(size: uint64, zero: Addr) -> Addr:
  if size > bytesMax().to(uint64, wrap): return rt.null()
  rt.tryAlloc(size, zero)
";

/// The refusal’s message is io text 71, which names the real limit.
const REFUSED: &str = "tooLarge: the file is larger than 2147483647 bytes, the largest Bytes";

/// runtime/io.lsc with `SMALL_MAX` for its `bytesMax`, and `readAll`'s two
/// allocations through `limitedAlloc`. Each substitution fails the test
/// if the source no longer has exactly what it replaces.
fn patched_io(text: &str) -> String {
    let max = "fn bytesMax() -> int:\n  2147483647\n";
    assert_eq!(text.matches(max).count(), 1, "io.lsc has no single bytesMax of 2147483647");
    let mut text = text.replacen(max, SMALL_MAX, 1);
    let start = text.find("\nfn readAll(out: Addr, fd: int32):\n").expect("io.lsc has no readAll");
    let end = start + text[start..].find("\n@export(").expect("io.lsc's readAll has no end");
    let body = &text[start..end];
    assert_eq!(body.matches("rt.tryAlloc(").count(), 2, "readAll takes other than two buffers:\n{body}");
    let limited = body.replace("rt.tryAlloc(", "limitedAlloc(");
    text.replace_range(start..end, &limited);
    text
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("runtime-read-bytes-limit")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// lsc2 at `bin/lsc2` in a home under `directory` (`runtime_home`,
/// tests/support/patched_runtime.rs) whose runtime/ is a copy of this
/// checkout's, with io.lsc patched (`patched_io`).
fn compiler(directory: &Path) -> PathBuf {
    patched_runtime::runtime_home(&directory.join("home"), |runtime| {
        let io = runtime.join("io.lsc");
        let text = std::fs::read_to_string(&io).unwrap();
        std::fs::write(&io, patched_io(&text)).unwrap();
    })
}

/// The program built with `flags` into `directory/main`, scheduled, as
/// tests/compiler_lsc2_checked_heap.rs builds its programs.
fn built(directory: &Path, flags: &[&str]) -> PathBuf {
    let compiler = compiler(directory);
    let source = directory.join("main.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let program = directory.join("main");
    let mut build = Command::new(&compiler);
    build
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .arg("--scheduled")
        .args(flags)
        .arg(&source)
        .arg("-o")
        .arg(&program);
    let made = cpu_limit::run(&mut build, Duration::from_secs(600)).unwrap();
    assert!(made.status.success(), "build {flags:?}: {}", String::from_utf8_lossy(&made.stderr));
    program
}

/// Byte `at` of every file the test reads.
fn content(length: usize) -> Vec<u8> {
    (0..length).map(|at| (at.wrapping_mul(7).wrapping_add(3) % 256) as u8).collect()
}

/// The files, each with its length and whether it is a FIFO.
const FILES: [(&str, usize, bool); 5] = [
    ("exact", LIMIT, false),
    ("capped-fifo", LIMIT - 1000, true),
    ("full-fifo", LIMIT, true),
    ("over-size", LIMIT + 1, false),
    ("over-fifo", LIMIT + 1, true),
];

/// The regular files and the FIFOs of `FILES` in `directory`.
fn make_files(directory: &Path) {
    for (name, length, fifo) in FILES {
        let path = directory.join(name);
        if fifo {
            let made = Command::new("mkfifo").arg(&path).status().unwrap();
            assert!(made.success(), "mkfifo {name}");
        } else {
            std::fs::write(&path, content(length)).unwrap();
        }
    }
}

/// O_NONBLOCK on Linux x86_64 and arm64.
const O_NONBLOCK: i32 = 0o4000;
/// ENXIO: a nonblocking write-only open of a FIFO that no reader has open.
const ENXIO: i32 = 6;
/// The default CPU-time limit for run and the harness tests; the
/// fault-past-limit test supplies 100 ms.
const RUN_LIMIT: Duration = Duration::from_secs(60);
/// An independent 90-second wall-clock deadline for FIFO writers; it can
/// expire before the child's load-adjusted wall-clock backstop.
const WRITER_DEADLINE: Duration = Duration::from_secs(90);

/// What a run's FIFO writers share: `stop`, which the run sets once its
/// child has ended; `running`, how many writers have not returned yet;
/// and `blocked`, how many times a writer found its pipe full.
#[derive(Default)]
struct Feeding {
    stop: AtomicBool,
    running: AtomicUsize,
    blocked: AtomicUsize,
}

/// `bytes` written to the FIFO at `path` without ever blocking: opened
/// write-only and nonblocking, which fails (ENXIO) until a reader has the
/// FIFO open, then written as fast as the pipe takes them, counting each
/// full pipe in `feeding.blocked`. It stops once `feeding.stop` is set,
/// the reader goes (EPIPE) or `deadline` passes, so a child that never
/// opens the FIFO, or holds it open unread with the pipe full, holds no
/// writer up. Returns how many bytes went.
fn feed_fifo(path: &Path, bytes: &[u8], feeding: &Feeding, deadline: Instant) -> usize {
    let over = || feeding.stop.load(Ordering::SeqCst) || Instant::now() >= deadline;
    let mut file = loop {
        match std::fs::OpenOptions::new().write(true).custom_flags(O_NONBLOCK).open(path) {
            Ok(file) => break file,
            Err(error) if error.raw_os_error() == Some(ENXIO) => {}
            Err(_) => return 0,
        }
        if over() {
            return 0;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    let mut at = 0;
    while at < bytes.len() {
        match file.write(&bytes[at..]) {
            Ok(0) => break,
            Ok(wrote) => at += wrote,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                feeding.blocked.fetch_add(1, Ordering::SeqCst);
                if over() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(_) => break,
        }
    }
    at
}

/// A thread running `feed_fifo`, counted in `feeding.running` from before
/// it starts until `feed_fifo` returns.
fn spawn_feeder(
    path: PathBuf,
    bytes: Vec<u8>,
    feeding: &Arc<Feeding>,
    deadline: Instant,
) -> std::thread::JoinHandle<usize> {
    feeding.running.fetch_add(1, Ordering::SeqCst);
    let feeding = Arc::clone(feeding);
    std::thread::spawn(move || {
        let wrote = feed_fifo(&path, &bytes, &feeding, deadline);
        feeding.running.fetch_sub(1, Ordering::SeqCst);
        wrote
    })
}

/// `program` to run in `directory`, as `run` runs the test's program.
fn child(program: &Path, directory: &Path) -> Command {
    let mut command = Command::new(program);
    command.current_dir(directory).env("TMPDIR", "/tmp").stdin(Stdio::null());
    command
}

/// `command` run, with a CPU-time limit of `limit`, on `names` in
/// `directory`, with a writer for each FIFO among them (`spawn_feeder`).
/// All FIFO writers are joined before the run is reported; every child
/// fault preserves cpu_limit::FAULT_MARKER, including a fault whose CPU
/// usage exceeded `limit`. The child runs under
/// `cpu_limit::run_keeping_faults`, whose CPU-limit error leads with a
/// fault's `cpu_limit::fault_line`; then `feeding.stop` is set and every
/// writer joined; only then is the run's error, or a fault's line with
/// the child's output, returned. A fault's line starts the error.
fn run_feeding(
    mut command: Command,
    directory: &Path,
    names: &[&str],
    feeding: &Arc<Feeding>,
    limit: Duration,
) -> Result<Output, String> {
    let listed: String = names.iter().map(|name| format!("{}\n", directory.join(name).display())).collect();
    std::fs::write(directory.join("names"), listed).unwrap();
    let deadline = Instant::now() + WRITER_DEADLINE;
    let mut writers = Vec::new();
    for (name, length, fifo) in FILES {
        if fifo && names.contains(&name) {
            writers.push(spawn_feeder(directory.join(name), content(length), feeding, deadline));
        }
    }
    let ran = cpu_limit::run_keeping_faults(&mut command, limit);
    feeding.stop.store(true, Ordering::SeqCst);
    for writer in writers {
        writer.join().expect("a FIFO writer panicked");
    }
    let program = command.get_program().to_owned();
    let ran = ran.map_err(|error| format!("{error}\n--- run of {}", program.to_string_lossy()))?;
    if let Some(line) = cpu_limit::fault_line(&program, &ran.status) {
        return Err(format!(
            "{line}\n--- stdout\n{}\n--- stderr\n{}",
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        ));
    }
    Ok(ran)
}

/// `run_feeding` with writers of its own; a run error or a child fault
/// fails the test. All FIFO writers are joined before the run is
/// reported; every child fault preserves cpu_limit::FAULT_MARKER,
/// including a fault whose CPU usage exceeded RUN_LIMIT.
fn run(program: &Path, directory: &Path, names: &[&str]) -> Output {
    run_feeding(child(program, directory), directory, names, &Arc::new(Feeding::default()), RUN_LIMIT)
        .unwrap_or_else(|why| panic!("{why}"))
}

/// The shell script `body` at `directory/name`, to run as a child that
/// dies by SIGSEGV on purpose, with nothing for a core to leak
/// (`no_cores::guard`). The script permits its deliberate signal only
/// after verifying both core limits are 1, or both are 0 and a successful
/// core_pattern read identifies a file pattern; otherwise it exits 3. The
/// script starts with `no_cores(CORE_PATTERN)`, which this puts before
/// `body`, so no caller can leave it out.
/// `/bin/sh` reads the script rather than the kernel executing it: a test
/// thread that forks while this one still holds the script open for
/// writing would make exec of the script fail with ETXTBSY.
fn crash_child(directory: &Path, name: &str, body: &str) -> Command {
    let script = directory.join(name);
    std::fs::write(&script, format!("{}{body}", no_cores(CORE_PATTERN))).unwrap();
    let mut command = Command::new("/bin/sh");
    command.arg(&script);
    no_cores::guard(&mut command);
    command.current_dir(directory).stdin(Stdio::null());
    command
}

/// The process's descriptors after the reads are the ones before: the
/// program's `before` and `after` lines are both there, each a snapshot
/// that was read (stdin, stdout and stderr in it at least), and equal.
fn descriptors_kept(out: &[String]) -> Result<(), String> {
    let snapshot = |label: &str| -> Result<String, String> {
        let prefix = format!("{label} ");
        let line = out.iter().find(|line| line.starts_with(&prefix)).ok_or(format!("no {label} snapshot"))?;
        let taken = line[prefix.len()..].to_string();
        let numbers: Vec<&str> =
            taken.split(' ').filter_map(|entry| entry.split_once('=').map(|(fd, _)| fd)).collect();
        for fd in ["0", "1", "2"] {
            if !numbers.contains(&fd) {
                return Err(format!("the {label} snapshot has no descriptor {fd}: {taken:?}"));
            }
        }
        Ok(taken)
    };
    let before = snapshot("before")?;
    let after = snapshot("after")?;
    if before != after {
        return Err(format!("descriptors differ:\nbefore {before}\nafter {after}"));
    }
    Ok(())
}

/// The program's lines, with the directory taken off each name.
fn lines(directory: &Path, output: &Output) -> Vec<String> {
    let prefix = format!("{}/", directory.display());
    String::from_utf8_lossy(&output.stdout).lines().map(|line| line.replace(&prefix, "")).collect()
}

/// `name`'s `.out` file, which the program wrote from what it read, is the
/// file's bytes.
fn assert_read_whole(directory: &Path, name: &str, length: usize) {
    let out = std::fs::read(directory.join(format!("{name}.out"))).unwrap_or_default();
    assert_eq!(out.len(), length, "{name}.out");
    assert!(out == content(length), "{name}.out differs from {name}'s bytes");
}

/// The count of `heap: <n> blocks live`, a checked build's last line on
/// stderr.
fn live(output: &Output) -> i64 {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let last = stderr.lines().last().unwrap_or("");
    last.strip_prefix("heap: ")
        .and_then(|tail| tail.strip_suffix(" blocks live"))
        .and_then(|count| count.parse().ok())
        .unwrap_or_else(|| panic!("no leak check's line:\n{stderr}"))
}

#[test]
fn read_bytes_reads_to_the_limit_and_refuses_one_byte_past_it() {
    let directory = scratch("plain");
    let program = built(&directory, &[]);
    make_files(&directory);
    let names: Vec<&str> = FILES.iter().map(|(name, _, _)| *name).collect();
    let ran = run(&program, &directory, &names);
    let out = lines(&directory, &ran);
    let all = out.join("\n");
    assert!(ran.status.success(), "{all}\n{}", String::from_utf8_lossy(&ran.stderr));
    let expected = [
        format!("exact read {LIMIT}"),
        format!("capped-fifo read {}", LIMIT - 1000),
        format!("full-fifo read {LIMIT}"),
        format!("over-size {REFUSED}"),
        format!("over-fifo {REFUSED}"),
    ];
    assert_eq!(out.get(..expected.len()), Some(&expected[..]), "{all}");
    descriptors_kept(&out).unwrap_or_else(|why| panic!("{why}\n{all}"));
    assert_read_whole(&directory, "exact", LIMIT);
    assert_read_whole(&directory, "capped-fifo", LIMIT - 1000);
    assert_read_whole(&directory, "full-fifo", LIMIT);
    for name in ["over-size", "over-fifo"] {
        assert!(!directory.join(format!("{name}.out")).exists(), "{name} was read: {all}");
    }
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn read_bytes_refusals_leave_no_buffer_live_under_checked_heap() {
    let directory = scratch("checked");
    let program = built(&directory, &["--checked-heap"]);
    make_files(&directory);
    // A run with no listed files measures the rest of the program’s
    // live-block baseline; this comparison does not identify which
    // allocations remain.
    let none = run(&program, &directory, &[]);
    let read = run(&program, &directory, &["exact", "capped-fifo", "full-fifo"]);
    let by_size = run(&program, &directory, &["over-size"]);
    let by_growth = run(&program, &directory, &["over-fifo"]);
    for (what, ran, first) in [
        ("read", &read, format!("exact read {LIMIT}")),
        ("by size", &by_size, format!("over-size {REFUSED}")),
        ("by growth", &by_growth, format!("over-fifo {REFUSED}")),
    ] {
        let out = lines(&directory, ran);
        let all = format!("{}\n{}", out.join("\n"), String::from_utf8_lossy(&ran.stderr));
        assert!(ran.status.success(), "{what}: {all}");
        assert_eq!(out.first(), Some(&first), "{what}: {all}");
        descriptors_kept(&out).unwrap_or_else(|why| panic!("{what}: {why}\n{all}"));
    }
    assert!(none.status.success(), "no reads: {}", String::from_utf8_lossy(&none.stderr));
    assert_eq!(live(&read), live(&none), "successful reads left blocks live");
    // A refusal by st_size takes no readAll buffer; growth takes and
    // releases one. Their live-block counts must match, including the
    // common baseline and any retained IoError payloads.
    assert_eq!(live(&by_growth), live(&by_size), "the grown buffer of a refused read stays live");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn descriptor_check_refuses_a_snapshot_it_cannot_trust() {
    let lines = |text: &str| -> Vec<String> { text.lines().map(str::to_string).collect() };
    let good = "0=/dev/null 1=pipe:[1] 2=pipe:[2]";
    assert_eq!(descriptors_kept(&lines(&format!("before {good}\nafter {good}"))), Ok(()));
    for (what, text) in [
        ("no snapshots", String::new()),
        ("no after", format!("before {good}")),
        ("two empty snapshots", "before \nafter ".to_string()),
        ("two failed listings", "before unlisted\nafter unlisted".to_string()),
        ("a descriptor left open", format!("before {good}\nafter {good} 3=/tmp/x")),
    ] {
        assert!(descriptors_kept(&lines(&text)).is_err(), "{what} passed");
    }
}

#[test]
fn fifo_writers_stop_when_the_child_never_opens_their_fifo() {
    let directory = scratch("never-opened");
    make_files(&directory);
    let feeding = Arc::new(Feeding::default());
    let started = Instant::now();
    let names = ["capped-fifo", "full-fifo", "over-fifo"];
    let ran = run_feeding(child(Path::new("/bin/true"), &directory), &directory, &names, &feeding, RUN_LIMIT);
    assert!(ran.is_ok_and(|ran| ran.status.success()), "/bin/true failed");
    assert_eq!(feeding.running.load(Ordering::SeqCst), 0, "a writer outlived the run");
    let took = started.elapsed();
    assert!(took < WRITER_DEADLINE, "the writers waited out their deadline: {took:?}");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_writer_of_a_full_fifo_stops_when_told_while_its_reader_stays_open() {
    let directory = scratch("full-pipe");
    let path = directory.join("full");
    assert!(Command::new("mkfifo").arg(&path).status().unwrap().success(), "mkfifo");
    // The reader holds the FIFO open without reading; the test writes a
    // 4 MiB payload and waits for an observed WouldBlock before stopping
    // the writer.
    let reader = std::fs::OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(&path).unwrap();
    let payload = vec![7u8; 4 << 20];
    let feeding = Arc::new(Feeding::default());
    let writer = spawn_feeder(path, payload.clone(), &feeding, Instant::now() + WRITER_DEADLINE);
    let waited = Instant::now();
    while feeding.blocked.load(Ordering::SeqCst) == 0 {
        assert!(waited.elapsed() < Duration::from_secs(30), "the writer never found the pipe full");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(feeding.running.load(Ordering::SeqCst), 1, "the writer ended before it was told to stop");
    let stopped = Instant::now();
    feeding.stop.store(true, Ordering::SeqCst);
    let wrote = writer.join().expect("the writer panicked");
    assert!(stopped.elapsed() < Duration::from_secs(10), "the writer took {:?} to stop", stopped.elapsed());
    assert!(wrote > 0 && wrote < payload.len(), "wrote {wrote} of {}", payload.len());
    assert_eq!(feeding.running.load(Ordering::SeqCst), 0);
    drop(reader);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn fifo_writers_are_stopped_and_joined_before_a_child_fault_is_reported() {
    let directory = scratch("fault");
    make_files(&directory);
    // A child that opens one FIFO, leaves the others unopened, and dies by
    // SIGSEGV.
    let faults = crash_child(&directory, "faults.sh", "exec 3<capped-fifo\nkill -SEGV $$\n");
    let feeding = Arc::new(Feeding::default());
    let ran =
        run_feeding(faults, &directory, &["capped-fifo", "full-fifo", "over-fifo"], &feeding, RUN_LIMIT);
    // Checked before anything else: the writers were done when the fault
    // came back.
    assert_eq!(feeding.running.load(Ordering::SeqCst), 0, "a writer outlived the faulting run");
    let why = match ran {
        Ok(ran) => panic!("the fault was not reported: {}", String::from_utf8_lossy(&ran.stderr)),
        Err(why) => why,
    };
    assert!(why.starts_with(cpu_limit::FAULT_MARKER), "the report does not start with the fault: {why}");
    assert!(why.contains("SIGSEGV"), "the fault's report names no SIGSEGV: {why}");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_fault_after_the_cpu_limit_keeps_its_marker_and_the_writers_are_joined() {
    let directory = scratch("fault-past-limit");
    make_files(&directory);
    // A child that opens one FIFO, spins until it has taken 300 ms of CPU,
    // past the 100 ms limit it runs under and short of the kernel's 1 s
    // RLIMIT_CPU, then dies by SIGSEGV. Fields 14 and 15 of
    // /proc/<pid>/stat are its user and system time, in clock ticks of
    // 1/100 s; `read` is a builtin, so the shell itself takes the time.
    let body = "exec 3<capped-fifo\nwhile :; do\n  read -r stat < /proc/$$/stat\n  set -- $stat\n  [ $(( ${14} + ${15} )) -ge 30 ] && break\ndone\nkill -SEGV $$\n";
    let faults = crash_child(&directory, "spins-then-faults.sh", body);
    let feeding = Arc::new(Feeding::default());
    let names = ["capped-fifo", "full-fifo", "over-fifo"];
    let ran = run_feeding(faults, &directory, &names, &feeding, Duration::from_millis(100));
    assert_eq!(feeding.running.load(Ordering::SeqCst), 0, "a writer outlived the faulting run");
    let why = match ran {
        Ok(ran) => panic!("the fault was not reported: {}", String::from_utf8_lossy(&ran.stderr)),
        Err(why) => why,
    };
    assert!(why.starts_with(cpu_limit::FAULT_MARKER), "the report does not start with the fault: {why}");
    assert!(why.contains("SIGSEGV"), "the fault's report names no SIGSEGV: {why}");
    assert!(why.contains(" of CPU time, over "), "the child did not pass its CPU limit: {why}");
    assert!(!cpu_limit::ran_out_of_time(&Err(why.clone())), "the fault counts as a time-out: {why}");
    let _ = std::fs::remove_dir_all(&directory);
}

/// The guard of `no_cores` alone, with no signal after it: a shell with
/// core limits of 0, soft and hard, passes it only when its pattern file
/// is read and names a file, also at a path with an apostrophe in it. A
/// pattern that can't be read, an empty file, a blank line read as an
/// empty pattern, and a piped one each stop it with exit status 3.
#[test]
fn the_core_guard_refuses_an_unread_empty_or_piped_pattern() {
    let directory = scratch("core-guard");
    let guarded = |pattern: &Path| -> Output {
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg(format!("{}echo passed\n", no_cores(&pattern.to_string_lossy())))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .stdin(Stdio::null());
        no_cores::zero_limits(&mut command);
        cpu_limit::run(&mut command, RUN_LIMIT).unwrap()
    };
    let write = |name: &str, text: &str| -> PathBuf {
        let path = directory.join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    // A file pattern, also at a path with an apostrophe in it, which the
    // guard quotes.
    for (what, file) in
        [("a file pattern", write("file", "core\n")), ("a quoted path", write("it's", "core\n"))]
    {
        let passed = guarded(&file);
        assert!(passed.status.success(), "{what}: {}", String::from_utf8_lossy(&passed.stderr));
        assert_eq!(String::from_utf8_lossy(&passed.stdout), "passed\n", "{what}");
    }
    // The empty file's read fails; the blank line's succeeds with an empty
    // pattern, which the guard's `case` refuses.
    for (what, pattern) in [
        ("an unread pattern", directory.join("no-such-pattern")),
        ("an empty pattern", write("empty", "")),
        ("a blank pattern", write("blank", "\n")),
        ("a piped pattern", write("piped", "|/usr/lib/systemd/systemd-coredump %P %u %g %s %t %c %h\n")),
    ] {
        let refused = guarded(&pattern);
        assert_eq!(refused.status.code(), Some(3), "{what}: {}", String::from_utf8_lossy(&refused.stderr));
        assert!(refused.stdout.is_empty(), "{what} passed the guard");
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// What `crash_child` gives its script, with no signal after it: the
/// environment the shell was started with is PATH alone, its core limits
/// are 1 and 1 or 0 and 0, and the guard it starts with lets it through.
/// `/proc/$$/environ` is what the exec passed,
/// whatever the shell exports itself. The script compares both itself and
/// prints only a fixed verdict line for each, so no value of an inherited
/// variable can reach a test's output or CI's log, even when isolation
/// fails. A variable added past the guard, with a value
/// that is never printed, must make the environment check fail.
#[test]
fn a_crash_child_gets_only_path_and_no_cores() {
    const SCRIPT: &str = "if [ \"$(tr '\\000' '\\n' < /proc/$$/environ)\" = 'PATH=/usr/bin:/bin' ]; then
  echo 'environment: PATH only'
else
  echo 'environment: more than PATH'
fi
if grep -Eq '^Max core file size +(1 +1|0 +0) +bytes' /proc/$$/limits; then
  echo 'cores: off'
else
  echo 'cores: on'
fi
";
    let directory = scratch("crash-child-guard");
    let verdicts = |extra: bool| -> String {
        let mut shows = crash_child(&directory, if extra { "shows-extra.sh" } else { "shows.sh" }, SCRIPT);
        if extra {
            shows.env("LSC_SYNTHETIC_EXTRA", "1");
        }
        let shown = cpu_limit::run(&mut shows, RUN_LIMIT).unwrap();
        // The script prints nothing but fixed lines, and its guard's
        // refusal is a fixed line too.
        assert!(shown.status.success(), "the guard refused: {}", String::from_utf8_lossy(&shown.stderr));
        String::from_utf8_lossy(&shown.stdout).into_owned()
    };
    assert_eq!(verdicts(false), "environment: PATH only\ncores: off\n");
    assert_eq!(verdicts(true), "environment: more than PATH\ncores: off\n");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn fifo_writers_are_joined_when_the_child_cannot_start() {
    let directory = scratch("no-start");
    make_files(&directory);
    let feeding = Arc::new(Feeding::default());
    let missing = directory.join("no-such-program");
    let names = ["capped-fifo", "full-fifo", "over-fifo"];
    let started = Instant::now();
    let ran = run_feeding(child(&missing, &directory), &directory, &names, &feeding, RUN_LIMIT);
    assert_eq!(feeding.running.load(Ordering::SeqCst), 0, "a writer outlived the failed spawn");
    let why = ran.expect_err("a missing program ran");
    assert!(why.contains("no-such-program"), "the error names no program: {why}");
    let took = started.elapsed();
    assert!(took < WRITER_DEADLINE, "the writers waited out their deadline: {took:?}");
    let _ = std::fs::remove_dir_all(&directory);
}
