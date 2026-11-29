//! Shared by tests/bounded_waits.rs, tests/node_bounded_waits.rs and
//! tests/compiler_lsc2_bounded_waits.rs (S1-12): building and running the
//! programs in this directory, and a peer that never answers a connect.
//! Each test binary that holds this module names how it builds a program
//! natively, as its own `native_build`: the Rust lsc's `lsc build --dev`
//! (`lsc_build`), or lsc2.
#![allow(dead_code)]

#[path = "../support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

/// lsc2's `--target` word for this host (tests/support/lsc2_build.rs).
#[allow(unused_imports)]
pub use lsc_test_compiler::HOST_TARGET;

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

/// The `lsc` under test, for a command that sets its own environment.
pub fn lsc_test_compiler_path() -> std::path::PathBuf {
    lsc_test_compiler::path().into()
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn unique() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    format!("{}-{stamp}-{n}", std::process::id())
}

/// A fresh directory for one test, under this test binary's temporary
/// directory.
pub fn fresh(name: &str) -> PathBuf {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bounded_waits").join(format!("{name}-{}", unique()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// tests/bounded_waits/`name`.lsc and its expected output.
pub fn program(name: &str) -> (String, String) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/bounded_waits");
    let source = std::fs::read_to_string(dir.join(format!("{name}.lsc"))).unwrap();
    let expected = std::fs::read_to_string(dir.join(format!("{name}.out"))).unwrap();
    (source, expected)
}

/// `lsc build --dev source -o exe` (`--dev`, for `print`).
pub fn lsc_build(source: &Path, exe: &Path) -> Output {
    lsc(&["build", "--dev", source.to_str().unwrap(), "-o", exe.to_str().unwrap()])
}

/// Builds tests/bounded_waits/`name`.lsc natively, with the test binary's
/// `native_build`.
pub fn build(name: &str) -> (PathBuf, String) {
    let (source, expected) = program(name);
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let exe = dir.join(name);
    let out = crate::native_build(&src, &exe);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: native build warns: {}", text(&out.stderr));
    (exe, expected)
}

/// Runs `cmd`, failing after `limit`.
pub fn run(mut cmd: Command, limit: Duration) -> Output {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let start = Instant::now();
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(limit) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than {limit:?} ({:?})", start.elapsed());
        }
    }
}

/// Runs `exe` with `args` and checks its output against `expected`.
pub fn expect(exe: &PathBuf, args: &[&str], expected: &str) {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    let out = run(cmd, Duration::from_secs(30));
    assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
}

/// A port no one listens on now.
pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// Whether a lookup of `localhost` answers on this machine without a
/// network, on every target (native Linux's runtime/resolver.lsc, macOS's
/// getaddrinfo and node's `dns.lookup`): /etc/hosts maps it, or, on Linux,
/// the first name server in /etc/resolv.conf is systemd-resolved's stub,
/// 127.0.0.53, which answers `localhost` itself. Our CI host's hosts file is
/// empty and its resolver is that stub, so there the lookup takes
/// resolver.lsc's DNS path, deadline and all.
pub fn localhost_resolves() -> bool {
    hosts_name_localhost() || (cfg!(target_os = "linux") && resolved_stub_first())
}

fn hosts_name_localhost() -> bool {
    let hosts = std::fs::read_to_string("/etc/hosts").unwrap_or_default();
    hosts.lines().any(|line| {
        let line = line.split('#').next().unwrap_or("");
        let mut fields = line.split_whitespace();
        fields.next().is_some() && fields.any(|name| name == "localhost")
    })
}

fn resolved_stub_first() -> bool {
    let conf = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
    let first = conf.lines().find_map(|line| {
        let mut fields = line.split(['#', ';']).next().unwrap_or("").split_whitespace();
        (fields.next() == Some("nameserver")).then(|| fields.next().unwrap_or("").to_string())
    });
    first.as_deref() == Some("127.0.0.53")
}

/// The directory that lists this process's open descriptors.
pub fn descriptor_dir() -> &'static str {
    if cfg!(target_os = "linux") { "/proc/self/fd" } else { "/dev/fd" }
}

/// A host and a port that take a connection's first packet and never
/// answer it, so a connect to them waits until its deadline. On Linux, a
/// native lsc listener (`backlog: 1`, so the queue fills at its second
/// connection, as the default backlog of 4096 would take thousands) whose
/// queue the test fills: the kernel then drops each new SYN. macOS refuses a connection to a full
/// queue at once, so there it is TEST-NET-1's 192.0.2.1 (RFC 5737), which
/// no host answers. The value keeps the listener and the queued
/// connections open until it drops: the holder keeps its listener until
/// its standard input ends, so however long a loaded host takes over a
/// test, the peer stays silent for all of it (the review of bbae4abd: a
/// fixed 60 s held it).
pub struct SilentPeer {
    pub host: String,
    pub port: u16,
    holder: Option<Child>,
    _held: Vec<TcpStream>,
}

