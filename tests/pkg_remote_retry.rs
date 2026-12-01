//! `lsc pkg` reads a served registry through `curl`
//! (compiler/lsc/pkg_remote.lsc). A read whose connection ended before
//! the registry sent any of its answer (refused, reset or closed in the
//! TLS handshake, or closed before the status line) is a GET, so `lsc`
//! tries it again, at most twice, 200 ms and then 1 s later, with a line
//! on standard error for each that names the host and curl's words. So is
//! a read answered 502, 503 or 504, a front whose backend is restarting:
//! at most twice, about 0.5 s and then about 2 s later, jittered, with a
//! line that names the host and the status. Nothing else is tried again:
//! not a certificate that does not verify, and not any other status, a 500
//! included. A measurement found one reset in 2,359 requests to
//! pkg.lightscript.org while its Caddy loaded a new config (Nov 12 2026),
//! and one reset failed the command; another found about 7 GETs on
//! fresh connections answered 502 at each rollback of a failed release.
//!
//! Each test serves tests/compiler_lsc_pkg_registry/reg over HTTPS with
//! `openssl s_server -HTTP`, from a copy whose files are whole HTTP
//! answers (`serve_copy`), with a certificate of 127.0.0.1 from a
//! throwaway CA that `CURL_CA_BUNDLE` names, behind a proxy on 127.0.0.1
//! that does to each connection, in order, what the test plans (`Act`):
//! reset it once the client's TLS hello has come, close it there, or pass
//! it to the server. `lsc pkg witness-status` then reads the log's
//! checkpoint and w's cosignature, as the `ws-file-url` case of
//! tests/compiler_lsc_pkg_registry/cases.txt reads them from disk.
//!
//! They need `curl` and `openssl` on PATH. Where there is no `openssl`,
//! the tests that serve say so on standard error and pass, as
//! tests/l8_tls_interop.rs does.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader, Read};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What `lsc pkg witness-status` prints for w's cosignature of the log.
const W_OK: &str = "SHA256:RXGJu17ub4bavlJ7mAaTBYmL3bBZ2Jy8M/3n0EhtObo: ok, cosigned size 1 ";

/// How each retry's line on standard error starts, before the host.
const RETRY: &str = "lsc pkg: no answer from ";

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/compiler_lsc_pkg_registry")
}

/// A fresh folder for the test `name`.
fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pkg_remote_retry").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("home")).unwrap();
    dir
}

