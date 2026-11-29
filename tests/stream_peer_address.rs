//! TCP peer addresses: accepted IPv4 streams, IPv6, native/Node parity,
//! closed and unsupported handles, and the checker's non-waiting result.
#![cfg(unix)]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader};
use std::net::{TcpListener, TcpStream};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn fresh() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "peer-address-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn built(dir: &Path, source: &str, node: bool) -> PathBuf {
    let src = dir.join("main.lsc");
    let exe = dir.join(if node { "main.mjs" } else { "main" });
    std::fs::write(&src, source).unwrap();
    let mut args = vec!["build", "--dev"];
    if node {
        args.extend(["--target", "node", "--main"]);
    }
    args.extend([src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    let out = lsc(&args);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(
        exe.is_file(),
        "compiler did not write {}: {}",
        exe.display(),
        String::from_utf8_lossy(&out.stdout)
    );
    exe
}

fn command(exe: &Path, node: bool) -> Command {
    let mut cmd = Command::new(if node { Path::new("node") } else { exe });
    if node {
        cmd.arg(exe);
    }
    cmd
}

fn node_available() -> bool {
    let found = Command::new("node").arg("--version").output().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "CI needs Node");
    found
}

// These cases print only a few lines, well below a pipe's capacity, so
// waiting for exit before collecting output cannot block on a full pipe.
fn bounded_output(mut child: Child) -> Output {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output().unwrap();
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let out = child.wait_with_output().unwrap();
            panic!("peer-address case exceeded 20 seconds: {}", String::from_utf8_lossy(&out.stderr));
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

const ACCEPT: &str = r#"
fn main[listen, log]() -> null | IoError:
  server <= listen.tcp(Port(0))!
  _ <= log.out(server.port().number.text())
  conn <= server.accept(timeout_ms: 10000)!
  p = conn.peerAddress()!
  _ <= log.out(f'${p.ip} ${p.port.number}')
  again = conn.peerAddress()!
  _ <= log.out(f'${again.ip == p.ip} ${again.port.number == p.port.number}')
  now conn.close()
  closed = conn.peerAddress()
  _ <= log.out((closed is ClosedError).text())
  now server.close()
  null
"#;

#[test]
fn accepted_peer_is_clients_independently_known_ip_and_port() {
    for node in [false, true] {
        if node && !node_available() {
            continue;
        }
        let dir = fresh();
        let exe = built(&dir, ACCEPT, node);
        let mut child = command(&exe, node)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let port: u16 = line.trim().parse().expect("listener port");
        let client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let expected = client.local_addr().unwrap();
        line.clear();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, format!("{} {}\n", expected.ip(), expected.port()));
        line.clear();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "true true\n");
        line.clear();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "true\n");
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        drop(client);
    }
}

#[test]
fn ipv6_connected_peer_on_native_and_node() {
    let listener = match TcpListener::bind("[::1]:0") {
        Ok(l) => l,
        Err(e)
            if [std::io::ErrorKind::AddrNotAvailable, std::io::ErrorKind::Unsupported]
                .contains(&e.kind()) =>
        {
            return;
        }
        Err(e) => panic!("IPv6 bind: {e}"),
    };
    let address = listener.local_addr().unwrap();
    for node in [false, true] {
        if node && !node_available() {
            continue;
        }
        let source = format!(
            r#"
fn main[net, log]() -> null | IoError:
  conn <= net.connect("::1", Port({}))!
  p = conn.peerAddress()!
  _ <= log.out(f'${{p.ip}} ${{p.port.number}}')
  now conn.close()
  null
"#,
            address.port()
        );
        let dir = fresh();
        let exe = built(&dir, &source, node);
        let mut child = command(&exe, node).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        listener.set_nonblocking(true).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let accepted = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if child.try_wait().unwrap().is_some() || std::time::Instant::now() >= deadline {
                        let _ = child.kill();
                        let out = child.wait_with_output().unwrap();
                        panic!(
                            "client did not connect (node={node}): {}",
                            String::from_utf8_lossy(&out.stderr)
                        );
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => panic!("accept: {e}"),
            }
        };
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout), format!("::1 {}\n", address.port()));
        drop(accepted);
    }
}

#[test]
fn accepted_ipv6_stream_native_getpeername() {
    let listener = match TcpListener::bind("[::1]:0") {
        Ok(l) => l,
        Err(e)
            if [std::io::ErrorKind::AddrNotAvailable, std::io::ErrorKind::Unsupported]
                .contains(&e.kind()) =>
        {
            return;
        }
        Err(e) => panic!("IPv6 bind: {e}"),
    };
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let expected = client.local_addr().unwrap();
    let (accepted, _) = listener.accept().unwrap();
    let dir = fresh();
    let exe = built(
        &dir,
        r#"
fn main[stdio, log]() -> null | IoError:
  p = stdio.input.peerAddress()!
  _ <= log.out(f'${p.ip} ${p.port.number}')
  null
"#,
        false,
    );
    let fd: OwnedFd = accepted.into();
    let out = command(&exe, false).stdin(Stdio::from(fd)).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("{} {}\n", expected.ip(), expected.port()));
}

