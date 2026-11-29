//! S1-12: every wait can be bounded (C4). `ch.receive(timeout_ms:)`,
//! `ch.trySend(v)`, `ch.tryReceive()`, `p.tryWait()`,
//! `l.accept(timeout_ms:)`, `net.connect(host, port, timeout_ms:)`,
//! `w.next(timeout_ms:)`, `signals.next(timeout_ms:)` and
//! `fs.lock(path, timeout_ms:)`, natively. An I/O wait that runs out gives
//! `IoError("timed out")`, of kind `timedOut`, as `p.wait(timeout_ms:)`
//! does; a timed receive, which is not I/O, gives the prelude's `TimedOutError`.
//! None holds a descriptor after it. tests/node_bounded_waits.rs runs the
//! programs that node has on node too.
//!
//! The programs are in tests/bounded_waits/, each with its expected output
//! beside it (`.out`). tests/compiler_lsc2_bounded_waits.rs runs these
//! tests again on lsc2's builds of them.

#[path = "bounded_waits/support.rs"]
mod support;

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use support::*;

/// How `support::build` builds a program natively here: with the Rust lsc.
/// Where tests/compiler_lsc2_bounded_waits.rs holds these tests, its own
/// `native_build` builds with lsc2, and this one goes unused.
#[allow(dead_code)]
fn native_build(source: &Path, exe: &Path) -> Output {
    lsc_build(source, exe)
}

/// Whether the test binary builds the programs with lsc2: false here, true
/// in tests/compiler_lsc2_bounded_waits.rs, which defines its own. The
/// tests that build no program, and only run the Rust lsc's check, fix or
/// node build, return at once there, so they run once, here.
#[allow(dead_code)]
const BUILDS_WITH_LSC2: bool = false;

/// Whether the programs are built by an lsc2 that stands aside at
/// `fs.watch`: false here, true in tests/compiler_lsc2_bounded_waits.rs
/// since stdlib S2-02. The tests whose programs call it return at
/// once there.
#[allow(dead_code)]
const LSC2_STANDS_ASIDE_AT_WATCH: bool = false;

/// `ch.receive(timeout_ms: t)` ends at its deadline on an empty channel,
/// with `TimedOutError`, at once with 0 or less, at the first send or the close
/// before it; a receive that timed out leaves no waiter. On a channel of
/// `IoError`s, in a generic function too, a received `IoError` is the
/// value sent and the timeout is `TimedOutError`. `ch.trySend(v)` gives true,
/// false on a full channel and `ChannelClosed` on a closed one;
/// `ch.tryReceive()` gives the value, null on an empty channel and
/// `ChannelClosed` on a closed, empty one. Each also runs as a task.
#[test]
fn channel_waits_are_bounded() {
    let (exe, expected) = build("channels");
    expect(&exe, &[], &expected);
}

/// `p.tryWait()` gives null at once while the child runs, then its status,
/// as `p.wait()` gives it, and runs as a task.
#[test]
fn try_wait_never_waits() {
    let (exe, expected) = build("process");
    expect(&exe, &[], &expected);
}

/// `l.accept(timeout_ms: t)` ends at its deadline with no client, and the
/// listener serves the next one; `net.connect(..., timeout_ms: t)` to a
/// listener connects, and with 0 or less gives "timed out" without
/// connecting. Long deadlines met early end at once.
#[test]
fn accept_and_connect_take_a_deadline() {
    let (exe, expected) = build("sockets");
    let port = free_port().to_string();
    expect(&exe, &[&port], &expected);
}

/// `net.connect(host, port, timeout_ms: t)` to a peer that never answers
/// ends at its deadline with "timed out", each time.
#[test]
fn a_connect_that_never_completes_ends_at_its_deadline() {
    let (exe, expected) = build("connect");
    let peer = silent_peer();
    let port = peer.port.to_string();
    expect(&exe, &[&peer.host, &port], &expected);
}

