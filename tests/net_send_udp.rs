//! `net.sendUdp(host, port, data)` sends one UDP datagram, fire and
//! forget, under `net` and narrowed by `net.only`
//! (docs/reference.md, "Capabilities" and "Sockets").
//!
//! 1. Natively: a DogStatsD line, `lsc.test:1|c`, reaches a socket this
//!    test binds on 127.0.0.1 and on ::1 (where the host has IPv6
//!    loopback), byte for byte, as one datagram.
//! 2. A `net.only` of another port, or of another host, refuses the send
//!    with `SandboxError`, and nothing arrives. An empty payload arrives
//!    as an empty datagram. The checker wants `net`, and target `dom`
//!    refuses the call.
//!    A narrowing matches the host as written: `localhost` does not let a
//!    send to 127.0.0.1 through.
//! 3. A payload of 65,508 bytes, one past the largest datagram, is an
//!    `InvalidError` at run time and sends nothing, never a cut-short
//!    datagram; on Linux 65,507 bytes arrive whole. The same payload
//!    written as a literal does not compile. On macOS, 20,000 bytes, past
//!    `net.inet.udp.maxdgram`, give the EMSGSIZE `InvalidError`.
//! 4. Port 0: a literal does not compile, and a computed one is an
//!    `InvalidError` before any lookup.
//! 5. `localhost` gets one datagram in all, with the port watched on
//!    127.0.0.1 and ::1, whichever address took it.
//! 6. `--target node` refuses the call at compile time.
//! 7. Under `lsc run --os-sandbox`, the rules derived from `net`
//!    leave the send working, and `--grant net.only=...` holds a
//!    send to another port back.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const LINE: &[u8] = b"lsc.test:1|c";

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused, so no test removes
/// anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("net_send_udp")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `lsc` in `dir`, with a cache of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// `source` built with `lsc build` into `dir`.
fn built(dir: &Path, source: &str) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(dir, &["build", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    dir.join("main")
}

fn run(exe: &Path, args: &[&str]) -> Output {
    Command::new(exe).args(args).output().unwrap()
}

/// A socket bound on `address`, a loopback address with port 0 for one the
/// kernel picks or a given port, or `None` where the host has no such
/// address (no IPv6 loopback) or another socket holds that port.
fn bound(address: &str) -> Option<UdpSocket> {
    let socket = UdpSocket::bind(address).ok()?;
    socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    Some(socket)
}

/// The next datagram `socket` takes, or `None` after `wait`.
fn received(socket: &UdpSocket, wait: Duration) -> Option<Vec<u8>> {
    socket.set_read_timeout(Some(wait)).unwrap();
    let mut buffer = vec![0u8; 70_000];
    match socket.recv(&mut buffer) {
        Ok(n) => Some(buffer[..n].to_vec()),
        // The wait ran out: Linux says EAGAIN, macOS too.
        Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => None,
        Err(e) => panic!("recv: {e}"),
    }
}

/// Sends `count` bytes to the host and port its arguments give: the
/// DogStatsD line when `count` is 0, no bytes when it is negative, else
/// that many `x`s. With a fourth argument, under a `net.only` of that port
/// and of the fifth argument's host, or the host itself. It prints `sent`,
/// `sandbox` for a `SandboxError`, `invalid: ` and the message for an
/// `InvalidError`, or another error's message.
const SEND: &str = r#"fn port(text: str) -> Port | null:
  n = int.parse(text)
  if n is int and n >= 0 and n <= 65535: return Port(n)
  null

fn send[net](host: str, to: Port, data: Bytes) -> null | IoError:
  sent <= net.sendUdp(host, to, data)
  sent

fn sendWithin[net](
  host: str
  to: Port
  data: Bytes
  allowed_host: str
  allowed: Port | null
) -> null | IoError:
  if allowed is Port:
    narrowed <= send[net.only(allowed_host, allowed)](host, to, data)
    return narrowed
  whole <= send[net](host, to, data)
  whole

fn main[net, args, log]():
  given = args.list()
  host = given.get(0) ?: ""
  to = port(given.get(1) ?: "")
  count = int.parse(given.get(2) ?: "0")
  if to is null or count is ParseError:
    _ <= log.out("usage: host port count [allowed [allowed-host]]")
    return
  let data = "x".repeat(count).bytes()
  if count == 0: now data = "lsc.test:1|c".bytes()
  allowed_host = given.get(4) ?: host
  sent <= sendWithin[net](host, to, data, allowed_host, port(given.get(3) ?: ""))
  if sent is SandboxError:
    _ <= log.out("sandbox")
  elif sent is InvalidError:
    _ <= log.out("invalid: " + sent.message)
  elif sent is IoError:
    _ <= log.out(sent.message)
  else:
    _ <= log.out("sent")
"#;

fn send(dir: &Path) -> PathBuf {
    built(dir, SEND)
}

#[test]
fn a_dogstatsd_line_reaches_ipv4_and_ipv6_loopback() {
    let dir = fresh("loopback");
    let exe = send(&dir);
    let mut tried = 0;
    for (host, address) in [("127.0.0.1", "127.0.0.1:0"), ("::1", "[::1]:0")] {
        let Some(socket) = bound(address) else {
            eprintln!("net_send_udp: no {host} here; skipped");
            continue;
        };
        tried += 1;
        let port = socket.local_addr().unwrap().port().to_string();
        let out = run(&exe, &[host, &port, "0"]);
        assert!(out.status.success(), "{host}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "sent\n", "{host}: {}", text(&out.stderr));
        let got = received(&socket, Duration::from_secs(5));
        assert_eq!(got.as_deref(), Some(LINE), "{host}: the datagram");
    }
    assert!(tried >= 1, "no loopback address could be bound");
}

#[test]
fn a_narrowed_net_of_another_port_sends_nothing() {
    let dir = fresh("narrowed");
    let exe = send(&dir);
    let socket = bound("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port();
    let other = if port == 65535 { 65534 } else { port + 1 };
    let out = run(&exe, &["127.0.0.1", &port.to_string(), "0", &other.to_string()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "sandbox\n");
    assert_eq!(received(&socket, Duration::from_millis(500)), None, "nothing arrives");

    // A narrowing of the right port on another host refuses it too.
    let out = run(&exe, &["127.0.0.1", &port.to_string(), "0", &port.to_string(), "127.0.0.2"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "sandbox\n", "{}", text(&out.stderr));
    assert_eq!(received(&socket, Duration::from_millis(500)), None, "nothing arrives");

    // The narrowing matches the host as written, never what it resolves
    // to: `localhost` does not let a send to 127.0.0.1 through.
    let out = run(&exe, &["127.0.0.1", &port.to_string(), "0", &port.to_string(), "localhost"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "sandbox\n", "{}", text(&out.stderr));
    assert_eq!(received(&socket, Duration::from_millis(500)), None, "nothing arrives");

    // The narrowing that names the host and port lets the same send through.
    let allowed = run(&exe, &["127.0.0.1", &port.to_string(), "0", &port.to_string()]);
    assert_eq!(text(&allowed.stdout), "sent\n", "{}", text(&allowed.stderr));
    assert_eq!(received(&socket, Duration::from_secs(5)).as_deref(), Some(LINE));
}

/// A name with an IPv6 and an IPv4 address gets one datagram, at the first
/// address that takes it, never one at each: the docs' reason to write
/// `"127.0.0.1"` for a local agent. The test watches the port on 127.0.0.1
/// and, where the host has IPv6 loopback, on ::1, whatever `localhost`
/// names, so every address LightScript's resolver could give is watched
/// and exactly one datagram must arrive in all. Where another socket holds
/// the port on ::1, it skips before sending, since that socket could take
/// the datagram unseen.
#[test]
fn localhost_gets_one_datagram_at_one_address() {
    let dir = fresh("localhost");
    let exe = send(&dir);
    let four = bound("127.0.0.1:0").unwrap();
    let port = four.local_addr().unwrap().port();
    let six = if bound("[::1]:0").is_some() {
        match bound(&format!("[::1]:{port}")) {
            Some(socket) => Some(socket),
            None => {
                eprintln!("net_send_udp: [::1]:{port} is taken; skipped before sending");
                return;
            }
        }
    } else {
        eprintln!("net_send_udp: no IPv6 loopback here; only 127.0.0.1 can take the datagram");
        None
    };
    // For the log only: what the system's own lookup says `localhost`
    // names, which NSS modules such as myhostname can make differ from
    // what LightScript's resolver reads in /etc/hosts. The assertion
    // below holds either way.
    use std::net::ToSocketAddrs;
    let named: Vec<_> = ("localhost", port).to_socket_addrs().map(|a| a.collect()).unwrap_or_default();
    if !(named.iter().any(|a| a.is_ipv4()) && named.iter().any(|a| a.is_ipv6())) {
        eprintln!(
            "net_send_udp: the system lookup names {named:?} for localhost here, not one address of each family"
        );
    }
    let out = run(&exe, &["localhost", &port.to_string(), "0"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "sent\n", "{}", text(&out.stderr));
    // Every datagram either socket takes within a second.
    let mut got = Vec::new();
    for socket in [Some(&four), six.as_ref()].into_iter().flatten() {
        while let Some(datagram) = received(socket, Duration::from_millis(1000)) {
            got.push(datagram);
        }
    }
    assert_eq!(got, vec![LINE.to_vec()], "one datagram in all");
}

/// No datagram goes to port 0: a literal does not compile, a computed one
/// fails when it runs.
#[test]
fn port_zero_is_refused() {
    let dir = fresh("zero");
    let exe = send(&dir);
    let out = run(&exe, &["127.0.0.1", "0", "0"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "invalid: the UDP port must be between 1 and 65535\n");
    // Before any lookup: a host that cannot resolve gets the same refusal,
    // not hostNotFound.
    let out = run(&exe, &["nohost.invalid", "0", "0"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "invalid: the UDP port must be between 1 and 65535\n");

    std::fs::write(
        dir.join("zero.lsc"),
        "fn main[net, log]():\n  sent <= net.sendUdp(\"127.0.0.1\", Port(0), \"a:1|c\".bytes())\n  if sent is IoError: _ <= log.out(sent.message)\n",
    )
    .unwrap();
    let out = lsc(&dir, &["check", "zero.lsc"]);
    assert!(!out.status.success(), "the check passed");
    assert!(text(&out.stderr).contains("`net.sendUdp` cannot send to port 0"), "{}", text(&out.stderr));
}

/// An empty payload is a datagram of no bytes, which arrives as one.
#[test]
fn an_empty_payload_sends_an_empty_datagram() {
    let dir = fresh("empty");
    let exe = send(&dir);
    let socket = bound("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port().to_string();
    let out = run(&exe, &["127.0.0.1", &port, "-1"]);
    assert_eq!(text(&out.stdout), "sent\n", "{}", text(&out.stderr));
    assert_eq!(received(&socket, Duration::from_secs(5)), Some(Vec::new()));
}

/// The checker wants `net`, and target `dom` has no `net.sendUdp`.
#[test]
fn it_needs_net_and_no_page_has_it() {
    let dir = fresh("checker");
    let call = "  sent <= net.sendUdp(\"127.0.0.1\", Port(8125), \"a:1|c\".bytes())\n  if sent is IoError: _ <= log.out(sent.message)\n";
    std::fs::write(dir.join("main.lsc"), format!("fn main[log]():\n{call}")).unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "the check passed");
    assert!(text(&out.stderr).contains("`net.sendUdp` needs `net`"), "{}", text(&out.stderr));

    std::fs::write(dir.join("main.lsc"), format!("fn main[net, log]():\n{call}")).unwrap();
    let out = lsc(&dir, &["check", "--target", "dom", "main.lsc"]);
    assert!(!out.status.success(), "the dom check passed");
    assert!(text(&out.stderr).contains("target `dom` has no `net.sendUdp`"), "{}", text(&out.stderr));
}

#[test]
fn a_payload_past_one_datagram_fails_and_sends_nothing() {
    let dir = fresh("oversize");
    let exe = send(&dir);
    let socket = bound("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port().to_string();
    let out = run(&exe, &["127.0.0.1", &port, "65508"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "invalid: UDP datagram is 65508 bytes; the limit is 65507\n");
    assert_eq!(received(&socket, Duration::from_millis(500)), None, "nothing arrives");

    // Linux's loopback takes the largest datagram whole; macOS refuses one
    // past `net.inet.udp.maxdgram` (9,216 bytes by default) with EMSGSIZE.
    if cfg!(target_os = "linux") {
        let out = run(&exe, &["127.0.0.1", &port, "65507"]);
        assert_eq!(text(&out.stdout), "sent\n", "{}", text(&out.stderr));
        let got = received(&socket, Duration::from_secs(5)).expect("the largest datagram arrives");
        assert_eq!(got.len(), 65507);
        assert!(got.iter().all(|&b| b == b'x'));
    }
    if cfg!(target_os = "macos") {
        let limit = Command::new("sysctl").args(["-n", "net.inet.udp.maxdgram"]).output().unwrap();
        let limit: usize = text(&limit.stdout).trim().parse().unwrap();
        if limit < 20_000 {
            let out = run(&exe, &["127.0.0.1", &port, "20000"]);
            assert!(out.status.success(), "{}", text(&out.stderr));
            assert_eq!(
                text(&out.stdout),
                "invalid: UDP datagram is 20000 bytes, too long for this system or its route (EMSGSIZE)\n"
            );
            assert_eq!(received(&socket, Duration::from_millis(500)), None, "nothing arrives");
        } else {
            eprintln!("net_send_udp: net.inet.udp.maxdgram is {limit} here; the EMSGSIZE case did not run");
        }
    }
}

#[test]
fn a_literal_payload_past_one_datagram_does_not_compile() {
    let dir = fresh("literal");
    let source = format!(
        "fn main[net, log]():\n  sent <= net.sendUdp(\"127.0.0.1\", Port(8125), \"{}\".bytes())\n  if sent is IoError: _ <= log.out(sent.message)\n",
        "x".repeat(65508)
    );
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "the check passed");
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("`net.sendUdp` sends at most 65507 bytes in one datagram; this payload is 65508"),
        "{stderr}"
    );

    // One byte less compiles.
    let source = format!(
        "fn main[net, log]():\n  sent <= net.sendUdp(\"127.0.0.1\", Port(8125), \"{}\".bytes())\n  if sent is IoError: _ <= log.out(sent.message)\n",
        "x".repeat(65507)
    );
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}

#[test]
fn the_node_target_refuses_it_at_compile_time() {
    let dir = fresh("node");
    std::fs::write(dir.join("main.lsc"), SEND).unwrap();
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.js"]);
    assert!(!out.status.success(), "the node build succeeded");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("`net.sendUdp` is native only for now"), "{stderr}");
    assert!(stderr.contains("help: build for native Linux or macOS"), "{stderr}");
    assert!(!dir.join("main.js").exists(), "the node build wrote main.js");
}

/// The OS sandbox's rules for `net` (Landlock's, which hold TCP only, and
/// seccomp's, which refuse a socket only without `net`) let the datagram
/// out; a launch grant of another port holds it back in the language.
#[cfg(target_os = "linux")]
#[test]
fn the_os_sandbox_lets_a_granted_send_through() {
    let dir = fresh("sandbox");
    std::fs::write(dir.join("main.lsc"), SEND).unwrap();
    let socket = bound("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port().to_string();
    let out = lsc(&dir, &["run", "--os-sandbox", "main.lsc", "--", "127.0.0.1", &port, "0"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "sent\n", "{}", text(&out.stderr));
    assert_eq!(received(&socket, Duration::from_secs(5)).as_deref(), Some(LINE));
    // Where the kernel lacks Landlock or seccomp, the run warns and goes on
    // with what it has, so the send above proves nothing about the missing
    // rules. The grant's checks below are the language's own, and hold
    // either way.
    if text(&out.stderr).contains("--os-sandbox") {
        eprintln!(
            "net_send_udp: the OS sandbox is incomplete here, so the kernel rules went unchecked: {}",
            text(&out.stderr)
        );
    }

    let grant = format!("net.only=127.0.0.1:{port}");
    let granted =
        ["run", "--os-sandbox", "--grant", &grant, "--grant", "args", "--grant", "log", "main.lsc", "--"];
    let mut args = granted.to_vec();
    args.extend(["127.0.0.1", &port, "0"]);
    let out = lsc(&dir, &args);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "sent\n", "{}", text(&out.stderr));
    assert_eq!(received(&socket, Duration::from_secs(5)).as_deref(), Some(LINE));

    // A send to a port the grant leaves out: refused, and nothing reaches
    // the socket bound there.
    let refused = bound("127.0.0.1:0").unwrap();
    let other = refused.local_addr().unwrap().port().to_string();
    let mut args = granted.to_vec();
    args.extend(["127.0.0.1", &other, "0"]);
    let out = lsc(&dir, &args);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "sandbox\n", "{}", text(&out.stderr));
    assert_eq!(received(&refused, Duration::from_millis(500)), None, "nothing arrives");
}
