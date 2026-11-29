//! lsc/tls's client against `openssl s_server` (docs/l8-tls.md, "Tests",
//! item 3, and "Interop (part 8)"). The program tests/l8_tls_interop/ is
//! a package that depends on lsc/tls and lsc/tls_client as any caller
//! does and calls `tls_client.connect` through the public API, with roots
//! from a PEM file. The test makes throwaway CAs with `openssl` in a
//! scratch directory (a P-256, P-384, RSA-2048, RSA-4096 and Ed25519
//! root, each with a leaf of its kind for `localhost`; a P-256 chain
//! through an intermediate; a P-384 chain signed with ecdsa-with-SHA256,
//! as OpenSSL signs by default; an RSA-1024 leaf; two P-256 leaves dated
//! outside the present, in 2020 and from 2040; and a CA the client never
//! trusts), then runs each case of `cases` against an `s_server -trace`
//! of its own, natively and on node:
//!
//! 1. each suite with each leaf, offering ALPN: the handshake, then a GET
//!    whose answer, `s_server -www`'s page, names the suite; the trace
//!    names the CertificateVerify's scheme;
//! 2. the negatives, each with its alert, which the trace must show the
//!    server sent or received: an unknown CA, a wrong host, a leaf past
//!    its notAfter or before its notBefore at the clock's time (`connect`
//!    reads the clock and takes no time), a TLS 1.2 server, a server with
//!    neither X25519 nor P-256 (P-384 only), a server that sends a HelloRetryRequest, a server that signs
//!    only with RSA PKCS#1 v1.5, no ALPN protocol in common, and two that
//!    a proxy makes: one flipped byte in the first protected record, and a
//!    bad server Finished, which the proxy seals again with the key from
//!    `s_server -keylogfile` (the program's `reseal` mode).
//!
//! Then lsc/https through a CONNECT proxy: tests/l8_https_tunnel, a
//! program that makes one `https.fetch` with the proxy variables in its
//! own environment, natively and on node, against one `s_server -HTTP`
//! that serves a page and redirects to it, with a leaf for `first.test`,
//! `second.test` and `localhost`. Each case has a CONNECT proxy of its
//! own (`ConnectProxy`) that sends every tunnel to the server and notes
//! each CONNECT line: a whole exchange through the tunnel, a redirect
//! between two https hosts that tunnels again, a redirect to a host
//! `NO_PROXY` lists that goes straight and one from it that tunnels, and
//! a name the leaf does not hold, which the handshake refuses through the
//! tunnel (alert 42).
//!
//! It needs OpenSSL 3 or later (`-trace`, `-keylogfile`, `-ciphersuites`):
//! `LSC_OPENSSL` names the binary, else the first `openssl` on PATH that
//! is one. Without one the test prints a line and passes, but fails when
//! `CI` is set; the node run does the same without `node`. Each run prints
//! its matrix; `LSC_TLS_INTEROP_TRACE=1` adds the server's trace to each
//! case that goes wrong.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn succeeded(what: &str, output: Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{what}: {:?}\nstdout:\n{stdout}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l8-tls-interop")
        .join(format!("{name}-{}", std::process::id()));
    if directory.exists() {
        std::fs::remove_dir_all(&directory).unwrap();
    }
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The major version of `binary` when it is OpenSSL, else 0.
fn openssl_major(binary: &str) -> u32 {
    let version = Command::new(binary)
        .arg("version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    version
        .strip_prefix("OpenSSL ")
        .and_then(|rest| rest.split('.').next())
        .and_then(|m| m.parse::<u32>().ok())
        .unwrap_or(0)
}

/// The `openssl` to run: `LSC_OPENSSL`, else the first `openssl` on PATH
/// that is OpenSSL 3 or later. LibreSSL, macOS's /usr/bin/openssl, has
/// no `-trace`. With `CI` set, finding none fails the test rather than
/// skips it.
fn openssl() -> Option<String> {
    let candidates: Vec<String> = match std::env::var("LSC_OPENSSL") {
        Ok(binary) => vec![binary],
        Err(_) => std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|dir| dir.join("openssl"))
            .filter(|path| path.is_file())
            .map(|path| path.to_str().unwrap().to_string())
            .collect(),
    };
    if let Some(binary) = candidates.iter().find(|b| openssl_major(b) >= 3) {
        return Some(binary.clone());
    }
    let why = format!("no OpenSSL 3 or later among {candidates:?}");
    assert!(std::env::var_os("CI").is_none(), "{why}, and `CI` is set");
    eprintln!("skipping the openssl interop: {why} (LSC_OPENSSL names one)");
    None
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

// ---------------------------------------------------------------------
// The throwaway PKI.

/// How `openssl req -newkey` makes each kind of key, and the digest each
/// kind signs with (none for Ed25519).
fn key_args(kind: &str) -> (&'static [&'static str], Option<&'static str>) {
    match kind {
        "p256" => (&["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256"], Some("-sha256")),
        "p384" => (&["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-384"], Some("-sha384")),
        // P-384 keys that sign with SHA-256, as OpenSSL 3.0 does by default.
        "p384sha256" => (&["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-384"], Some("-sha256")),
        "rsa1024" => (&["-newkey", "rsa:1024"], Some("-sha256")),
        "rsa2048" => (&["-newkey", "rsa:2048"], Some("-sha256")),
        "rsa4096" => (&["-newkey", "rsa:4096"], Some("-sha256")),
        "ed25519" => (&["-newkey", "ed25519"], None),
        _ => panic!("no key kind {kind}"),
    }
}

/// Runs `openssl` in `dir`; it must succeed.
fn run_openssl(openssl: &str, dir: &Path, args: &[&str]) {
    succeeded(
        &format!("openssl {}", args.join(" ")),
        Command::new(openssl).args(args).current_dir(dir).stdin(Stdio::null()).output().unwrap(),
    );
}