/// `net.connect(host, port, timeout_ms: t)` to a host name that resolves
/// connects well within its deadline, each time: runtime/resolver.lsc
/// answers within the deadline, on Linux and macOS. Only where `localhost` resolves without a network
/// (`localhost_resolves`: on our CI host, through systemd-resolved's stub).
#[test]
fn a_timed_connect_to_a_name_that_resolves() {
    if !localhost_resolves() {
        eprintln!("skipped: neither /etc/hosts nor systemd-resolved's stub answers localhost");
        return;
    }
    let (exe, expected) = build("named");
    let port = free_port().to_string();
    expect(&exe, &[&port, "localhost"], &expected);
}

/// `net.unix(path, timeout_ms: t)` to a listener with room
/// connects; with 0 or less it gives "timed out" without connecting; to no
/// socket it fails at once; and a narrowing still refuses a path it does
/// not list. On Linux and macOS.
#[test]
fn a_unix_connect_takes_a_deadline() {
    let (exe, expected) = build("unix");
    let dir = fresh("unix");
    let out = run_in(&dir, &exe, None, &[]);
    assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
}

/// A timed `net.unix` to a full queue that nothing accepts ends at
/// its deadline with "timed out", holding no descriptor after it; a stop
/// ends it at once, and no connect is tried after the stop; and one
/// waiting connects once an accept makes room. Linux only: macOS refuses
/// a connection to a full queue at once (support.rs, `full_unix_peer`).
#[test]
fn a_timed_unix_connect_to_a_full_queue() {
    if !cfg!(target_os = "linux") {
        eprintln!("skipped: only Linux holds a full Unix queue's connect");
        return;
    }
    let (exe, expected) = build("unix_queue");
    let dir = fresh("unix-queue");
    let mut peer = full_unix_peer(&dir);
    assert_eq!(run_queue(&dir, &exe, None, &mut peer), expected);
}

/// With no deadline, a connect to a full Unix queue fails at once
/// (EAGAIN), as before; with one, it waits for room, and connects once an
/// accept makes some.
#[test]
fn a_timed_unix_connect_waits_for_room() {
    if !cfg!(target_os = "linux") {
        eprintln!("skipped: only Linux holds a full Unix queue's connect");
        return;
    }
    let (exe, expected) = build("unix_room");
    let dir = fresh("unix-room");
    let out = run_in(&dir, &exe, None, &[]);
    assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
}

/// `signals.next(timeout_ms: t)` ends at its deadline with no signal, gives
/// a signal that comes within it, and null once stopped.
#[test]
fn signals_next_takes_a_deadline() {
    let (exe, expected) = build("signals");
    let mut child = Command::new(&exe).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut seen = String::new();
    while !seen.ends_with("ready\n") {
        let mut line = String::new();
        assert!(stdout.read_line(&mut line).unwrap() > 0, "the program ended early: {seen}");
        seen.push_str(&line);
    }
    let pid = child.id().to_string();
    assert!(Command::new("kill").args(["-TERM", &pid]).status().unwrap().success());
    stdout.read_to_string(&mut seen).unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "{status:?}");
    assert_eq!(seen, expected);
}

/// `w.next(timeout_ms: t)` ends at its deadline with no change, gives a
/// change that comes within it, and null once the watch is closed.
#[test]
fn watch_next_takes_a_deadline() {
    if crate::LSC2_STANDS_ASIDE_AT_WATCH {
        return;
    }
    let (exe, expected) = build("watch");
    let dir = fresh("watched");
    expect(&exe, &[dir.to_str().unwrap()], &expected);
}

/// `fs.lock(path, timeout_ms: t)` takes a free lock, ends at its deadline
/// with "timed out" (naming the path) while another descriptor holds it,
/// and takes it when the holder lets go within the deadline. Linux and
/// Apple Silicon macOS, as `fs.tryLock`.
#[test]
fn fs_lock_waits_at_most_its_deadline() {
    if cfg!(target_os = "macos") && !cfg!(target_arch = "aarch64") {
        return;
    }
    let (exe, expected) = build("lock");
    let dir = fresh("lock");
    expect(&exe, &[dir.join("lock").to_str().unwrap()], &expected);
}

/// Timed-out accepts, connects and receives hold no descriptor after them.
#[test]
fn timed_out_socket_waits_hold_no_descriptor() {
    let (exe, expected) = build("leaks");
    let peer = silent_peer();
    let port = free_port().to_string();
    let silent = peer.port.to_string();
    expect(&exe, &[descriptor_dir(), &port, &peer.host, &silent], &expected);
}