/// Whether `program arg` runs.
fn runs(program: &str, arg: &str) -> bool {
    Command::new(program)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Runs `openssl` in `dir`; it must succeed.
fn openssl(dir: &Path, args: &[&str]) {
    let out = Command::new("openssl").args(args).current_dir(dir).stdin(Stdio::null()).output().unwrap();
    assert!(
        out.status.success(),
        "openssl {}: {}{}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

const CA_CONFIG: &str = "[req]\ndistinguished_name = dn\nx509_extensions = ca\nprompt = no\n\
[dn]\nCN = lsc pkg retry test CA\n\
[ca]\nbasicConstraints = critical,CA:TRUE\nkeyUsage = critical,keyCertSign,cRLSign\nsubjectKeyIdentifier = hash\n";

const LEAF_CONFIG: &str = "[req]\ndistinguished_name = dn\nprompt = no\n\
[dn]\nCN = 127.0.0.1\n\
[leaf]\nbasicConstraints = critical,CA:FALSE\nkeyUsage = critical,digitalSignature\n\
extendedKeyUsage = serverAuth\nsubjectAltName = IP:127.0.0.1\n\
subjectKeyIdentifier = hash\nauthorityKeyIdentifier = keyid\n";

/// In `dir`: a CA's certificate `<name>.pem` and its key `<name>.key`.
fn make_ca(dir: &Path, name: &str) {
    std::fs::write(dir.join("ca.cnf"), CA_CONFIG).unwrap();
    let (key, cert) = (format!("{name}.key"), format!("{name}.pem"));
    openssl(
        dir,
        &[
            "req",
            "-x509",
            "-config",
            "ca.cnf",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:prime256v1",
            "-nodes",
            "-keyout",
            &key,
            "-out",
            &cert,
            "-days",
            "2",
        ],
    );
}

/// In `dir`: leaf.pem, a certificate of 127.0.0.1 that the CA `ca`
/// issued, and its key leaf.key.
fn make_leaf(dir: &Path, ca: &str) {
    std::fs::write(dir.join("leaf.cnf"), LEAF_CONFIG).unwrap();
    openssl(
        dir,
        &[
            "req",
            "-new",
            "-config",
            "leaf.cnf",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:prime256v1",
            "-nodes",
            "-keyout",
            "leaf.key",
            "-out",
            "leaf.csr",
        ],
    );
    let (ca_cert, ca_key) = (format!("{ca}.pem"), format!("{ca}.key"));
    openssl(
        dir,
        &[
            "x509",
            "-req",
            "-in",
            "leaf.csr",
            "-CA",
            &ca_cert,
            "-CAkey",
            &ca_key,
            "-set_serial",
            "2",
            "-days",
            "2",
            "-extfile",
            "leaf.cnf",
            "-extensions",
            "leaf",
            "-out",
            "leaf.pem",
        ],
    );
}

/// The HTTP answer `s_server -HTTP` sends for a file of `body`.
fn answer(status: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.0 {status}\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body);
    out
}

/// Each file under `from`, at its place under `to` as a whole HTTP answer
/// that holds it.
fn serve_copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().unwrap().is_dir() {
            serve_copy(&source, &target);
        } else {
            std::fs::write(&target, answer("200 OK", &std::fs::read(&source).unwrap())).unwrap();
        }
    }
}

