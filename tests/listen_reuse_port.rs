//! `listen.tcp(port, reusePort: true)`: SO_REUSEPORT set before the bind,
//! so listeners of the same user share one 127.0.0.1 port and Linux spreads
//! new connections among them (runtime/streams.lsc, `tcpListener`;
//! docs/reference.md, "Capabilities", item 6.5).
//!
//! A server can run its old and new process on one port while it
//! restarts, so a restart cuts no accepted stream. These tests run two
//! built programs on one port, as such old and new processes are, and check that both take
//! connections, that the other still takes them once one closes its
//! listener, that a listen without the flag still finds the port in use,
//! that `backlog:` goes with it, and that node fails closed rather than
//! listen without it (macOS's refusal only builds here: it runs only on a
//! Mac). Linux only: SO_REUSEPORT is native Linux's.
#![cfg(target_os = "linux")]

#[path = "support/ci.rs"]
mod ci;
mod port_lock;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use port_lock::free_port;
use std::io::{BufRead, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Duration;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one build, never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "lsc-reuse-port-{name}-{}-{}-{n}",
        std::process::id(),
        stamp % 1_000_000_000
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `lsc` in `dir`, with a cache of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_RUN_CACHE", "off")
        .env_remove("LSC_RUN_CACHE_LOG")
        .output()
        .unwrap()
}

/// The server, listening with `listen` (the call, as `listen.tcp(port,
/// reusePort: true)`) on the port its first argument names, under the
/// name its second gives. It says `listening`, or `listen error <kind>
/// <message>` and ends. Each connection sends one line and gets the
/// server's name back; a line `close` also closes the listener, which
/// then says `closed` and waits for its standard input to end.
fn program(listen: &str) -> String {
    format!(
        r#"fn kindOf(e: IoError) -> str:
  if e:
    | is AddressInUseError: "addressInUse"
    | is UnsupportedError: "unsupported"
    | is SandboxError: "sandbox"
    | else: "other"

fn main[args, listen, log, stdio]() -> int in 0..255:
  given = args.list()
  parsed = int.parse(given.get(0) ?: "0")
  if parsed is ParseError or parsed < 1 or parsed > 65535: return 2
  port = Port(parsed)
  name = given.get(1) ?: "x"
  made <= {listen}
  if made is IoError:
    log(f'listen error ${{kindOf(made)}} ${{made.message}}')
    return 1
  l = made
  log("listening")
  while true:
    c <= l.accept()
    if c is IoError:
      log(f'accept error ${{c.message}}')
      return 1
    line <= c.reader().readLine(max_bytes: 64, timeout_ms: 10000)
    sent <= c.write(f'${{name}}\n'.bytes())
    now c.close()
    if sent is IoError: log(f'write error ${{sent.message}}')
    if line is str and line == "close":
      now l.close()
      log("closed")
      _ <= stdio.input.reader().readLine()
      return 0
  0
"#
    )
}

/// `program(listen)` built in a fresh directory named for `name`.
fn built(name: &str, listen: &str) -> PathBuf {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), program(listen)).unwrap();
    let out = lsc(&dir, &["build", "--dev", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "build: {}{}", text(&out.stdout), text(&out.stderr));
    dir.join("main")
}

/// A running server, killed when the test ends, so none outlives a failed
/// test; its standard output a line at a time.
struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    seen: Vec<String>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    fn start(binary: &Path, port: u16, name: &str) -> Server {
        let mut child = Command::new(binary)
            .arg(port.to_string())
            .arg(name)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (send, lines) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        Server { child, stdin, lines, seen: Vec::new() }
    }

    /// The next line, within 20 s.
    fn next_line(&mut self) -> String {
        let limit = Duration::from_secs(20);
        match self.lines.recv_timeout(limit) {
            Ok(line) => {
                self.seen.push(line.clone());
                line
            }
            Err(_) => panic!("no line within {limit:?}; the server wrote {:?}", self.seen),
        }
    }

    /// Lines until one is `want`, within 20 s each.
    fn until(&mut self, want: &str) {
        while !self.seen.iter().any(|l| l == want) {
            self.next_line();
        }
    }
}