/// Timed-out `w.next`, `signals.next` and `fs.lock` hold no descriptor
/// after them.
#[test]
fn timed_out_watch_signal_and_lock_waits_hold_no_descriptor() {
    if cfg!(target_os = "macos") && !cfg!(target_arch = "aarch64") || crate::LSC2_STANDS_ASIDE_AT_WATCH {
        return;
    }
    let (exe, expected) = build("leaks_native");
    let dir = fresh("leaks-native");
    let watched = dir.join("watched");
    std::fs::create_dir_all(&watched).unwrap();
    expect(
        &exe,
        &[descriptor_dir(), watched.to_str().unwrap(), dir.join("lock").to_str().unwrap()],
        &expected,
    );
}

/// The first error line of `lsc check` on `source`, and its first help.
fn check_error(source: &str) -> (String, String) {
    let dir = fresh("check");
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", src.to_str().unwrap()]);
    assert!(!out.status.success(), "{source} checked");
    let stderr = text(&out.stderr);
    let error = stderr.lines().find(|l| l.contains(": error: ")).unwrap_or("").to_string();
    let error = error.split(": error: ").nth(1).unwrap_or("").to_string();
    let help = stderr.lines().find_map(|l| l.trim().strip_prefix("help: ")).unwrap_or("").to_string();
    (error, help)
}