impl Drop for SilentPeer {
    fn drop(&mut self) {
        if let Some(mut child) = self.holder.take() {
            drop(child.stdin.take());
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

const HOLDER: &str = "fn main[args, listen, stdio, log]() -> null | IoError:
  parsed = int.parse(args.list().get(0) ?: \"0\")
  if parsed is ParseError or parsed < 0 or parsed > 65535: return null
  started <= listen.tcp(Port(parsed), backlog: 1)
  held = started!
  _ <= log.out(\"ready\")
  while true:
    got <= stdio.input.read(max: 1)
    if got is null or got is IoError: break
  now held.close()
  null
";

pub fn silent_peer() -> SilentPeer {
    if !cfg!(target_os = "linux") {
        return SilentPeer { host: "192.0.2.1".into(), port: 9, holder: None, _held: Vec::new() };
    }
    let dir = fresh("holder");
    let src = dir.join("holder.lsc");
    std::fs::write(&src, HOLDER).unwrap();
    let exe = dir.join("holder");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "holder: {}", text(&out.stderr));
    let port = free_port();
    let mut child = Command::new(&exe)
        .arg(port.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    assert_eq!(line, "ready\n", "the holder listens");
    let address: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut held = Vec::new();
    loop {
        assert!(held.len() < 1000, "the listener's queue never filled");
        match TcpStream::connect_timeout(&address, Duration::from_millis(500)) {
            Ok(stream) => held.push(stream),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => {
                break;
            }
            Err(e) => panic!("filling the queue: {e}"),
        }
    }
    SilentPeer { host: "127.0.0.1".into(), port, holder: Some(child), _held: held }
}

/// A Unix listener at `dir`/full.sock whose queue is full, so
/// `net.unix("full.sock")` run in `dir` fails at once on Linux (EAGAIN)
/// and a timed one waits for room until its deadline. A native lsc holder
/// listens with `backlog: 1` and connects to itself until Linux's queue
/// refuses one. Each byte on its standard input has it accept one
/// connection, which makes room for one, and keep it (`make_room`); it
/// keeps the listener and every connection until its standard input ends,
/// which the value's drop does. Linux only: macOS refuses a connection to
/// a full queue as it refuses one to a socket with no listener
/// (ECONNREFUSED).
pub struct FullUnixPeer {
    holder: Option<Child>,
    lines: Option<BufReader<std::process::ChildStdout>>,
}

impl FullUnixPeer {
    /// Has the holder accept one queued connection, and waits until it has.
    pub fn make_room(&mut self) {
        let child = self.holder.as_mut().unwrap();
        child.stdin.as_mut().unwrap().write_all(b"a").unwrap();
        child.stdin.as_mut().unwrap().flush().unwrap();
        let mut line = String::new();
        self.lines.as_mut().unwrap().read_line(&mut line).unwrap();
        assert_eq!(line, "accepted\n", "the holder accepts one");
    }
}

impl Drop for FullUnixPeer {
    fn drop(&mut self) {
        if let Some(mut child) = self.holder.take() {
            drop(child.stdin.take());
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

const UNIX_HOLDER: &str = "fn main[listen, net, stdio, log]() -> null | IoError:
  started <= listen.unix(\"full.sock\", backlog: 1)
  listener = started!
  mut held: List<Stream> = []
  let refused = \"\"
  while held.length() < 64:
    s <= net.unix(\"full.sock\")
    if s is IoError:
      now refused = s.message
      break
    now held.push(s)
  _ <= log.out(f'full ${held.length()}: ${refused}')
  while true:
    got <= stdio.input.read(max: 1)
    if got is null or got is IoError: break
    a <= listener.accept(timeout_ms: 5000)
    if a is Stream:
      now held.push(a)
      _ <= log.out(\"accepted\")
    else:
      _ <= log.out(\"no connection\")
  now listener.close()
  null
";

pub fn full_unix_peer(dir: &Path) -> FullUnixPeer {
    let build = fresh("unix-holder");
    let src = build.join("holder.lsc");
    std::fs::write(&src, UNIX_HOLDER).unwrap();
    let exe = build.join("holder");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "unix holder: {}", text(&out.stderr));
    let mut child = Command::new(&exe)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    lines.read_line(&mut line).unwrap();
    let peer = FullUnixPeer { holder: Some(child), lines: Some(lines) };
    // EAGAIN, named since the stage that added it.
    assert_eq!(
        line, "full 2: I/O failed: resource temporarily unavailable (EAGAIN)\n",
        "the holder fills its queue"
    );
    peer
}

/// Runs `exe` (node with `script`, when `script` is given) in `dir`, with
/// `args`, failing after 30 s.
pub fn run_in(dir: &Path, exe: &Path, script: Option<&Path>, args: &[&str]) -> Output {
    let mut cmd = Command::new(exe);
    if let Some(script) = script {
        cmd.arg(script);
    }
    cmd.args(args).current_dir(dir);
    run(cmd, Duration::from_secs(30))
}

/// Runs tests/bounded_waits/unix_queue.lsc's build, `exe` (node with
/// `script`, when it is given), in `dir` beside `peer`'s full queue: when
/// it asks for room, and when it waits for it, the holder accepts one
/// connection. Its standard output, failing after 30 s.
pub fn run_queue(dir: &Path, exe: &Path, script: Option<&Path>, peer: &mut FullUnixPeer) -> String {
    let mut cmd = Command::new(exe);
    if let Some(script) = script {
        cmd.arg(script);
    }
    let mut child = cmd
        .arg(descriptor_dir())
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel::<String>();
    let mut lines = BufReader::new(child.stdout.take().unwrap());
    std::thread::spawn(move || {
        loop {
            let mut line = String::new();
            if lines.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let mut out = String::new();
    let mut stdin = child.stdin.take();
    let start = Instant::now();
    loop {
        let left = Duration::from_secs(30).saturating_sub(start.elapsed());
        match receive.recv_timeout(left) {
            Ok(line) => {
                out.push_str(&line);
                if line == "room for one?\n" {
                    peer.make_room();
                    let input = stdin.as_mut().unwrap();
                    input.write_all(b"go\n").unwrap();
                    input.flush().unwrap();
                } else if line == "waiting for room\n" {
                    peer.make_room();
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
                panic!("took longer than 30 s; so far:\n{out}");
            }
        }
    }
    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success(), "{status:?}; output:\n{out}");
    out
}