/// `openssl s_server -HTTP` on 127.0.0.1 at `port`, serving the folder it
/// runs in; it ends when dropped.
struct Server {
    child: Child,
    // Held open: s_server reads its stdin.
    _stdin: ChildStdin,
    port: u16,
    /// What it printed, both streams, for a failure's message.
    printed: Arc<Mutex<String>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A port on 127.0.0.1 that nothing listens on now.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// Copies each line of `from` into `printed`, and says on `ready` when one
/// starts with `ACCEPT`, which s_server prints once it listens.
fn collect(from: impl Read + Send + 'static, printed: Arc<Mutex<String>>, ready: mpsc::Sender<()>) {
    std::thread::spawn(move || {
        for line in BufReader::new(from).lines() {
            let Ok(line) = line else { break };
            if line.starts_with("ACCEPT") {
                let _ = ready.send(());
            }
            let mut p = printed.lock().unwrap();
            p.push_str(&line);
            p.push('\n');
        }
    });
}

/// s_server with `pki`'s leaf, serving `root`. `free_port` lets its port
/// go before s_server binds it, so another test can take it in between:
/// a server that exits before it listens is started again on a new port,
/// up to three times.
fn start_server(pki: &Path, root: &Path) -> Server {
    for _ in 0..3 {
        if let Some(server) = try_start_server(pki, root) {
            return server;
        }
    }
    panic!("openssl s_server exited before it listened, on three ports");
}

/// One start of s_server on a fresh port: the server once it listens, or
/// None when it exited first (its port was taken).
fn try_start_server(pki: &Path, root: &Path) -> Option<Server> {
    let port = free_port();
    let mut child = Command::new("openssl")
        .args(["s_server", "-accept", &format!("127.0.0.1:{port}"), "-HTTP", "-cert"])
        .arg(pki.join("leaf.pem"))
        .arg("-key")
        .arg(pki.join("leaf.key"))
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();
    let printed = Arc::new(Mutex::new(String::new()));
    let (ready, listening) = mpsc::channel();
    collect(child.stdout.take().unwrap(), printed.clone(), ready.clone());
    collect(child.stderr.take().unwrap(), printed.clone(), ready);
    let mut server = Server { child, _stdin: stdin, port, printed };
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(60) {
        if listening.recv_timeout(Duration::from_millis(200)).is_ok() {
            return Some(server);
        }
        if let Ok(Some(_)) = server.child.try_wait() {
            return None;
        }
    }
    panic!("openssl s_server printed no ACCEPT line: {}", server.printed.lock().unwrap());
}

/// What the proxy does to a connection.
#[derive(Clone, Copy, Debug)]
enum Act {
    /// Waits for the client's first bytes (its TLS hello), then closes
    /// with them unread, so the system sends a reset (RST), not an end.
    Reset,
    /// Reads what the client sends until it waits for an answer, then
    /// ends the stream (FIN): an end of file in the TLS handshake.
    Close,
    /// Passes the connection to the server, both ways.
    Pass,
    /// Passes the connection to the busy server, whose every file answers
    /// with a status (`busy_copy`): a front whose backend is restarting.
    Busy,
}

/// A proxy on 127.0.0.1 that acts on the `n`th connection it takes as its
/// plan's `n`th item says, and passes those after the plan to the server.
struct Proxy {
    port: u16,
    taken: Arc<AtomicUsize>,
}

/// Copies `from` into `to` to its end, then ends `to`'s writing half.
fn pump(mut from: TcpStream, mut to: TcpStream) {
    let _ = std::io::copy(&mut from, &mut to);
    let _ = to.shutdown(Shutdown::Write);
}

fn act(client: TcpStream, act: Act, server_port: u16, busy_port: u16) {
    match act {
        Act::Busy => {
            let Ok(server) = TcpStream::connect(("127.0.0.1", busy_port)) else { return };
            let (client_in, server_out) = (client.try_clone().unwrap(), server.try_clone().unwrap());
            let up = std::thread::spawn(move || pump(client_in, server_out));
            pump(server, client);
            let _ = up.join();
        }
        Act::Reset => {
            let _ = client.set_read_timeout(Some(Duration::from_secs(30)));
            let mut first = [0u8; 1];
            let _ = client.peek(&mut first);
            drop(client);
        }
        Act::Close => {
            let _ = client.set_read_timeout(Some(Duration::from_millis(300)));
            let mut buffer = [0u8; 65536];
            let mut reading = &client;
            while let Ok(n) = reading.read(&mut buffer) {
                if n == 0 {
                    break;
                }
            }
            let _ = client.shutdown(Shutdown::Both);
        }
        Act::Pass => {
            let Ok(server) = TcpStream::connect(("127.0.0.1", server_port)) else { return };
            let (client_in, server_out) = (client.try_clone().unwrap(), server.try_clone().unwrap());
            let up = std::thread::spawn(move || pump(client_in, server_out));
            pump(server, client);
            let _ = up.join();
        }
    }
}

fn start_proxy(server_port: u16, plan: Vec<Act>) -> Proxy {
    start_proxy_busy(server_port, server_port, plan)
}

/// `start_proxy`, with `Act::Busy` passing to the server at `busy_port`.
fn start_proxy_busy(server_port: u16, busy_port: u16, plan: Vec<Act>) -> Proxy {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let taken = Arc::new(AtomicUsize::new(0));
    let count = taken.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(client) = stream else { continue };
            let n = count.fetch_add(1, Ordering::SeqCst);
            let what = plan.get(n).copied().unwrap_or(Act::Pass);
            std::thread::spawn(move || act(client, what, server_port, busy_port));
        }
    });
    Proxy { port, taken }
}

/// The test's folder and a server of the registry, its served files
/// changed by `change`; or `None`, said on standard error, where there is
/// no `openssl`.
fn serving(name: &str, change: impl Fn(&Path)) -> Option<(PathBuf, Server)> {
    if !runs("openssl", "version") {
        eprintln!("skipping {name}: no `openssl` on PATH to serve HTTPS with");
        return None;
    }
    let dir = workspace(name);
    let pki = dir.join("pki");
    std::fs::create_dir_all(&pki).unwrap();
    make_ca(&pki, "ca");
    make_ca(&pki, "other");
    make_leaf(&pki, "ca");
    let root = dir.join("served");
    serve_copy(&fixtures().join("reg"), &root.join("reg"));
    change(&root);
    let server = start_server(&pki, &root);
    Some((dir, server))
}