/// Each misuse says what to write instead, and a name from another
/// language's API (`poll`, `try_recv`, `recv_timeout`, `try_send`) points at
/// the bounded form.
#[test]
fn misuse_says_what_to_write() {
    if crate::BUILDS_WITH_LSC2 {
        return;
    }
    let cases: &[(&str, &str, &str)] = &[
        (
            "fn main[log]():\n  ch = Channel<int>(capacity: 1)\n  r <= ch.receive(timeout_ms: 5)\n",
            "`ch.receive(timeout_ms:)` needs `clock`; `main` does not hold it",
            "list it in `main`'s declaration: `fn main[log, clock]():`",
        ),
        (
            "fn main[clock, log]():\n  ch = Channel<int>(capacity: 1)\n  r <= ch.receive(5, 6)\n",
            "`receive` takes 0 or 1 arguments, found 2",
            "write `v <= ch.receive()` to wait for a value, or `v <= ch.receive(timeout_ms: t)` to wait at most `t` milliseconds",
        ),
        (
            "fn main[clock, log]():\n  ch = Channel<int>(capacity: 1)\n  r <= ch.tryReceive(timeout_ms: 5)\n",
            "unexpected argument label `timeout_ms`",
            "`ch.tryReceive()` never waits; to wait at most `t` milliseconds, write `v <= ch.receive(timeout_ms: t)`",
        ),
        (
            "fn main[clock, log]():\n  ch = Channel<int>(capacity: 1)\n  r = ch.trySend(1)\n",
            "`trySend` never waits, but it is a channel operation; write `ok <= ch.trySend(v)`",
            "",
        ),
        (
            "fn main[clock, log]():\n  ch = Channel<int>(capacity: 1)\n  r <= ch.peek()\n",
            "unknown method `peek` for `Channel<int>`",
            "a `Channel` has `x <= ch.send(v)`, `v <= ch.receive()`, `v <= ch.receive(timeout_ms: t)` (needs `clock`), `ok <= ch.trySend(v)`, `v <= ch.tryReceive()` and `now ch.close()`",
        ),
        (
            "fn main[clock, log]():\n  ch = Channel<int>(capacity: 1)\n  r <= ch.poll()\n",
            "unknown method `poll` for `Channel<int>`",
            "`v <= ch.tryReceive()` takes a value without waiting: null when the channel is empty",
        ),
        (
            "fn main[clock, log]():\n  ch = Channel<int>(capacity: 1)\n  r <= ch.recv_timeout(5)\n",
            "unknown method `recv_timeout` for `Channel<int>`",
            "`v <= ch.receive(timeout_ms: t)` waits at most `t` milliseconds: `TimedOutError` past them",
        ),
        (
            "fn main[clock, log]():\n  ch = Channel<int>(capacity: 1)\n  r <= ch.try_send(1)\n",
            "unknown method `try_send` for `Channel<int>`",
            "`ok <= ch.trySend(v)` sends without waiting: false when the channel is full",
        ),
        (
            "fn main[proc, log]():\n  p <= proc.start(\"/bin/true\", args: [])\n  if p is Process:\n    r <= p.poll()\n",
            "unknown method `poll` for `Process`",
            "`code <= p.tryWait()` gives the child's status, or null while it runs, and never waits; `code <= p.wait(timeout_ms: t)` waits at most `t` milliseconds",
        ),
        (
            "fn main[proc, log]():\n  p <= proc.start(\"/bin/true\", args: [])\n  if p is Process:\n    r <= p.tryWait(timeout_ms: 5)\n",
            "unexpected argument label `timeout_ms`",
            "`p.tryWait()` never waits; to wait at most `t` milliseconds, write `code <= p.wait(timeout_ms: t)`",
        ),
        (
            "fn main[listen, log]():\n  l <= listen.tcp(Port(5000))\n  if l is Listener:\n    r <= l.accept(1, 2)\n",
            "`accept` takes 0 or 1 arguments, found 2",
            "write `c <= l.accept()`, or `c <= l.accept(timeout_ms: t)` to wait at most `t` milliseconds",
        ),
        (
            "fn main[net, log]():\n  r <= net.connect(\"h\", Port(1), 2, 3)\n",
            "`net.connect` takes 2 or 3 arguments, found 4",
            "write `s <= net.connect(host, port)`, or `s <= net.connect(host, port, timeout_ms: t)` to give up after `t` milliseconds",
        ),
        (
            "fn main[signals, log]():\n  r <= signals.next(1, 2)\n",
            "`signals.next` takes 0 or 1 arguments, found 2",
            "write `s <= signals.next()`, or `s <= signals.next(timeout_ms: t)` to wait at most `t` milliseconds",
        ),
        // Every builtin wait takes its deadline labeled only, so
        // `receive(5)` never reads as "receive 5". `p.wait(5000)`,
        // `s.read(16, 5000)` and `s.write(b, 5000)`, which compiled up to
        // the 2026-11 release, are errors too, which `lsc fix` repairs
        // (`lsc_fix_labels_the_older_deadlines`).
        (
            "fn main[proc, log]():\n  p <= proc.start(\"/bin/true\", args: [])\n  if p is Process:\n    r <= p.wait(5000)\n",
            "`wait` takes its deadline with the `timeout_ms:` label",
            "write `p.wait(timeout_ms: 5000)`, or run `lsc fix`, which adds the label to every such call",
        ),
        (
            "fn main[proc, log]():\n  p <= proc.start(\"/bin/cat\", args: [])\n  if p is Process:\n    got <= p.stdout.read(16, 5000)\n",
            "`read` takes its deadline with the `timeout_ms:` label",
            "write `p.stdout.read(16, timeout_ms: 5000)`, or run `lsc fix`, which adds the label to every such call",
        ),
        (
            "fn drain(s: Stream, n: int) -> Bytes | null | IoError:\n  got <= s.read(max: 16, n * 2)\n  got\nfn main(): pass\n",
            "`read` takes its deadline with the `timeout_ms:` label",
            "write `s.read(16, timeout_ms: t)`, or run `lsc fix`, which adds the label to every such call",
        ),
        (
            "fn send(s: Stream, data: Bytes, t: int) -> null | IoError:\n  done <= s.write(data, t)\n  done\nfn main(): pass\n",
            "`write` takes its deadline with the `timeout_ms:` label",
            "write `s.write(data, timeout_ms: t)`, or run `lsc fix`, which adds the label to every such call",
        ),
        (
            "fn reap[proc](p: Process | null) -> int | IoError | null:\n  code <= p?.wait(5)\n  code\nfn main(): pass\n",
            "`wait` takes its deadline with the `timeout_ms:` label",
            "write `p?.wait(timeout_ms: 5)`, or run `lsc fix`, which adds the label to every such call",
        ),
        (
            "fn main[clock, log]():\n  ch = Channel<int>(capacity: 1)\n  r <= ch.receive(5)\n",
            "`receive` takes its deadline with the `timeout_ms:` label",
            "write `v <= ch.receive(timeout_ms: t)` to wait at most `t` milliseconds",
        ),
        (
            "fn main[listen, log]():\n  l <= listen.tcp(Port(5000))\n  if l is Listener:\n    r <= l.accept(5)\n",
            "`accept` takes its deadline with the `timeout_ms:` label",
            "write `c <= l.accept(timeout_ms: t)` to wait at most `t` milliseconds",
        ),
        (
            "fn main[fs, log]():\n  w <= fs.watch(\".\")\n  if w is Watch:\n    e <= w.next(5)\n",
            "`next` takes its deadline with the `timeout_ms:` label",
            "write `e <= w.next(timeout_ms: t)` to wait at most `t` milliseconds",
        ),
        (
            "fn main[net, log]():\n  r <= net.connect(\"h\", Port(1), 5)\n",
            "`net.connect` takes its deadline with the `timeout_ms:` label",
            "write `s <= net.connect(host, port, timeout_ms: t)` to wait at most `t` milliseconds",
        ),
        (
            "fn main[signals, log]():\n  r <= signals.next(1)\n",
            "`signals.next` takes its deadline with the `timeout_ms:` label",
            "write `s <= signals.next(timeout_ms: t)` to wait at most `t` milliseconds",
        ),
        (
            "fn main[proc, log]():\n  p <= proc.start(\"/bin/true\", args: [])\n  if p is Process:\n    r <= p.wait(1, 2)\n",
            "`wait` takes 0 or 1 arguments, found 2",
            "write `code <= p.wait()`, `code <= p.wait(timeout_ms: t)` to wait at most `t` milliseconds, or `code <= p.tryWait()` not to wait",
        ),
        // `timeout_ms:` labels a builtin wait's deadline only: a method of
        // the program's own named `receive`, `next`, `accept` or
        // `connect`, and `connect` or `lock` on a local value named `net`
        // or `fs`, refuse it as they did before S1-12.
        (
            "struct Box:\n  n: int\n  fn receive(self, t: int) -> int: t\nfn main[log]():\n  b = Box(n: 1)\n  _ <= log.out(f'${b.receive(timeout_ms: 5)}')\n",
            "unexpected argument label `timeout_ms`",
            "",
        ),
        (
            "struct Words:\n  n: int\n  fn next(self, t: int) -> int: t\nfn main[log]():\n  w = Words(n: 1)\n  x = w.next(timeout_ms: 5)\n  _ <= log.out(f'${x}')\n",
            "unexpected argument label `timeout_ms`",
            "",
        ),
        (
            "struct Door:\n  n: int\n  fn accept(self) -> int: self.n\nfn main[log]():\n  d = Door(n: 1)\n  x = d.accept(timeout_ms: 5)\n  _ <= log.out(f'${x}')\n",
            "unexpected argument label `timeout_ms`",
            "",
        ),
        (
            "struct Net:\n  n: int\n  fn connect(self, h: str, p: int, t: int) -> int: t\nfn main[log]():\n  net = Net(n: 1)\n  x = net.connect(\"h\", 1, timeout_ms: 5)\n  _ <= log.out(f'${x}')\n",
            "unexpected argument label `timeout_ms`",
            "",
        ),
        (
            "struct Locker:\n  n: int\n  fn lock(self, path: str, t: int) -> int: t\nfn main[log]():\n  fs = Locker(n: 1)\n  x = fs.lock(\"x\", timeout_ms: 5)\n  _ <= log.out(f'${x}')\n",
            "unexpected argument label `timeout_ms`",
            "",
        ),
        // `net.unix(path, timeout_ms: t)`.
        (
            "struct Net:\n  n: int\n  fn unix(self, path: str, t: int) -> int: t\nfn main[log]():\n  net = Net(n: 1)\n  x = net.unix(\"p\", timeout_ms: 5)\n  _ <= log.out(f'${x}')\n",
            "unexpected argument label `timeout_ms`",
            "",
        ),
        (
            "fn main[net, log]():\n  r <= net.unix(\"p\", 5)\n",
            "`net.unix` takes its deadline with the `timeout_ms:` label",
            "write `s <= net.unix(path, timeout_ms: t)` to wait at most `t` milliseconds",
        ),
        (
            "fn main[net, log]():\n  r <= net.unix(\"p\", 1, 2)\n",
            "`net.unix` takes 1 or 2 arguments, found 3",
            "write `s <= net.unix(path)`, or `s <= net.unix(path, timeout_ms: t)` to give up after `t` milliseconds",
        ),
        (
            "fn main[net, log]():\n  r <= net.unix(\"p\", timeout_ms: \"5\")\n",
            "expected `int`, found `str`",
            "",
        ),
        (
            "fn main[fs, log]():\n  r <= fs.lock(\"x\")\n",
            "`fs.lock` requires the `timeout_ms:` label",
            "write `lock <= fs.lock(path, timeout_ms: t)` to wait at most `t` milliseconds for the lock, or `lock <= fs.tryLock(path)` not to wait",
        ),
        // On the capability an unlabeled deadline is refused too; on a
        // local value named `fs` it is that value's own method
        // (`own_methods_and_older_waits_are_unchanged`).
        (
            "fn main[fs, log]():\n  r <= fs.lock(\"x\", 5)\n",
            "`fs.lock` requires the `timeout_ms:` label",
            "write `lock <= fs.lock(path, timeout_ms: t)` to wait at most `t` milliseconds for the lock, or `lock <= fs.tryLock(path)` not to wait",
        ),
        (
            "fn main[fs, log]():\n  r <= fs.tryLock(\"x\", timeout_ms: 5)\n",
            "unexpected argument label `timeout_ms`",
            "`fs.tryLock(path)` never waits; to wait at most `t` milliseconds, write `lock <= fs.lock(path, timeout_ms: t)`",
        ),
        (
            "fn main[proc, log]():\n  p <= proc.start(\"/bin/true\", args: [], detach: true)\n  if p is Process:\n    r <= p.tryWait()\n",
            "a detached process cannot be waited",
            "",
        ),
    ];
    for (source, error, help) in cases {
        let (got_error, got_help) = check_error(source);
        assert_eq!(&got_error, error, "{source}");
        assert_eq!(&got_help, help, "{source}");
    }
}