/// A self-signed root `<name>-ca.pem` with its key `<name>-ca.key`.
fn make_root(openssl: &str, dir: &Path, name: &str, kind: &str) {
    let (newkey, digest) = key_args(kind);
    let mut args = vec!["req", "-x509"];
    args.extend_from_slice(newkey);
    let key = format!("{name}-ca.key");
    let cert = format!("{name}-ca.pem");
    let subject = format!("/CN=lsc interop {name} root");
    args.extend_from_slice(&["-nodes", "-keyout", &key, "-out", &cert, "-days", "30", "-subj", &subject]);
    args.extend_from_slice(&[
        "-addext",
        "basicConstraints=critical,CA:TRUE",
        "-addext",
        "keyUsage=critical,keyCertSign,cRLSign",
    ]);
    args.extend(digest);
    run_openssl(openssl, dir, &args);
}

/// A certificate `<name>.pem` with its key `<name>.key`, of `kind`, issued
/// by `<issuer>.pem` (whose key is `<issuer>.key`, of `issuer_kind`) with
/// the extensions `extensions`, signed with the issuer kind's digest.
fn make_issued(
    openssl: &str,
    dir: &Path,
    name: &str,
    kind: &str,
    issuer: &str,
    issuer_kind: &str,
    extensions: &str,
) {
    static SERIAL: AtomicU32 = AtomicU32::new(1);
    let serial = SERIAL.fetch_add(1, Ordering::SeqCst);
    let (newkey, _) = key_args(kind);
    let digest = key_args(issuer_kind).1;
    let key = format!("{name}.key");
    let csr = format!("{name}.csr");
    let cert = format!("{name}.pem");
    let ext = format!("{name}.ext");
    let subject = format!("/CN=lsc interop {name}");
    let mut args = vec!["req", "-new"];
    args.extend_from_slice(newkey);
    args.extend_from_slice(&["-nodes", "-keyout", &key, "-out", &csr, "-subj", &subject]);
    run_openssl(openssl, dir, &args);
    std::fs::write(dir.join(&ext), extensions).unwrap();
    let issuer_cert = format!("{issuer}.pem");
    let issuer_key = format!("{issuer}.key");
    let serial = serial.to_string();
    let mut args = vec![
        "x509",
        "-req",
        "-in",
        &csr,
        "-CA",
        &issuer_cert,
        "-CAkey",
        &issuer_key,
        "-set_serial",
        &serial,
        "-out",
        &cert,
        "-days",
        "30",
        "-extfile",
        &ext,
    ];
    args.extend(digest);
    run_openssl(openssl, dir, &args);
}

/// `openssl ca`'s configuration for `make_dated`: any subject, SHA-256.
const CA_CONFIG: &str = "[ca]\ndefault_ca = dated\n[dated]\ndatabase = index.txt\nnew_certs_dir = .\nserial = serial\ndefault_md = sha256\npolicy = anything\nunique_subject = no\n[anything]\ncommonName = supplied\n";

/// A P-256 leaf `<name>-leaf.pem` for `localhost`, with its key, issued by
/// the P-256 root and valid only from `start` to `end`
/// (`YYYYMMDDHHMMSSZ`), and its chain, the root. `connect` reads the time
/// from the clock, so a case outside the validity needs such a leaf;
/// `openssl x509 -req` sets no dates before OpenSSL 3.4, so `openssl ca`
/// signs it, in a database of its own.
fn make_dated(openssl: &str, dir: &Path, name: &str, start: &str, end: &str) {
    let (newkey, _) = key_args("p256");
    let key = format!("{name}-leaf.key");
    let csr = format!("{name}-leaf.csr");
    let subject = format!("/CN=lsc interop {name}-leaf");
    let mut args = vec!["req", "-new"];
    args.extend_from_slice(newkey);
    args.extend_from_slice(&["-nodes", "-keyout", &key, "-out", &csr, "-subj", &subject]);
    run_openssl(openssl, dir, &args);
    let ca = dir.join(format!("dated-{name}"));
    std::fs::create_dir_all(&ca).unwrap();
    std::fs::write(ca.join("index.txt"), "").unwrap();
    std::fs::write(ca.join("serial"), "1000\n").unwrap();
    std::fs::write(ca.join("ca.cnf"), CA_CONFIG).unwrap();
    std::fs::write(ca.join("leaf.ext"), LEAF_EXTENSIONS).unwrap();
    let path = |file: String| dir.join(file).to_str().unwrap().to_string();
    let (root, root_key) = (path("p256-ca.pem".into()), path("p256-ca.key".into()));
    let (csr, cert) = (path(csr), path(format!("{name}-leaf.pem")));
    let mut args = vec!["ca", "-batch", "-notext", "-config", "ca.cnf", "-extfile", "leaf.ext"];
    args.extend_from_slice(&["-cert", &root, "-keyfile", &root_key, "-in", &csr, "-out", &cert]);
    args.extend_from_slice(&["-startdate", start, "-enddate", end]);
    run_openssl(openssl, &ca, &args);
    std::fs::copy(dir.join("p256-ca.pem"), dir.join(format!("{name}-chain.pem"))).unwrap();
}

const LEAF_EXTENSIONS: &str = "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:localhost\n";
const INTERMEDIATE_EXTENSIONS: &str =
    "basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign,cRLSign\n";

