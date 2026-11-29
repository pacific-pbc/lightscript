//! The listen backlog: how many connections a native listener's queue
//! holds that no `accept` has taken yet (runtime/streams.lsc,
//! `defaultBacklog`; docs/reference.md, "Capabilities", item 6).
//!
//! A Go client, such as Caddy's `reverse_proxy`, dials a Unix socket
//! without blocking, so a full queue fails its dial at once with EAGAIN,
//! and Caddy answers its own client 502 with no retry. With the old
//! backlog of 128, 500 slow clients through Caddy to a LightScript proxy
//! on a Unix socket on a CI host (Nov 12 2026) got 2,928 of 5,014 requests
//! 502, each "dial unix ...: connect: resource temporarily unavailable".
//! So a listener's default backlog is 4096, Linux's SOMAXCONN, which the
//! kernel caps at `net.core.somaxconn`, and `backlog: n` sets one
//! listener's own.
//!
//! Each program connects to its own listener from the same task, one
//! connect at a time, and never accepts. Native's connects are
//! non-blocking, as Go's are, so a full queue shows at once: `net.unix`
//! gives an `IoError` (EAGAIN), and a TCP connect waits until its deadline,
//! as Linux drops the SYN (tests/bounded_waits/support.rs, `silent_peer`).
//! Linux's queue holds one more connection than the backlog
//! (`sk_acceptq_is_full` and `unix_recvq_full` compare with `>`), as
//! tests/node_net.rs measures for its flood. Linux only: macOS caps a
//! backlog at `kern.ipc.somaxconn`, 128 unless the host raises it.
#![cfg(target_os = "linux")]

mod port_lock;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use port_lock::free_port;
use std::path::{Path, PathBuf};
use std::process::Command;

/// How many connections each program tries: more than the old backlog of
/// 128 holds, and fewer than the 1,024 descriptors an ssh session on a CI
/// host starts with, as each held connection is the program's own client
/// socket too.
const TRIES: usize = 300;

/// The backlog the label tests give: small, so the queue fills at once.
const SMALL: usize = 4;

fn lsc() -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command.env("LSC_DIAGNOSTICS_LOG", "off").env("LSC_RUN_CACHE", "off").env_remove("LSC_RUN_CACHE_LOG");
    command
}

/// A directory of the test's own, under TMPDIR. Its path can be long, so
/// the socket goes in it by a relative path: a Unix socket's path holds at
/// most 107 bytes (tests/cleanups.rs, `scratch`).
fn scratch(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("lsc-listen-backlog-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The program that listens with `listen` (the call, as `listen.unix("s.sock")`)
/// and connects with `connect` until a connect fails or `TRIES` are held.
/// It prints `held <n>`, then the failed connect's message, if one failed.
/// A TCP program takes its port as its argument, as `port`.
fn program(listen: &str, connect: &str, tcp: bool) -> String {
    let head = if tcp {
        "fn main[args, listen, net, log]() -> null | IoError:
  parsed = int.parse(args.list().get(0) ?: \"0\")
  if parsed is ParseError or parsed < 1 or parsed > 65535: return null
  port = Port(parsed)
"
    } else {
        "fn main[listen, net, log]() -> null | IoError:
"
    };
    format!(
        "{head}  l <= {listen}
  listener = l!
  mut held: List<Stream> = []
  let refused = \"\"
  while held.length() < {TRIES}:
    s <= {connect}
    if s:
      | is IoError:
        now refused = s.message
        break
      | else: now held.push(s)
  print(f'held ${{held.length()}}')
  if refused != \"\": print(\"then: \" + refused)
  now listener.close()
  null
"
    )
}

/// Builds `source` in `dir` and runs it there with `port` as its argument,
/// giving its standard output.
fn run(dir: &Path, source: &str, port: u16) -> String {
    let file = dir.join("main.lsc");
    std::fs::write(&file, source).unwrap();
    let executable = dir.join("main");
    let built = lsc().args(["build", "--dev"]).arg(&file).arg("-o").arg(&executable).output().unwrap();
    assert!(built.status.success(), "build: {}", String::from_utf8_lossy(&built.stderr));
    let out = Command::new(&executable).arg(port.to_string()).current_dir(dir).output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "the program failed: {stderr}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn unix_connect() -> &'static str {
    "net.unix(\"s.sock\")"
}

/// A connect whose deadline is far past what a loopback connect takes on
/// a loaded host, so only a full queue's dropped SYN makes it run out.
fn tcp_connect() -> &'static str {
    "net.connect(\"127.0.0.1\", port, timeout_ms: 3000)"
}

/// The host's own cap on a backlog, which every test here needs to be
/// above `TRIES`: 4096 by default since Linux 5.4.
fn assert_somaxconn() {
    let somaxconn: usize =
        std::fs::read_to_string("/proc/sys/net/core/somaxconn").unwrap().trim().parse().unwrap();
    assert!(somaxconn > TRIES, "net.core.somaxconn is {somaxconn} here; these tests need more than {TRIES}");
}

/// The default backlog holds every one of `TRIES` Unix connections that no
/// accept took. With 128, the 130th connect failed with EAGAIN.
#[test]
fn the_default_backlog_holds_more_than_128_unix_connections() {
    assert_somaxconn();
    let dir = scratch("unix-default");
    let out = run(&dir, &program("listen.unix(\"s.sock\")", unix_connect(), false), 0);
    assert_eq!(out, format!("held {TRIES}\n"));
}

/// The same for TCP: with 128, the 130th connect's SYN was dropped and it
/// timed out.
#[test]
fn the_default_backlog_holds_more_than_128_tcp_connections() {
    assert_somaxconn();
    let dir = scratch("tcp-default");
    let (port, _lock) = free_port();
    let out = run(&dir, &program("listen.tcp(port)", tcp_connect(), true), port);
    assert_eq!(out, format!("held {TRIES}\n"));
}

/// `backlog: n` sets one Unix listener's queue: it holds n + 1 (the
/// kernel's `>`), and the next connect fails at once, with EAGAIN, named
/// since the backlog change's stage 3.
#[test]
fn a_backlog_label_sets_a_unix_listeners_queue() {
    let dir = scratch("unix-label");
    let out =
        run(&dir, &program(&format!("listen.unix(\"s.sock\", backlog: {SMALL})"), unix_connect(), false), 0);
    assert_eq!(
        out,
        format!("held {}\nthen: I/O failed: resource temporarily unavailable (EAGAIN)\n", SMALL + 1)
    );
}

/// And a TCP listener's. A connect can finish its handshake as the queue
/// fills (the kernel then drops its last ACK and the client never hears),
/// so the count may run a little over n + 1; it stays far under `TRIES`,
/// and the connect past it times out.
#[test]
fn a_backlog_label_sets_a_tcp_listeners_queue() {
    let dir = scratch("tcp-label");
    let (port, _lock) = free_port();
    let out = run(&dir, &program(&format!("listen.tcp(port, backlog: {SMALL})"), tcp_connect(), true), port);
    let (held, then) = out.split_once('\n').unwrap();
    let held: usize = held.strip_prefix("held ").unwrap().parse().unwrap();
    assert!(held > SMALL && held < SMALL + 16, "{out}");
    assert_eq!(then, "then: timed out\n", "{out}");
}
