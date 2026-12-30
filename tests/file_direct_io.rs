//! Small reads of a `FileHandle` run direct on the task's worker with
//! RWF_NOWAIT, and take the I/O thread where that would wait
//! (runtime/files.lsc, `readChunk`). Linux only: macOS keeps the
//! hand-off. Small writes (a plain pwrite, no RWF_NOWAIT), fstat and locks
//! that never wait run on the worker too (`writeChunk`, `statusOn`,
//! `setLock`, `flockOn`).
//!
//! - Warm reads go direct: strace shows `preadv2` with RWF_NOWAIT and no
//!   `pread64`.
//! - A cold read (the file's pages dropped with `dd iflag=nocache`) gets
//!   EAGAIN direct, then reads on the I/O thread, with the same bytes.
//! - `LSC_IO_DIRECT=off` keeps every call on the I/O thread.
//! - A small write is a plain `pwrite64` on the worker
//!   (`LSC_IO_DIRECT_WRITE=off` keeps it on an I/O thread), with the same
//!   bytes; the reads on that handle still go direct. `LSC_IO_DIRECT_LOG=1`
//!   writes one line at exit.
//! - A task reading in a loop still lets the other tasks on its worker
//!   run, though a direct read no longer hands the task off: the program
//!   yields before each waited call that does I/O (compiler/lsc's
//!   lower_tasks.lsc, `lowerIoWait`), and a probe gives way after the call
//!   where another task waits (runtime/files.lsc, `readChunk`'s
//!   `taskYield`); a plain read keeps only the yield before it. Measured on
//!   the worker-call path this replaced, with one
//!   worker, two tasks playing ping-pong beside 200,000 direct reads made
//!   1,600,005 rounds; 800,005 with lsc's yield taken out (a mutant
//!   build); and 9 with both taken out, where only the preemption tick lets
//!   them run (a PR build host, Nov 26).
//!   The test asks for 20,000.
//!
//! - `lock`, `unlock` (F_SETLK), `flock` and `unflock` (LOCK_NB), and `size`,
//!   `info` and `linked` (fstat) run on the worker.
//!
//! The strace checks run where strace is on PATH and are skipped, with a
//! line saying so, where it isn't; the bytes and the ticker are checked
//! everywhere.

#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/seccomp_filter.rs"]
#[allow(dead_code)]
mod seccomp_filter;

#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

const PROGRAM: &str = r#"fn sumOf(b: Bytes) -> int:
  let sum = 0
  for x in b:
    now sum = sum.add(int(x), saturate)
  sum

fn reads[fs](path: str, n: int) -> int | IoError:
  h <= fs.open(path, write: false, create: false, noFollow: false)
  if h is IoError: return h
  let sum = 0
  let i = 0
  while i < n:
    r <= h.readAt(0, 136)
    if r is IoError: return r
    now sum = sumOf(r)
    now i = i.add(1, saturate)
  sum

fn writes[fs](path: str, n: int) -> int | IoError:
  h <= fs.open(path, write: true, create: false, noFollow: false)
  if h is IoError: return h
  mut data = Bytes.withCapacity(136)
  let k = 0
  while k < 136:
    now data.push(uint8(k))
    now k = k + 1
  let i = 0
  while i < n:
    w <= h.writeAt(0, data)
    if w is IoError: return w
    now i = i.add(1, saturate)
  r <= h.readAt(0, 136)
  if r is IoError: return r
  sumOf(r)

fn locks[fs](path: str, n: int) -> int | IoError:
  h <= fs.open(path, write: true, create: false, noFollow: false)
  if h is IoError: return h
  let i = 0
  let size = 0
  while i < n:
    l <= h.lock(0, 1, shared: false)
    if l is IoError: return l
    s <= h.size()
    if s is IoError: return s
    now size = s
    u <= h.unlock(0, 1)
    if u is IoError: return u
    f <= h.flock(shared: false)
    if f is IoError: return f
    g <= h.unflock()
    if g is IoError: return g
    info <= h.info()
    if info is IoError: return info
    linked <= h.linked()
    if linked is IoError: return linked
    now i = i.add(1, saturate)
  r <= h.readAt(0, 136)
  if r is IoError: return r
  size

// A read at the bottom of `level` calls, each one `deepRead` frame further
// down the task's stack (`readChunk` runs the direct read on the task's
// own stack).
fn deepRead[fs](h: FileHandle, level: int) -> int | IoError:
  if level <= 0:
    r <= h.readAt(0, 136)
    if r is IoError: return r
    return sumOf(r)
  below <= deepRead(h, level - 1)
  below

// How many of the reads at depths 0 to `n` - 1 did not give `want`.
fn deeps[fs](path: str, n: int, want: int) -> int | IoError:
  h <= fs.open(path, write: false, create: false, noFollow: false)
  if h is IoError: return h
  let bad = 0
  let d = 0
  while d < n:
    got <= deepRead(h, d)
    if got is IoError: return got
    if got != want: now bad = bad.add(1, saturate)
    now d = d.add(1, saturate)
  bad

// Reads of `h` until one is refused as closed, at most `most`: how many
// gave other bytes than `want`, or failed for another reason.
fn raceReads[fs](h: FileHandle, want: int, most: int) -> int:
  let bad = 0
  let i = 0
  while i < most:
    r <= h.readAt(0, 136)
    if r is IoError:
      if r.message != "the file handle is closed": now bad = bad.add(1, saturate)
      return bad
    if sumOf(r) != want: now bad = bad.add(1, saturate)
    now i = i.add(1, saturate)
  bad

// The sum of the first 136 bytes of `h`, or -1 where that read fails.
fn firstSumOf[fs](h: FileHandle) -> int:
  r <= h.readAt(0, 136)
  if r is IoError: return -1
  sumOf(r)