/// The PKI in `dir`. Each server name `n` has `n-leaf.pem`, `n-leaf.key`
/// and `n-chain.pem` (what the server sends after the leaf); each root is
/// `n-ca.pem`. `other-ca.pem` issued nothing the servers send.
fn make_pki(openssl: &str, dir: &Path) {
    for kind in ["p256", "p384", "p384sha256", "rsa2048", "rsa4096", "ed25519"] {
        make_root(openssl, dir, kind, kind);
        make_issued(
            openssl,
            dir,
            &format!("{kind}-leaf"),
            kind,
            &format!("{kind}-ca"),
            kind,
            LEAF_EXTENSIONS,
        );
        std::fs::copy(dir.join(format!("{kind}-ca.pem")), dir.join(format!("{kind}-chain.pem"))).unwrap();
    }
    // A P-256 leaf under an intermediate of the P-256 root; the server
    // sends the intermediate.
    make_issued(openssl, dir, "inter-ca", "p256", "p256-ca", "p256", INTERMEDIATE_EXTENSIONS);
    make_issued(openssl, dir, "inter-leaf", "p256", "inter-ca", "p256", LEAF_EXTENSIONS);
    std::fs::copy(dir.join("inter-ca.pem"), dir.join("inter-chain.pem")).unwrap();
    // An RSA-1024 leaf under the P-256 root: the key policy refuses it.
    make_issued(openssl, dir, "weak-leaf", "rsa1024", "p256-ca", "p256", LEAF_EXTENSIONS);
    std::fs::copy(dir.join("p256-ca.pem"), dir.join("weak-chain.pem")).unwrap();
    // P-256 leaves under the P-256 root that the clock's time is after
    // and before.
    make_dated(openssl, dir, "expired", "20200101000000Z", "20200201000000Z");
    make_dated(openssl, dir, "future", "20400101000000Z", "20400201000000Z");
    make_root(openssl, dir, "other", "p256");
}

// ---------------------------------------------------------------------
// The cases.

/// A proxy between the client and the server that changes what the
/// server sends.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tamper {
    None,
    /// One flipped bit in the tag of the server's first protected record.
    FlipRecord,
    /// The server Finished's last byte flipped, then sealed again.
    BadFinished,
}

