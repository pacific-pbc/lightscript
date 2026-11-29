//! Deterministic native TCP sockaddr formatting. The fixture changes only
//! successful getpeername results, retaining the real TCP peer's port.
//! No routed IPv6 address or network-interface configuration is needed.
#![cfg(any(target_os = "linux", target_os = "macos"))]

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::net::{TcpListener, TcpStream};
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

struct Fixture {
    words: [u16; 8],
    scope: u32,
    expected: &'static str,
}

const FIXTURES: &[Fixture] = &[
    // Equal two-word runs: the leftmost wins.
    Fixture { words: [0x2001, 0, 0, 1, 0, 0, 1, 1], scope: 0, expected: "2001::1:0:0:1:1" },
    // A longer later run wins over an earlier two-word run.
    Fixture { words: [0x2001, 0, 0, 1, 0, 0, 0, 1], scope: 0, expected: "2001:0:0:1::1" },
    Fixture {
        words: [0x2001, 0xdb8, 0xabcd, 0x12, 0x34, 0x56, 0x78, 0x9a],
        scope: 0,
        expected: "2001:db8:abcd:12:34:56:78:9a",
    },
    Fixture { words: [0; 8], scope: 0, expected: "::" },
    Fixture { words: [0, 0, 0, 0, 0, 0, 0, 1], scope: 0, expected: "::1" },
    Fixture { words: [0, 0, 0, 0, 0, 0xffff, 0x7f00, 1], scope: 0, expected: "::ffff:127.0.0.1" },
    Fixture { words: [0, 0, 0, 0, 0, 0, 0x0102, 0x0304], scope: 0, expected: "::1.2.3.4" },
    Fixture { words: [0xfe80, 0, 0, 0, 0, 0, 0, 1], scope: 7, expected: "fe80::1%7" },
    // The scope rule is fe80::/10, not just fe80::/16.
    Fixture { words: [0xfebf, 0, 0, 0, 0, 0, 0, 1], scope: 42, expected: "febf::1%42" },
    Fixture { words: [0xfec0, 0, 0, 0, 0, 0, 0, 1], scope: 7, expected: "fec0::1" },
    Fixture { words: [0x2001, 0xdb8, 0, 0, 0, 0, 0, 1], scope: 9, expected: "2001:db8::1" },
    Fixture { words: [0xfe80, 0, 0, 0, 0, 0, 0, 1], scope: 0, expected: "fe80::1" },
];