// `rounds` rounds of a close racing four tasks reading the same handle,
// quiet or `waited`: each read gives the file's bytes or "closed", and
// the descriptor numbers the close frees, taken at once by three opens of
// `other`, are never read through the closed handle nor closed again. The
// count of bad reads, and the open descriptors after the first round and
// after the last.
fn race[fs, task](path: str, other: str, rounds: int, waited: bool) -> str | IoError:
  let bad = 0
  let first = 0
  let last = 0
  let k = 0
  while k < rounds:
    h <= fs.open(path, write: false, create: false, noFollow: false)
    if h is IoError: return h
    want <= firstSumOf(h)
    t1 = task raceReads(h, want, 20000)
    t2 = task raceReads(h, want, 20000)
    t3 = task raceReads(h, want, 20000)
    t4 = task raceReads(h, want, 20000)
    // A few reads first, a different number each round, so the close
    // meets the tasks at different points of their reads.
    let j = 0
    while j < k % 16:
      again <= firstSumOf(h)
      if again != want: now bad = bad.add(1, saturate)
      now j = j.add(1, saturate)
    if waited:
      c <= now h.close()
      if c is IoError: now bad = bad.add(1, saturate)
    else:
      now h.close()
    o1 <= fs.open(other, write: false, create: false, noFollow: false)
    o2 <= fs.open(other, write: false, create: false, noFollow: false)
    o3 <= fs.open(other, write: false, create: false, noFollow: false)
    b1 <= t1
    b2 <= t2
    b3 <= t3
    b4 <= t4
    if o1 is IoError: return o1
    if o2 is IoError: return o2
    if o3 is IoError: return o3
    now bad = bad.add(b1, saturate).add(b2, saturate).add(b3, saturate).add(b4, saturate)
    otherWant = 136 * 255
    s1 <= firstSumOf(o1)
    s2 <= firstSumOf(o2)
    s3 <= firstSumOf(o3)
    if s1 != otherWant: now bad = bad.add(1, saturate)
    if s2 != otherWant: now bad = bad.add(1, saturate)
    if s3 != otherWant: now bad = bad.add(1, saturate)
    now o1.close()
    now o2.close()
    now o3.close()
    fds <= fs.list("/proc/self/fd")
    if fds is IoError: return fds
    if k == 0: now first = fds.length()
    now last = fds.length()
    now k = k.add(1, saturate)
  "bad " + bad.text() + " fds " + first.text() + " " + last.text()

// The SIGHUPs that arrive until `done` holds a value.
fn sigCount[signals, clock](done: Channel<int>) -> int:
  let n = 0
  while true:
    s <= signals.next(timeout_ms: 5)
    if s is null: return n
    if s is str: now n = n.add(1, saturate)
    stop <= done.receive(timeout_ms: 0)
    if stop is int: return n
  n

fn pinger(a: Channel<int>, b: Channel<int>) -> int:
  let n = 0
  while true:
    sent <= a.send(n)
    if sent is ChannelClosed: return n
    back <= b.receive()
    if back is null: return n
    now n = n.add(1, saturate)
  n

fn ponger(a: Channel<int>, b: Channel<int>):
  while v <:= a.receive():
    _ <= b.send(v)
  now b.close()

// The steps in `list` from index 2, in threes: a 4 KiB page of the file,
// how many times to read from its start with `readAt`, and how many bytes
// each read asks for; or, for a count of 0, the page dropped from the page
// cache (`dd iflag=nocache`). The bytes read.
fn script[fs, proc](path: str, list: List<str>) -> int | IoError:
  h <= fs.open(path, write: false, create: false, noFollow: false)
  if h is IoError: return h
  let total = 0
  let i = 2
  while i.add(2, saturate) < list.length():
    page = int.parse(list.get(i) ?: "0") catch 0
    count = int.parse(list.get(i.add(1, saturate)) ?: "0") catch 0
    asked = int.parse(list.get(i.add(2, saturate)) ?: "4096") catch 4096
    size = if asked >= 1 and asked <= 65536: asked else: 4096
    if count == 0:
      command = "dd if=\"$0\" of=/dev/null bs=4096 count=1 iflag=nocache status=none skip=" + page.text()
      out <= proc.output("/bin/sh", args: ["-c", command, path], timeout_ms: 30000)
      if out is IoError: return out
    let k = 0
    while k < count:
      r <= h.readAt(page.mul(4096, saturate), size)
      if r is IoError: return r
      now total = total.add(r.length(), saturate)
      now k = k.add(1, saturate)
    now i = i.add(3, saturate)
  total

fn main[fs, clock, task, log, args, signals, proc]() -> int in 0..255:
  list = args.list()
  mode = list.get(0) ?: ""
  path = list.get(1) ?: ""
  n = int.parse(list.get(2) ?: "1") catch 1
  if mode == "read":
    got <= reads(path, n)
    log(if got is IoError: "error " + got.message else: "sum " + got.text())
  elif mode == "write":
    got <= writes(path, n)
    log(if got is IoError: "error " + got.message else: "sum " + got.text())
  elif mode == "locks":
    got <= locks(path, n)
    log(if got is IoError: "error " + got.message else: "size " + got.text())
  elif mode == "script":
    got <= script(path, list)
    log(if got is IoError: "error " + got.message else: "bytes " + got.text())
  elif mode == "deep":
    // In a task whose first segment is 4 KiB, the least a task takes, so
    // the reads cross many segment ends.
    deep = task(stack: 4096) deeps(path, n, int.parse(list.get(3) ?: "0") catch 0)
    got <= deep
    log(if got is IoError: "error " + got.message else: "bad " + got.text())
  elif mode == "sigread":
    // The capture is on before "ready", so no SIGHUP the test sends after
    // it ends the process.
    _ <= signals.next(timeout_ms: 0)
    done = Channel<int>(capacity: 1)
    counter = task sigCount(done)
    log("ready")
    got <= reads(path, n)
    _ <= done.send(1)
    seen <= counter
    log((if got is IoError: "error " + got.message else: "sum " + got.text()) + " signals " + seen.text())
  elif mode == "tail":
    // Two reads of 4,096 bytes at `n`, a page's start in a file that ends
    // inside that page, on one handle: the first probes and maps the page,
    // so the second is a plain read. Each one's length and sum.
    h <= fs.open(path, write: false, create: false, noFollow: false)
    if h is IoError:
      log("error " + h.message)
      return 1
    r <= h.readAt(n, 4096)
    log(if r is IoError: "error " + r.message else: "length " + r.length().text() + " sum " + sumOf(r).text())
    again <= h.readAt(n, 4096)
    log(if again is IoError: "error " + again.message else: "length " + again.length().text() + " sum " + sumOf(again).text())
  elif mode == "race":
    got <= race(path, list.get(3) ?: "", n, (list.get(4) ?: "") == "waited")
    log(if got is IoError: "error " + got.message else: got)
  elif mode == "fairw":
    a = Channel<int>(capacity: 1)
    b = Channel<int>(capacity: 1)
    pings = task pinger(a, b)
    pongs = task ponger(a, b)
    writer = task writes(path, n)
    got <= writer
    now a.close()
    rounds <= pings
    <= pongs
    log((if got is IoError: "error " + got.message else: "sum " + got.text()) + " rounds " + rounds.text())
  else:
    a = Channel<int>(capacity: 1)
    b = Channel<int>(capacity: 1)
    pings = task pinger(a, b)
    pongs = task ponger(a, b)
    reader = task reads(path, n)
    got <= reader
    now a.close()
    rounds <= pings
    <= pongs
    log((if got is IoError: "error " + got.message else: "sum " + got.text()) + " rounds " + rounds.text())
  0