/// A method of the program's own named `receive`, `accept`, `next`,
/// `connect` or `lock` (on a local named `fs` too, which RC1 compiled)
/// takes its arguments as before, unlabeled: only the builtin
/// waits require `timeout_ms:`. So does one named `read`, `write` or
/// `wait`, which the next release's refusal of `p.wait(5000)`,
/// `s.read(16, 5000)` and `s.write(b, 5000)` leaves alone; the builtin
/// waits take the label, and a channel of `IoError`s takes a timed
/// receive.
#[test]
fn own_methods_keep_unlabeled_arguments() {
    if crate::BUILDS_WITH_LSC2 {
        return;
    }
    let dir = fresh("unchanged");
    let src = dir.join("main.lsc");
    let source = [
        "struct Source:",
        "  value: str",
        "  fn next(self, n: int) -> str: self.value",
        "  fn receive(self, n: int) -> int: n",
        "  fn accept(self, n: int) -> int: n",
        "struct Dialer:",
        "  value: int",
        "  fn connect(self, host: str, port: int, n: int) -> int: n",
        "  fn unix(self, path: str, n: int) -> int: n",
        "struct Locker:",
        "  value: int",
        "  fn lock(self, path: str, n: int) -> int: n",
        "struct Disk:",
        "  value: int",
        "  fn read(self, offset: int, n: int) -> int: n",
        "  fn write(self, offset: int, n: int) -> int: offset",
        "  fn wait(self, n: int) -> int: n",
        "fn main[proc, clock, log]():",
        "  signals = Source(value: \"local\")",
        "  _ <= log.out(signals.next(1))",
        "  _ <= log.out(f'${signals.receive(2)}')",
        "  _ <= log.out(f'${signals.accept(3)}')",
        "  net = Dialer(value: 1)",
        "  _ <= log.out(f'${net.connect(\"h\", 1, 4)}')",
        "  _ <= log.out(f'${net.unix(\"p\", 4)}')",
        "  fs = Locker(value: 1)",
        "  _ <= log.out(f'${fs.lock(\"x\", 5)}')",
        "  d = Disk(value: 1)",
        "  _ <= log.out(f'${d.read(6, 7)} ${d.write(8, 9)} ${d.wait(10)}')",
        "  p <= proc.start(\"/bin/cat\", args: [])",
        "  if p is Process:",
        "    wrote <= p.stdin.write(\"x\".bytes(), timeout_ms: 5000)",
        "    _ <= log.out(f'${wrote is IoError}')",
        "    now p.stdin.close()",
        "    got <= p.stdout.read(16, timeout_ms: 5000)",
        "    _ <= log.out(f'${got is Bytes}')",
        "    code <= p.wait(timeout_ms: 5000)",
        "    _ <= log.out(f'${code is int}')",
        "  ch = Channel<str | IoError>(capacity: 1)",
        "  now ch.close()",
        "  v <= ch.receive()",
        "  _ <= log.out(f'${v == null}')",
        "  w <= ch.receive(timeout_ms: 5)",
        "  _ <= log.out(f'${w is TimedOutError}')",
    ];
    std::fs::write(&src, source.join("\n") + "\n").unwrap();
    let out = lsc(&["check", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "", "lsc check warned");
}

/// The next release refuses a builtin wait's deadline with no label, where
/// RC3 took one with no warning, on every target alike (C7): the check
/// that refuses it is the one each target runs. Its last line names the
/// topic that explains the waits' deadlines.
#[test]
fn older_deadlines_are_refused_on_every_target() {
    if crate::BUILDS_WITH_LSC2 {
        return;
    }
    let dir = fresh("older");
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        "fn main[proc, log]():\n  p <= proc.start(\"/bin/cat\", args: [])\n  if p is Process:\n    code <= p.wait(5000)\n",
    )
    .unwrap();
    let path = src.to_str().unwrap();
    let want = format!(
        "{path}:4:14: error: `wait` takes its deadline with the `timeout_ms:` label\n  help: write `p.wait(timeout_ms: 5000)`, or run `lsc fix`, which adds the label to every such call\nthe language reference on this error: `lsc doc capabilities`; all topics: `lsc doc`\n"
    );
    for args in [
        vec!["check", path],
        vec!["check", "--target", "node", path],
        vec!["build", path, "-o", dir.join("m").to_str().unwrap()],
        vec!["build", "--target", "node", "--main", path, "-o", dir.join("m.mjs").to_str().unwrap()],
    ] {
        let out = lsc(&args);
        assert!(!out.status.success(), "{args:?}");
        assert_eq!(after_fix_line(&text(&out.stderr)), want, "{args:?}");
    }
}