fn fresh() -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("peer-address-format-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn bounded_output(mut child: Child, timeout: Duration) -> Output {
    let deadline = Instant::now() + timeout;
    loop {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output().unwrap();
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let out = child.wait_with_output().unwrap();
            panic!("formatter fixture exceeded {timeout:?}: {}", String::from_utf8_lossy(&out.stderr));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn native_sockaddr_formatting_is_canonical_and_scope_is_link_local_only() {
    let dir = fresh();
    let compiler = patched_runtime::runtime_home(&dir.join("home"), |runtime| {
        let path = runtime.join("streams.lsc");
        let original = std::fs::read_to_string(&path).unwrap();
        // This point is after workerCall, the getpeername error handling and
        // allocation. The fixture never turns a failed query into a success,
        // and changes neither the handle nor the peer's network-order port.
        let needle = "  address = packet.offset(16)\n  text = rt.data(buffer)";
        assert_eq!(original.matches(needle).count(), 1);
        let mut injected = String::from("  address = packet.offset(16)\n");
        // sockaddr_in6 has a one-byte family after its length on Darwin,
        // versus a native-endian two-byte family on Linux.
        if cfg!(target_os = "macos") {
            injected.push_str(
                "  address.store(uint8, 28)\n  address.offset(1).store(uint8, inet6().to(uint8, wrap))\n",
            );
        } else {
            injected.push_str("  address.store(uint16, inet6().to(uint16, wrap))\n");
        }
        injected.push_str(
            "  fixtureCounter = rt.global(int, 1, \"lsc.test.peer_address_fixture\")\n  fixtureIndex = fixtureCounter.load(int)\n  fixtureCounter.store(int, fixtureIndex.add(1, wrap))\n",
        );
        for (index, fixture) in FIXTURES.iter().enumerate() {
            injected.push_str(&format!("  if fixtureIndex == {index}:\n"));
            for (word_index, word) in fixture.words.iter().enumerate() {
                injected.push_str(&format!(
                    "    address.offset({}).store(uint8, {})\n    address.offset({}).store(uint8, {})\n",
                    8 + word_index * 2,
                    word >> 8,
                    9 + word_index * 2,
                    word & 255,
                ));
            }
            injected.push_str(&format!("    address.offset(24).store(uint32, {})\n", fixture.scope));
        }
        injected.push_str("  text = rt.data(buffer)");
        std::fs::write(path, original.replacen(needle, &injected, 1)).unwrap();
    });
    let source = dir.join("main.lsc");
    let exe = dir.join("main");
    let mut program = String::from("fn main[stdio, log]() -> null | IoError:\n");
    for index in 0..FIXTURES.len() {
        program.push_str(&format!(
            "  p{index} = stdio.input.peerAddress()!\n  _ <= log.out(f'${{p{index}.ip}} ${{p{index}.port.number}}')\n"
        ));
    }
    program.push_str("  null\n");
    std::fs::write(&source, program).unwrap();
    // One patched compiler and one program for every fixture. Compiler output
    // is small; give compilation a separate bound from the runtime assertions.
    let compilation = Command::new(compiler)
        .args(["build", "--dev", source.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let out = bounded_output(compilation, Duration::from_secs(180));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(exe.is_file(), "compiler did not write {}", exe.display());

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = TcpStream::connect_timeout(&listener.local_addr().unwrap(), Duration::from_secs(5)).unwrap();
    let expected_port = client.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let accepted = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "fixture TCP connection was never accepted");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("fixture TCP accept: {e}"),
        }
    };
    let fd: OwnedFd = accepted.into();
    let child = Command::new(exe)
        .stdin(Stdio::from(fd))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let out = bounded_output(child, Duration::from_secs(20));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let expected: String =
        FIXTURES.iter().map(|fixture| format!("{} {expected_port}\n", fixture.expected)).collect();
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

/// Exercise the actual Node normalization helper with deterministic OS
/// interface metadata. Real CI interfaces need not have a link-local address.
#[test]
fn node_scopes_are_numeric_link_local_only_and_never_invented() {
    let available = Command::new("node").arg("--version").output().is_ok();
    assert!(available || std::env::var_os("CI").is_none(), "CI needs Node");
    if !available {
        return;
    }
    let source = include_str!("../compiler/lsc2/carried/jsgen-runtime-net.js");
    let start = source.find("function $peerAddressIp(ip) {").unwrap();
    let end = source[start..].find("\n}\n").unwrap() + start + 3;
    let mut js = String::from(
        r#"
const $apply = Reflect.apply;
const $ObjectKeys = Object.keys;
const $peerIndexOf = String.prototype.indexOf;
const slice = String.prototype.slice;
const $cut = (s, a, b) => $apply(slice, s, [a, b]);
const $peerInterfaces = () => ({
  ethFixture: [{ family: "IPv4", address: "127.0.0.1" }, { family: "IPv6", scopeid: 42 }],
  ipv4Only: [{ family: "IPv4", address: "127.0.0.1" }],
});
"#,
    );
    js.push_str(&source[start..end]);
    js.push_str(
        r#"
const cases = [
  ["127.0.0.1", "127.0.0.1"], ["::1", "::1"],
  ["::ffff:127.0.0.1", "::ffff:127.0.0.1"],
  ["fe80::1%ethFixture", "fe80::1%42"],
  ["febf::1%0007", "febf::1%7"], ["fe80::1%0", "fe80::1"],
  ["fe80::1%4294967295", "fe80::1%4294967295"],
  ["fec0::1%ethFixture", "fec0::1"], ["2001:db8::1%9", "2001:db8::1"],
  ["fe80::1%missing", null], ["fe80::1%ipv4Only", null],
  ["fe80::1%4294967296", null],
];
// Captured string and Object operations still work after host mutation.
String.prototype.indexOf = () => { throw Error("poisoned indexOf"); };
String.prototype.slice = () => { throw Error("poisoned slice"); };
Object.keys = () => { throw Error("poisoned keys"); };
for (let i = 0; i < cases.length; i++) {
  const got = $peerAddressIp(cases[i][0]);
  if (got !== cases[i][1]) throw Error(`case ${i}: ${got} != ${cases[i][1]}`);
}
"#,
    );
    let dir = fresh();
    let script = dir.join("scope.mjs");
    std::fs::write(&script, js).unwrap();
    let child =
        Command::new("node").arg(script).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let out = bounded_output(child, Duration::from_secs(20));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}