"#;

fn build(base: &Path) -> PathBuf {
    std::fs::create_dir_all(base).unwrap();
    let src = base.join("main.lsc");
    std::fs::write(&src, PROGRAM).unwrap();
    let exe = base.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    exe
}

fn strace_on_path() -> bool {
    Command::new("strace").arg("-V").output().map(|o| o.status.success()).unwrap_or(false)
}

/// `exe args` with `env`, under strace (`-f -e trace=...`) when `trace`;
/// its output, and the trace's text or "".
fn run(exe: &Path, args: &[&str], env: &[(&str, &str)], trace: Option<&Path>) -> (Output, String) {
    let mut cmd = match trace {
        Some(log) => {
            let mut c = Command::new("strace");
            c.args(["-f", "-qq", "-e", "trace=preadv2,pwritev2,pread64,pwrite64,clock_gettime", "-o"])
                .arg(log)
                .arg(exe);
            c
        }
        None => Command::new(exe),
    };
    cmd.args(args);
    cmd.env_remove("LSC_IO_DIRECT")
        .env_remove("LSC_IO_DIRECT_WRITE")
        .env_remove("LSC_IO_DIRECT_LOG")
        .env_remove("LSC_CPU_WORKERS");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let traced = trace.map(|log| std::fs::read_to_string(log).unwrap_or_default()).unwrap_or_default();
    (out, traced)
}

/// The trace's lines of `call` that returned `result` (as strace writes
/// it after "= "), and those that returned anything else.
fn calls(trace: &str, call: &str, result: &str) -> (usize, usize) {
    let lines: Vec<&str> = trace.lines().filter(|l| l.contains(&format!("{call}("))).collect();
    let hit = lines.iter().filter(|l| l.trim_end().ends_with(&format!("= {result}"))).count();
    (hit, lines.len() - hit)
}

fn data_file(dir: &Path) -> PathBuf {
    let path = dir.join("data.bin");
    let bytes: Vec<u8> = (0..32768u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&path, bytes).unwrap();
    path
}

/// The sum of the first 136 bytes of `data_file`'s file.
fn first_sum() -> u64 {
    (0..136u64).map(|i| i % 251).sum()
}