#[path = "support/fix_first_line.rs"]
mod fix_first_line;
use fix_first_line::after_fix_line;

/// `lsc fix` writes `timeout_ms: ` before each builtin wait's deadline that
/// has no label, wherever the deadline starts: on a line of its own, in
/// parentheses, after `?.`; it leaves a method of the program's own named
/// `read`, `write` or `wait` as it was, and a second run changes nothing.
#[test]
fn lsc_fix_labels_the_older_deadlines() {
    if crate::BUILDS_WITH_LSC2 {
        return;
    }
    let dir = fresh("fix");
    let src = dir.join("main.lsc");
    let (before, after) = older_deadlines();
    std::fs::write(&src, &before).unwrap();
    let path = src.to_str().unwrap();
    let refused = lsc(&["check", path]);
    assert!(!refused.status.success());
    let out = lsc(&["fix", path]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&src).unwrap(), after);
    let checked = lsc(&["check", path]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    let again = lsc(&["fix", "--check", path]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert_eq!(std::fs::read_to_string(&src).unwrap(), after);
}

/// `lsc fix` of a program labels the deadlines in a module it imports too:
/// the module's file gets each `timeout_ms: `, the root's file is left as it
/// was, and a second run changes nothing. Main's
/// tests/compiler_lsc2_fix.rs held this as `deadline-labels-module`, which
/// compared lsc2's fix with the Rust lsc's; that compare went with the Rust
/// lsc.
#[test]
fn lsc_fix_labels_the_older_deadlines_in_an_imported_module() {
    if crate::BUILDS_WITH_LSC2 {
        return;
    }
    let dir = fresh("fix-module");
    let root = dir.join("main.lsc");
    let module = dir.join("disk/disk.lsc");
    let (before, after) = older_deadlines();
    let as_module = |text: &str| text.replace("fn main[proc, log]()", "pub fn run[proc, log]()");
    let root_text = "import disk\n\nfn main[proc, log]():\n  await disk.run()\n";
    std::fs::create_dir_all(dir.join("disk")).unwrap();
    std::fs::write(&root, root_text).unwrap();
    std::fs::write(&module, as_module(&before)).unwrap();
    let path = root.to_str().unwrap();
    let refused = lsc(&["check", path]);
    assert!(!refused.status.success());
    let out = lsc(&["fix", path]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&module).unwrap(), as_module(&after));
    assert_eq!(std::fs::read_to_string(&root).unwrap(), root_text);
    let checked = lsc(&["check", path]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    let again = lsc(&["fix", "--check", path]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert_eq!(std::fs::read_to_string(&module).unwrap(), as_module(&after));
}

/// A program whose built-in waits' deadlines have no `timeout_ms:` label,
/// on lines of their own, in parentheses and after `?.`, beside a struct's
/// own `read`, `write` and `wait`; and the same program as `lsc fix` writes
/// it, with the six labels.
fn older_deadlines() -> (String, String) {
    let before = [
        "struct Disk:",
        "  value: int",
        "  fn read(self, offset: int, n: int) -> int: n",
        "  fn write(self, offset: int, n: int) -> int: offset",
        "  fn wait(self, n: int) -> int: n",
        "",
        "fn limit() -> int in 0..100000: 5000",
        "",
        "fn reap(p: Process | null) -> int | IoError | null:",
        "  code <= p?.wait(10)",
        "  code",
        "",
        "fn main[proc, log]():",
        "  d = Disk(value: 1)",
        "  _ <= log.out(f'${d.read(1, 2)} ${d.write(3, 4)} ${d.wait(5)}')",
        "  p <= proc.start(\"/bin/cat\", args: [])",
        "  if p is Process:",
        "    wrote <= p.stdin.write(",
        "      \"x\".bytes()",
        "      limit()",
        "    )",
        "    again <= p.stdin.write(\"y\".bytes(), ((limit())))",
        "    _ <= log.out(f'${wrote is IoError} ${again is IoError}')",
        "    now p.stdin.close()",
        "    got <= p.stdout.read(16,",
        "      limit())",
        "    other <= p.stdout.read(max: 16, 2 * 3)",
        "    _ <= log.out(f'${got is Bytes} ${other is Bytes}')",
        "    code <= p.wait(5_000)",
        "    _ <= log.out(f'${code is int}')",
        "  c <= reap(null)",
        "  _ <= log.out(f'${c == null}')",
    ]
    .join("\n")
        + "\n";
    let after = before
        .replace("p?.wait(10)", "p?.wait(timeout_ms: 10)")
        .replace("      limit()\n    )", "      timeout_ms: limit()\n    )")
        .replace("((limit())))", "timeout_ms: ((limit())))")
        .replace("      limit())", "      timeout_ms: limit())")
        .replace("16, 2 * 3)", "16, timeout_ms: 2 * 3)")
        .replace("p.wait(5_000)", "p.wait(timeout_ms: 5_000)");
    assert_eq!(after.matches("timeout_ms: ").count(), 6);
    (before, after)
}

/// `fs.lock` is native's, as `fs.tryLock` is: node has no OS lock backend.
#[test]
fn node_refuses_fs_lock() {
    if crate::BUILDS_WITH_LSC2 {
        return;
    }
    let dir = fresh("node-lock");
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        "fn main[fs, log]():\n  k <= fs.lock(\"x\", timeout_ms: 5)\n  if k is FileLock: now k.close()\n",
    )
    .unwrap();
    let out = lsc(&[
        "build",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        dir.join("m.mjs").to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains(
            "`fs.tryLock`, `fs.lock`, `fs.lockHeld` and `FileLock` run on native Linux and Apple Silicon macOS only; node has no OS lock backend"
        ),
        "{}",
        text(&out.stderr)
    );
}