/// Each file under `from`, at its place under `to`, as an answer of
/// `status` instead of the file: what a front sends while its backend
/// restarts.
fn busy_copy(from: &Path, to: &Path, status: &str) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().unwrap().is_dir() {
            busy_copy(&source, &target, status);
        } else {
            std::fs::write(&target, answer(status, b"busy\n")).unwrap();
        }
    }
}

/// A second server with the test's leaf, whose every registry file
/// answers `status` (as `502 Bad Gateway`).
fn busy_server(dir: &Path, status: &str) -> Server {
    let root = dir.join("busy");
    busy_copy(&fixtures().join("reg"), &root.join("reg"), status);
    start_server(&dir.join("pki"), &root)
}

/// The lines of standard error that announce a retry after a busy status
/// from 127.0.0.1:`port`.
fn busy_retries(out: &Output, port: u16) -> Vec<String> {
    let host = format!("lsc pkg: 127.0.0.1:{port} answered HTTP ");
    String::from_utf8_lossy(&out.stderr).lines().filter(|l| l.starts_with(&host)).map(String::from).collect()
}

/// The wait in ms that a retry's line names (`trying again in <n> ms`).
fn waited_ms(line: &str) -> u64 {
    let after = line.split("trying again in ").nth(1).unwrap_or("");
    after.split(" ms").next().unwrap_or("").parse().unwrap_or(0)
}

/// `lsc pkg witness-status` of w on the registry at 127.0.0.1:`port`,
/// with curl trusting only the CA `ca` names (`ca.pem` or `other.pem` in
/// the test's pki folder) where there is one, in a home of the test's
/// own; stopped after 2 minutes. Also how long it ran.
fn witness_status(dir: &Path, port: u16, ca: Option<&str>) -> (Output, Duration) {
    assert!(
        runs("curl", "--version"),
        "`lsc pkg` reads a served registry through `curl`, which is not on PATH"
    );
    let started = Instant::now();
    let mut command = Command::new(lsc_test_compiler::path());
    if let Some(ca) = ca {
        command.env("CURL_CA_BUNDLE", dir.join("pki").join(ca));
    }
    let child = command
        .args(["pkg", "witness-status", "--witness"])
        .arg(fixtures().join("keys/w.pub"))
        .args(["--max-age", "999999999999"])
        .arg(format!("https://127.0.0.1:{port}/reg"))
        .current_dir(dir)
        .env("HOME", dir.join("home"))
        .env("XDG_CACHE_HOME", dir.join("home/.cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_FIX_LOG")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("LSC_RUST")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let (done, output) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(child.wait_with_output());
    });
    match output.recv_timeout(Duration::from_secs(120)) {
        Ok(out) => (out.unwrap(), started.elapsed()),
        Err(_) => {
            let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
            panic!("lsc pkg witness-status ran past 2 minutes");
        }
    }
}

/// The lines of standard error that announce a retry of a read from
/// 127.0.0.1:`port`.
fn retries(out: &Output, port: u16) -> Vec<String> {
    let host = format!("{RETRY}127.0.0.1:{port} ");
    String::from_utf8_lossy(&out.stderr).lines().filter(|l| l.starts_with(&host)).map(String::from).collect()
}

/// `out` for a failure's message, with what the server printed.
fn show(out: &Output, server: Option<&Server>) -> String {
    format!(
        "exit {:?}\n--- stdout ---\n{}--- stderr ---\n{}--- server ---\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
        server.map(|s| s.printed.lock().unwrap().clone()).unwrap_or_default()
    )
}

/// The plain case first: with no fault, the served registry reads as the
/// one on disk does, and nothing is tried again.
#[test]
fn a_served_registry_reads_with_no_retry() {
    let Some((dir, server)) = serving("plain", |_| {}) else { return };
    let proxy = start_proxy(server.port, vec![]);
    let (out, _) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert!(out.status.success(), "{shown}");
    assert!(String::from_utf8_lossy(&out.stdout).starts_with(W_OK), "{shown}");
    assert!(retries(&out, proxy.port).is_empty(), "{shown}");
}

