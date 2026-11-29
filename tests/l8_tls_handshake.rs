//! lib/tls_client's record layer, handshake and TlsStream (docs/l8-tls.md,
//! part 4).
//!
//! The package's public API never turns the certificate checks off (the
//! lead's ruling 3), so the first test builds an internal entry:
//! lib/tls_client's own files as one program, `pub` dropped, with
//! lib/tls_client/harness/handshake/servercert.lsc and signature.lsc in place
//! of the two hooks (lsc/tls's `serverKey` and `verifyCertificateVerify`),
//! which RFC 8448's RSA-1,024 certificate of 2016 would not pass, and that
//! directory's other files, whose main.lsc runs every case. It runs
//! natively, then on node, plain and under tests/golden_node.rs's
//! poisoned prelude with its `NET_UNPOISON`, as for any program that uses
//! `net`; every output must be native's, byte for byte. The cases:
//! 1. RFC 8448 section 3 through the state machine, byte for byte: the
//!    ClientHello's record, the handshake keys, the client's Finished
//!    record, the application keys, the client's data and close_notify
//!    records; and the same flight cut, padded and fed a byte at a time;
//! 2. the ClientHello's offers, and the checks of the ServerHello and of
//!    each record and message after it, each with the alert it gives and
//!    the alert record the client sends;
//! 3. handshakes with a test server for ChaCha20-Poly1305, ALPN,
//!    compatibility mode and a CertificateRequest;
//! 4. the connection after the handshake: KeyUpdate both ways, the limit
//!    of records under one key (at 4), alerts and close_notify, the bound
//!    on records and messages that carry no data, and the checks of a
//!    NewSessionTicket;
//! 5. `connectWith` and `TlsStream` over a Unix socket: RFC 8448's
//!    connection, a server that cuts it (a `ClosedError`), a
//!    flipped record, a read past its deadline, and a failed handshake.
//!
//! The second test builds the real hooks' program: lib/tls_client's own
//! files, `pub` dropped, its servercert.lsc and signature.lsc among them,
//! so the handshake checks the server through lsc/tls's `serverKey` and
//! `verifyCertificateVerify`, with the first test's test server and a test
//! PKI whose Ed25519 leaf signs the CertificateVerify
//! (lib/tls_client/harness/real).
//!
//! The third test is a program that imports lsc/tls_client as a package and
//! calls `connect` as any caller does, with the package's own hooks, its
//! own random values, against a TLS 1.2 server and with an IP address for
//! a host. tests/l8_tls_live.rs connects to real servers.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

// The wipe test's program, held still while `occurrences` reads it.
#[cfg(target_os = "linux")]
#[path = "support/stopped.rs"]
mod stopped;

use std::io::Read;
use std::os::raw::c_long;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::time::Duration;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// A raw string constant of tests/golden_node.rs, so that the poisoned
/// runs poison exactly the same built-ins.
fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