/// Passing the accepted dual-stack socket as stdin exercises the native
/// sockaddr formatter, rather than Rust formatting the value for LightScript.
#[test]
fn ipv4_mapped_peer_on_an_accepted_ipv6_socket() {
    let listener = match TcpListener::bind("[::]:0") {
        Ok(l) => l,
        Err(e)
            if [std::io::ErrorKind::AddrNotAvailable, std::io::ErrorKind::Unsupported]
                .contains(&e.kind()) =>
        {
            eprintln!("SKIP mapped peer: IPv6 is unavailable: {e}");
            return;
        }
        Err(e) => panic!("IPv6 wildcard bind: {e}"),
    };
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], listener.local_addr().unwrap().port()));
    let client = match TcpStream::connect_timeout(&address, std::time::Duration::from_secs(5)) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
            eprintln!("SKIP mapped peer: this IPv6 listener is IPv6-only: {e}");
            return;
        }
        Err(e) => panic!("IPv4 connection to dual-stack listener: {e}"),
    };
    let expected_port = client.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let (accepted, peer) = loop {
        match listener.accept() {
            Ok(pair) => break pair,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(std::time::Instant::now() < deadline, "connected mapped peer was never accepted");
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(e) => panic!("mapped accept: {e}"),
        }
    };
    assert!(peer.ip().is_ipv6(), "dual-stack socket should retain its IPv6 peer family: {peer}");
    let dir = fresh();
    let exe = built(
        &dir,
        r#"
fn main[stdio, log]() -> null | IoError:
  p = stdio.input.peerAddress()!
  _ <= log.out(f'${p.ip} ${p.port.number}')
  null
"#,
        false,
    );
    let fd: OwnedFd = accepted.into();
    let child = command(&exe, false)
        .stdin(Stdio::from(fd))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let out = bounded_output(child);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("::ffff:127.0.0.1 {expected_port}\n"));
}

#[test]
fn pipe_stdin_has_no_tcp_peer_on_native_and_node() {
    for node in [false, true] {
        if node && !node_available() {
            continue;
        }
        let dir = fresh();
        let exe = built(
            &dir,
            r#"
fn main[stdio, log]() -> null | IoError:
  p = stdio.input.peerAddress()
  if p is UnsupportedError:
    _ <= log.out(p.message)
  else:
    _ <= log.out("wrong peer result")
  null
"#,
            node,
        );
        let mut child = command(&exe, node)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // EOF does not turn the pipe into a socket or a locally closed Stream.
        drop(child.stdin.take());
        let out = bounded_output(child);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout), "the stream has no TCP peer address\n");
    }
}

const TRANSFERRED_TCP: &str = r#"
fn main[listen, net, proc, log]() -> null | IoError:
  server <= listen.tcp(Port(0))!
  client <= net.connect("127.0.0.1", server.port())!
  conn <= server.accept(timeout_ms: 10000)!
  before = conn.peerAddress()!
  _ <= log.out((before.ip == "127.0.0.1").text())
  child <= proc.start("/bin/true", args: [], stdin: conn)!
  after = conn.peerAddress()
  _ <= log.out((after is ClosedError).text())
  _ <= child.wait()
  now client.close()
  now server.close()
  null
"#;

#[test]
fn tcp_stream_given_to_a_child_has_no_peer_in_the_parent() {
    let dir = fresh();
    let exe = built(&dir, TRANSFERRED_TCP, false);
    let child = command(&exe, false)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let out = bounded_output(child);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "true\ntrue\n");
}

/// Node has no given-away state through this API yet: redirects, including
/// Stream stdin, are rejected by the compiler rather than silently ignored.
#[test]
fn node_refuses_transferring_a_tcp_stream_to_a_child() {
    let dir = fresh();
    let src = dir.join("main.lsc");
    let exe = dir.join("main.mjs");
    std::fs::write(&src, TRANSFERRED_TCP).unwrap();
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        exe.to_str().unwrap(),
    ]);
    assert!(!out.status.success(), "Node unexpectedly accepted a Stream stdin transfer");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("`stdin:`"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn unix_stream_is_unsupported_and_then_closed_on_both_backends() {
    for node in [false, true] {
        if node && !node_available() {
            continue;
        }
        let dir = fresh();
        let exe = built(
            &dir,
            r#"
fn main[fs, net, listen, log]() -> null | IoError:
  dir <= fs.makeTempDir("tcp-peer-")!
  path = dir + "/s"
  server <= listen.unix(path)!
  client <= net.unix(path)!
  conn <= server.accept()!
  p = conn.peerAddress()
  if p is UnsupportedError:
    _ <= log.out(p.message)
  else:
    _ <= log.out("wrong peer result")
  now conn.close()
  closed = conn.peerAddress()
  if closed is ClosedError:
    _ <= log.out(closed.message)
  else:
    _ <= log.out("wrong closed result")
  now client.close()
  now server.close()
  _ <= fs.removeTree(dir)
  null
"#,
            node,
        );
        let out = command(&exe, node).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "the stream has no TCP peer address\nthe stream is closed\n"
        );
    }
}

#[test]
fn checker_knows_peer_address_is_typed_non_waiting_and_fallible() {
    for (body, want) in [
        ("fn f(s: Stream) -> TcpPeer | IoError: s.peerAddress()\n", ""),
        ("fn f(s: Stream) -> TcpPeer | IoError: s.peerAddress(1)\n", "takes 0 arguments"),
        ("fn f(s: Stream):\n  s.peerAddress()\n", "is dropped"),
        ("fn f(s: Stream) -> TcpPeer | IoError:\n  p <= s.peerAddress()\n  p\n", "nothing to wait for"),
    ] {
        let dir = fresh();
        let src = dir.join("main.lsc");
        std::fs::write(&src, format!("{body}fn main(): pass\n")).unwrap();
        let out = lsc(&["check", src.to_str().unwrap()]);
        assert_eq!(out.status.success(), want.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
        assert!(String::from_utf8_lossy(&out.stderr).contains(want));
    }
}