/// A reset as the TLS handshake begins, as a host reloading its config
/// gives, is tried again 200 ms later, with one line that names the host,
/// and the read then succeeds.
#[test]
fn a_reset_in_the_tls_handshake_is_tried_again() {
    let Some((dir, server)) = serving("reset", |_| {}) else { return };
    let proxy = start_proxy(server.port, vec![Act::Reset]);
    let (out, _) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert!(out.status.success(), "{shown}");
    assert!(String::from_utf8_lossy(&out.stdout).starts_with(W_OK), "{shown}");
    let lines = retries(&out, proxy.port);
    assert_eq!(lines.len(), 1, "{shown}");
    assert!(lines[0].ends_with("; trying again in 200 ms (retry 1 of 2)"), "{shown}");
}

/// The cosignature, read second and through the read that takes a
/// missing file as none (`pkgRemoteGetInto`), is tried again the same
/// way: the checkpoint's connection passes, the cosignature's first is
/// reset.
#[test]
fn a_reset_of_the_second_read_is_tried_again() {
    let Some((dir, server)) = serving("reset-second", |_| {}) else { return };
    let proxy = start_proxy(server.port, vec![Act::Pass, Act::Reset]);
    let (out, _) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert!(out.status.success(), "{shown}");
    assert!(String::from_utf8_lossy(&out.stdout).starts_with(W_OK), "{shown}");
    let lines = retries(&out, proxy.port);
    assert_eq!(lines.len(), 1, "{shown}");
    assert!(lines[0].ends_with("; trying again in 200 ms (retry 1 of 2)"), "{shown}");
    assert_eq!(proxy.taken.load(Ordering::SeqCst), 3, "connections taken\n{shown}");
}

/// An end of the stream in the TLS handshake, then a reset, are each
/// tried again, 200 ms and then 1 s later: two retries, and the third try
/// succeeds.
#[test]
fn a_close_and_then_a_reset_are_each_tried_again() {
    let Some((dir, server)) = serving("close-reset", |_| {}) else { return };
    let proxy = start_proxy(server.port, vec![Act::Close, Act::Reset]);
    let (out, took) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert!(out.status.success(), "{shown}");
    assert!(String::from_utf8_lossy(&out.stdout).starts_with(W_OK), "{shown}");
    let lines = retries(&out, proxy.port);
    assert_eq!(lines.len(), 2, "{shown}");
    assert!(lines[0].ends_with("; trying again in 200 ms (retry 1 of 2)"), "{shown}");
    assert!(lines[1].ends_with("; trying again in 1000 ms (retry 2 of 2)"), "{shown}");
    assert!(
        took >= Duration::from_millis(1200),
        "it waited {took:?} in all, less than the two backoffs\n{shown}"
    );
}