/// One connection to the port: sends `line`, gives the server's name.
fn ask(port: u16, line: &str) -> String {
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(10)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    stream.write_all(format!("{line}\n").as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer.trim_end().to_string()
}

/// Connects up to 400 times, and gives each name that answered, in the
/// order each first did, once both of `names` have.
fn both_answer(port: u16, names: [&str; 2]) -> Vec<String> {
    let mut answered: Vec<String> = Vec::new();
    for _ in 0..400 {
        let name = ask(port, "who");
        assert!(names.contains(&name.as_str()), "an answer from neither server: {name:?}");
        if !answered.contains(&name) {
            answered.push(name);
        }
        if answered.len() == 2 {
            break;
        }
    }
    answered
}

const SHARED: &str = "listen.tcp(port, reusePort: true)";

/// Case 1: two programs listen on one port, each with `reusePort: true`, and
/// both get connections: Linux spreads new connections among a port's
/// SO_REUSEPORT group by each one's addresses and ports.
#[test]
fn two_listeners_share_a_port_and_both_get_connections() {
    let binary = built("both", SHARED);
    let (port, _lock) = free_port();
    let mut a = Server::start(&binary, port, "a");
    a.until("listening");
    let mut b = Server::start(&binary, port, "b");
    let said = b.next_line();
    assert_eq!(said, "listening", "the second listener on the port");
    let answered = both_answer(port, ["a", "b"]);
    assert_eq!(answered.len(), 2, "in 400 connections only {answered:?} answered");
}

/// Case 2: once one closes its listener, every new connection reaches the
/// other, as the router's old instance hands over to the new.
#[test]
fn after_one_closes_its_listener_the_other_takes_every_connection() {
    let binary = built("handover", SHARED);
    let (port, _lock) = free_port();
    let mut a = Server::start(&binary, port, "a");
    a.until("listening");
    let mut b = Server::start(&binary, port, "b");
    b.until("listening");
    let closer = ask(port, "close");
    let (closed, other) = if closer == "a" { (&mut a, "b") } else { (&mut b, "a") };
    assert!(closer == "a" || closer == "b", "an answer from neither server: {closer:?}");
    closed.until("closed");
    for i in 0..50 {
        let name = ask(port, "who");
        assert_eq!(name, other, "connection {i} after `{closer}` closed its listener");
    }
    // The closed one's process still runs: only its listener closed.
    assert!(closed.child.try_wait().unwrap().is_none(), "the closed listener's program ended");
    drop(closed.stdin.take());
}

/// Case 3: without the flag, the second listen finds the port in use, as
/// before: when neither sets it, when only the first does, and when only
/// the second does (Linux joins only sockets that all set it). And
/// `reusePort: false` listens as no flag does.
#[test]
fn without_the_flag_the_second_listen_finds_the_port_in_use() {
    let plain = built("plain", "listen.tcp(port)");
    let off = built("off", "listen.tcp(port, reusePort: false)");
    let shared = built("shared", SHARED);
    for (first, second, case) in [
        (&plain, &plain, "neither sets it"),
        (&off, &off, "reusePort: false on both"),
        (&shared, &plain, "only the first sets it"),
        (&plain, &shared, "only the second sets it"),
    ] {
        let (port, _lock) = free_port();
        let mut a = Server::start(first, port, "a");
        a.until("listening");
        let mut b = Server::start(second, port, "b");
        let said = b.next_line();
        assert!(
            said.starts_with("listen error addressInUse ") && said.contains("address already in use"),
            "{case}: the second listen said {said:?}"
        );
        let code = b.child.wait().unwrap();
        assert_eq!(code.code(), Some(1), "{case}");
        assert_eq!(ask(port, "who"), "a", "{case}: the first still listens");
    }
}

/// Case 4: `backlog:` goes with `reusePort:`, before it.
#[test]
fn reuse_port_with_a_backlog_shares_the_port() {
    let binary = built("backlog", "listen.tcp(port, backlog: 16, reusePort: true)");
    let (port, _lock) = free_port();
    let mut a = Server::start(&binary, port, "a");
    a.until("listening");
    let mut b = Server::start(&binary, port, "b");
    let said = b.next_line();
    assert_eq!(said, "listening", "the second listener on the port");
    let answered = both_answer(port, ["a", "b"]);
    assert_eq!(answered.len(), 2, "in 400 connections only {answered:?} answered");
}

/// The checker takes a `bool` for `reusePort:`, a literal or a value, with
/// or without `backlog:` before it, and refuses anything else, naming the
/// label. tests/errors/listen-reuse-port-*.lsc have the refusals' words.
#[test]
fn the_label_takes_a_bool() {
    let dir = fresh("check");
    let good = "fn serve[listen](port: Port, shared: bool) -> Listener | IoError:
  l <= listen.tcp(port, reusePort: shared)
  l

fn main[listen]():
  a <= listen.tcp(Port(0), reusePort: true)
  if a is Listener: now a.close()
  b <= listen.tcp(Port(0), backlog: 8, reusePort: false)
  if b is Listener: now b.close()
  c <= serve(Port(0), true)
  if c is Listener: now c.close()
";
    std::fs::write(dir.join("good.lsc"), good).unwrap();
    let out = lsc(&dir, &["check", "good.lsc"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    let bad = "fn main[listen]():
  a <= listen.tcp(Port(0), reusePort: \"yes\")
  if a is Listener: now a.close()
";
    std::fs::write(dir.join("bad.lsc"), bad).unwrap();
    let out = lsc(&dir, &["check", "bad.lsc"]);
    assert!(!out.status.success(), "{}", text(&out.stdout));
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert!(said.contains("`reusePort:` of `listen.tcp`"), "{said}");
    assert!(said.contains("SO_REUSEPORT"), "{said}");
}

/// node has no SO_REUSEPORT route here: `reusePort: true` is an
/// `UnsupportedError`, never a listen without it, and `reusePort: false`
/// listens as before.
#[test]
fn node_says_unsupported() {
    if !ci::node_available() {
        eprintln!("listen_reuse_port: no node here; skipped");
        return;
    }
    for (listen, want) in [
        (
            SHARED,
            "listen error unsupported listen.tcp: reusePort is supported on Linux only, where SO_REUSEPORT lets listeners of one user share a port",
        ),
        ("listen.tcp(port, reusePort: false)", "listening"),
    ] {
        let dir = fresh("node");
        std::fs::write(dir.join("main.lsc"), program(listen)).unwrap();
        let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
        assert!(out.status.success(), "build: {}{}", text(&out.stdout), text(&out.stderr));
        let (port, _lock) = free_port();
        let mut child = Command::new("node")
            .arg(dir.join("main.mjs"))
            .arg(port.to_string())
            .arg("n")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let mut first = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut first).unwrap();
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(first.trim_end(), want, "{listen}");
    }
}

/// macOS's route, an `UnsupportedError` before any socket, builds; it runs
/// only on a Mac.
#[test]
fn macos_builds() {
    let dir = fresh("macos");
    std::fs::write(dir.join("main.lsc"), program(SHARED)).unwrap();
    let out = lsc(&dir, &["build", "--target", "arm64-macos", "main.lsc", "-o", "main-macos"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}