#[test]
fn warm_reads_go_direct_and_cold_ones_take_the_io_thread() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-r-{}", std::process::id()));
    let exe = build(&base);
    let path = data_file(&base);
    let p = path.to_str().unwrap();
    let want = format!("sum {}\n", first_sum());
    let traced = strace_on_path();
    if !traced {
        eprintln!("strace is not on PATH: the system-call checks are skipped");
    }
    let log = base.join("trace");
    // Warm: the file was just written, so its pages are cached.
    let (out, trace) = run(&exe, &["read", p, "200"], &[], traced.then_some(log.as_path()));
    assert_eq!(text(&out.stdout), want, "warm: {}", text(&out.stderr));
    if traced {
        // A probe with RWF_NOWAIT (preadv2) first and every 64th read; the
        // reads between are plain pread64s on the same thread, of the page a
        // probe found cached (runtime/files.lsc, `plainAfterProbe`), never
        // the I/O thread's.
        let (direct, other) = calls(&trace, "preadv2", "136");
        let (plain, _) = calls(&trace, "pread64", "136");
        let probing = threads_of(&trace, "preadv2", "", "136");
        let plain_threads = threads_of(&trace, "pread64", "", "136");
        assert!(
            (3..=8).contains(&direct) && other == 0 && direct + plain == 200,
            "warm: {direct} probes, {other} other, {plain} plain:\n{trace}"
        );
        assert!(
            plain_threads.iter().all(|t| probing.contains(t)),
            "warm: a plain read off the probing thread:\n{trace}"
        );
    }
    // LSC_IO_PLAIN_READ=off, the kill switch: every read probes, as
    // before the valve, all 200 a preadv2 on the worker.
    let (out, trace) =
        run(&exe, &["read", p, "200"], &[("LSC_IO_PLAIN_READ", "off")], traced.then_some(log.as_path()));
    assert_eq!(text(&out.stdout), want, "plain off: {}", text(&out.stderr));
    assert!(out.stderr.is_empty(), "plain off: {}", text(&out.stderr));
    if traced {
        let (direct, other) = calls(&trace, "preadv2", "136");
        let (plain, _) = calls(&trace, "pread64", "136");
        assert!(
            direct == 200 && other == 0 && plain == 0,
            "plain off: {direct} probes, {other} other, {plain} plain:\n{trace}"
        );
    }
    // A value that is neither on nor off: one line, and the valve stays on.
    let (out, trace) =
        run(&exe, &["read", p, "200"], &[("LSC_IO_PLAIN_READ", "0")], traced.then_some(log.as_path()));
    assert_eq!(text(&out.stdout), want, "plain 0: {}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "lsc: LSC_IO_PLAIN_READ is not on or off; plain reads stay on\n");
    if traced {
        let (plain, _) = calls(&trace, "pread64", "136");
        assert!(plain > 100, "plain 0: the valve stayed on, yet {plain} plain reads:\n{trace}");
    }
    // Cold: the pages dropped, the first read waits on the disk.
    let dropped = Command::new("dd")
        .args([&format!("if={p}"), "iflag=nocache", "count=0", "status=none"])
        .status()
        .unwrap();
    assert!(dropped.success(), "dd iflag=nocache");
    let (out, trace) = run(&exe, &["read", p, "1"], &[], traced.then_some(log.as_path()));
    assert_eq!(text(&out.stdout), want, "cold: {}", text(&out.stderr));
    if traced {
        let (eagain, _) = calls(&trace, "preadv2", "-1 EAGAIN (Resource temporarily unavailable)");
        let (hops, _) = calls(&trace, "pread64", "136");
        // A page cache that refetched the file between dd and the read
        // reads direct; the bytes are checked above either way.
        if eagain > 0 {
            assert!(hops >= 1, "cold: EAGAIN with no I/O-thread read:\n{trace}");
        } else {
            eprintln!("cold: the pages were back before the read; no EAGAIN to check:\n{trace}");
        }
    }
    // Off: every read on the I/O thread.
    let (out, trace) =
        run(&exe, &["read", p, "50"], &[("LSC_IO_DIRECT", "off")], traced.then_some(log.as_path()));
    assert_eq!(text(&out.stdout), want, "off: {}", text(&out.stderr));
    if traced {
        let (direct, other) = calls(&trace, "preadv2", "136");
        let (hops, _) = calls(&trace, "pread64", "136");
        assert!(
            direct == 0 && other == 0 && hops >= 50,
            "off: {direct} direct, {other} other, {hops} hops:\n{trace}"
        );
    }
    // A value that is neither on nor off: one line, and reads stay direct.
    let (out, _) = run(&exe, &["read", p, "1"], &[("LSC_IO_DIRECT", "maybe")], None);
    assert_eq!(text(&out.stdout), want);
    assert_eq!(text(&out.stderr), "lsc: LSC_IO_DIRECT is not on or off; direct calls stay on\n");
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn small_writes_and_reads_after_them_go_direct() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-w-{}", std::process::id()));
    let exe = build(&base);
    let path = data_file(&base);
    let p = path.to_str().unwrap();
    // 0..135 written over the first 136 bytes.
    let want = format!("sum {}\n", (0..136u64).sum::<u64>());
    let traced = strace_on_path();
    let log = base.join("trace");
    let (out, trace) = run(&exe, &["write", p, "100"], &[], traced.then_some(log.as_path()));
    assert_eq!(text(&out.stdout), want, "write: {}", text(&out.stderr));
    if traced {
        // A plain pwrite64 each (on the worker: the next test).
        let (plain, _) = calls(&trace, "pwrite64", "136");
        assert!(plain == 100 && !trace.contains("pwritev2("), "write: {plain} plain:\n{trace}");
        // The read after the writes goes direct.
        let (read_direct, _) = calls(&trace, "preadv2", "136");
        let (read_hops, _) = calls(&trace, "pread64", "136");
        assert!(
            read_direct == 1 && read_hops == 0,
            "read after writes: {read_direct} direct, {read_hops} hops:\n{trace}"
        );
    }
    let (out, _) = run(&exe, &["write", p, "10"], &[("LSC_IO_DIRECT", "off")], None);
    assert_eq!(text(&out.stdout), want, "write off: {}", text(&out.stderr));
    // A value of LSC_IO_DIRECT_WRITE that is neither on nor off: one line,
    // and the writes stay direct.
    let (out, _) = run(&exe, &["write", p, "10"], &[("LSC_IO_DIRECT_WRITE", "0")], None);
    assert_eq!(text(&out.stdout), want, "write 0: {}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "lsc: LSC_IO_DIRECT_WRITE is not on or off; small writes stay direct\n");
    // LSC_IO_DIRECT_LOG=1: one line at exit, the plain writes over 1 ms and
    // the slowest.
    let (out, _) = run(&exe, &["write", p, "10"], &[("LSC_IO_DIRECT_LOG", "1")], None);
    assert_eq!(text(&out.stdout), want, "write log: {}", text(&out.stderr));
    let line = text(&out.stderr);
    let words: Vec<&str> = line.trim_end().split(' ').collect();
    assert!(
        line.ends_with('\n')
            && line.lines().count() == 1
            && words.len() == 9
            && words[..3] == ["lsc:", "io", "direct"]
            && words[3].strip_prefix("slow-writes=").is_some_and(|n| n.parse::<u64>().is_ok())
            && words[4].strip_prefix("slowest-us=").is_some_and(|n| n.parse::<u64>().is_ok())
            && words[5].strip_prefix("slow-plain-reads=").is_some_and(|n| n.parse::<u64>().is_ok())
            && words[6].strip_prefix("slowest-plain-us=").is_some_and(|n| n.parse::<u64>().is_ok())
            && words[7].strip_prefix("plain-drops=").is_some_and(|n| n.parse::<u64>().is_ok())
            && words[8].strip_prefix("timed-plain-reads=").is_some_and(|n| n.parse::<u64>().is_ok()),
        "the exit line: {line:?}"
    );
    std::fs::remove_dir_all(&base).unwrap();
}

/// The thread ids (strace -f's first word) of the trace's lines of `call`
/// that contain `part` and returned `result`.
fn threads_of(trace: &str, call: &str, part: &str, result: &str) -> Vec<String> {
    trace
        .lines()
        .filter(|l| l.contains(&format!("{call}(")) && l.contains(part))
        .filter(|l| l.trim_end().ends_with(&format!("= {result}")))
        .map(|l| l.split_whitespace().next().unwrap_or("").to_string())
        .collect()
}

#[test]
fn small_writes_run_on_the_worker_unless_switched_off() {
    if !strace_on_path() {
        eprintln!("strace is not on PATH: skipped");
        return;
    }
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-p-{}", std::process::id()));
    let exe = build(&base);
    let path = data_file(&base);
    let p = path.to_str().unwrap();
    let want = format!("sum {}\n", (0..136u64).sum::<u64>());
    let log = base.join("trace");
    let workers = ("LSC_CPU_WORKERS", "1");
    // The worker is the thread that made the read after the writes, a
    // direct preadv2.
    let (out, trace) = run(&exe, &["write", p, "100"], &[workers], Some(log.as_path()));
    assert_eq!(text(&out.stdout), want, "write: {}", text(&out.stderr));
    let worker = threads_of(&trace, "preadv2", "", "136");
    assert_eq!(worker.len(), 1, "{trace}");
    let plain = threads_of(&trace, "pwrite64", "", "136");
    assert_eq!(plain.len(), 100, "{trace}");
    assert!(plain.iter().all(|t| *t == worker[0]), "a write left the worker {}:\n{trace}", worker[0]);
    // LSC_IO_DIRECT_WRITE=off: the same bytes, every write on an I/O thread.
    let (out, trace) =
        run(&exe, &["write", p, "100"], &[workers, ("LSC_IO_DIRECT_WRITE", "off")], Some(log.as_path()));
    assert_eq!(text(&out.stdout), want, "write off: {}", text(&out.stderr));
    let worker = threads_of(&trace, "preadv2", "", "136");
    let plain = threads_of(&trace, "pwrite64", "", "136");
    assert_eq!(plain.len(), 100, "{trace}");
    assert!(plain.iter().all(|t| *t != worker[0]), "a write stayed on the worker {}:\n{trace}", worker[0]);
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn locks_and_sizes_run_on_the_worker() {
    if !strace_on_path() {
        eprintln!("strace is not on PATH: skipped");
        return;
    }
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-l-{}", std::process::id()));
    let exe = build(&base);
    let path = data_file(&base);
    let p = path.to_str().unwrap();
    let log = base.join("trace");
    let mut cmd = Command::new("strace");
    cmd.args(["-f", "-qq", "-e", "trace=fcntl,flock,fstat,newfstatat,preadv2,pread64", "-o"])
        .arg(&log)
        .arg(&exe);
    cmd.args(["locks", p, "50"])
        .env_remove("LSC_IO_DIRECT")
        .env_remove("LSC_IO_DIRECT_WRITE")
        .env_remove("LSC_IO_DIRECT_LOG")
        .env("LSC_CPU_WORKERS", "1");
    let out = cmd.output().unwrap();
    assert_eq!(text(&out.stdout), "size 32768\n", "{}", text(&out.stderr));
    let trace = std::fs::read_to_string(&log).unwrap();
    let worker = threads_of(&trace, "preadv2", "", "136");
    assert_eq!(worker.len(), 1, "{trace}");
    // 50 locks and 50 unlocks, F_SETLK each, all on the worker.
    let locks = threads_of(&trace, "fcntl", "F_SETLK,", "0");
    assert_eq!(locks.len(), 100, "{trace}");
    assert!(locks.iter().all(|t| *t == worker[0]), "a lock left the worker {}:\n{trace}", worker[0]);
    // 50 flocks and 50 unflocks, LOCK_EX|LOCK_NB and LOCK_UN, on the
    // worker (the handle's close adds a LOCK_UN of its own, wherever the
    // close runs).
    let flocks = threads_of(&trace, "flock", "LOCK_EX|LOCK_NB", "0");
    assert_eq!(flocks.len(), 50, "{trace}");
    assert!(flocks.iter().all(|t| *t == worker[0]), "a flock left the worker {}:\n{trace}", worker[0]);
    let unflocks = threads_of(&trace, "flock", "LOCK_UN", "0");
    let on_worker = unflocks.iter().filter(|t| **t == worker[0]).count();
    assert!(
        unflocks.len() >= 50 && on_worker >= 50,
        "{} unflocks, {on_worker} on the worker:\n{trace}",
        unflocks.len()
    );
    // 50 each of size, info and linked, an fstat each on the worker
    // (newfstatat with AT_EMPTY_PATH where the C library spells it so).
    let sizes = threads_of(&trace, "fstat", "", "0").len()
        + threads_of(&trace, "newfstatat", "AT_EMPTY_PATH", "0").len();
    let on_worker = trace
        .lines()
        .filter(|l| l.starts_with(&format!("{} ", worker[0])))
        .filter(|l| l.contains("fstat(") || (l.contains("newfstatat(") && l.contains("AT_EMPTY_PATH")))
        .count();
    assert!(sizes >= 150 && on_worker >= 150, "{sizes} fstat, {on_worker} on the worker:\n{trace}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// A preadv2 that a filter refuses, with EPERM, EINVAL, ENOSYS or
/// EOPNOTSUPP in turn, as a container's seccomp filter, an old kernel or a
/// file system can: the read gives the same bytes from the I/O thread, and
/// the handle remembers the refusal, so it asks once and then reads with
/// pread64 (runtime/files.lsc, `directAnswered`).
#[test]
fn a_refused_preadv2_reads_on_the_io_thread_from_then_on() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-f-{}", std::process::id()));
    let exe = build(&base);
    let path = data_file(&base);
    let p = path.to_str().unwrap();
    let want = format!("sum {}\n", first_sum());
    let traced = strace_on_path();
    let log = base.join("trace");
    for (errno, name) in [(1, "EPERM"), (22, "EINVAL"), (38, "ENOSYS"), (95, "EOPNOTSUPP")] {
        let filter = vec![
            (0x20, 0, 0, 0),
            (0x15, 0, 1, syscall_numbers::preadv2()),
            (0x06, 0, 0, 0x0005_0000 | errno),
            (0x06, 0, 0, 0x7fff_0000),
        ];
        // The filter goes on strace's child too, so strace sees the
        // refusal; with no strace, the program alone.
        let mut cmd = if traced {
            let mut c = Command::new("strace");
            c.args(["-f", "-qq", "-e", "trace=preadv2,pread64", "-o"]).arg(&log).arg(&exe);
            c
        } else {
            Command::new(&exe)
        };
        cmd.args(["read", p, "20"]).env_remove("LSC_IO_DIRECT");
        let out = seccomp_filter::under_filter(cmd, filter).output().unwrap();
        assert_eq!(text(&out.stdout), want, "{name}: {}", text(&out.stderr));
        if traced {
            let trace = std::fs::read_to_string(&log).unwrap();
            let refused =
                trace.lines().filter(|l| l.contains("preadv2(") && l.contains(&format!(" {name} "))).count();
            let (hops, _) = calls(&trace, "pread64", "136");
            assert!(refused == 1 && hops == 20, "{name}: {refused} refused, {hops} hops:\n{trace}");
        }
    }
    std::fs::remove_dir_all(&base).unwrap();
}

/// A file of `pages` 4 KiB pages, page k's bytes all `k % 251`, synced
/// so that `dd iflag=nocache` can drop its pages; or, with `sparse_to`, a
/// sparse file of that length whose last page is written.
fn page_file(dir: &Path, name: &str, pages: u64, sparse_to: Option<u64>) -> PathBuf {
    use std::io::{Seek, SeekFrom, Write};
    let path = dir.join(name);
    let mut file = std::fs::File::create(&path).unwrap();
    match sparse_to {
        Some(length) => {
            file.set_len(length).unwrap();
            file.seek(SeekFrom::Start(length - 4096)).unwrap();
            file.write_all(&[7u8; 4096]).unwrap();
        }
        None => {
            for k in 0..pages {
                file.write_all(&[(k % 251) as u8; 4096]).unwrap();
            }
        }
    }
    file.sync_all().unwrap();
    path
}

/// The trace's lines of reads of 4096 bytes at `offset`, in order: `P` for
/// a probe that got its bytes, `E` for one that got EAGAIN, `p` for a
/// pread64, each with its thread id.
fn reads_at(trace: &str, offset: u64) -> Vec<(char, String)> {
    reads_of(trace, offset, 4096)
}

/// `reads_at` for reads of `len` bytes.
fn reads_of(trace: &str, offset: u64, len: u64) -> Vec<(char, String)> {
    let probe = format!("iov_len={len}}}], 1, {offset}, RWF_NOWAIT)");
    let plain = format!(", {len}, {offset}) = ");
    let got = format!("= {len}");
    trace
        .lines()
        .filter_map(|l| {
            let thread = l.split_whitespace().next().unwrap_or("").to_string();
            if l.contains("preadv2(") && l.contains(&probe) {
                if l.trim_end().ends_with(&got) {
                    Some(('P', thread))
                } else if l.contains("EAGAIN") {
                    Some(('E', thread))
                } else {
                    None
                }
            } else if l.contains("pread64(") && l.contains(&plain) {
                Some(('p', thread))
            } else {
                None
            }
        })
        .collect()
}

/// The page map's safety (runtime/files.lsc, `plainReadFits`): a plain
/// pread64 reads only pages a probe on this handle found cached. Page 31
/// probed, then pages 0 to 30 once each, all cached: each is a probe of
/// its own, never a plain read, though every one sits below a probed page
/// (a review found that a range kept as [0, end] made them plain).
#[test]
fn a_page_no_probe_found_is_probed_though_a_higher_one_was() {
    if !strace_on_path() {
        eprintln!("strace is not on PATH: skipped");
        return;
    }
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-g-{}", std::process::id()));
    let exe = build(&base);
    let path = page_file(&base, "pages.bin", 32, None);
    let p = path.to_str().unwrap();
    let mut args: Vec<String> = vec!["script".into(), p.into(), "31".into(), "1".into(), "4096".into()];
    for k in 0..31 {
        args.push(k.to_string());
        args.push("1".into());
        args.push("4096".into());
    }
    let refs: Vec<&str> = args.iter().map(|a| a.as_str()).collect();
    let (out, trace) = run(&exe, &refs, &[], Some(base.join("trace").as_path()));
    assert_eq!(text(&out.stdout), format!("bytes {}\n", 32 * 4096), "{}", text(&out.stderr));
    for k in 0..32u64 {
        let seen = reads_at(&trace, k * 4096);
        let kinds: String = seen.iter().map(|(c, _)| *c).collect();
        assert_eq!(kinds, "P", "page {k}: {kinds}:\n{trace}");
    }
    std::fs::remove_dir_all(&base).unwrap();
}

/// A probe's EAGAIN clears the page map (`probed`): page 1 probed, then
/// page 0 read 65 times (a probe, then 64 plain reads), so the next read
/// probes; page 1 dropped; its probe gets EAGAIN and an I/O thread reads
/// it; then page 0, which the map held, is probed again, not read plain,
/// and the read after that probe is plain again.
/// `LSC_IO_DIRECT_LOG=1` counts the drop (`plainDrops`).
#[test]
fn eagain_on_a_mapped_page_clears_the_map_and_counts_a_drop() {
    if !strace_on_path() {
        eprintln!("strace is not on PATH: skipped");
        return;
    }
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-e-{}", std::process::id()));
    let exe = build(&base);
    let path = page_file(&base, "pages.bin", 8, None);
    let p = path.to_str().unwrap();
    let steps =
        ["script", p, "1", "1", "4096", "0", "65", "4096", "1", "0", "0", "1", "1", "4096", "0", "2", "4096"];
    let (out, trace) = run(
        &exe,
        &steps,
        &[("LSC_IO_DIRECT_LOG", "1"), ("LSC_CPU_WORKERS", "1")],
        Some(base.join("trace").as_path()),
    );
    assert_eq!(text(&out.stdout), format!("bytes {}\n", 69 * 4096), "{}", text(&out.stderr));
    let page1: String = reads_at(&trace, 4096).iter().map(|(c, _)| *c).collect();
    assert_eq!(page1, "PEp", "page 1: a probe, then EAGAIN and an I/O thread's read:\n{trace}");
    let page0 = reads_at(&trace, 0);
    let kinds: String = page0.iter().map(|(c, _)| *c).collect();
    assert_eq!(kinds, format!("P{}Pp", "p".repeat(64)), "page 0:\n{trace}");
    let worker = &page0[0].1;
    let hop = &reads_at(&trace, 4096)[2].1;
    assert_ne!(hop, worker, "the read after EAGAIN stayed on the worker:\n{trace}");
    // With LSC_IO_DIRECT_LOG=1 one plain read in 16 is timed
    // (`plainReadWork`, `plainTimeEvery`): of the first 64 here, counted
    // 1 to 64 since their probe, the 16th, 32nd, 48th and 64th; the 65th
    // is the first after the next probe. Under strace each takes well over
    // a microsecond.
    let line = text(&out.stderr);
    let field = |name: &str| -> u64 {
        line.split_whitespace()
            .find_map(|w| w.strip_prefix(name))
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("no {name} in the exit line: {line:?}"))
    };
    assert_eq!(field("plain-drops="), 1, "the exit line: {line:?}");
    assert_eq!(field("timed-plain-reads="), 4, "the exit line: {line:?}");
    // The timer reads the vDSO's clock (`monotonicNs`, `lsc.clock_read`), so
    // its 4 timed reads make no clock_gettime system call. Count only inside
    // the 64 plain reads' span on `worker`, not during the later
    // `proc.output("/bin/sh", "dd ...")` drop step where allocator-lock
    // contention (`allocatorNap`, runtime/heap.lsc) legitimately calls
    // `clock_gettime(CLOCK_MONOTONIC)` on a loaded host. With the system call
    // instead of vDSO, reads 16, 32, 48 and 64 emit 7 clock_gettime calls
    // strictly inside `first_plain..=last_plain` (two around reads 16, 32 and
    // 48, plus the start read before 64).
    let lines: Vec<&str> = trace.lines().collect();
    let plain_lines: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            (l.contains("pread64(")
                && l.contains(", 4096, 0) = ")
                && l.split_whitespace().next() == Some(worker.as_str()))
            .then_some(i)
        })
        .collect();
    assert!(
        plain_lines.len() >= 64,
        "expected at least 64 page-0 plain reads on worker {worker}, got {}:\n{trace}",
        plain_lines.len()
    );
    let clock_calls = lines[plain_lines[0]..=plain_lines[63]]
        .iter()
        .filter(|l| l.contains("clock_gettime(") && l.split_whitespace().next() == Some(worker.as_str()))
        .count();
    assert!(
        clock_calls < 7,
        "the plain reads' thread called clock_gettime {clock_calls} times during the 64 plain reads:\n{trace}"
    );
    assert!(field("slowest-plain-us=") > 0, "the exit line: {line:?}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// A read of two pages goes plain only where both are in the page map
/// (`plainReadFits`' loop): page 0 probed alone, then 8 KiB
/// at 0, which page 1 makes a probe, not a plain read; that probe maps
/// both pages, so the same 8 KiB read again is plain.
#[test]
fn a_read_of_two_pages_is_plain_only_where_both_are_mapped() {
    if !strace_on_path() {
        eprintln!("strace is not on PATH: skipped");
        return;
    }
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-t2-{}", std::process::id()));
    let exe = build(&base);
    let path = page_file(&base, "pages.bin", 8, None);
    let p = path.to_str().unwrap();
    let steps = ["script", p, "0", "1", "4096", "0", "1", "8192", "0", "1", "8192"];
    let (out, trace) = run(&exe, &steps, &[], Some(base.join("trace").as_path()));
    assert_eq!(text(&out.stdout), format!("bytes {}\n", 4096 + 8192 * 2), "{}", text(&out.stderr));
    let one: String = reads_at(&trace, 0).iter().map(|(c, _)| *c).collect();
    assert_eq!(one, "P", "4 KiB at 0:\n{trace}");
    let two: String = reads_of(&trace, 0, 8192).iter().map(|(c, _)| *c).collect();
    assert_eq!(two, "Pp", "8 KiB at 0: a probe while page 1 is unmapped, then plain:\n{trace}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// The page map covers a file's first 64 MiB (`pageMapBytes`): a page past
/// it is probed at every read, never read plain.
#[test]
fn a_page_past_64_mib_is_probed_at_every_read() {
    if !strace_on_path() {
        eprintln!("strace is not on PATH: skipped");
        return;
    }
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-m-{}", std::process::id()));
    let exe = build(&base);
    let length = 64 * 1024 * 1024 + 8192;
    let path = page_file(&base, "big.bin", 0, Some(length));
    let p = path.to_str().unwrap();
    let last = (length / 4096 - 1).to_string();
    let (out, trace) =
        run(&exe, &["script", p, &last, "100", "4096"], &[], Some(base.join("trace").as_path()));
    assert_eq!(text(&out.stdout), format!("bytes {}\n", 100 * 4096), "{}", text(&out.stderr));
    let kinds: String = reads_at(&trace, length - 4096).iter().map(|(c, _)| *c).collect();
    assert_eq!(kinds, "P".repeat(100), "past 64 MiB:\n{trace}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// The same for a task writing in a loop, now that a small write is a
/// plain pwrite on the worker.
#[test]
fn a_task_writing_in_a_loop_lets_other_tasks_on_its_worker_run() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-u-{}", std::process::id()));
    let exe = build(&base);
    let path = data_file(&base);
    let p = path.to_str().unwrap();
    let (out, _) = run(&exe, &["fairw", p, "200000"], &[("LSC_CPU_WORKERS", "1")], None);
    let stdout = text(&out.stdout);
    let want = format!("sum {} ", (0..136u64).sum::<u64>());
    assert!(stdout.starts_with(&want), "{stdout}{}", text(&out.stderr));
    let rounds: usize = stdout.trim().rsplit(' ').next().unwrap().parse().unwrap();
    assert!(rounds >= 20000, "the ping-pong pair made {rounds} rounds while 200,000 writes ran: {stdout}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// A direct read runs on the task's own stack (`readChunk`): reads at the
/// bottom of every depth from 0 to 3,999 calls, in a task whose first
/// segment is 4 KiB, each give the file's bytes, with one worker and with
/// the default. Each depth moves the read one `deepRead` frame, 480 bytes
/// (x86_64, lsc, a PR build host, Nov 27), down the task's stack: about 1.9 MB
/// in all, through the 4 KiB first segment and the doubling ones after it
/// (`stackSegmentFor`), about ten segment ends, so at each end some read
/// runs in the last frame that fits above that segment's 2 KiB reserve
/// (`stackReserve`).
#[test]
fn direct_reads_at_every_stack_depth_give_the_same_bytes() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-d-{}", std::process::id()));
    let exe = build(&base);
    let path = data_file(&base);
    let p = path.to_str().unwrap();
    let want = first_sum().to_string();
    for env in [&[("LSC_CPU_WORKERS", "1")][..], &[][..]] {
        let (out, _) = run(&exe, &["deep", p, "4000", &want], env, None);
        assert_eq!(text(&out.stdout).trim(), "bad 0", "{}", text(&out.stderr));
        assert!(out.status.success(), "{}", text(&out.stderr));
    }
    std::fs::remove_dir_all(&base).unwrap();
}

/// Signals arriving while direct reads run on the task's stack are handled
/// on the thread's signal stack (SA_ONSTACK) and change nothing: SIGHUP,
/// which the program takes as an event, sent every millisecond through
/// 400,000 reads; the sum is the file's and some of the signals arrive.
#[test]
fn signals_during_direct_reads_change_nothing() {
    use std::io::{BufRead, BufReader, Read};
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-s-{}", std::process::id()));
    let exe = build(&base);
    let path = data_file(&base);
    let mut child = Command::new(&exe)
        .args(["sigread", path.to_str().unwrap(), "400000"])
        .env_remove("LSC_IO_DIRECT")
        .env_remove("LSC_CPU_WORKERS")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "ready");
    let pid = child.id().to_string();
    let mut sent = 0;
    while child.try_wait().unwrap().is_none() {
        let _ = Command::new("kill").args(["-HUP", &pid]).status();
        sent += 1;
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let mut rest = String::new();
    reader.read_to_string(&mut rest).unwrap();
    let status = child.wait().unwrap();
    let mut err = String::new();
    child.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    assert!(status.success(), "{status:?} after {sent} signals: {rest}{err}");
    let want = format!("sum {} signals ", first_sum());
    assert!(rest.trim().starts_with(&want), "{rest}{err}");
    let seen: usize = rest.trim().rsplit(' ').next().unwrap().parse().unwrap();
    assert!(sent < 2 || seen > 0, "{sent} signals sent, none seen: {rest}");
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_task_reading_in_a_loop_lets_other_tasks_on_its_worker_run() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-t-{}", std::process::id()));
    let exe = build(&base);
    let path = data_file(&base);
    let p = path.to_str().unwrap();
    // One worker, with the reader a task of its own beside the pair: the
    // pair runs only where the reading task gives way, before each read,
    // or at a preemption tick without that.
    let (out, _) = run(&exe, &["fair", p, "200000"], &[("LSC_CPU_WORKERS", "1")], None);
    let stdout = text(&out.stdout);
    assert!(stdout.starts_with(&format!("sum {} ", first_sum())), "{stdout}{}", text(&out.stderr));
    let rounds: usize = stdout.trim().rsplit(' ').next().unwrap().parse().unwrap();
    assert!(rounds >= 20000, "the ping-pong pair made {rounds} rounds while 200,000 reads ran: {stdout}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// A close racing reads of the same handle: each read gives the file's
/// bytes or "the file handle is closed", the close waits for reads in
/// flight (a waited close) or the last of them closes the descriptor (a
/// quiet one), and no read reaches the descriptor number once it is closed
/// and taken by another open; the descriptor is closed exactly once, so
/// none leaks and none of the later opens loses its own (runtime/files.lsc,
/// `enter`, `leave`, `lastAfterClose`). Four workers, four reading tasks
/// and 300 rounds of each kind of close; a hang past two minutes fails.
#[test]
fn a_close_racing_reads_of_the_handle_waits_for_them_and_closes_once() {
    use std::io::Read;
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("file_direct_io-c-{}", std::process::id()));
    let exe = build(&base);
    let path = data_file(&base);
    let other = base.join("other.bin");
    std::fs::write(&other, vec![255u8; 4096]).unwrap();
    let rounds = std::env::var("LSC_RACE_ROUNDS").unwrap_or_else(|_| "300".to_string());
    for kind in ["quiet", "waited"] {
        let mut child = Command::new(&exe)
            .args(["race", path.to_str().unwrap(), &rounds, other.to_str().unwrap(), kind])
            .env("LSC_CPU_WORKERS", "4")
            .env_remove("LSC_IO_DIRECT")
            .env_remove("LSC_IO_DIRECT_LOG")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let start = std::time::Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if start.elapsed() > std::time::Duration::from_secs(120) {
                child.kill().unwrap();
                let _ = child.wait();
                panic!("{kind}: the race did not end in two minutes");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        let mut stdout = String::new();
        child.stdout.take().unwrap().read_to_string(&mut stdout).unwrap();
        let mut stderr = String::new();
        child.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
        assert!(status.success(), "{kind}: {status:?}: {stdout}{stderr}");
        let words: Vec<&str> = stdout.split_whitespace().collect();
        assert_eq!(words.len(), 5, "{kind}: {stdout}{stderr}");
        assert_eq!(words[1], "0", "{kind}: reads that gave other bytes or another failure: {stdout}");
        assert_eq!(words[3], words[4], "{kind}: open descriptors grew over the rounds: {stdout}");
    }
    std::fs::remove_dir_all(&base).unwrap();
}

/// A read that reaches past the end gives the bytes there and no more
/// (runtime/files.lsc, `fileReadAt`'s one-buffer read sets the length to
/// what the read got), on a probe and on the plain read after it. The file
/// ends inside the page the reads start at, so the probe maps every page
/// the request covers; strace, where it is on PATH, shows the second read
/// as a pread64 that got the 1,308 bytes left.
#[test]
fn a_read_past_the_end_gives_only_the_bytes_there() {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("file_direct_io-tail-{}", std::process::id()));
    let exe = build(&base);
    let path = base.join("tail.bin");
    std::fs::write(&path, (0..9500u32).map(|i| (i % 251) as u8).collect::<Vec<u8>>()).unwrap();
    let p = path.to_str().unwrap();
    let traced = strace_on_path();
    let log = base.join("trace");
    let (out, trace) = run(&exe, &["tail", p, "8192"], &[], traced.then_some(log.as_path()));
    let want: u64 = (8192..9500u64).map(|i| i % 251).sum();
    let line = format!("length 1308 sum {want}\n");
    assert_eq!(text(&out.stdout), format!("{line}{line}"), "{}", text(&out.stderr));
    if traced {
        let (plain, _) = calls(&trace, "pread64", "1308");
        assert_eq!(plain, 1, "the second read is a plain pread64 that got 1308 bytes:\n{trace}");
    } else {
        eprintln!("strace is not on PATH: the plain-read check is skipped");
    }
    std::fs::remove_dir_all(&base).unwrap();
}