/// The poisoned copy of `script`: the prelude, then `NET_UNPOISON`, as
/// tests/golden_node.rs runs a program that grants `net` or `listen`
/// (both programs here do: they talk over a Unix socket).
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    let prelude = golden_const("POISON_PRELUDE");
    let unpoison = golden_const("NET_UNPOISON");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{unpoison}\n{after}")).unwrap();
    out
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l8-tls-handshake")
        .join(format!("{name}-{}", std::process::id()));
    if directory.exists() {
        std::fs::remove_dir_all(&directory).unwrap();
    }
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A path for a Unix socket, short enough for the 104 bytes macOS allows:
/// in the system's temporary directory, not the target directory.
fn socket(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("lsc-tls-{}-{label}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

/// lib/tls_client's manifest as a program's: named `name`, declaring
/// `capabilities`, its dependencies' paths made absolute.
fn manifest(name: &str, capabilities: &str) -> String {
    let library = root().join("lib/tls_client");
    let manifest = std::fs::read_to_string(library.join("package.lsc")).unwrap();
    assert!(
        manifest.contains("capabilities: [random, clock]"),
        "lib/tls_client's manifest changed: {manifest}"
    );
    let mut manifest = manifest
        .replace("name: \"lsc/tls_client\"", &format!("name: \"{name}\""))
        .replace("capabilities: [random, clock]", &format!("capabilities: [{capabilities}]"));
    while let Some(at) = manifest.find("path: \"../") {
        let from = at + "path: \"".len();
        let end = from + manifest[from..].find('"').unwrap();
        let absolute = library.join(&manifest[from..end]).canonicalize().unwrap();
        manifest.replace_range(from..end, absolute.to_str().unwrap());
    }
    manifest
}

/// A program of lib/tls_client's sources, `pub` dropped (a program has no
/// exports), but for `library_skips`, then every file of each harness
/// directory of `harnesses` but for the ones named beside it, declaring
/// `capabilities`. Its dependency `tls` is lib/tls, as the package's is.
fn harness_program(
    name: &str,
    capabilities: &str,
    library_skips: &[&str],
    harnesses: &[(&str, &[&str])],
) -> PathBuf {
    let directory = scratch(name);
    let library = root().join("lib/tls_client");
    for entry in std::fs::read_dir(&library).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap().to_string();
        if !file.ends_with(".lsc") || file == "package.lsc" || library_skips.contains(&file.as_str()) {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let source = format!("\n{source}").replace("\npub ", "\n");
        std::fs::write(directory.join(&file), &source[1..]).unwrap();
    }
    for (harness, skips) in harnesses {
        for entry in std::fs::read_dir(library.join("harness").join(harness)).unwrap() {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_str().unwrap().to_string();
            if file.ends_with(".lsc") && !skips.contains(&file.as_str()) {
                assert!(!directory.join(&file).exists(), "{file} is in two of the program's sources");
                std::fs::copy(&path, directory.join(&file)).unwrap();
            }
        }
    }
    std::fs::write(directory.join("package.lsc"), manifest("lsc/tls_handshake_test", capabilities)).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// The internal entry's program: lib/tls_client's sources but for the two
/// hooks, then every file of lib/tls_client/harness/handshake, whose
/// servercert.lsc and signature.lsc take the hooks' places.
fn handshake_program() -> PathBuf {
    harness_program(
        "program",
        "log, net, listen, task, args, random, clock",
        &["servercert.lsc", "signature.lsc"],
        &[("handshake", &[])],
    )
}

/// The real hooks' program: all of lib/tls_client's sources, its
/// servercert.lsc and signature.lsc among them, then
/// lib/tls_client/harness/handshake's test server and shared checks but
/// not its stubs or its main.lsc, then lib/tls_client/harness/real, whose
/// main.lsc runs the cases.
fn real_program() -> PathBuf {
    harness_program(
        "real",
        "log, net, listen, task, args, random, clock",
        &[],
        &[("handshake", &["main.lsc", "servercert.lsc", "signature.lsc"]), ("real", &[])],
    )
}

/// Runs the program in `directory` natively, then on node, plain and
/// poisoned, each with a Unix socket's path as its argument: every run
/// must succeed and print native's output. Gives native's.
fn same_on_native_and_node(name: &str, directory: &Path) -> String {
    let path = socket(&format!("{name}-native"));
    let native = succeeded(invoke(directory, &["run", "--dev", ".", "--", path.to_str().unwrap()]));
    let _ = std::fs::remove_file(&path);
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return native;
    }
    let script = directory.join("program.mjs");
    succeeded(invoke(
        directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    for (label, script) in [("node", script.clone()), ("poisoned", poisoned(&script))] {
        let path = socket(&format!("{name}-{label}"));
        let node =
            succeeded(Command::new("node").arg(&script).arg(&path).current_dir(directory).output().unwrap());
        let _ = std::fs::remove_file(&path);
        assert_eq!(node, native, "{}: standard output", script.display());
    }
    native
}

/// Lines the cases must print: L8's negatives (docs/l8-tls.md, "Tests")
/// that need no real server, among the rest.
const REQUIRED: [&str; 35] = [
    "TLS over TCP preserves peer address and closes it with the stream",
    "the ClientHello with a P-256 key: groups X25519 then secp256r1, a key share on each",
    "secp256r1, a server with no X25519, TLS_AES_128_GCM_SHA256: done",
    "secp256r1, a server with no X25519, TLS_CHACHA20_POLY1305_SHA256 in compatibility mode: done",
    "a HelloRetryRequest for secp256r1, offered: illegal_parameter (47): the server sent a HelloRetryRequest for a secp256r1 key share, which the ClientHello already holds",
    "a secp256r1 key share of 64 bytes: illegal_parameter (47): the server's secp256r1 key share is 64 bytes, not 65",
    "a secp256r1 key share off the curve: illegal_parameter (47): the server's secp256r1 key share gives no shared secret: crypto.p256Ecdh: the public key is not a point of P-256",
    "a secp256r1 key share of 32 bytes: illegal_parameter (47): the server's secp256r1 key share is 32 bytes, not 65",
    "a secp256r1 key share with x = p: illegal_parameter (47): the server's secp256r1 key share gives no shared secret: crypto.p256Ecdh: the public key has a coordinate that is not below p",
    "a secp256r1 key share of (0, 0), off the curve: illegal_parameter (47): the server's secp256r1 key share gives no shared secret: crypto.p256Ecdh: the public key is not a point of P-256",
    "a compressed secp256r1 key share, padded: illegal_parameter (47): the server's secp256r1 key share gives no shared secret: crypto.p256Ecdh: the public key does not start with 04, an uncompressed point",
    "a handshake of 1,114,112 bytes of records, 68 of them padded: done",
    "a handshake of 1,114,113 bytes of records: unexpected_message (10): the server sent more than 1114112 bytes of records in the handshake",
    "the trace's flight a byte a record, each padded to 16,385 bytes: unexpected_message (10): the server sent more than 1114112 bytes of records in the handshake",
    "RFC 8448 section 3: the ClientHello, the keys, the client's Finished, data and close_notify are the trace's, byte for byte",
    "a server Finished with one byte flipped: decrypt_error (51): ",
    "the flight's record with a ciphertext byte flipped: bad_record_mac (20): ",
    "a data record with a byte flipped: bad_record_mac (20): ",
    "a Certificate before the EncryptedExtensions: unexpected_message (10): ",
    "a Finished with no CertificateVerify: unexpected_message (10): ",
    "the alert close_notify for the ClientHello: close_notify (0): the server sent the alert close_notify (0) in answer to the ClientHello: it shares no TLS version, cipher suite or group with lsc/tls",
    "an empty alert record: unexpected_message (10): the server sent an empty alert record",
    "a sealed record of 16,641 bytes: record_overflow (22): ",
    "a record of 16,386 bytes of plaintext: record_overflow (22): ",
    "a HelloRetryRequest for secp256r1: illegal_parameter (47): the server sent a HelloRetryRequest for a key share on secp256r1 (0x0017), and lsc/tls offers only X25519 and sends no second ClientHello",
    "a TLS 1.2 ServerHello with the downgrade sentinel: illegal_parameter (47): ",
    "a TLS 1.3 ServerHello with legacy_version 0x0304: illegal_parameter (47): ",
    "an ALPN protocol with a line break in its name: illegal_parameter (47): the server chose the ALPN protocol \"h3\\x0a[ok] fake log line\\x1b[2J\\x22\\x5c\\xc3\\xa9\", which",
    "33 user_canceled alerts in a row: unexpected_message (10): ",
    "33 NewSessionTickets in one record: unexpected_message (10): ",
    "a NewSessionTicket in 33 records: unexpected_message (10): ",
    "16 KeyUpdates, 15 NewSessionTickets, a user_canceled and an empty record: unexpected_message (10): ",
    "4,096 empty NewSessionTickets in one record: decode_error (50): ",
    "a Stream: RFC 8448's connection, byte for byte, from connect to close_notify each way",
    "a Stream that ends after the data: IoError(closed): ",
];

#[test]
fn the_handshake_cases_pass_natively_and_on_node() {
    let directory = handshake_program();
    let output = same_on_native_and_node("cases", &directory);
    assert!(output.ends_with("all cases passed\n"), "{output}");
    for line in REQUIRED {
        assert!(output.lines().any(|l| l.starts_with(line)), "no line starts with {line:?}:\n{output}");
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// Lines the real hooks' cases must print, each with its alert.
const REAL_REQUIRED: [&str; 11] = [
    "the test root by parseRoots, ed25519: done",
    "one Config kept, a handshake inside the leaf's validity: done",
    "the same Config, a handshake after the leaf expires: certificate_expired (45): ",
    "connect, with the clock's time and its own random values: done",
    "a host the leaf does not name: bad_certificate (42): ",
    "roots narrowed to a root that does not anchor the chain: unknown_ca (48): ",
    "a distrusted root among the roots: internal_error (80): ",
    "a time after the leaf expires: certificate_expired (45): ",
    "an Ed25519 signature by another key: decrypt_error (51): ",
    "an Ed25519 key's signature sent as scheme 1027: decrypt_error (51): ",
    "RSASSA-PKCS1-v1_5 scheme 1025 in a CertificateVerify: illegal_parameter (47): ",
];

/// The handshake with the hooks a program that imports lsc/tls_client
/// gets, lsc/tls's `serverKey` and `verifyCertificateVerify`, and a test
/// server whose Ed25519 leaf signs its CertificateVerify: the chain, the
/// host, the roots (made by `tls.parseRoots` and by hand, narrowed, with a
/// distrusted root, empty), the time, one `Config` kept for handshakes at
/// several times, each wrong scheme and signature, and `connect` itself on
/// a Unix socket, with its own random values and the clock's time.
#[test]
fn the_real_hooks_check_the_server_natively_and_on_node() {
    let directory = real_program();
    let output = same_on_native_and_node("real", &directory);
    assert!(output.ends_with("all real hook cases passed\n"), "{output}");
    for line in REAL_REQUIRED {
        assert!(output.lines().any(|l| l.starts_with(line)), "no line starts with {line:?}:\n{output}");
    }
    let _ = std::fs::remove_dir_all(&directory);
}

const PUBLIC_MAIN: &str = concat!(
    r#"// lsc/tls_client's public API, as a program that imports it uses it:
// `config` and `connect`, with the package's own hooks and random values,
// and lsc/tls's `Roots`.
import tls
import tls_client

// A record from the client: its header, then its fragment.
fn readRecord(conn: Stream) -> Bytes | null:
  mut got = Bytes.withCapacity(512)
  let want = 5
  let rounds = 0
  while got.length() < want and rounds < 1000:
    chunk <= conn.read(max: want - got.length(), timeout_ms: 5000)
    if chunk is IoError: return null
    if chunk is null: return null
    now got.append(chunk)
    if got.length() == 5: now want = 5 + int(got.u16Be(3) ?: uint16(0))
    now rounds = rounds + 1
  got

// A server that answers the ClientHello with a TLS 1.2 ServerHello, and
// gives the ClientHello's record and the client's answer.
fn olderServer(conn: Stream) -> str:
  let c = conn
  hello = readRecord(c).await ?: Bytes.withCapacity(0)
  random = "1111111111111111111111111111111111111111111111111111111111111111"
  sh = Bytes.fromHex("160303002a" + "02000026" + "0303" + random + "00" + "c02f" + "00") ?: Bytes.withCapacity(0)
  w <= c.write(sh)
  answer = readRecord(c).await ?: Bytes.withCapacity(0)
  now c.close()
  let sni = "no server_name"
  if hello.hex().contains("000b6578616d706c652e636f6d"): now sni = "server_name example.com"
  "a record of " + (hello.slice(0, 3) ?: Bytes()).hex() + " with " + sni + "; the client's answer: " + answer.hex()

// A server that reads until the client closes.
fn silentServer(conn: Stream) -> str:
  let c = conn
  got <= c.read(max: 100, timeout_ms: 5000)
  now c.close()
  if got is null: return "the client sent nothing and closed"
  if got is IoError: return got.message
  "the client sent " + got.hex()

fn describe(result: tls_client.TlsStream | tls.TlsError | IoError) -> str:
  if result is tls.TlsError: return "TlsError(alert: " + result.alert.text() + "): " + result.message
  if result is IoError: return "IoError(" + kindOf(result) + "): " + result.message
  "a connection, ALPN " + (result.alpn ?: "none")

fn main[log, net, listen, task, args, random, clock]() -> int in 0..255:
  path = args.list().get(0) ?: return 2
  l <= listen.unix(path)
  if l is IoError: return 3
  let listener = l
  cfg = tls_client.config(tls.Roots(certificates: [], skipped: [])).withAlpn(["h2", "http/1.1"]).withTimeout(5000)

  s1 <= net.unix(path)
  if s1 is IoError: return 4
  c1 <= listener.accept(timeout_ms: 5000)
  if c1 is IoError: return 5
  h1 = task olderServer(c1)
  r1 <= tls_client.connect(s1, "Example.COM", cfg)
  seen1 <= h1
  _ <= log.out("a TLS 1.2 server: " + describe(r1))
  _ <= log.out("its side: " + seen1)

  s2 <= net.unix(path)
  if s2 is IoError: return 4
  c2 <= listener.accept(timeout_ms: 5000)
  if c2 is IoError: return 5
  h2 = task silentServer(c2)
  r2 <= tls_client.connect(s2, "127.0.0.1", cfg)
  seen2 <= h2
  _ <= log.out("an IP address host: " + describe(r2))
  _ <= log.out("its side: " + seen2)
  now listener.close()
  0
"#,
    kind_of!()
);

const PUBLIC_OUTPUT: &str =
    "a TLS 1.2 server: TlsError(alert: 70): the server chose TLS 1.2, and lsc/tls speaks only TLS 1.3
its side: a record of 160301 with server_name example.com; the client's answer: 15030300020246
an IP address host: TlsError(alert: 80): an IP address host, which lsc/tls does not take: 127.0.0.1
its side: the client sent nothing and closed
";

#[test]
fn a_program_that_imports_lsc_tls_client_connects_through_its_public_api() {
    let directory = scratch("public");
    let client = root().join("lib/tls_client");
    std::fs::write(
        directory.join("package.lsc"),
        format!(
            "Package(\n  name: \"lsc/tls_public_test\"\n  version: \"0.1.0\"\n  capabilities: [log, net, listen, task, args, random, clock]\n  deps: [Dep(name: \"tls\", path: \"{}\"), Dep(name: \"tls_client\", path: \"{}\", grant: [random, clock])]\n)\n",
            root().join("lib/tls").display(),
            client.display()
        ),
    )
    .unwrap();
    std::fs::write(directory.join("main.lsc"), PUBLIC_MAIN).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    assert_eq!(same_on_native_and_node("public", &directory), PUBLIC_OUTPUT);
    let _ = std::fs::remove_dir_all(&directory);
}

#[repr(C)]
#[derive(Default)]
struct Timeval {
    seconds: c_long,
    #[cfg(target_os = "macos")]
    microseconds: i32,
    #[cfg(not(target_os = "macos"))]
    microseconds: c_long,
}

#[repr(C)]
#[derive(Default)]
struct ResourceUsage {
    user: Timeval,
    system: Timeval,
    other_fields: [c_long; 14],
}

unsafe extern "C" {
    fn wait4(pid: i32, status: *mut i32, options: i32, usage: *mut ResourceUsage) -> i32;
}

fn seconds(time: &Timeval) -> Duration {
    Duration::from_secs(time.seconds as u64) + Duration::from_micros(time.microseconds as u64)
}

/// Runs `command` to the end and gives its stdout and its own CPU time,
/// user plus system, as tests/l8_tls_x509.rs measures it: a wall-clock
/// bound fails on a loaded host, and wait4 counts only this child.
#[expect(clippy::zombie_processes, reason = "wait4 reaps the child")]
fn cpu_timed(mut command: Command) -> (String, Duration) {
    let mut child =
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let stdout = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).unwrap();
        bytes
    });
    let stderr = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.read_to_end(&mut bytes).unwrap();
        bytes
    });
    // The pointers are aligned, initialized, and valid for the entire call.
    let pid = child.id() as i32;
    let mut status = 0;
    let mut usage = ResourceUsage::default();
    assert_eq!(unsafe { wait4(pid, &mut status, 0, &mut usage) }, pid);
    let time = seconds(&usage.user) + seconds(&usage.system);
    let status = ExitStatus::from_raw(status);
    let stdout = String::from_utf8(stdout.join().unwrap()).unwrap();
    let stderr = String::from_utf8(stderr.join().unwrap()).unwrap();
    assert!(status.success(), "{command:?}: {status:?}\nstdout:\n{stdout}\nstderr:\n{stderr}");
    (stdout, time)
}

/// The record sizes of `feed_is_linear_in_a_record_that_comes_a_byte_at_a_time`,
/// each with its count of runs: the same 262,496 bytes for each, in
/// records of the most a record holds and in records of an eighth of it.
const FEED_RUNS: [(usize, usize); 2] = [(16, 16_406), (128, 2_050)];

/// Makes the command that feeds `count` records of `size` bytes.
type FeedCommand<'a> = Box<dyn Fn(usize, usize) -> Command + 'a>;

/// The handshake takes a record that comes a byte per read in time linear
/// in its length (an audit finding): `feed` copied the bytes
/// of the record taken so far at each call, so a server that sent its
/// flight a byte per TCP segment cost the client time in the square of
/// each record's length, about 0.65 s of CPU for a record of 16 KiB on
/// node and 24 ms natively, where the whole record took 7 ms and under
/// 1 ms. Each run feeds the same bytes, natively and on node, in records
/// of 16,406 bytes and of 2,050, a byte at a time: the larger records may
/// cost at most twice the CPU time of the smaller (linear gives about
/// the same; the copies gave 4 times on node and 7 natively).
#[test]
fn feed_is_linear_in_a_record_that_comes_a_byte_at_a_time() {
    let directory = harness_program(
        "feed",
        "log, net, listen, task, args, random, clock",
        &["servercert.lsc", "signature.lsc"],
        &[("handshake", &["main.lsc"]), ("feed", &[])],
    );
    let executable = directory.join("feed");
    succeeded(invoke(&directory, &["build", "--dev", ".", "-o", executable.to_str().unwrap()]));
    let mut targets: Vec<(&str, FeedCommand<'_>)> = vec![(
        "native",
        Box::new(|count: usize, size: usize| {
            let mut command = Command::new(&executable);
            command.arg(count.to_string()).arg(size.to_string()).current_dir(&directory);
            command
        }),
    )];
    if node_available() {
        let script = directory.join("feed.mjs");
        succeeded(invoke(
            &directory,
            &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
        ));
        targets.push((
            "node",
            Box::new(move |count: usize, size: usize| {
                let mut command = Command::new("node");
                command.arg(&script).arg(count.to_string()).arg(size.to_string());
                command
            }),
        ));
    }
    for (target, command) in &targets {
        let mut times = Vec::new();
        for (count, size) in FEED_RUNS {
            // The lesser of two runs, to keep a stall of a loaded host out.
            let mut best = Duration::MAX;
            for _ in 0..2 {
                let (output, cpu) = cpu_timed(command(count, size));
                assert_eq!(
                    output,
                    format!("fed {count} records of {size} bytes a byte at a time\n"),
                    "{target}"
                );
                best = best.min(cpu);
            }
            eprintln!("feed, {target}: {count} records of {size} bytes, a byte at a time: {best:?} of CPU");
            times.push(best);
        }
        assert!(
            times[0] < times[1] * 2,
            "{target}: records of 16,406 bytes a byte at a time took {:?} of CPU, and the same bytes in records of 2,050 took {:?}",
            times[0],
            times[1]
        );
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// RFC 8448's secrets that the client holds, in hex: the X25519 private
/// key and each side's handshake and application write keys; and the
/// P-256 private key that harness/wipe adds to the trace's offer.
#[cfg(target_os = "linux")]
const TRACE_SECRETS: [(&str, &str); 6] = [
    ("the client's X25519 private key", "49af42ba7f7994852d713ef2784bcbcaa7911de26adc5642cb634540e7ea5005"),
    ("the client's handshake write key", "dbfaa693d1762c5b666af5d950258d01"),
    ("the server's handshake write key", "3fce516009c21727d0f2e4e86ee403bc"),
    ("the client's application write key", "17422dda596ed5d9acd890e3c63f5051"),
    ("the server's application write key", "9f02283b6c9c07efc26bb9f2ac92e356"),
    // Not the trace's: harness/wipe's `wipeOffer` adds it, RFC 5903
    // section 8.1's i, so the handshake makes its public point.
    ("the client's P-256 private key", "c88f01f510d9ac3f70a292daa2316de544e9aab8afe84049c62a9c57862d1433"),
];

/// RFC 8448's key schedule beyond `TRACE_SECRETS`, in hex, with whether
/// the client may still hold it in use at the `connected` stop: the
/// (EC)DHE shared secret, which `takeServerHello` zeroes once used; the
/// early secret, the handshake secret and both "derived" salts, which
/// lib/tls's `handshakeSecrets` zeroes; the Master Secret and the
/// handshake traffic secrets and IVs, which `wipeHandshake` zeroes; both
/// Finished keys, which `finishedData` zeroes; the exporter master secret,
/// which `takeFinished` zeroes; the application traffic secrets and IVs,
/// in use until `close`; and the tail of HKDF-Expand's first block past
/// each key and IV, which only a left-over `okm` or `t` holds
/// (`hkdfExpand`). The early
/// and handshake secrets and the salts are the RFC's; the tails and the
/// Finished keys follow from its secrets by RFC 8446 section 7.1, each
/// checked against the key or IV the RFC gives.
#[cfg(target_os = "linux")]
const SCHEDULE_SECRETS: [(&str, &str, bool); 23] = [
    ("the (EC)DHE shared secret", "8bd4054fb55b9d63fdfbacf9f04b9f0d35e6d63f537563efd46272900f89492d", false),
    ("the early secret", "33ad0a1c607ec03b09e6cd9893680ce210adf300aa1f2660e1b22e10f170f92a", false),
    (
        "the early secret's \"derived\" salt",
        "6f2615a108c702c5678f54fc9dbab69716c076189c48250cebeac3576c3611ba",
        false,
    ),
    ("the handshake secret", "1dc826e93606aa6fdc0aadc12f741b01046aa6b99f691ed221a9f0ca043fbeac", false),
    (
        "the handshake secret's \"derived\" salt",
        "43de77e0c77713859a944db9db2590b53190a65b3ee2e4f12dd7a0bb7ce254b4",
        false,
    ),
    ("the Master Secret", "18df06843d13a08bf2a449844c5f8a478001bc4d4c627984d5a41da8d0402919", false),
    (
        "the client's handshake traffic secret",
        "b3eddb126e067f35a780b3abf45e2d8f3b1a950738f52e9600746a0e27a55a21",
        false,
    ),
    (
        "the server's handshake traffic secret",
        "b67b7d690cc16c4e75e54213cb2d37b4e9c912bcded9105d42befd59d391ad38",
        false,
    ),
    ("the client's handshake write IV", "5bd3c71b836e0b76bb73265f", false),
    ("the server's handshake write IV", "5d313eb2671276ee13000b30", false),
    ("the client's Finished key", "b80ad01015fb2f0bd65ff7d4da5d6bf83f84821d1f87fdc7d3c75b5a7b42d9c4", false),
    ("the server's Finished key", "008d3b66f816ea559f96b537e885c31fc068bf492c652f01f288a1d8cdc19fc8", false),
    ("the exporter master secret", "fe22f881176eda18eb8f44529e6792c50c9a3f89452f68d8ae311b4309d3cf50", false),
    (
        "the client's application traffic secret",
        "9e40646ce79a7f9dc05af8889bce6552875afa0b06df0087f792ebb7c17504a5",
        true,
    ),
    (
        "the server's application traffic secret",
        "a11af9f05531f856ad47116b45a950328204b4f44bfb6b3a4b4f1f3fcb631643",
        true,
    ),
    ("the client's application write IV", "5b78923dee08579033e523d9", true),
    ("the server's application write IV", "cf782b88dd83549aadf1e984", true),
    ("the tail of the client's handshake key's block", "697fbf9652c04c16dcf791040d7c645d", false),
    ("the tail of the server's handshake key's block", "47cfb0f69809b8ba7f3fea5bc4b1bbc7", false),
    ("the tail of the client's handshake IV's block", "cfae06a3848dd12b74da9bba70a13f52e5e2b479", false),
    ("the tail of the server's handshake IV's block", "16363100b7eae927c3422d2fbc7c3bbdae3918c3", false),
    ("the tail of the client's application key's block", "87c70fd541830ca87fa2d5debeb13387", false),
    ("the tail of the server's application IV's block", "fdb2fe379dfbfb1c2170855d92cef5ea5588be4b", false),
];

#[cfg(target_os = "linux")]
fn from_hex(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

/// How many times each of `needles` is in the writable memory of the
/// process `pid`, a child of this one that is stopped (`stopped::Stopped`),
/// as /proc/<pid>/maps lists it, read through /proc/<pid>/mem (a parent may
/// read its child's, under Yama's ptrace_scope 1 too). A range of a
/// writable mapping that it cannot read fails the test, with every such
/// range listed, since a copy of a secret there would go uncounted,
/// as tests/l8_crypto.rs's `found_in_memory` does.
#[cfg(target_os = "linux")]
fn occurrences(pid: u32, needles: &[Vec<u8>]) -> Vec<usize> {
    use std::io::{Seek, SeekFrom};
    const CHUNK: u64 = 1 << 20;
    let maps = std::fs::read_to_string(format!("/proc/{pid}/maps")).unwrap();
    let mut memory = std::fs::File::open(format!("/proc/{pid}/mem")).unwrap();
    let keep = needles.iter().map(Vec::len).max().unwrap() - 1;
    let mut counts = vec![0; needles.len()];
    let mut unread: Vec<String> = Vec::new();
    for line in maps.lines() {
        let mut fields = line.split_whitespace();
        let (range, permissions) = (fields.next().unwrap(), fields.next().unwrap());
        if !permissions.starts_with("rw") {
            continue;
        }
        let (start, end) = range.split_once('-').unwrap();
        let (start, end) = (u64::from_str_radix(start, 16).unwrap(), u64::from_str_radix(end, 16).unwrap());
        // The last `keep` bytes of the chunk before, then this chunk: a
        // match is counted in the chunk where it ends, so once.
        let mut buffer: Vec<u8> = Vec::new();
        let mut at = start;
        while at < end {
            let size = CHUNK.min(end - at);
            let carried = buffer.len();
            buffer.resize(carried + size as usize, 0);
            let read =
                memory.seek(SeekFrom::Start(at)).and_then(|_| memory.read_exact(&mut buffer[carried..]));
            if let Err(e) = read {
                unread.push(format!("{at:x}-{:x} of `{line}`: {e}", at + size));
                // No match spans a range it could not read.
                buffer.clear();
                at += size;
                continue;
            }
            for (count, needle) in counts.iter_mut().zip(needles) {
                *count += buffer
                    .windows(needle.len())
                    .enumerate()
                    .filter(|(i, window)| i + needle.len() > carried && *window == &needle[..])
                    .count();
            }
            buffer.drain(..buffer.len().saturating_sub(keep));
            at += size;
        }
    }
    assert!(
        unread.is_empty(),
        "{} range(s) of process {pid}'s writable memory could not be read, so a secret there would go uncounted:\n{}",
        unread.len(),
        unread.join("\n")
    );
    counts
}

/// The client wipes what it no longer needs (docs/l8-tls.md, "Risks", item 11):
/// natively on Linux, lib/tls_client/harness/wipe runs RFC 8448's connection
/// and stops once connected and once closed, then a second connect whose server
/// sends its ServerHello and closes, and stops once that connect has given its
/// `IoError`; the test reads the process's memory for the trace's secrets each
/// time. Connected, the application keys must be there, which shows that the
/// read finds a key in use; the X25519 private key and the handshake keys,
/// which the handshake wiped as it ended, must not. Closed, the application
/// keys must not be there either. Failed, neither the private key nor the
/// handshake keys, which the second connect made from the same trace, may be
/// there (`connectWith`'s IoError returns, a review follow-up). node keeps its
/// own copies inside `node:crypto`, and docs/l8-tls.md claims nothing for it.
///
/// Then three connects that end early, each on the trace's offer with RFC 5903's
/// P-256 key, and none may leave the X25519 key, either handshake write
/// key or the P-256 key: one whose ClientHello can't be written (its
/// Stream closed first), one whose read times out after the ServerHello,
/// and one that `within` stops while it waits after the ServerHello, as
/// lsc/https's stops do, whose secrets the program zeroes through the
/// connect's `Keys` (`wipeKeys`), since the stopped task runs none of the
/// client's wipes (mutation 4 below).
///
/// Both connects go through `connectWiping`, as `connect` does, and the program
/// holds each offer through its stops and then checks that its private key
/// reads as zeros, so the key `connect` zeroes is in a live buffer when the
/// test reads: found on every run if the zeroing is skipped. (Earlier, a zeroing
/// of a copy, as when lsc did not move the field out, left the original freed
/// and whole: docs/l8-tls.md, "Risks", item 11.6; `Bytes.wipe` zeroes the buffer
/// whoever holds it.) Until a later fix the first connect's offer was dropped unzeroed, and the read
/// found its key in the freed buffer whenever no allocation had reused it yet:
/// 75 of 1,400 runs on a build host (Nov 7 2026, 24 at a time beside 24 busy
/// loops), each a free 32-byte block just after the offer's random. Under the
/// same load, 0 of 600 runs of this program failed, and 0 of 500 of main's with
/// its first offer zeroed.
///
/// The first client's P-256 key is not a fixed one: the program builds its
/// offer as `connect` does, the key drawn with `drawP256Key` straight into
/// the field, prints it and stops, and the read must find it exactly once
/// and then at no later stop. Since `Bytes.wipe`, a binding that shares
/// the key's buffer is zeroed with it. `crypto.p256GeneratePrivateKey`, the draw before, also left
/// an unzeroed copy in a freed buffer, which this read did not find
/// natively; the draw removes it by construction.
///
/// Then two connects to harness/wipe's servers with no X25519, which answer on
/// secp256r1, so the client runs `crypto.p256Ecdh` as every such server (AWS
/// STS among them) makes it: a third client draws its key as `connect` does,
/// which the read must find exactly once, then neither it nor the trace's
/// X25519 key, both offered, connected or closed; a fourth, whose server's
/// secp256r1 key share is (0, 0), off the curve, must give illegal_parameter
/// and leave neither its P-256 key (RFC 5903's i) nor the X25519 key.
///
/// The test fails, on every run, with any of these mutations (items 1 and
/// 2 taken out on a build host, Nov 7 2026, 10 runs each, the first on two
/// other build hosts on Nov 5 too; item 3 on a build host, Nov 26 2026, at 15086bdb,
/// and item 4 at afe33aa7):
/// 1. `connectWith`'s four `wipeAbandoned` calls: both handshake keys
///    stay, once each, at the third stop;
/// 2. `wipeBytes`'s zeroing: all five secrets stay, once each, connected
///    and closed, and the program's check of its offer fails;
/// 3. lib/tls/keyschedule.lsc's `wipeSecret` calls: the early and
///    handshake secrets, both salts and the leftovers of HKDF-Expand stay
///    (`SCHEDULE_SECRETS`), at `failed` and `hello unsent` among others;
/// 4. `wipeKeys` in harness/wipe's `stoppedClient`: both handshake write
///    keys stay, once each, at `stopped`.
///
/// Taking out `connectWiping`'s zeroing of the offer's keys no longer
/// fails it: since `Bytes.wipe`, `takeServerHello`'s zeroing of the
/// handshake's copy of the offer reaches the caller's (the same run).
#[cfg(target_os = "linux")]
#[test]
fn the_client_wipes_its_secrets_from_memory() {
    let directory = harness_program(
        "wipe",
        "log, net, listen, task, args, random, clock, stdio",
        &["servercert.lsc", "signature.lsc"],
        &[("handshake", &["main.lsc"]), ("wipe", &[])],
    );
    let executable = directory.join("wipe");
    succeeded(invoke(&directory, &["build", "--dev", ".", "-o", executable.to_str().unwrap()]));
    // A file, not a pipe that nothing drains while the program stops: its
    // `TestFailure`, such as an offer whose key reads other than zeros.
    let errors = directory.join("wipe.stderr");
    let mut child = Command::new(&executable)
        .arg(socket("wipe"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(std::fs::File::create(&errors).unwrap())
        .spawn()
        .unwrap();
    let pid = child.id();
    let (lines, receive) = std::sync::mpsc::channel();
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    std::thread::spawn(move || {
        use std::io::BufRead;
        let mut line = String::new();
        while stdout.read_line(&mut line).is_ok_and(|n| n > 0) {
            if lines.send(std::mem::take(&mut line)).is_err() {
                break;
            }
        }
    });
    let mut stdin = child.stdin.take().unwrap();
    let mut needles: Vec<Vec<u8>> = TRACE_SECRETS.iter().map(|(_, hex)| from_hex(hex)).collect();
    // The P-256 key the first client drew as `connect` draws it
    // (`drawP256Key`), the 7th needle: the wipe must reach it, with no
    // copy left anywhere (both reviews of the P-256 change found
    // `crypto.p256GeneratePrivateKey`'s draw left in a freed buffer).
    let drawn = match receive.recv_timeout(Duration::from_secs(120)) {
        Ok(line) if line.starts_with("drawn ") && line.len() == "drawn ".len() + 65 => {
            from_hex(line["drawn ".len()..].trim_end())
        }
        line => {
            let _ = child.kill();
            let _ = child.wait();
            let stderr = std::fs::read_to_string(&errors).unwrap_or_default();
            panic!("waiting for the drawn key, the program gave {line:?}\nstderr:\n{stderr}");
        }
    };
    // Also search the key's last 16 bytes (the 8th needle), so a copy with
    // an overwritten prefix remains detectable.
    let tail = drawn[16..].to_vec();
    needles.push(drawn);
    needles.push(tail);
    // Drawn: the key must be in memory exactly once, in the buffer the
    // offer takes, whole and by its tail; that also shows the read finds
    // it. The draw through `crypto.p256GeneratePrivateKey` makes a second,
    // unzeroed copy in a freed buffer, which this read did not find.
    let at_draw = {
        let _stopped = stopped::Stopped::new(pid);
        occurrences(pid, &needles[6..])
    };
    std::io::Write::write_all(&mut stdin, b"\n").unwrap();
    eprintln!(
        "the client's drawn P-256 private key, drawn: {} whole, {} by its last 16 bytes",
        at_draw[0], at_draw[1]
    );
    if at_draw != [1, 1] {
        let _ = child.kill();
        let _ = child.wait();
        panic!(
            "the drawn P-256 key is in memory {at_draw:?} times (whole, by its last 16 bytes) right after the draw, not once"
        );
    }
    let schedule: Vec<Vec<u8>> = SCHEDULE_SECRETS.iter().map(|(_, hex, _)| from_hex(hex)).collect();
    let mut seen = Vec::new();
    let mut seen_schedule: Vec<Vec<usize>> = Vec::new();
    for stop in ["connected\n", "closed\n", "failed\n", "hello unsent\n", "read failed\n", "stopped\n"] {
        let line = receive.recv_timeout(Duration::from_secs(120));
        if line.as_deref() != Ok(stop) {
            let _ = child.kill();
            let _ = child.wait();
            let stderr = std::fs::read_to_string(&errors).unwrap_or_default();
            panic!("waiting for {stop:?}, the program gave {line:?}\nstderr:\n{stderr}");
        }
        // Stopped while the scan reads it, so no thread, the trace's
        // server task's among them, changes a mapping under the scan; it
        // continues as `_stopped` goes, also when a check fails.
        let counts = {
            let _stopped = stopped::Stopped::new(pid);
            occurrences(pid, &[needles.clone(), schedule.clone()].concat())
        };
        let (trace, rest) = counts.split_at(needles.len());
        seen.push(trace.to_vec());
        seen_schedule.push(rest.to_vec());
        std::io::Write::write_all(&mut stdin, b"\n").unwrap();
    }
    // The connects on secp256r1:
    // the third client's drawn P-256 key, the 9th needle, and its last 16
    // bytes, the 10th.
    let drawn = match receive.recv_timeout(Duration::from_secs(120)) {
        Ok(line) if line.starts_with("p256 drawn ") && line.len() == "p256 drawn ".len() + 65 => {
            from_hex(line["p256 drawn ".len()..].trim_end())
        }
        line => {
            let _ = child.kill();
            let _ = child.wait();
            let stderr = std::fs::read_to_string(&errors).unwrap_or_default();
            panic!(
                "waiting for the secp256r1 client's drawn key, the program gave {line:?}\nstderr:\n{stderr}"
            );
        }
    };
    let tail = drawn[16..].to_vec();
    needles.push(drawn);
    needles.push(tail);
    let at_p256_draw = {
        let _stopped = stopped::Stopped::new(pid);
        occurrences(pid, &needles[8..])
    };
    std::io::Write::write_all(&mut stdin, b"\n").unwrap();
    if at_p256_draw != [1, 1] {
        let _ = child.kill();
        let _ = child.wait();
        panic!(
            "the secp256r1 client's drawn P-256 key is in memory {at_p256_draw:?} times (whole, by its last 16 bytes) right after the draw, not once"
        );
    }
    for stop in ["p256 connected\n", "p256 closed\n", "p256 refused\n"] {
        let line = receive.recv_timeout(Duration::from_secs(120));
        if line.as_deref() != Ok(stop) {
            let _ = child.kill();
            let _ = child.wait();
            let stderr = std::fs::read_to_string(&errors).unwrap_or_default();
            panic!("waiting for {stop:?}, the program gave {line:?}\nstderr:\n{stderr}");
        }
        let counts = {
            let _stopped = stopped::Stopped::new(pid);
            occurrences(pid, &needles)
        };
        seen.push(counts);
        std::io::Write::write_all(&mut stdin, b"\n").unwrap();
    }
    drop(stdin);
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the program did not end");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(
        status.success(),
        "{status:?}\nstderr:\n{}",
        std::fs::read_to_string(&errors).unwrap_or_default()
    );
    for ((what, _), counts) in TRACE_SECRETS.iter().zip(0..) {
        eprintln!(
            "{what}: {} connected, {} closed, {} failed",
            seen[0][counts], seen[1][counts], seen[2][counts]
        );
    }
    eprintln!(
        "the client's drawn P-256 private key: {} connected, {} closed, {} failed; its last 16 bytes {}, {}, {}",
        seen[0][6], seen[1][6], seen[2][6], seen[0][7], seen[1][7], seen[2][7]
    );
    let (connected, closed, failed) = (&seen[0], &seen[1], &seen[2]);
    assert!(connected[3] >= 1 && connected[4] >= 1, "the read did not find the keys in use: {connected:?}");
    let wiped = [
        connected[0],
        connected[1],
        connected[2],
        connected[6],
        connected[7],
        closed[3],
        closed[4],
        closed[6],
        closed[7],
    ];
    assert_eq!(wiped, [0; 9], "secrets the client no longer needs are still in its memory");
    let abandoned = [failed[0], failed[1], failed[2], failed[5], failed[6], failed[7]];
    assert_eq!(abandoned, [0; 6], "a connect that gave an IoError left its handshake's secrets in memory");
    // The three connects that end early: the X25519 key, both handshake keys and RFC 5903's i.
    for (stop, counts) in [("hello unsent", &seen[3]), ("read failed", &seen[4]), ("stopped", &seen[5])] {
        eprintln!(
            "{stop}: the X25519 private key {}, the handshake write keys {} and {}, the P-256 private key {}",
            counts[0], counts[1], counts[2], counts[5]
        );
        assert_eq!(
            [counts[0], counts[1], counts[2], counts[5]],
            [0; 4],
            "a connect that ended early ({stop}) left a private key or a handshake key in memory"
        );
    }
    // The key schedule (`SCHEDULE_SECRETS`), at the same six stops: only
    // the application secrets and IVs, in use, at `connected`, which also
    // shows the read finds them, and nothing else at any stop. At
    // `stopped` this is what the connect's `Keys` held and `wipeKeys`
    // zeroed: its traffic secrets, Master Secret and IVs.
    let stops = ["connected", "closed", "failed", "hello unsent", "read failed", "stopped"];
    let mut left = Vec::new();
    for (stop, counts) in stops.iter().zip(&seen_schedule) {
        for ((what, _, live), count) in SCHEDULE_SECRETS.iter().zip(counts) {
            if *count > 0 && !(*live && *stop == "connected") {
                left.push(format!("{what}: {count} at `{stop}`"));
            }
        }
    }
    let in_use: Vec<usize> = SCHEDULE_SECRETS
        .iter()
        .zip(&seen_schedule[0])
        .filter(|((_, _, live), _)| *live)
        .map(|(_, count)| *count)
        .collect();
    assert!(
        in_use.iter().all(|&count| count >= 1),
        "the read did not find the application secrets and IVs in use at `connected`: {in_use:?}"
    );
    assert!(left.is_empty(), "the key schedule's secrets are still in memory:\n{}", left.join("\n"));
    let (p256_connected, p256_closed, p256_refused) = (&seen[6], &seen[7], &seen[8]);
    eprintln!(
        "on secp256r1: the X25519 private key {}, {}, {} (connected, closed, refused); the drawn P-256 key {}, {} and its last 16 bytes {}, {} (connected, closed); RFC 5903's i, refused: {}",
        p256_connected[0],
        p256_closed[0],
        p256_refused[0],
        p256_connected[8],
        p256_closed[8],
        p256_connected[9],
        p256_closed[9],
        p256_refused[5]
    );
    let p256_wiped = [
        p256_connected[0],
        p256_connected[8],
        p256_connected[9],
        p256_closed[0],
        p256_closed[8],
        p256_closed[9],
        p256_refused[0],
        p256_refused[5],
    ];
    assert_eq!(
        p256_wiped, [0; 8],
        "a connect on secp256r1, or one refused for its server's secp256r1 key share, left a private key in memory"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// The client's P-256 key is drawn by `drawP256Key` (lib/tls_client/stream.lsc)
/// straight from `random.bytes`, never through `crypto.p256GeneratePrivateKey`,
/// whose drawn bytes stay in a freed buffer that nothing zeroes
/// (docs/reference.md, `crypto`, item 21). The memory test did not find
/// that copy with the generator put back, most likely because the
/// allocator had reused its block by the time it read, so this test guards
/// it at the source, three ways:
/// 1. no code line of lib/tls_client's own .lsc files (not its harnesses),
///    outside comments, names the generator or `crypto.engineP256`, whose
///    op 3 the generator runs;
/// 2. `connect` draws its key with `drawP256Key`, and before that holds
///    the X25519 key it has just drawn in its `Keys`, with nothing but
///    blank and comment lines between (lib/tls_client/keys.lsc; reviews
///    772703 and 773551), and wipes it and closes the Stream when the
///    P-256 draw fails;
/// 3. `drawP256Key`'s body is the draw this test knows: the key is the
///    buffer `random.bytes(32)` gives, checked by `crypto.p256PublicKey`
///    and returned as it is, so a draw through any other function, such
///    as a new wrapper over op 3, changes this body and fails here.
///
/// With `drawP256Key` drawing through the generator again, or through
/// another function, it fails.
#[test]
fn the_client_draws_its_p256_key_without_the_generators_freed_copy() {
    let library = root().join("lib/tls_client");
    let mut calls: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(&library).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "lsc") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        // A `'''` docstring's lines are prose, as a `//` comment is.
        let mut in_doc = false;
        for (number, line) in source.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("'''") {
                if !(trimmed.len() > 3 && trimmed.ends_with("'''")) {
                    in_doc = !in_doc;
                }
                continue;
            }
            if in_doc {
                continue;
            }
            let code = line.split("//").next().unwrap();
            if code.contains("p256GeneratePrivateKey") || code.contains("engineP256") {
                calls.push(format!("{}:{}: {line}", path.display(), number + 1));
            }
        }
    }
    assert!(
        calls.is_empty(),
        "lib/tls_client calls crypto.p256GeneratePrivateKey or crypto.engineP256:\n{}",
        calls.join("\n")
    );
    let stream = std::fs::read_to_string(library.join("stream.lsc")).unwrap();
    // `connect`'s draws, in this order: the X25519 key, its hold, the
    // P-256 key, each failure of that draw wiping the X25519 key, and the
    // offer.
    let connect = &stream[stream.find("\npub fn connect[random, clock](").expect("no `connect`")..];
    let mut at = 0;
    for (index, step) in [
        "  private_key <= random.bytes(32)\n",
        "  if keys is Keys and private_key is Bytes:\n    _ <= keys.held.trySend([private_key])\n",
        "  if private_key is IoError:\n    now stream.close()\n    return private_key\n",
        "  drawn <= drawP256Key(keys)\n",
        "  if drawn is TlsError:\n    wipeBytes(private_key)\n    now stream.close()\n    return drawn\n",
        "  if drawn is IoError:\n    wipeBytes(private_key)\n    now stream.close()\n    return drawn\n",
        "  mut offer = Offer(\n",
        "    p256_private_key: drawn\n",
    ]
    .into_iter()
    .enumerate()
    {
        match connect[at..].find(step) {
            Some(found) => {
                // Between the X25519 key's draw and its hold, nothing but
                // blank and comment lines: any other line could wait, and a
                // stop there would leave the key unheld (keys.lsc).
                if index == 1 {
                    let between = &connect[at..at + found];
                    let other: Vec<&str> = between
                        .lines()
                        .filter(|l| !l.trim().is_empty() && !l.trim().starts_with("//"))
                        .collect();
                    assert!(
                        other.is_empty(),
                        "`connect` has code between the X25519 key's draw and its hold: {other:?}"
                    );
                }
                at += found + step.len();
            }
            None => panic!("`connect` no longer has, in its order, as this test knows it:\n{step}"),
        }
    }
    let start = stream
        .find("\nfn drawP256Key[random](keys: Keys | null = null) -> Bytes | TlsError | IoError:\n")
        .expect("no `drawP256Key`");
    let body = &stream[start + 1..];
    let body = &body[..body[1..].find("\n\n").map_or(body.len(), |end| end + 1)];
    let code: Vec<&str> = body
        .lines()
        .map(|line| line.split("//").next().unwrap().trim())
        .filter(|line| !line.is_empty())
        .collect();
    assert_eq!(
        code,
        [
            "fn drawP256Key[random](keys: Keys | null = null) -> Bytes | TlsError | IoError:",
            "let tries = 0",
            "while tries < 64:",
            "mut key <= random.bytes(32)!",
            "if keys is Keys: _ <= keys.held.trySend([key])",
            "if crypto.p256PublicKey(key) is Bytes: return key",
            "wipeBytes(key)",
            "now tries = tries + 1",
            "TlsError(",
            "alert: alertInternalError()",
            "message: \"64 draws of 32 random bytes were all out of P-256's [1, n - 1]\"",
            ")",
        ],
        "`drawP256Key` no longer draws its key straight from `random.bytes(32)` as this test knows; \
         check that no draw leaves a copy that nothing zeroes, then update this test"
    );
}

/// lsc/https zeroes the secrets of a connection that `within` stopped: a stopped
/// task runs none of lib/tls_client's own wipes, so lib/https/fetch.lsc's
/// `connect` and `hop` each give the connect a `Keys` and call `wipeKeys`
/// on it, `connect` after its stop and `hop` after every exchange.
/// `the_client_wipes_its_secrets_from_memory` shows `wipeKeys` reaches the
/// stopped task's keys; no test stops a real fetch at its deadline, so
/// this one guards the two calls at the source, as
/// `the_client_draws_its_p256_key_without_the_generators_freed_copy`
/// guards the draw. With either call, or either `keys` passed to the
/// connect, taken out, it fails.
#[test]
fn lsc_https_wipes_the_keys_of_a_stopped_connect() {
    let fetch = std::fs::read_to_string(root().join("lib/https/fetch.lsc")).unwrap();
    for (what, shape) in [
        (
            "`connect` wipes its `Keys` after its stop",
            "  if shaken is TimedOutError:\n    await tls_client.wipeKeys(keys)\n",
        ),
        (
            "`connect`'s handshake gets the `Keys`",
            "startTls(stream, host, port, via, name, alpn, roots, timeout_ms, deadline, keys)",
        ),
        (
            "`hop` wipes its `Keys` after the exchange",
            "      keys\n    )\n  )\n  await tls_client.wipeKeys(keys)\n  let c = stream\n  now c.close()\n",
        ),
        ("the exchange's handshake gets the `Keys`", "trusted, null, keys)"),
        (
            "each handshake passes the `Keys` to the client",
            "await tls_client.connect(s, host, cfg, keys: keys)",
        ),
    ] {
        assert!(
            fetch.contains(shape),
            "lib/https/fetch.lsc: {what} no longer, as this test knows it:\n{shape}"
        );
    }
    assert_eq!(
        fetch.matches("tls_client.keys()").count(),
        2,
        "lib/https/fetch.lsc makes a `Keys` other than twice"
    );
}