/// A read is tried at most three times: after two retries, the third
/// reset fails the command with curl's words, as one reset did before.
#[test]
fn a_third_reset_is_not_tried_again() {
    let Some((dir, server)) = serving("cap", |_| {}) else { return };
    let proxy = start_proxy(server.port, vec![Act::Reset, Act::Reset, Act::Reset]);
    let (out, _) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert_eq!(out.status.code(), Some(1), "{shown}");
    assert_eq!(retries(&out, proxy.port).len(), 2, "{shown}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&format!("error: cannot read `https://127.0.0.1:{}/reg/", proxy.port)),
        "{shown}"
    );
    assert_eq!(proxy.taken.load(Ordering::SeqCst), 3, "connections taken\n{shown}");
}

/// A connection refused (nothing listens) is tried again twice too, then
/// fails.
#[test]
fn a_refused_connection_is_tried_again_twice() {
    assert!(
        runs("curl", "--version"),
        "`lsc pkg` reads a served registry through `curl`, which is not on PATH"
    );
    let dir = workspace("refused");
    let port = free_port();
    let (out, _) = witness_status(&dir, port, None);
    let shown = show(&out, None);
    assert_eq!(out.status.code(), Some(1), "{shown}");
    assert_eq!(retries(&out, port).len(), 2, "{shown}");
}

/// A certificate that does not verify still fails closed, at once: it is
/// never tried again.
#[test]
fn a_certificate_that_does_not_verify_is_not_tried_again() {
    let Some((dir, server)) = serving("certificate", |_| {}) else { return };
    let proxy = start_proxy(server.port, vec![]);
    let (out, _) = witness_status(&dir, proxy.port, Some("other.pem"));
    let shown = show(&out, Some(&server));
    assert_eq!(out.status.code(), Some(1), "{shown}");
    assert!(retries(&out, proxy.port).is_empty(), "{shown}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("certificate"), "{shown}");
    assert_eq!(proxy.taken.load(Ordering::SeqCst), 1, "connections taken\n{shown}");
}

/// An answer with a status is never tried again, a 500 included: the
/// log's checkpoint, which `lsc` reads first, answers 500 and fails the
/// command after one connection.
#[test]
fn a_500_is_not_tried_again() {
    let Some((dir, server)) = serving("500", |root| {
        let body = b"try later\n";
        std::fs::write(root.join("reg/log/checkpoint"), answer("500 Internal Server Error", body)).unwrap();
    }) else {
        return;
    };
    let proxy = start_proxy(server.port, vec![]);
    let (out, _) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert_eq!(out.status.code(), Some(1), "{shown}");
    assert!(retries(&out, proxy.port).is_empty(), "{shown}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("500"), "{shown}");
    assert_eq!(proxy.taken.load(Ordering::SeqCst), 1, "connections taken\n{shown}");
}

/// Nor is a 500 for the cosignature, read second: two connections in
/// all, one per file, and the command fails.
#[test]
fn a_500_of_the_second_read_is_not_tried_again() {
    let Some((dir, server)) = serving("500-second", |root| {
        for entry in std::fs::read_dir(root.join("reg/log/witness")).unwrap() {
            std::fs::write(entry.unwrap().path(), answer("500 Internal Server Error", b"try later\n"))
                .unwrap();
        }
    }) else {
        return;
    };
    let proxy = start_proxy(server.port, vec![]);
    let (out, _) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert_ne!(out.status.code(), Some(0), "{shown}");
    assert!(retries(&out, proxy.port).is_empty(), "{shown}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("500"), "{shown}");
    assert_eq!(proxy.taken.load(Ordering::SeqCst), 2, "connections taken\n{shown}");
}

/// A 502, as a front gives a request that comes in while it rolls back a
/// failed release (a measurement of Nov 12 2026: about 7 GETs
/// on fresh connections a rollback), is a GET's answer from a server that
/// will be back: it is tried again about 0.5 s later, with one line that
/// names the host and the status, and the read then succeeds.
#[test]
fn a_502_is_tried_again() {
    let Some((dir, server)) = serving("502", |_| {}) else { return };
    let busy = busy_server(&dir, "502 Bad Gateway");
    let proxy = start_proxy_busy(server.port, busy.port, vec![Act::Busy]);
    let (out, took) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert!(out.status.success(), "{shown}");
    assert!(String::from_utf8_lossy(&out.stdout).starts_with(W_OK), "{shown}");
    let lines = busy_retries(&out, proxy.port);
    assert_eq!(lines.len(), 1, "{shown}");
    assert!(lines[0].contains(" answered HTTP 502; trying again in "), "{shown}");
    assert!(lines[0].ends_with(" ms (retry 1 of 2)"), "{shown}");
    let wait = waited_ms(&lines[0]);
    assert!((400..=600).contains(&wait), "a first wait of {wait} ms\n{shown}");
    assert!(took >= Duration::from_millis(wait), "it ran {took:?}, less than its wait\n{shown}");
    assert!(retries(&out, proxy.port).is_empty(), "{shown}");
    assert_eq!(proxy.taken.load(Ordering::SeqCst), 3, "connections taken\n{shown}");
}

/// The cosignature, read second and through the read that takes a missing
/// file as none (`pkgRemoteGetInto`, which runs curl without `--fail`), is
/// tried again the same way.
#[test]
fn a_502_of_the_second_read_is_tried_again() {
    let Some((dir, server)) = serving("502-second", |_| {}) else { return };
    let busy = busy_server(&dir, "502 Bad Gateway");
    let proxy = start_proxy_busy(server.port, busy.port, vec![Act::Pass, Act::Busy]);
    let (out, _) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert!(out.status.success(), "{shown}");
    assert!(String::from_utf8_lossy(&out.stdout).starts_with(W_OK), "{shown}");
    let lines = busy_retries(&out, proxy.port);
    assert_eq!(lines.len(), 1, "{shown}");
    assert!(lines[0].contains(" answered HTTP 502; "), "{shown}");
    assert!(lines[0].ends_with(" ms (retry 1 of 2)"), "{shown}");
    assert_eq!(proxy.taken.load(Ordering::SeqCst), 3, "connections taken\n{shown}");
}

/// Two 503s are each tried again, about 0.5 s and then about 2 s later
/// (each wait jittered), and the third try succeeds.
#[test]
fn two_503s_are_each_tried_again() {
    let Some((dir, server)) = serving("503", |_| {}) else { return };
    let busy = busy_server(&dir, "503 Service Unavailable");
    let proxy = start_proxy_busy(server.port, busy.port, vec![Act::Busy, Act::Busy]);
    let (out, took) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert!(out.status.success(), "{shown}");
    let lines = busy_retries(&out, proxy.port);
    assert_eq!(lines.len(), 2, "{shown}");
    assert!(lines[0].contains(" answered HTTP 503; "), "{shown}");
    assert!(lines[1].ends_with(" ms (retry 2 of 2)"), "{shown}");
    let (first, second) = (waited_ms(&lines[0]), waited_ms(&lines[1]));
    assert!((400..=600).contains(&first), "a first wait of {first} ms\n{shown}");
    assert!((1600..=2400).contains(&second), "a second wait of {second} ms\n{shown}");
    assert!(took >= Duration::from_millis(first + second), "it ran {took:?}\n{shown}");
}

/// A read is tried at most three times: a third 504 fails the command with
/// the status named, after two retries.
#[test]
fn a_third_504_is_not_tried_again() {
    let Some((dir, server)) = serving("504", |_| {}) else { return };
    let busy = busy_server(&dir, "504 Gateway Timeout");
    let proxy = start_proxy_busy(server.port, busy.port, vec![Act::Busy, Act::Busy, Act::Busy]);
    let (out, _) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert_eq!(out.status.code(), Some(1), "{shown}");
    assert_eq!(busy_retries(&out, proxy.port).len(), 2, "{shown}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("error: cannot read `https://127.0.0.1:"), "{shown}");
    // curl's own words for the status, so the proxy's port can't match.
    assert!(stderr.lines().any(|l| l.starts_with("error: ") && l.contains("error: 504")), "{shown}");
    assert_eq!(proxy.taken.load(Ordering::SeqCst), 3, "connections taken\n{shown}");
}

/// The same for the cosignature, read second through `pkgRemoteGetInto`
/// (curl without `--fail`): after two retries its third 504 fails the
/// command, in that read's own words.
#[test]
fn a_third_504_of_the_second_read_is_not_tried_again() {
    let Some((dir, server)) = serving("504-second", |_| {}) else { return };
    let busy = busy_server(&dir, "504 Gateway Timeout");
    let proxy = start_proxy_busy(server.port, busy.port, vec![Act::Pass, Act::Busy, Act::Busy, Act::Busy]);
    let (out, _) = witness_status(&dir, proxy.port, Some("ca.pem"));
    let shown = show(&out, Some(&server));
    assert_ne!(out.status.code(), Some(0), "{shown}");
    assert_eq!(busy_retries(&out, proxy.port).len(), 2, "{shown}");
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("the server answered HTTP 504"), "{shown}");
    assert_eq!(proxy.taken.load(Ordering::SeqCst), 4, "connections taken\n{shown}");
}