#[derive(Clone, Debug, PartialEq)]
enum Expect {
    /// The handshake and the page: the suite the page names, the ALPN
    /// protocol the client reports, and the CertificateVerify scheme the
    /// trace names.
    Page { cipher: &'static str, alpn: &'static str, scheme: &'static str },
    /// `connect` gives the client's alert, which the trace shows received.
    Sends(u8),
    /// `connect` gives the client's alert; the trace shows an alert record
    /// received that OpenSSL did not decode (its stateless mode reads only
    /// a ClientHello after its HelloRetryRequest).
    SendsUndecoded(u8),
    /// `connect` gives the server's alert, which the trace shows sent.
    Receives(u8),
}

#[derive(Clone, Debug)]
struct Case {
    name: String,
    /// The server's files: `<server>-leaf.pem`, `.key` and `-chain.pem`.
    server: &'static str,
    /// The roots the client trusts, a PEM file of the PKI.
    roots: &'static str,
    host: &'static str,
    /// More arguments of `s_server`.
    args: Vec<&'static str>,
    /// Whether the server answers a GET with its status page.
    www: bool,
    /// The ALPN protocols the client offers, joined by `,`; `-` for none.
    alpn: &'static str,
    tamper: Tamper,
    expect: Expect,
}

const SUITES: &[(&str, &str)] =
    &[("aes", "TLS_AES_128_GCM_SHA256"), ("chacha", "TLS_CHACHA20_POLY1305_SHA256")];

/// Each leaf, with the scheme its CertificateVerify must use.
const LEAVES: &[(&str, &str)] = &[
    ("p256", "0x0403"),
    ("p384", "0x0503"),
    ("rsa2048", "0x0804"),
    ("rsa4096", "0x0804"),
    ("ed25519", "0x0807"),
];

fn good(name: &str, server: &'static str, roots: &'static str) -> Case {
    Case {
        name: name.to_string(),
        server,
        roots,
        host: "localhost",
        args: vec![],
        www: true,
        alpn: "-",
        tamper: Tamper::None,
        expect: Expect::Page { cipher: "TLS_AES_128_GCM_SHA256", alpn: "none", scheme: "0x0403" },
    }
}

fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    for (leaf, scheme) in LEAVES {
        for (label, suite) in SUITES {
            out.push(Case {
                args: vec!["-ciphersuites", *suite, "-alpn", "http/1.1"],
                alpn: "h2,http/1.1",
                expect: Expect::Page { cipher: suite, alpn: "http/1.1", scheme },
                ..good(&format!("{leaf} {label}"), leaf, leak(format!("{leaf}-ca.pem")))
            });
        }
    }
    let p256 = || good("", "p256", "p256-ca.pem");
    out.extend([
        Case { name: "p256 through an intermediate".into(), server: "inter", ..p256() },
        Case { name: "ALPN offered, the server has none".into(), alpn: "h2,http/1.1", ..p256() },
        Case { name: "ALPN on the server only".into(), args: vec!["-alpn", "http/1.1"], ..p256() },
        Case {
            name: "ALPN with no protocol in common".into(),
            args: vec!["-alpn", "h2"],
            alpn: "http/1.1",
            expect: Expect::Receives(120),
            ..p256()
        },
        Case { name: "unknown CA".into(), roots: "other-ca.pem", expect: Expect::Sends(48), ..p256() },
        Case { name: "wrong host".into(), host: "example.com", expect: Expect::Sends(42), ..p256() },
        Case { name: "after notAfter".into(), server: "expired", expect: Expect::Sends(45), ..p256() },
        Case { name: "before notBefore".into(), server: "future", expect: Expect::Sends(45), ..p256() },
        Case {
            name: "a TLS 1.2 server".into(),
            args: vec!["-tls1_2"],
            expect: Expect::Receives(70),
            ..p256()
        },
        // The client offers X25519 and secp256r1, a key share on each: a server
        // with either group answers the first ClientHello, as AWS's sts, sqs
        // and sns endpoints, which have no X25519, now do.
        Case {
            name: "a server with P-256 only".into(),
            args: vec!["-groups", "P-256"],
            expect: Expect::Page { cipher: "TLS_AES_128_GCM_SHA256", alpn: "none", scheme: "0x0403" },
            ..p256()
        },
        Case {
            name: "a server with X25519 only".into(),
            args: vec!["-groups", "X25519"],
            expect: Expect::Page { cipher: "TLS_AES_128_GCM_SHA256", alpn: "none", scheme: "0x0403" },
            ..p256()
        },
        Case {
            name: "a server with P-384 only".into(),
            args: vec!["-groups", "P-384"],
            expect: Expect::Receives(40),
            ..p256()
        },
        // An HRR that asks only for a cookie: refused like every HRR
        // (docs/l8-tls.md, "Risks", item 26).
        Case {
            name: "a HelloRetryRequest (-stateless)".into(),
            args: vec!["-stateless"],
            www: false,
            expect: Expect::SendsUndecoded(40),
            ..p256()
        },
        Case {
            name: "a server that signs with PKCS#1 v1.5 only".into(),
            server: "rsa2048",
            roots: "rsa2048-ca.pem",
            args: vec!["-sigalgs", "rsa_pkcs1_sha256"],
            expect: Expect::Receives(40),
            ..p256()
        },
        Case {
            name: "an RSA-1024 leaf".into(),
            server: "weak",
            // OpenSSL's security level 2 (Ubuntu's default) refuses to
            // serve the key.
            args: vec!["-cipher", "DEFAULT:@SECLEVEL=0"],
            expect: Expect::Sends(42),
            ..p256()
        },
        // docs/l8-tls.md, "Risks", item 17: a certificate's crossed curve
        // and hash are taken, as Go, BoringSSL and webpki take them
        // ("Integration", decision 17; it gave 43 before). The
        // CertificateVerify is the P-384 leaf's own scheme.
        Case {
            name: "P-384 signed with ecdsa-with-SHA256".into(),
            server: "p384sha256",
            roots: "p384sha256-ca.pem",
            expect: Expect::Page { cipher: "TLS_AES_128_GCM_SHA256", alpn: "none", scheme: "0x0503" },
            ..p256()
        },
        Case {
            name: "a flipped record".into(),
            tamper: Tamper::FlipRecord,
            expect: Expect::Sends(20),
            ..p256()
        },
    ]);
    for (label, suite) in SUITES {
        out.push(Case {
            name: format!("a bad Finished, {label}"),
            args: vec!["-ciphersuites", *suite],
            tamper: Tamper::BadFinished,
            expect: Expect::Sends(51),
            ..p256()
        });
    }
    out
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

// ---------------------------------------------------------------------
// The program.

/// How to run the program: the native binary, or node and the script.
#[derive(Clone)]
struct Client {
    command: Vec<String>,
}

/// The program's package in `dir`: tests/l8_tls_interop's files and a
/// manifest that depends on lib/tls and lib/tls_client, granting the
/// client `random` and `clock`; built for `target` (`native` or `node`).
fn build(dir: &Path, target: &str) -> Client {
    let lib = root().join("lib");
    let manifest = format!(
        "Package(\n  name: \"lsc/tls_interop_test\"\n  version: \"0.1.0\"\n  capabilities: [log, net, random, clock, fs.read, args]\n  deps: [\n    Dep(name: \"tls\", path: \"{}\")\n    Dep(name: \"tls_client\", path: \"{}\", grant: [random, clock])\n  ]\n)\n",
        lib.join("tls").display(),
        lib.join("tls_client").display()
    );
    let from = root().join("tests/l8_tls_interop");
    build_package(&dir.join("program"), &from, &["main.lsc", "reseal.lsc"], &manifest, "interop", target)
}

/// A package in `program`: `files` from `from` and `manifest`, locked,
/// then built as `name` for `target` (`native` or `node`).
fn build_package(
    program: &Path,
    from: &Path,
    files: &[&str],
    manifest: &str,
    name: &str,
    target: &str,
) -> Client {
    std::fs::create_dir_all(program).unwrap();
    for file in files {
        std::fs::copy(from.join(file), program.join(file)).unwrap();
    }
    std::fs::write(program.join("package.lsc"), manifest).unwrap();
    let lsc = lsc_test_compiler::path();
    succeeded(
        "lsc pkg lock",
        Command::new(lsc).args(["pkg", "lock", "."]).current_dir(program).output().unwrap(),
    );
    if target == "native" {
        let binary = program.join(name);
        succeeded(
            "lsc build",
            Command::new(lsc)
                .args(["build", "--dev", ".", "-o", binary.to_str().unwrap()])
                .current_dir(program)
                .output()
                .unwrap(),
        );
        Client { command: vec![binary.to_str().unwrap().to_string()] }
    } else {
        let script = program.join(format!("{name}.mjs"));
        succeeded(
            "lsc build --target node",
            Command::new(lsc)
                .args(["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()])
                .current_dir(program)
                .output()
                .unwrap(),
        );
        Client { command: vec!["node".to_string(), script.to_str().unwrap().to_string()] }
    }
}

/// Runs `client` with `args`, at most `limit`; gives its stdout, trimmed.
fn run_client(client: &Client, args: &[String], limit: Duration) -> String {
    run_client_with(client, args, &[], limit)
}

/// `run_client` with the variables `env` set in the client's environment.
fn run_client_with(client: &Client, args: &[String], env: &[(String, String)], limit: Duration) -> String {
    let mut child = Command::new(&client.command[0])
        .args(&client.command[1..])
        .args(args)
        .envs(env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let out = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let err = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let stdout = out.join().unwrap();
    let stderr = err.join().unwrap();
    match status {
        Some(s) if s.success() => stdout.trim().to_string(),
        Some(s) => format!("exit {s:?}: {} {}", stdout.trim(), stderr.trim()),
        None => format!("timed out after {limit:?}: {} {}", stdout.trim(), stderr.trim()),
    }
}

// ---------------------------------------------------------------------
// The server.

struct Server {
    child: Child,
    // Held open: without `-www`, s_server ends at the end of its stdin.
    _stdin: ChildStdin,
    port: u16,
    lines: Receiver<String>,
    stderr: std::thread::JoinHandle<String>,
}

/// `openssl s_server` on 127.0.0.1 at a port the system picks, for one
/// connection, with `-trace`; or why it did not start.
fn start_server(openssl: &str, pki: &Path, case: &Case, keylog: Option<&Path>) -> Result<Server, String> {
    let leaf = format!("{}-leaf.pem", case.server);
    let key = format!("{}-leaf.key", case.server);
    let chain = format!("{}-chain.pem", case.server);
    let mut args: Vec<String> = [
        "s_server",
        "-accept",
        "127.0.0.1:0",
        "-naccept",
        "1",
        "-trace",
        "-cert",
        &leaf,
        "-key",
        &key,
        "-cert_chain",
        &chain,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if case.www {
        args.push("-www".into());
    }
    if let Some(path) = keylog {
        args.push("-keylogfile".into());
        args.push(path.to_str().unwrap().into());
    }
    args.extend(case.args.iter().map(|s| s.to_string()));
    spawn_server(openssl, &args, pki)
}

/// `openssl` with `args`, an `s_server` that accepts on port 0, run in
/// `dir`; its port once it prints its ACCEPT line, or why it did not.
fn spawn_server(openssl: &str, args: &[String], dir: &Path) -> Result<Server, String> {
    let mut child = Command::new(openssl)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            match line {
                Ok(line) => {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let stderr = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let started = Instant::now();
    let mut seen = Vec::new();
    let port = loop {
        let left = Duration::from_secs(60).saturating_sub(started.elapsed());
        match lines.recv_timeout(left) {
            Ok(line) => {
                if let Some(address) = line.strip_prefix("ACCEPT ") {
                    break address.rsplit(':').next().unwrap().parse::<u16>().unwrap();
                }
                seen.push(line);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let stderr = stderr.join().unwrap();
                return Err(format!(
                    "openssl {} printed no ACCEPT line: {} {}",
                    args.join(" "),
                    seen.join(" "),
                    stderr.trim()
                ));
            }
        }
    };
    Ok(Server { child, _stdin: stdin, port, lines, stderr })
}

/// Waits for the server to end (it serves one connection), at most 20 s,
/// and gives its trace and its stderr.
fn finish_server(mut server: Server) -> (String, String) {
    let started = Instant::now();
    loop {
        if server.child.try_wait().unwrap().is_some() {
            break;
        }
        if started.elapsed() > Duration::from_secs(20) {
            let _ = server.child.kill();
            let _ = server.child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut trace = String::new();
    while let Ok(line) = server.lines.recv_timeout(Duration::from_secs(5)) {
        trace.push_str(&line);
        trace.push('\n');
    }
    (trace, server.stderr.join().unwrap())
}

/// The alerts in an `s_server -trace`, in order: whether the server sent
/// it, and its description, or None for an alert record it did not decode.
fn trace_alerts(trace: &str) -> Vec<(bool, Option<u8>)> {
    let mut out = Vec::new();
    let mut sent = false;
    let mut alert_record = false;
    for line in trace.lines() {
        let line = line.trim();
        if line == "Sent Record" || line == "Received Record" {
            if alert_record {
                out.push((sent, None));
            }
            sent = line == "Sent Record";
            alert_record = false;
        } else if line.starts_with("Content Type = Alert") || line.starts_with("Inner Content Type = Alert") {
            alert_record = true;
        } else if let Some(at) = line.find("description=") {
            let text = &line[at..];
            let code = text.rsplit_once('(').and_then(|(_, n)| n.trim_end_matches(')').parse::<u8>().ok());
            out.push((sent, code));
            alert_record = false;
        }
    }
    if alert_record {
        out.push((sent, None));
    }
    out
}

/// The scheme of the server's CertificateVerify in the trace, as `0x0403`.
fn trace_scheme(trace: &str) -> Option<String> {
    let mut lines = trace.lines();
    while let Some(line) = lines.next() {
        if line.trim().starts_with("CertificateVerify") {
            let next = lines.next()?;
            let at = next.rfind("(0x")?;
            return Some(next[at + 1..at + 7].to_string());
        }
    }
    None
}

// ---------------------------------------------------------------------
// The proxy.

/// Reads one record from `from`: its header and its fragment.
fn read_record(from: &mut TcpStream) -> Option<Vec<u8>> {
    let mut header = [0u8; 5];
    from.read_exact(&mut header).ok()?;
    let length = u16::from_be_bytes([header[3], header[4]]) as usize;
    let mut record = header.to_vec();
    record.resize(5 + length, 0);
    from.read_exact(&mut record[5..]).ok()?;
    Some(record)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

/// The server handshake traffic secret in `s_server -keylogfile`'s file,
/// waiting at most 20 s for it.
fn server_handshake_secret(keylog: &Path) -> String {
    let started = Instant::now();
    loop {
        let text = std::fs::read_to_string(keylog).unwrap_or_default();
        if let Some(line) = text.lines().find(|l| l.starts_with("SERVER_HANDSHAKE_TRAFFIC_SECRET ")) {
            return line.rsplit(' ').next().unwrap().to_string();
        }
        assert!(started.elapsed() < Duration::from_secs(20), "no server handshake secret in {keylog:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A proxy on 127.0.0.1 for one connection to the server at `port`: it
/// passes the client's bytes on as they come, and the server's record by
/// record, changing them as `tamper` says. Its thread gives what it did.
fn start_proxy(
    port: u16,
    tamper: Tamper,
    keylog: Option<PathBuf>,
    client: Client,
) -> (u16, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy_port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        let started = Instant::now();
        let mut to_client = loop {
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(_) if started.elapsed() < Duration::from_secs(120) => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                Err(e) => return format!("no client came: {e}"),
            }
        };
        to_client.set_nonblocking(false).unwrap();
        let mut to_server = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut client_reader = to_client.try_clone().unwrap();
        let mut server_writer = to_server.try_clone().unwrap();
        let upstream = std::thread::spawn(move || {
            let _ = std::io::copy(&mut client_reader, &mut server_writer);
            let _ = server_writer.shutdown(Shutdown::Write);
        });
        let mut log = String::from("nothing changed");
        let mut suite = 0u16;
        let mut held: Vec<Vec<u8>> = Vec::new();
        let mut done = false;
        while let Some(mut record) = read_record(&mut to_server) {
            if done || tamper == Tamper::None {
                let _ = to_client.write_all(&record);
                continue;
            }
            match (tamper, record[0]) {
                (Tamper::FlipRecord, 23) => {
                    let last = record.len() - 1;
                    record[last] ^= 1;
                    log = "flipped a bit of the first protected record's tag".into();
                    done = true;
                    let _ = to_client.write_all(&record);
                }
                (Tamper::BadFinished, 22) if record.len() > 44 => {
                    // The ServerHello: its suite follows the session ID.
                    let at = 44 + record[43] as usize;
                    suite = u16::from_be_bytes([record[at], record[at + 1]]);
                    let _ = to_client.write_all(&record);
                }
                (Tamper::BadFinished, 23) => {
                    held.push(record);
                    let secret = server_handshake_secret(keylog.as_ref().unwrap());
                    let mut args = vec!["reseal".to_string(), suite.to_string(), secret];
                    args.extend(held.iter().map(|r| hex(r)));
                    let answer = run_client(&client, &args, Duration::from_secs(120));
                    if let Some(sealed) = answer.strip_prefix("flipped ") {
                        let last = held.len() - 1;
                        held[last] = unhex(sealed);
                        for r in &held {
                            let _ = to_client.write_all(r);
                        }
                        log = format!("flipped the Finished's last byte in protected record {last}");
                        done = true;
                    } else if answer != "more" {
                        log = format!("reseal: {answer}");
                        for r in &held {
                            let _ = to_client.write_all(r);
                        }
                        done = true;
                    }
                }
                _ => {
                    let _ = to_client.write_all(&record);
                }
            }
        }
        let _ = to_client.shutdown(Shutdown::Write);
        let _ = upstream.join();
        log
    });
    (proxy_port, handle)
}

// ---------------------------------------------------------------------
// The runs.

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

/// The client's line for a case, and what is wrong with it (empty when it
/// is what the case expects).
type CaseResult = (String, Vec<String>);

/// Runs `case` against a server of its own.
fn run_case(openssl: &str, pki: &Path, client: &Client, case: &Case, index: usize) -> CaseResult {
    let keylog =
        (case.tamper == Tamper::BadFinished).then(|| pki.join(format!("keylog-{index}-{}.txt", now_ms())));
    let server = match start_server(openssl, pki, case, keylog.as_deref()) {
        Ok(server) => server,
        Err(why) => return ("no server".into(), vec![why]),
    };
    let (port, proxy) = if case.tamper == Tamper::None {
        (server.port, None)
    } else {
        let (port, handle) = start_proxy(server.port, case.tamper, keylog.clone(), client.clone());
        (port, Some(handle))
    };
    let args: Vec<String> = vec![
        "connect".into(),
        port.to_string(),
        case.host.into(),
        pki.join(case.roots).to_str().unwrap().into(),
        case.alpn.into(),
    ];
    let line = run_client(client, &args, Duration::from_secs(180));
    let proxy_log = proxy.map(|h| h.join().unwrap());
    let (trace, stderr) = finish_server(server);
    let alerts = trace_alerts(&trace);
    let mut wrong = Vec::new();
    match &case.expect {
        Expect::Page { cipher, alpn, scheme } => {
            let want = format!("ok alpn={alpn} cipher={cipher} ");
            if !line.starts_with(&want) || !line.ends_with(" end=close_notify") {
                wrong.push(format!("the client gave `{line}`, not `{want}... end=close_notify`"));
            }
            let got = trace_scheme(&trace).unwrap_or_else(|| "none".into());
            if got != *scheme {
                wrong.push(format!("the CertificateVerify's scheme is {got}, not {scheme}"));
            }
            if alerts.iter().any(|(_, code)| *code != Some(0)) {
                wrong.push(format!("the trace holds alerts other than close_notify: {alerts:?}"));
            }
        }
        Expect::Sends(code) | Expect::SendsUndecoded(code) => {
            let want = format!("fail alert={code} ");
            if !line.starts_with(&want) {
                wrong.push(format!("the client gave `{line}`, not `{want}...`"));
            }
            let seen = if matches!(case.expect, Expect::Sends(_)) { Some(*code) } else { None };
            if !alerts.contains(&(false, seen)) {
                wrong.push(format!("the server did not receive the alert {seen:?}: {alerts:?}"));
            }
        }
        Expect::Receives(code) => {
            let want = format!("fail alert={code} ");
            if !line.starts_with(&want) {
                wrong.push(format!("the client gave `{line}`, not `{want}...`"));
            }
            if !alerts.contains(&(true, Some(*code))) {
                wrong.push(format!("the server did not send the alert {code}: {alerts:?}"));
            }
        }
    }
    if let Some(log) = &proxy_log
        && !log.starts_with("flipped")
    {
        wrong.push(format!("the proxy changed nothing: {log}"));
    }
    if !wrong.is_empty() {
        wrong.push(format!("server stderr: {}", stderr.trim()));
        if std::env::var_os("LSC_TLS_INTEROP_TRACE").is_some() {
            wrong.push(format!("trace:\n{trace}"));
        }
    }
    let shown = match proxy_log {
        Some(log) => format!("{line} [proxy: {log}]"),
        None => line,
    };
    (shown, wrong)
}

/// Runs every case for `target`, four at a time, prints the matrix, and
/// fails with each case that went wrong.
fn interop(target: &str) {
    let Some(openssl) = openssl() else { return };
    if target == "node" && !node_available() {
        eprintln!("skipping the node run: `node` is not on PATH");
        return;
    }
    let dir = scratch(target);
    let pki = dir.join("pki");
    std::fs::create_dir_all(&pki).unwrap();
    make_pki(&openssl, &pki);
    let client = build(&dir, target);
    let cases = cases();
    let results: Mutex<Vec<Option<CaseResult>>> = Mutex::new(vec![None; cases.len()]);
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::SeqCst);
                    let Some(case) = cases.get(index) else { break };
                    let result = run_case(&openssl, &pki, &client, case, index);
                    results.lock().unwrap()[index] = Some(result);
                }
            });
        }
    });
    let results = results.lock().unwrap();
    let mut matrix = format!("== {target}\n");
    let mut failures = Vec::new();
    for (case, result) in cases.iter().zip(results.iter()) {
        let (line, wrong) = result.clone().unwrap();
        matrix.push_str(&format!("{} {}: {line}\n", if wrong.is_empty() { "  " } else { "X " }, case.name));
        for w in wrong {
            failures.push(format!("{target}, {}: {w}", case.name));
        }
    }
    eprint!("{matrix}");
    if failures.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(failures.is_empty(), "cases that went wrong:\n{}", failures.join("\n"));
}

#[test]
fn the_client_interoperates_with_openssl_s_server_natively() {
    interop("native");
}

#[test]
fn the_client_interoperates_with_openssl_s_server_on_node() {
    interop("node");
}

// ---------------------------------------------------------------------
// lsc/https through a CONNECT proxy.

/// The tunnel cases' leaf, under the `tunnel` root: P-256, for the names
/// the cases fetch through the proxy and for `localhost`, which they reach
/// straight.
const TUNNEL_LEAF_EXTENSIONS: &str = "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:first.test,DNS:second.test,DNS:localhost\n";

/// tests/l8_https_tunnel's package in `dir`, on lib/https, built for
/// `target`.
fn build_tunnel(dir: &Path, target: &str) -> Client {
    let lib = root().join("lib");
    let manifest = format!(
        "Package(\n  name: \"lsc/https_tunnel_test\"\n  version: \"0.1.0\"\n  capabilities: [log, net, clock, random, fs.read, env, task, args]\n  deps: [\n    Dep(name: \"http\", path: \"{}\")\n    Dep(name: \"https\", path: \"{}\", grant: [net, clock, random, fs.read, env, task])\n    Dep(name: \"tls\", path: \"{}\")\n  ]\n)\n",
        lib.join("http").display(),
        lib.join("https").display(),
        lib.join("tls").display()
    );
    let from = root().join("tests/l8_https_tunnel");
    build_package(&dir.join("tunnel-program"), &from, &["main.lsc"], &manifest, "tunnel", target)
}

/// The files `s_server -HTTP` serves from `site`, each a whole HTTP
/// response: a page, and redirects to it on another host. `port` is the
/// server's, for the redirect to `localhost`.
fn write_site(site: &Path, port: u16) {
    let page = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 8\r\nConnection: close\r\n\r\nthe page";
    let moved = |to: String| {
        format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
    };
    std::fs::write(site.join("page"), page).unwrap();
    std::fs::write(site.join("hop"), moved("https://second.test/page".into())).unwrap();
    std::fs::write(site.join("tolocal"), moved(format!("https://localhost:{port}/page"))).unwrap();
    std::fs::write(site.join("tofirst"), moved("https://first.test/page".into())).unwrap();
}

/// A CONNECT proxy on 127.0.0.1 for one tunnel case: for each connection
/// it reads the CONNECT request's head and notes its first line, then
/// connects to the server at 127.0.0.1:`server`, whatever host the
/// request names, answers 200 and passes bytes both ways until both
/// sides end. It takes connections until `finish`.
struct ConnectProxy {
    port: u16,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    handle: std::thread::JoinHandle<()>,
}

fn start_connect_proxy(server: u16) -> ConnectProxy {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let (noted, stopping) = (seen.clone(), stop.clone());
    let handle = std::thread::spawn(move || {
        while !stopping.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((client, _)) => {
                    let noted = noted.clone();
                    std::thread::spawn(move || tunnel_one(client, server, &noted));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    });
    ConnectProxy { port, seen, stop, handle }
}

impl ConnectProxy {
    /// Stops taking connections; gives the request line of each CONNECT
    /// it took, in order. Each is noted before its 200, which the client
    /// waits for, so once the client has ended every one is here.
    fn finish(self) -> Vec<String> {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.handle.join();
        self.seen.lock().unwrap().clone()
    }
}

/// One connection of `ConnectProxy`.
fn tunnel_one(mut client: TcpStream, server: u16, seen: &Mutex<Vec<String>>) {
    client.set_nonblocking(false).unwrap();
    let _ = client.set_read_timeout(Some(Duration::from_secs(60)));
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") && head.len() < 8192 {
        match client.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => break,
        }
    }
    let line = String::from_utf8_lossy(&head).lines().next().unwrap_or("").to_string();
    seen.lock().unwrap().push(line);
    let Ok(mut to_server) = TcpStream::connect(("127.0.0.1", server)) else { return };
    if client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").is_err() {
        return;
    }
    let _ = client.set_read_timeout(None);
    let mut client_reader = client.try_clone().unwrap();
    let mut server_writer = to_server.try_clone().unwrap();
    let upstream = std::thread::spawn(move || {
        let _ = std::io::copy(&mut client_reader, &mut server_writer);
        let _ = server_writer.shutdown(Shutdown::Write);
    });
    let _ = std::io::copy(&mut to_server, &mut client);
    let _ = client.shutdown(Shutdown::Write);
    let _ = upstream.join();
}

/// A tunnel case: the program fetches `url`, following at most
/// `redirects`, with `HTTPS_PROXY` at the case's proxy and `NO_PROXY` set
/// to `no_proxy`. Its line must start with `want`, and the proxy must see
/// exactly the CONNECT lines `connects`, in order.
struct TunnelCase {
    name: &'static str,
    url: String,
    redirects: u32,
    no_proxy: &'static str,
    want: String,
    connects: Vec<&'static str>,
}

/// The tunnel cases, with the server at `port`. The last fails its
/// handshake, so it runs last, in case the server ends there.
fn tunnel_cases(port: u16) -> Vec<TunnelCase> {
    let first = "CONNECT first.test:443 HTTP/1.1";
    vec![
        TunnelCase {
            name: "a whole exchange through the tunnel",
            url: "https://first.test/page".into(),
            redirects: 0,
            no_proxy: "",
            want: "ok 200 https://first.test/page the page".into(),
            connects: vec![first],
        },
        TunnelCase {
            name: "a redirect between two https hosts tunnels again",
            url: "https://first.test/hop".into(),
            redirects: 1,
            no_proxy: "",
            want: "ok 200 https://second.test/page the page".into(),
            connects: vec![first, "CONNECT second.test:443 HTTP/1.1"],
        },
        TunnelCase {
            name: "a redirect to a host NO_PROXY lists goes straight",
            url: "https://first.test/tolocal".into(),
            redirects: 1,
            no_proxy: "localhost",
            want: format!("ok 200 https://localhost:{port}/page the page"),
            connects: vec![first],
        },
        TunnelCase {
            name: "a redirect from a host NO_PROXY lists tunnels",
            url: format!("https://localhost:{port}/tofirst"),
            redirects: 1,
            no_proxy: "localhost",
            want: "ok 200 https://first.test/page the page".into(),
            connects: vec![first],
        },
        TunnelCase {
            name: "the server's name is checked through the tunnel",
            url: "https://wrong.test/page".into(),
            redirects: 0,
            no_proxy: "",
            want: "fail TlsError(42): ".into(),
            connects: vec!["CONNECT wrong.test:443 HTTP/1.1"],
        },
    ]
}

/// Runs every tunnel case for `target` against one `s_server -HTTP`,
/// each with a proxy of its own, prints the matrix, and fails with each
/// case that went wrong.
fn tunnel(target: &str) {
    let Some(openssl) = openssl() else { return };
    if target == "node" && !node_available() {
        eprintln!("skipping the node run: `node` is not on PATH");
        return;
    }
    let dir = scratch(&format!("tunnel-{target}"));
    let pki = dir.join("pki");
    let site = dir.join("site");
    std::fs::create_dir_all(&pki).unwrap();
    std::fs::create_dir_all(&site).unwrap();
    make_root(&openssl, &pki, "tunnel", "p256");
    make_issued(&openssl, &pki, "tunnel-leaf", "p256", "tunnel-ca", "p256", TUNNEL_LEAF_EXTENSIONS);
    std::fs::copy(pki.join("tunnel-ca.pem"), pki.join("tunnel-chain.pem")).unwrap();
    let client = build_tunnel(&dir, target);
    let file = |name: &str| pki.join(name).to_str().unwrap().to_string();
    let args: Vec<String> = vec![
        "s_server".into(),
        "-accept".into(),
        "127.0.0.1:0".into(),
        "-HTTP".into(),
        "-cert".into(),
        file("tunnel-leaf.pem"),
        "-key".into(),
        file("tunnel-leaf.key"),
        "-cert_chain".into(),
        file("tunnel-chain.pem"),
    ];
    let mut server = spawn_server(&openssl, &args, &site).unwrap_or_else(|why| panic!("{why}"));
    write_site(&site, server.port);
    let roots = file("tunnel-ca.pem");
    let mut matrix = format!("== {target}\n");
    let mut failures = Vec::new();
    for case in tunnel_cases(server.port) {
        let proxy = start_connect_proxy(server.port);
        let env: Vec<(String, String)> = vec![
            ("https_proxy".into(), String::new()),
            ("HTTPS_PROXY".into(), format!("http://127.0.0.1:{}", proxy.port)),
            ("no_proxy".into(), String::new()),
            ("NO_PROXY".into(), case.no_proxy.into()),
        ];
        let args = vec![case.url.clone(), roots.clone(), case.redirects.to_string()];
        let line = run_client_with(&client, &args, &env, Duration::from_secs(120));
        let seen = proxy.finish();
        let mut wrong = Vec::new();
        if !line.starts_with(&case.want) {
            wrong.push(format!("the client gave `{line}`, not `{}...`", case.want));
        }
        if seen != case.connects {
            wrong.push(format!("the proxy saw {seen:?}, not {:?}", case.connects));
        }
        let mark = if wrong.is_empty() { "  " } else { "X " };
        matrix.push_str(&format!("{mark} {}: {line} [proxy: {}]\n", case.name, seen.join(", ")));
        for w in wrong {
            failures.push(format!("{target}, {}: {w}", case.name));
        }
    }
    let _ = server.child.kill();
    let _ = server.child.wait();
    let stderr = server.stderr.join().unwrap_or_default();
    eprint!("{matrix}");
    if failures.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
    } else {
        failures.push(format!("server stderr: {}", stderr.trim()));
    }
    assert!(failures.is_empty(), "tunnel cases that went wrong:\n{}", failures.join("\n"));
}

#[test]
fn https_fetches_through_a_connect_proxy_natively() {
    tunnel("native");
}

#[test]
fn https_fetches_through_a_connect_proxy_on_node() {
    tunnel("node");
}
