//! J2 slice C3: the `net` and `listen` capabilities and the `net.only`,
//! `net.onlyPath` and `listen.onlyPath` membranes on `--target node`
//! (docs/j1-js-backend.md, "J2 slice C3"). Each parity program runs
//! natively and on node, plain and under `tests/golden_node.rs`'s poisoned
//! prelude plus its `NET_UNPOISON`; standard output, standard error and the
//! exit status must match byte for byte. Every server is local: a TCP
//! listener on 127.0.0.1, or a Unix socket in the system's temporary
//! directory when its path fits, otherwise under /tmp. The rebinding test
//! is node only: it swaps node's resolver for a fixed one, and node refuses
//! where native would connect (a recorded deviation).

#[path = "support/ci.rs"]
mod ci;
mod port_lock;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/socket_link.rs"]
mod socket_link;

#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use ci::node_available;
use port_lock::free_port;
use socket_link::lsc_literal;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// node's full path: each run clears the environment, `PATH` included.
fn node() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join("node"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| "node".into())
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn unique() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    format!("{}-{stamp}-{n}", std::process::id())
}

/// A fresh directory for one test, under this test binary's temporary
/// directory. It is never reused, so no test removes anything it did not
/// create.
fn fresh(name: &str) -> PathBuf {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_net").join(format!("{name}-{}", unique()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// A fresh Unix socket path in the system's temporary folder where it fits
/// `sun_path` (104 bytes on macOS), else under /tmp
/// (tests/support/socket_link.rs; a macOS CI host refuses /tmp).
fn sock_path(name: &str) -> String {
    socket_link::socket_path(&format!("lsc-node-net-{name}-{}.sock", unique()))
}

/// A raw string constant from `tests/golden_node.rs`, so that both tests
/// poison exactly the same built-ins.
fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

/// The poisoned copy of `script`: the prelude, then `NET_UNPOISON`, as
/// `tests/golden_node.rs` runs a program that grants `net` or `listen`.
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

/// A program built three ways: native, node, and node poisoned.
struct Built {
    native: PathBuf,
    node: PathBuf,
    poisoned: PathBuf,
}

fn build(name: &str, source: &str) -> Built {
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    let node = dir.join(format!("{name}.mjs"));
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        node.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    let poisoned = poisoned(&node);
    Built { native, node, poisoned }
}

/// Runs `cmd` with an empty environment and fails after 30 seconds.
fn run(mut cmd: Command) -> Output {
    cmd.env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 30 seconds");
        }
    }
}

fn node_cmd(script: &Path) -> Command {
    let mut c = Command::new(node());
    c.arg(script);
    c
}

fn assert_same(label: &str, out: &Output, native: &Output) {
    assert_eq!(
        text(&out.stdout),
        text(&native.stdout),
        "{label}: standard output (stderr: {})",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stderr), text(&native.stderr), "{label}: standard error");
    assert_eq!(out.status.code(), native.status.code(), "{label}: exit status");
    assert_eq!(out.status.signal(), native.status.signal(), "{label}: signal");
}

/// Runs `b` natively, on node and on node poisoned. `before` runs before
/// each run (with its label) and `after` after it. Every run must match
/// native's; returns native's output.
fn same_with(b: &Built, before: impl Fn(&str), after: impl Fn(&str)) -> Output {
    before("native");
    let native = run(Command::new(&b.native));
    after("native");
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        before(label);
        let out = run(node_cmd(script));
        after(label);
        assert_same(label, &out, &native);
    }
    native
}

fn same(b: &Built) -> Output {
    same_with(b, |_| {}, |_| {})
}

const HELPERS: &str = "fn said(b: Bytes) -> str:
  t = b.text()
  if t:
    | is Utf8Error: \"bad\"
    | else: t

fn try[net, log](label: str, host: str, port: Port):
  s <= net.connect(host, port)
  if s:
    | is IoError: print(label + \": \" + s.message)
    | else:
      print(label + \": connected\")
      now s.close()

fn dial[net, log](label: str, path: str):
  s <= net.unix(path)
  if s:
    | is IoError: print(label + \": \" + s.message)
    | else:
      print(label + \": connected\")
      _ <= s.write(\"hi\".bytes())
      now s.close()

fn acceptOne[listen, net, log](l: Listener) -> null | IoError:
  c <= l.accept()
  conn = c!
  chunk <= conn.read(max: 16)
  got = chunk!
  if got:
    | is null: print(\"accepted: eof\")
    | else: print(\"accepted: \" + said(got))
  now conn.close()
  null
";

/// A TCP echo through `listen.tcp` and `net.connect`, with the connecting
/// side under `net.only(\"127.0.0.1\", port)`; then every host spelling
/// that `net.only` must refuse, each tried while the listener is open, so a
/// leak would print `connected`: uppercase, a trailing dot, a subdomain,
/// another port, punycode against its unicode form, and the loopback
/// aliases `127.0.0.1`, `[::1]`, `::1`, `2130706433` and `0x7f.1` under a
/// name grant. The IP literal grant connects. After close, the port
/// refuses. (A port outside 0..65535 is no longer a runtime case: a `Port`
/// cannot hold one, so `Port(70000)` is a compile error.)
#[test]
fn tcp_echo_and_net_only_match_native() {
    if !node_available() {
        return;
    }
    let (port, _port_lock) = free_port();
    let mut refusals = String::new();
    for (grant, grant_port, host, host_port) in [
        ("api.example.com", "443", "API.example.com", "443"),
        ("api.example.com", "443", "api.example.com.", "443"),
        ("api.example.com", "443", "x.api.example.com", "443"),
        ("api.example.com", "443", "api.example.com", "444"),
        ("xn--bcher-kva.example", "443", "b\u{fc}cher.example", "443"),
        ("b\u{fc}cher.example", "443", "xn--bcher-kva.example", "443"),
        ("api.example.com", "port", "127.0.0.1", "port"),
        ("api.example.com", "port", "[::1]", "port"),
        ("api.example.com", "port", "::1", "port"),
        ("api.example.com", "port", "2130706433", "port"),
        ("api.example.com", "port", "0x7f.1", "port"),
        ("localhost", "port", "127.0.0.1", "port"),
        ("127.0.0.1", "port", "127.0.0.2", "port"),
        ("127.0.0.1", "port", "127.0.0.1", "0"),
        ("127.0.0.1", "port", "127.0.0.1", "port"),
    ] {
        // `port` is the listener's `Port`; a number is written `Port(n)`.
        let port_of = |p: &str| if p == "port" { p.to_string() } else { format!("Port({p})") };
        let (grant_at, host_at) = (port_of(grant_port), port_of(host_port));
        refusals.push_str(&format!(
            "  await try[net.only(\"{grant}\", {grant_at}), log](\"only {grant} {grant_port} -> {host} {host_port}\", \"{host}\", {host_at})\n"
        ));
    }
    let source = format!(
        "{HELPERS}
fn ask[net, log](host: str, port: Port) -> null | IoError:
  s <= net.connect(host, port)
  conn = s!
  await conn.write(\"ping\".bytes())!
  chunk <= conn.read(max: 4096)
  got = chunk!
  if got:
    | is null: print(\"client: closed\")
    | else: print(\"client got \" + said(got))
  now conn.close()
  null

fn echo[listen, net, log](l: Listener) -> null | IoError:
  c <= l.accept()
  conn = c!
  chunk <= conn.read(max: 4096)
  got = chunk!
  if got:
    | is null: print(\"server: closed\")
    | else:
      print(\"server got \" + said(got))
      await conn.write(\"pong\".bytes())!
  now conn.close()
  null

fn go[listen, net, log, task]() -> null | IoError:
  port = Port({port})
  l <= listen.tcp(port)
  server = l!
  e = task echo(server)
  a <= ask[net.only(\"127.0.0.1\", port), log](\"127.0.0.1\", port)
  if a is IoError: print(\"ask: \" + a.message)
  b <= e
  if b is IoError: print(\"echo: \" + b.message)
{refusals}  now server.close()
  await try(\"closed port\", \"127.0.0.1\", port)
  await try(\"empty host\", \"\", port)
  null

fn main[listen, net, log, task]():
  r <= go()
  if r is IoError: print(\"go: \" + r.message)
"
    );
    let b = build("tcp", &source);
    let out = same(&b);
    let stdout = text(&out.stdout);
    assert!(stdout.contains("server got ping\nclient got pong\n"), "{stdout}");
    let connected: Vec<&str> = stdout.lines().filter(|l| l.ends_with(": connected")).collect();
    assert_eq!(connected, ["only 127.0.0.1 port -> 127.0.0.1 port: connected"], "{stdout}");
    for line in stdout
        .lines()
        .filter(|l| l.starts_with("only ") && !l.starts_with("only 127.0.0.1 port -> 127.0.0.1"))
    {
        assert!(line.ends_with(": permission denied"), "{line}");
    }
}

/// The resolver the rebinding test swaps in: fixed answers for names under
/// `rebind.test`. It captures what it calls, so the poisoned prelude does
/// not reach it.
const REBIND_HOOK: &str = r#"import dns from "node:dns";
import { syncBuiltinESMExports } from "node:module";
const real = dns.lookup;
const tick = process.nextTick;
const apply = Reflect.apply;
let calls = 0;
const v4 = (address) => ({ __proto__: null, address, family: 4 });
const v6 = (address) => ({ __proto__: null, address, family: 6 });
const answers = {
  __proto__: null,
  "loop.rebind.test": [v4("127.0.0.1")],
  "mixed.rebind.test": [v4("8.8.8.8"), v4("127.0.0.1")],
  "private.rebind.test": [v4("10.1.2.3")],
  "cgnat.rebind.test": [v4("100.64.0.1")],
  "link.rebind.test": [v4("169.254.169.254")],
  "zero.rebind.test": [v4("0.0.0.0")],
  "mapped.rebind.test": [v6("::ffff:127.0.0.1")],
  "six.rebind.test": [v6("::1")],
  "unspec.rebind.test": [v6("::")],
  "ula.rebind.test": [v6("fd00::1")],
  "local6.rebind.test": [v6("fe80::1")],
  "nat64.rebind.test": [v6("64:ff9b::7f00:1")],
  "sixtofour.rebind.test": [v6("2002:7f00:1::1")],
  "translated.rebind.test": [v6("::ffff:0:127.0.0.1")],
  "nat64local.rebind.test": [v6("64:ff9b:1::808:808")],
  "nat64private.rebind.test": [v6("64:ff9b::a01:203")],
  "teredo.rebind.test": [v6("2001:0:4136:e378:8000:63bf:3fff:fdd2")],
  "doc6.rebind.test": [v6("2001:db8::1")],
  "testnet1.rebind.test": [v4("192.0.2.1")],
  "testnet2.rebind.test": [v4("198.51.100.1")],
  "testnet3.rebind.test": [v4("203.0.113.1")],
};
dns.lookup = function (host, options, cb) {
  const a = answers[host];
  if (a === undefined) return apply(real, dns, [host, options, cb]);
  calls += 1;
  apply(tick, process, [() => cb(null, a)]);
};
syncBuiltinESMExports();
"#;

/// DNS rebinding: under a name grant, a name whose addresses include a loopback, private, link-local or
/// other special address is refused at connect time, on node only; native connects wherever the name
/// resolves (a recorded deviation). The name `localhost` itself is refused under `net.only("localhost",
/// port)`. The IP literal grant and the unnarrowed `net` still connect to the same listener.
#[test]
fn a_name_grant_never_reaches_a_local_address_on_node() {
    if !node_available() {
        return;
    }
    let (port, _port_lock) = free_port();
    let names = [
        "localhost",
        "loop.rebind.test",
        "mixed.rebind.test",
        "private.rebind.test",
        "cgnat.rebind.test",
        "link.rebind.test",
        "zero.rebind.test",
        "mapped.rebind.test",
        "six.rebind.test",
        "unspec.rebind.test",
        "ula.rebind.test",
        "local6.rebind.test",
        "nat64.rebind.test",
        "sixtofour.rebind.test",
        "translated.rebind.test",
        "nat64local.rebind.test",
        "nat64private.rebind.test",
        "teredo.rebind.test",
        "doc6.rebind.test",
        "testnet1.rebind.test",
        "testnet2.rebind.test",
        "testnet3.rebind.test",
    ];
    let mut body = String::new();
    for name in names {
        body.push_str(&format!(
            "      await try[net.only(\"{name}\", port), log](\"{name}\", \"{name}\", port)\n"
        ));
    }
    let source = format!(
        "{HELPERS}
fn main[listen, net, log]():
  port = Port({port})
  l <= listen.tcp(port)
  if l:
    | is IoError: print(\"listen: \" + l.message)
    | else:
{body}      await try[net.only(\"127.0.0.1\", port), log](\"literal\", \"127.0.0.1\", port)
      await try(\"unnarrowed\", \"localhost\", port)
      now l.close()
"
    );
    let b = build("rebind", &source);
    let hook = b.node.with_file_name("rebind-hook.mjs");
    std::fs::write(&hook, REBIND_HOOK).unwrap();
    let mut expected = String::new();
    for name in names {
        expected.push_str(&format!("{name}: permission denied\n"));
    }
    expected.push_str("literal: connected\nunnarrowed: connected\n");
    for script in [&b.node, &b.poisoned] {
        let mut cmd = Command::new(node());
        cmd.arg(format!("--import={}", hook.display())).arg(script);
        let out = run(cmd);
        assert_eq!(text(&out.stdout), expected, "{}: stderr {}", script.display(), text(&out.stderr));
        assert_eq!(text(&out.stderr), "", "{}", script.display());
        assert!(out.status.success(), "{}", script.display());
    }
}

/// Listeners, TCP and Unix: accept in a task, accept after close, a
/// connection after close, listening again on a closed path, a path longer
/// than `sun_path`, `net.onlyPath` against a closed path, and
/// `listen.onlyPath` against another path, a TCP port and its own path.
/// The second Unix listener, the TCP one and the narrowed one take a
/// `backlog:` label, which both targets read (tests/listen_backlog.rs
/// tests what it holds natively).
#[test]
fn listeners_match_native() {
    if !node_available() {
        return;
    }
    let path = sock_path("listen");
    let only = sock_path("only");
    let (port, _port_lock) = free_port();
    let long = format!("/tmp/{}.sock", "x".repeat(200));
    let source = format!(
        "{HELPERS}
fn go[listen, net, log, task, clock]() -> null | IoError:
  path = \"{path}\"
  l <= listen.unix(path)
  first = l!
  waiter = task acceptOne(first)
  await clock.sleepMs(50)
  await dial(\"dial 1\", path)
  w <= waiter
  if w is IoError: print(\"waiter: \" + w.message)
  now first.close()
  now first.close()
  again <= first.accept()
  if again:
    | is IoError: print(\"accept after close: \" + again.message)
    | else: print(\"accept after close: unexpected\")
  await dial(\"dial after close\", path)
  l2 <= listen.unix(path, backlog: 16)
  if l2:
    | is IoError: print(\"relisten: \" + l2.message)
    | else:
      print(\"relisten: ok\")
      now l2.close()
  t <= listen.tcp(Port({port}), backlog: 16)
  if t:
    | is IoError: print(\"tcp listen: \" + t.message)
    | else:
      pending = task acceptOne(t)
      await clock.sleepMs(50)
      await try(\"tcp dial\", \"127.0.0.1\", Port({port}))
      p <= pending
      if p is IoError: print(\"tcp accept: \" + p.message)
      now t.close()
  await try(\"tcp after close\", \"127.0.0.1\", Port({port}))
  <= dial[net.onlyPath(path), log](\"onlyPath closed\", path)
  lb <= listen.unix(\"{long}\")
  if lb:
    | is IoError: print(\"long path: \" + lb.message)
    | else: print(\"long path: unexpected\")
  await dial(\"dial long\", \"{long}\")
  <= only[listen.onlyPath(\"{only}\"), log]()
  null

fn only[listen, log]():
  a <= listen.unix(\"{only}.other\")
  if a:
    | is IoError: print(\"listen onlyPath other: \" + a.message)
    | else: now a.close()
  b <= listen.tcp(Port({port}))
  if b:
    | is IoError: print(\"listen onlyPath tcp: \" + b.message)
    | else: now b.close()
  c <= listen.unix(\"{only}\", backlog: 8)
  if c:
    | is IoError: print(\"listen onlyPath same: \" + c.message)
    | else:
      print(\"listen onlyPath same: ok\")
      now c.close()

fn main[listen, net, log, task, clock]():
  r <= go()
  if r is IoError: print(\"go: \" + r.message)
",
        path = lsc_literal(&path),
        only = lsc_literal(&only),
    );
    let b = build("listeners", &source);
    let out = same(&b);
    let stdout = text(&out.stdout);
    // A path longer than `sun_path` takes says its length and the limit, the longest path that fits.
    let limit = if cfg!(target_os = "macos") { 103 } else { 107 };
    let hint = if cfg!(target_os = "macos") { "; try a shorter TMPDIR" } else { "" };
    let too_long = format!("unix socket path is {} bytes; the limit is {limit}{hint}", long.len());
    assert_eq!(
        stdout,
        format!(
            "dial 1: connected\naccepted: hi\naccept after close: I/O failed\ndial after close: I/O failed: no such file or directory (ENOENT)\n\
             relisten: ok\ntcp dial: connected\naccepted: eof\ntcp after close: I/O failed: connection refused (ECONNREFUSED)\n\
             onlyPath closed: I/O failed: no such file or directory (ENOENT)\nlong path: {too_long}\ndial long: {too_long}\n\
             listen onlyPath other: permission denied\nlisten onlyPath tcp: permission denied\n\
             listen onlyPath same: ok\n"
        )
    );
    assert!(!Path::new(&path).exists(), "close removes the socket file");
}

fn listen_once(path: &str) -> String {
    format!(
        "fn main[listen, log]():
  l <= listen.unix(\"{path}\")
  if l:
    | is IoError: print(\"listen: \" + l.message)
    | else:
      print(\"listen: ok\")
      now l.close()
",
        path = lsc_literal(path),
    )
}

/// A socket call that the OS refuses names the error, "I/O failed: " its text and its name, the same on
/// both targets. Before, each was "I/O failed", and a refusal by a sandbox could not be told from any other
/// failure.
#[test]
fn a_refused_socket_call_names_the_os_error() {
    if !node_available() {
        return;
    }
    // This directory is the parent of the s.sock path used to test
    // permission errors, so it is placed where that path fits `sun_path`
    // (tests/support/socket_link.rs).
    let read_only = socket_link::short_link(&format!("lsc-node-net-ro-{}", unique()), "s.sock");
    std::fs::create_dir(&read_only).unwrap();
    let file = sock_path("file");
    std::fs::write(&file, "keep").unwrap();
    let (closed, _closed_lock) = free_port();
    // The OS picks the taken port, so no other program can hold it before
    // this bind; a `free_port()` port could be taken in between (EADDRINUSE
    // here on main-tip 2e67f3a4).
    let holder = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let taken = holder.local_addr().unwrap().port();
    let missing = sock_path("missing");
    let source = format!(
        "{HELPERS}
fn listening[listen, log](label: str, path: str):
  l <= listen.unix(path)
  if l:
    | is IoError: print(label + \": \" + l.message)
    | else:
      print(label + \": ok\")
      now l.close()

fn main[net, listen, log]():
  await dial(\"missing path\", \"{missing}\")
  await try(\"closed port\", \"127.0.0.1\", Port({closed}))
  t <= listen.tcp(Port({taken}))
  if t:
    | is IoError: print(\"taken port: \" + t.message)
    | else:
      print(\"taken port: ok\")
      now t.close()
  await listening(\"regular file\", \"{file}\")
  await listening(\"read-only directory\", \"{socket}\")
",
        missing = lsc_literal(&missing),
        file = lsc_literal(&file),
        socket = lsc_literal(&read_only.join("s.sock").display().to_string()),
    );
    let b = build("os-errors", &source);
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&read_only, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Root passes the directory's mode, so the refusal needs another user.
    let enforced = std::fs::write(read_only.join("probe"), "").is_err();
    let out = same(&b);
    let refused = if enforced { "I/O failed: permission denied (EACCES)" } else { "ok" };
    std::fs::set_permissions(&read_only, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::remove_dir_all(&read_only).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(
        text(&out.stdout),
        format!(
            "missing path: I/O failed: no such file or directory (ENOENT)\n\
             closed port: I/O failed: connection refused (ECONNREFUSED)\n\
             taken port: I/O failed: address already in use (EADDRINUSE)\n\
             regular file: I/O failed: address already in use (EADDRINUSE)\n\
             read-only directory: {refused}\n"
        )
    );
}

/// A sandbox that refuses Unix sockets (`socket(AF_UNIX, ...)` fails with EPERM, as under a seccomp
/// filter). The native program runs under such a filter, set before it starts; node is left out,
/// since node itself may need a Unix socket to start.
#[cfg(target_os = "linux")]
#[test]
fn a_sandbox_that_refuses_unix_sockets_is_named() {
    use std::os::unix::process::CommandExt;
    let path = sock_path("sandboxed");
    let dir = fresh("sandboxed-build");
    let src = dir.join("sandboxed.lsc");
    std::fs::write(&src, listen_once(&path)).unwrap();
    let native = dir.join("sandboxed");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let mut command = Command::new(&native);
    // SAFETY: the closure makes two prctl(2) calls, each one system call
    // whose libc wrapper takes no lock and allocates nothing (POSIX's
    // async-signal-safe list does not name prctl), and touches only its
    // own stack.
    unsafe { command.pre_exec(refuse_unix_sockets) };
    let out = run(command);
    assert_eq!(
        text(&out.stdout),
        "listen: I/O failed: operation not permitted (EPERM)\n",
        "{}",
        text(&out.stderr)
    );
    assert!(out.status.success(), "{:?}", out.status);
    assert!(!Path::new(&path).exists());
}

/// A seccomp filter for this process and its children: `socket` with
/// AF_UNIX (1) fails with EPERM, and every other call runs.
#[cfg(target_os = "linux")]
fn refuse_unix_sockets() -> std::io::Result<()> {
    #[repr(C)]
    struct Filter {
        code: u16,
        jump_true: u8,
        jump_false: u8,
        k: u32,
    }
    #[repr(C)]
    struct Program {
        length: u16,
        filter: *const Filter,
    }
    unsafe extern "C" {
        fn prctl(option: i32, ...) -> i32;
    }
    #[cfg(target_arch = "x86_64")]
    let arch = 0xc000_003e_u32;
    #[cfg(target_arch = "aarch64")]
    let arch = 0xc000_00b7_u32;
    let socket = syscall_numbers::socket();
    let load = |offset: u32| Filter { code: 0x20, jump_true: 0, jump_false: 0, k: offset };
    let equal = |value: u32, skip: u8| Filter { code: 0x15, jump_true: 0, jump_false: skip, k: value };
    let give = |action: u32| Filter { code: 0x06, jump_true: 0, jump_false: 0, k: action };
    // `struct seccomp_data`: the call's number at 0, the architecture at 4,
    // the first argument's low word at 16.
    let filter = [
        load(4),
        equal(arch, 5),
        load(0),
        equal(socket, 3),
        load(16),
        equal(1, 1),
        give(0x0005_0000 | 1),
        give(0x7fff_0000),
    ];
    let program = Program { length: filter.len() as u16, filter: filter.as_ptr() };
    // SAFETY: PR_SET_NO_NEW_PRIVS (38) and PR_SET_SECCOMP (22) with
    // SECCOMP_MODE_FILTER (2) read only `program` and `filter`, which live
    // across the calls.
    let set = unsafe {
        prctl(38, 1_u64, 0_u64, 0_u64, 0_u64) == 0 && prctl(22, 2_u64, &program as *const Program) == 0
    };
    if set { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// A temporary folder may be named with a quote, a backslash, braces or a character source may not
/// hold (a carriage return, another control character), so each path from it reaches a generated
/// program through `lsc_literal`. Here the stale socket sits in such a folder: the program
/// compiles, replaces exactly that socket and its close removes it, which it could not do had the
/// path been cut short at the quote, changed at the backslash or refused at the control character.
#[test]
fn a_socket_path_with_quotes_and_backslashes_reaches_the_program_whole() {
    assert_eq!(lsc_literal("a\"b\\c{d}\n\te"), "a\\\"b\\\\c\\{d\\}\\n\\te");
    assert_eq!(
        lsc_literal("a\rb\u{1}c\u{2028}d\u{7f}e\u{85}f\u{2029}"),
        "a\\rb\\u{1}c\\u{2028}d\\u{7f}e\\u{85}f\\u{2029}"
    );
    assert_eq!(lsc_literal("é→\u{a0}"), "é→\u{a0}");
    if !node_available() {
        return;
    }
    let dir = socket_link::short_link(&format!("lsc-nn-q\"b\\c{{d}}\r\u{1}-{}", unique()), "s.sock");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("s.sock").display().to_string();
    let b = build("quoted", &listen_once(&path));
    let out = same_with(
        &b,
        |_| drop(std::os::unix::net::UnixListener::bind(&path).unwrap()),
        |label| assert!(!Path::new(&path).exists(), "{label}: the stale socket was replaced, then removed"),
    );
    assert_eq!(text(&out.stdout), "listen: ok\n");
    std::fs::remove_dir(&dir).unwrap();
}

/// A stale socket (one nobody listens on) is replaced; a symbolic link, a
/// regular file and a live socket are not, and each stays as it was.
#[test]
fn listen_replaces_only_a_stale_socket() {
    if !node_available() {
        return;
    }
    let stale = sock_path("stale");
    let b = build("stale", &listen_once(&stale));
    let out = same_with(
        &b,
        |_| {
            // std's listener leaves its socket file behind when dropped.
            drop(std::os::unix::net::UnixListener::bind(&stale).unwrap());
        },
        |label| assert!(!Path::new(&stale).exists(), "{label}: the stale socket was replaced, then removed"),
    );
    assert_eq!(text(&out.stdout), "listen: ok\n");

    let dir = fresh("targets");
    let link = sock_path("link");
    let target = dir.join("target.txt");
    std::fs::write(&target, "target").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let b = build("link", &listen_once(&link));
    let out = same_with(
        &b,
        |_| {},
        |label| {
            assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "{label}");
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "target", "{label}");
        },
    );
    assert_eq!(text(&out.stdout), "listen: the socket path is a symbolic link\n");

    let file = sock_path("file");
    std::fs::write(&file, "keep").unwrap();
    let b = build("file", &listen_once(&file));
    let out =
        same_with(&b, |_| {}, |label| assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep", "{label}"));
    assert_eq!(text(&out.stdout), "listen: I/O failed: address already in use (EADDRINUSE)\n");

    let live = sock_path("live");
    let keep = std::os::unix::net::UnixListener::bind(&live).unwrap();
    let b = build("live", &listen_once(&live));
    let out = same_with(
        &b,
        |_| {},
        |label| {
            assert!(
                std::os::unix::net::UnixStream::connect(&live).is_ok(),
                "{label}: the live socket still answers"
            )
        },
    );
    assert_eq!(text(&out.stdout), "listen: I/O failed: address already in use (EADDRINUSE)\n");
    drop(keep);
}

/// A program that listens on `path`, waits 1.5 seconds, then closes the
/// listener (`close`) or leaves it open until `main` returns.
fn swap_program(path: &str, close: bool) -> String {
    let end =
        if close { "      now l.close()\n      print(\"closed\")\n" } else { "      print(\"left open\")\n" };
    format!(
        "fn main[listen, log, clock]():
  l <= listen.unix(\"{path}\")
  if l:
    | is IoError: print(\"listen: \" + l.message)
    | else:
      await clock.sleepMs(1500)
{end}",
        path = lsc_literal(path),
    )
}

/// Runs `swap_program` three ways. A thread swaps a regular file in by
/// rename once the socket appears; after each run the regular file must
/// still be there, untouched. Returns native's output.
fn replaced_socket_survives(name: &str, close: bool) -> Output {
    let path = sock_path(name);
    let b = build(name, &swap_program(&path, close));
    let dir = fresh(name);
    // Beside the socket, not in `dir`: the socket's folder (TMPDIR, or /tmp
    // where the path would not fit) can be on another mount than `dir`
    // (tmpfs, or systemd's PrivateTmp), where a rename across fails with
    // EXDEV.
    let spare = PathBuf::from(format!("{path}.spare"));
    let swapper = |_: &str| {
        let path = path.clone();
        let spare = spare.clone();
        std::fs::write(&spare, "replacement").unwrap();
        std::thread::spawn(move || {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(10) {
                if let Ok(m) = std::fs::symlink_metadata(&path)
                    && std::os::unix::fs::FileTypeExt::is_socket(&m.file_type())
                {
                    std::fs::rename(&spare, &path).unwrap();
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("the socket never appeared");
        });
    };
    let check = |label: &str| {
        let kept = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{label}: the replacement is gone: {e}"));
        assert_eq!(kept, "replacement", "{label}: the replacement survives");
        // The next run needs the path free again: copy the file aside, then
        // remove it (a rename into `dir` could cross mounts).
        std::fs::copy(&path, dir.join(format!("kept-{label}.txt"))).unwrap();
        std::fs::remove_file(&path).unwrap();
    };
    same_with(&b, swapper, check)
}

/// If the socket file is replaced while the listener is open, close leaves
/// the new file alone, as native does: libuv's close would remove whatever
/// the path names.
#[test]
fn close_never_removes_a_file_that_replaced_the_socket() {
    if !node_available() {
        return;
    }
    assert_eq!(text(&replaced_socket_survives("swap-close", true).stdout), "closed\n");
}

/// The same at exit, for a listener still open when `main` returns: node's
/// own exit closes every handle, and libuv would remove the path then.
#[test]
fn exit_never_removes_a_file_that_replaced_the_socket() {
    if !node_available() {
        return;
    }
    assert_eq!(text(&replaced_socket_survives("swap-exit", false).stdout), "left open\n");
}

/// A listener still open when `main` returns has its socket file removed
/// at exit, as native releases it then.
#[test]
fn exit_removes_an_unclosed_socket_file() {
    if !node_available() {
        return;
    }
    let path = sock_path("unclosed");
    let source = format!(
        "fn main[listen, log]():
  l <= listen.unix(\"{path}\")
  if l:
    | is IoError: print(\"listen: \" + l.message)
    | else: print(\"listening\")
",
        path = lsc_literal(&path),
    );
    let b = build("unclosed", &source);
    let out =
        same_with(&b, |_| {}, |label| assert!(!Path::new(&path).exists(), "{label}: the socket is left"));
    assert_eq!(text(&out.stdout), "listening\n");
}

/// The command `lsc caps --target node` prints runs a socket program under
/// node's permission model with native's output: `--allow-net` covers TCP
/// and Unix sockets, and a Unix listener still removes its path on close.
#[test]
fn the_permission_model_command_runs_sockets() {
    if !node_available() {
        return;
    }
    let path = sock_path("perm");
    let (port, _port_lock) = free_port();
    let source = format!(
        "{HELPERS}
fn main[listen, net, log, task, clock]():
  u <= listen.unix(\"{path}\")
  if u is Listener:
    waiter = task acceptOne(u)
    await clock.sleepMs(50)
    await dial(\"unix\", \"{path}\")
    w <= waiter
    if w is IoError: print(\"unix accept: \" + w.message)
    now u.close()
  await dial(\"unix after close\", \"{path}\")
  t <= listen.tcp(Port({port}))
  if t is Listener:
    pending = task acceptOne(t)
    await clock.sleepMs(50)
    await try(\"tcp\", \"127.0.0.1\", Port({port}))
    p <= pending
    if p is IoError: print(\"tcp accept: \" + p.message)
    now t.close()
",
        path = lsc_literal(&path),
    );
    let b = build("perm", &source);
    let caps = lsc(&["caps", "--target", "node", b.native.with_extension("lsc").to_str().unwrap()]);
    let caps = text(&caps.stdout);
    assert!(caps.contains(" --allow-net "), "{caps}");
    assert!(caps.contains("node: --allow-net needs node 25 or later;"), "{caps}");
    let native = run(Command::new(&b.native));
    assert_eq!(
        text(&native.stdout),
        "unix: connected\naccepted: hi\nunix after close: I/O failed: no such file or directory (ENOENT)\ntcp: connected\naccepted: eof\n"
    );
    // `--allow-net` was added in node 25.0.0; an older node rejects it, so
    // the command cannot run there.
    if !node_has_allow_net() {
        eprintln!("skipped: node lacks --allow-net ({})", node_version());
        return;
    }
    let real = b.node.canonicalize().unwrap();
    // With read access to the socket's directory (the `lsc caps` hint for
    // `listen.unix`), as the program names it and by its real path, the
    // listener checks its socket file and removes it at close, as natively.
    let dir = Path::new(&path).parent().unwrap();
    let mut cmd = Command::new(node());
    cmd.arg("--permission")
        .arg(format!("--allow-fs-read={}", real.display()))
        .arg(format!("--allow-fs-read={}", dir.display()))
        .arg(format!("--allow-fs-read={}", dir.canonicalize().unwrap().display()))
        .arg("--allow-net")
        .arg(&real);
    let out = run(cmd);
    assert_eq!(text(&out.stdout), text(&native.stdout), "stderr: {}", text(&out.stderr));
    assert!(out.status.success());
    assert!(!Path::new(&path).exists(), "close removes the socket file");
    // Without it, `lstat` of the socket is refused and the listener fails
    // closed: it never removes the path, and the socket file stays.
    let mut cmd = Command::new(node());
    cmd.arg("--permission").arg(format!("--allow-fs-read={}", real.display())).arg("--allow-net").arg(&real);
    let out = run(cmd);
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    let m = std::fs::symlink_metadata(&path).expect("the socket file stays");
    assert!(std::os::unix::fs::FileTypeExt::is_socket(&m.file_type()));
}

/// Whether this node accepts `--permission --allow-net`.
fn node_has_allow_net() -> bool {
    let mut cmd = Command::new(node());
    cmd.args(["--permission", "--allow-net", "-e", "0"]);
    run(cmd).status.success()
}

fn node_version() -> String {
    let mut cmd = Command::new(node());
    cmd.arg("--version");
    text(&run(cmd).stdout).trim().to_string()
}

/// How many connections one listener holds that no `accept` took, at most,
/// for native: its default backlog of 4096 (runtime/streams.lsc,
/// `defaultBacklog`), as each kernel applies it, capped at the host's
/// `net.core.somaxconn` or `kern.ipc.somaxconn`.
/// 1. macOS: the accept queue holds at most the backlog (measured here:
///    128 of 399, under the old backlog of 128).
/// 2. Linux: `sk_acceptq_is_full` (include/net/sock.h) is
///    `sk_ack_backlog > sk_max_ack_backlog`, so the queue takes one more
///    than the backlog.
///
/// So native may hold the whole flood. The kernel queue holds no
/// descriptor: the descriptor bound is the check on standard error and the
/// `readText` after the flood.
const NATIVE_HELD_LIMIT: usize = if cfg!(target_os = "linux") { 4097 } else { 4096 };

/// Node accepts each connection into a descriptor as it comes, so its
/// runtime holds at most 128 that no `accept` took, whatever the backlog
/// (`$listenHeldMax`), and resets the rest on arrival: that bound is what
/// keeps a flood from exhausting node's descriptors.
const NODE_HELD_LIMIT: usize = 128;

/// The limit for one run. On Linux, native gets up to one more connection
/// per CPU: `sk_acceptq_is_full` is read before `sk_acceptq_added`, with no
/// lock between them, so handshakes that complete at once on different CPUs
/// can each pass the check. Main's CI saw 130 twice on Sep 30 2026 (after
/// two merges), under the old backlog of 128. Node's bound is its own
/// runtime's, so it gets no slack.
fn held_limit(label: &str) -> usize {
    if label != "native" {
        NODE_HELD_LIMIT
    } else if cfg!(target_os = "linux") {
        NATIVE_HELD_LIMIT + std::thread::available_parallelism().map_or(1, |n| n.get())
    } else {
        NATIVE_HELD_LIMIT
    }
}

/// The flood connections that the program at `pid` holds on `port`.
/// 1. Linux, on the server side: the established TCP sockets the process
///    has on that port (less the one it accepted), plus the kernel's accept
///    queue for its listener. The client side is not usable there: a full
///    accept queue drops the handshake's last ACK and sends no reset
///    (`tcp_check_req`'s `listen_overflow`, with `tcp_abort_on_overflow` 0),
///    so a client can believe it is connected while the server holds
///    nothing.
/// 2. macOS, on the client side (`macos_held`).
fn flood_held(pid: u32, port: u16, open: &[std::net::TcpStream]) -> usize {
    if cfg!(target_os = "linux") {
        let (established, queued) = linux_held(pid, port);
        established.saturating_sub(1) + queued
    } else {
        macos_held(open)
    }
}

/// `/proc/<pid>/fd` gives the process's socket inodes; `/proc/net/tcp`
/// gives each socket's local port, its state (01 established, 0A listen)
/// and, for a listener, the accept queue's length in `rx_queue`.
///
/// Each socket counts once, by inode. One read of `/proc/net/tcp` is not a
/// snapshot: the kernel fills it a buffer at a time and resumes each fill by
/// position in a hash bucket, so when other sockets come and go meanwhile,
/// one socket's row can appear more than once. With 20 copies of this
/// binary at once on a Linux CI host (Oct 7 2026), up to 17 rows a read were
/// repeats; counted per row, node's 128 read as up to 140 (`/proc/<pid>/fd`
/// held 130 sockets throughout).
fn linux_held(pid: u32, port: u16) -> (usize, usize) {
    let mut inodes = std::collections::HashSet::new();
    for entry in std::fs::read_dir(format!("/proc/{pid}/fd")).unwrap() {
        if let Ok(link) = std::fs::read_link(entry.unwrap().path()) {
            let link = link.to_string_lossy().into_owned();
            if let Some(inode) = link.strip_prefix("socket:[").and_then(|s| s.strip_suffix(']')) {
                inodes.insert(inode.to_string());
            }
        }
    }
    let hex_port = format!("{port:04X}");
    let mut established = std::collections::HashSet::new();
    let mut queued = std::collections::HashMap::new();
    for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
        let Ok(rows) = std::fs::read_to_string(table) else { continue };
        for row in rows.lines().skip(1) {
            let f: Vec<&str> = row.split_whitespace().collect();
            if f.len() < 10 || f[1].rsplit(':').next() != Some(hex_port.as_str()) || !inodes.contains(f[9]) {
                continue;
            }
            if f[3] == "0A" {
                let rx = f[4].split(':').nth(1).unwrap_or("0");
                queued.insert(f[9].to_string(), usize::from_str_radix(rx, 16).unwrap_or(0));
            } else if f[3] == "01" {
                established.insert(f[9].to_string());
            }
        }
    }
    (established.len(), queued.values().sum())
}

/// macOS: a full accept queue refuses a connection with a reset, so every
/// connection the program does not hold ends on the client side too. A
/// client socket whose read would wait is one the program still holds (in
/// the kernel's queue, or in node's). The kernel's own queue length is not
/// read: `netstat -Lan` omits its listen-queue table when a test runs it.
fn macos_held(open: &[std::net::TcpStream]) -> usize {
    open.iter()
        .filter(|s| {
            s.set_nonblocking(true).unwrap();
            let mut byte = [0u8; 1];
            let mut stream: &std::net::TcpStream = s;
            matches!(std::io::Read::read(&mut stream, &mut byte), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock)
        })
        .count()
}

/// A connection flood. Under `ulimit -n 256`, the program accepts one connection and waits on
/// `read(max: 1)`. Meanwhile the test opens 399 more connections at once, each with a one-second
/// connect timeout (a timeout is not held: on Linux a full queue drops the SYN, and a connect would
/// otherwise retry for minutes). The program may then hold at most `held_limit` of them, counted on
/// the server side (`flood_held`). Native's kernel queue, of the default backlog, holds them with
/// no descriptor of the program's (macOS's default `kern.ipc.somaxconn` refuses those past 128),
/// and node's runtime resets each one over its bound. Then the first connection sends one byte, and
/// `fs.readTextStrict` must still work. Without the bound, node accepted all 400, ran out of
/// descriptors, and libuv wrote `kqueue(): Too many open files` to standard error.
#[test]
fn a_connection_flood_never_exhausts_descriptors() {
    if !node_available() {
        return;
    }
    let (port, _port_lock) = free_port();
    let dir = fresh("flood");
    let file = dir.join("kept.txt");
    std::fs::write(&file, "kept").unwrap();
    let source = format!(
        "fn go[listen, net, fs, log]() -> null | IoError:
  l <= listen.tcp(Port({port}))
  server = l!
  c <= server.accept()
  conn = c!
  chunk <= conn.read(max: 1)
  got = chunk!
  if got:
    | is null: print(\"read: eof\")
    | else: print(\"read: \" + got.length().text())
  r <= fs.readTextStrict(\"{}\")
  if r:
    | is IoError: print(\"readText: \" + r.message)
    | else: print(\"readText: \" + r)
  now conn.close()
  now server.close()
  null

fn main[listen, net, fs, log]():
  r <= go()
  if r is IoError: print(\"go: \" + r.message)
",
        file.display()
    );
    let b = build("flood", &source);
    let flood = |label: &str, program: String| -> Output {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c").arg(format!("ulimit -n 256; exec {program}"));
        cmd.env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = cmd.spawn().unwrap();
        // `exec` keeps the shell's process id for the program.
        let pid = child.id();
        let start = Instant::now();
        let first = loop {
            if let Ok(s) = std::net::TcpStream::connect(("127.0.0.1", port)) {
                break s;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{label}: the listener never came up");
            std::thread::sleep(Duration::from_millis(20));
        };
        let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        // 21 dialers of 19 connections each, one after another: a burst of all
        // 399 at once would overflow node's own kernel backlog before node
        // accepts, and so would not test the runtime's bound.
        let dialers: Vec<_> = (0..21)
            .map(|_| {
                std::thread::spawn(move || {
                    (0..19)
                        .filter_map(|_| {
                            std::net::TcpStream::connect_timeout(&address, Duration::from_secs(1)).ok()
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let open: Vec<std::net::TcpStream> = dialers.into_iter().flat_map(|d| d.join().unwrap()).collect();
        std::thread::sleep(Duration::from_millis(1500));
        // Node's bound acts as node accepts: until node's event loop runs, the
        // flood waits in the kernel's accept queue, which `flood_held` counts.
        // On a loaded host (CI runs hundreds of tests at once) node can be off
        // the CPU for the whole 1.5 s, so a bounded node read as 399 held
        // (51f8063e, f6b3d035, 1b9dcf0c, Nov 28: each passed alone in about
        // 7 s). So the count is read again until it is within the limit, for up
        // to 30 s more: a node that bounds nothing keeps the flood, in
        // descriptors until they run out and in the accept queue after, so it
        // stays over the limit and fails at the deadline.
        let limit = held_limit(label);
        let settle = Instant::now();
        let mut held = flood_held(pid, port, &open);
        while held > limit && settle.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(250));
            held = flood_held(pid, port, &open);
        }
        eprintln!(
            "flood {label}: the program holds {held} flood connections ({} ms after the first read)",
            settle.elapsed().as_millis()
        );
        assert!(held <= limit, "{label}: the program holds {held} flood connections (the limit is {limit})");
        std::io::Write::write_all(&mut &first, b"x").unwrap();
        let out = child.wait_with_output().unwrap();
        drop(open);
        drop(first);
        let stderr = text(&out.stderr);
        assert!(
            !stderr.contains("kqueue")
                && !stderr.contains("epoll")
                && !stderr.contains("EMFILE")
                && !stderr.contains("Too many open files"),
            "{label}: {stderr}"
        );
        out
    };
    let native = flood("native", format!("'{}'", b.native.display()));
    assert_eq!(text(&native.stdout), "read: 1\nreadText: kept\n");
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let out = flood(label, format!("'{}' '{}'", node().display(), script.display()));
        assert_same(label, &out, &native);
    }
}

/// `net` and `listen` at a library export stay compile errors.
#[test]
fn net_at_a_library_export_is_a_compile_error() {
    for (cap, body) in [
        (
            "net",
            "pub fn dial[net](host: str) -> Stream | IoError:\n  s <= net.connect(host, Port(80))\n  s\n",
        ),
        ("listen", "pub fn serve[listen](port: Port) -> Listener | IoError:\n  l <= listen.tcp(port)\n  l\n"),
    ] {
        let dir = fresh("export");
        let src = dir.join("lib.lsc");
        std::fs::write(&src, body).unwrap();
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            "node",
            src.to_str().unwrap(),
            "-o",
            dir.join("lib.mjs").to_str().unwrap(),
        ]);
        assert!(!out.status.success(), "{cap}");
        assert!(
            text(&out.stderr).contains(&format!("which takes the capability `{cap}`")),
            "{cap}: {}",
            text(&out.stderr)
        );
    }
}

/// `s.read(max: n, timeout_ms: t)` on a socket whose peer
/// sends nothing gives `IoError("timed out")` after `t` milliseconds, and
/// leaves the stream as it was: twenty more timeouts, then bytes sent after
/// a timeout reach the next read, bytes that come between a timeout and the
/// next read wait for it (a smaller read leaves the rest), the peer's end
/// comes before a timeout, and a closed stream fails at once. The bounds
/// are loose: a busy machine runs other builds.
#[test]
fn a_read_times_out_on_a_silent_peer_and_the_stream_reads_on() {
    if !node_available() {
        return;
    }
    let (port, _port_lock) = free_port();
    let source = format!(
        "{HELPERS}
// What a read gave: its text, \"end\", or its error.
fn shown(r: Bytes | null | IoError) -> str:
  if r:
    | is IoError: \"error: \" + r.message
    | is null: \"end\"
    | else: said(r)

fn go[listen, net, clock, log]() -> null | IoError:
  l <= listen.tcp(Port({port}))
  server = l!
  c <= net.connect(\"127.0.0.1\", Port({port}))
  client = c!
  a <= server.accept()
  peer = a!
  start = clock.nowMs()
  silent <= client.read(max: 16, timeout_ms: 300)
  waited = clock.nowMs().sub(start, saturate)
  print(\"silent: \" + shown(silent))
  if waited >= 250 and waited < 20000:
    print(\"silent: waited in bounds\")
  else:
    print(\"silent: waited \" + waited.text())
  let timeouts = 0
  let i = 0
  while i < 20:
    r <= client.read(max: 16, timeout_ms: 1)
    if shown(r) == \"error: timed out\": now timeouts = timeouts.add(1, saturate)
    now i = i + 1
  print(\"short timeouts: \" + timeouts.text())
  _ <= peer.write(\"late\".bytes())
  late <= client.read(max: 16, timeout_ms: 5000)
  print(\"late: \" + shown(late))
  before <= client.read(max: 16, timeout_ms: 50)
  print(\"before kept: \" + shown(before))
  _ <= peer.write(\"kept\".bytes())
  await clock.sleepMs(200)
  head <= client.read(max: 2, timeout_ms: 5000)
  tail <= client.read(max: 16, timeout_ms: 5000)
  print(\"kept: \" + shown(head) + \" \" + shown(tail))
  now peer.close()
  ended <= client.read(max: 16, timeout_ms: 5000)
  print(\"end: \" + shown(ended))
  now client.close()
  closed <= client.read(max: 16, timeout_ms: 5000)
  print(\"closed: \" + shown(closed))
  now server.close()
  null

fn main[listen, net, clock, log]():
  r <= go()
  if r is IoError: print(\"go: \" + r.message)
"
    );
    let b = build("read-timeout", &source);
    let out = same(&b);
    assert_eq!(
        text(&out.stdout),
        "silent: error: timed out\nsilent: waited in bounds\nshort timeouts: 20\nlate: late\n\
         before kept: error: timed out\nkept: ke pt\nend: end\nclosed: error: I/O failed\n"
    );
}

/// `s.write(bytes, timeout_ms: t)` on a socket.
/// 1. With room in the buffers, a small write with `timeout_ms: 0` or a
///    negative one goes out.
/// 2. A peer that reads nothing: 1 MiB writes, each a `task` with
///    `timeout_ms: 300`, fill the buffers until one gives
///    `IoError("timed out")` after about 300 ms. Then a write with 0 or a
///    negative timeout gives it at once.
/// 3. A read that waits on the same socket meanwhile still gets the peer's
///    bytes after those timeouts.
/// 4. A peer that reads: 4 MiB go out within a 10-second timeout, and the
///    peer gets every byte.
///
/// What the silent peer got before a timeout is not printed: native stops
/// at the deadline, and node sends the rest later (docs/j1-js-backend.md,
/// J2 slice C1, deviation 7). The bounds are loose: a busy machine runs
/// other builds.
#[test]
fn a_write_times_out_on_a_peer_that_reads_nothing() {
    if !node_available() {
        return;
    }
    let (port, _port_lock) = free_port();
    let source = format!(
        "{HELPERS}
fn shown(r: null | IoError) -> str:
  if r is IoError: return \"error: \" + r.message
  \"ok\"

fn shownRead(r: Bytes | null | IoError) -> str:
  if r:
    | is IoError: \"error: \" + r.message
    | is null: \"end\"
    | else: said(r)

// 1 MiB of x.
fn mebibyte() -> Bytes:
  let chunk = \"x\".bytes()
  let i = 0
  while i < 20:
    now chunk = chunk + chunk
    now i = i + 1
  chunk

// Reads `s` to its end; how many bytes came.
fn drain(s: Stream) -> int | IoError:
  let total = 0
  while true:
    got <= s.read(max: 65536)
    if got is IoError: return got
    if got is not Bytes: break
    now total = total.add(got.length(), saturate)
  total

fn go[listen, net, clock, log, task]() -> null | IoError:
  l <= listen.tcp(Port({port}))
  server = l!
  c <= net.connect(\"127.0.0.1\", Port({port}))
  client = c!
  a <= server.accept()
  peer = a!
  zero <= client.write(\"hi\".bytes(), timeout_ms: 0)
  print(\"zero, room: \" + shown(zero))
  negative <= client.write(\"hi\".bytes(), timeout_ms: -5)
  print(\"negative, room: \" + shown(negative))
  waiting = task client.read(max: 16)
  chunk = mebibyte()
  let writes = 0
  while writes < 256:
    start = clock.nowMs()
    w = task client.write(chunk, timeout_ms: 300)
    r <= w
    waited = clock.nowMs().sub(start, saturate)
    if r is IoError:
      print(\"full: error: \" + r.message)
      if waited >= 250 and waited < 10000:
        print(\"full: waited in bounds\")
      else:
        print(\"full: waited \" + waited.text())
      break
    now writes = writes + 1
  if writes == 256: print(\"full: no timeout in 256 writes\")
  zero_full <= client.write(chunk, timeout_ms: 0)
  print(\"zero, full: \" + shown(zero_full))
  negative_full <= client.write(chunk, timeout_ms: -5)
  print(\"negative, full: \" + shown(negative_full))
  _ <= peer.write(\"back\".bytes())
  back <= waiting
  print(\"read after the timeouts: \" + shownRead(back))
  now client.close()
  now peer.close()
  c2 <= net.connect(\"127.0.0.1\", Port({port}))
  client2 = c2!
  a2 <= server.accept()
  peer2 = a2!
  reader = task drain(peer2)
  big = chunk + chunk + chunk + chunk
  sent <= client2.write(big, timeout_ms: 10000)
  print(\"reading peer: \" + shown(sent))
  now client2.close()
  got <= reader
  total = got!
  print(\"reading peer got: \" + total.text())
  now peer2.close()
  now server.close()
  null

fn main[listen, net, clock, log, task]():
  r <= go()
  if r is IoError: print(\"go: \" + r.message)
"
    );
    let b = build("write-timeout", &source);
    let out = same(&b);
    assert_eq!(
        text(&out.stdout),
        "zero, room: ok\nnegative, room: ok\nfull: error: timed out\nfull: waited in bounds\n\
         zero, full: error: timed out\nnegative, full: error: timed out\n\
         read after the timeouts: back\nreading peer: ok\nreading peer got: 4194304\n"
    );
}

/// `script` with `poison` put after the runtime-ready marker, alone.
fn poisoned_with(script: &Path, tag: &str, poison: &str) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension(format!("{tag}.mjs"));
    std::fs::write(&out, format!("{before}{MARKER}\n{poison}\n{after}")).unwrap();
    out
}

/// Runs `script`, which dials `path` once, against a listener of this
/// test's own; returns its output and every byte the listener read.
fn dialed(script: &Path, path: &str) -> (Output, Vec<u8>) {
    let _ = std::fs::remove_file(path);
    let listener = std::os::unix::net::UnixListener::bind(path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let peer = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            match listener.accept() {
                Ok((mut conn, _)) => {
                    conn.set_nonblocking(false).unwrap();
                    // The program may have written and closed before this
                    // accept, and macOS then refuses `SO_RCVTIMEO` with
                    // EINVAL. `read_to_end` then returns at once anyway.
                    let _ = conn.set_read_timeout(Some(Duration::from_secs(20)));
                    let mut got = Vec::new();
                    let _ = std::io::Read::read_to_end(&mut conn, &mut got);
                    return got;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("accept: {e}"),
            }
        }
    });
    let out = run(node_cmd(script));
    let got = peer.join().unwrap();
    let _ = std::fs::remove_file(path);
    (out, got)
}

/// Node's `Socket` and `Server` copy their options with `{ ...options }`
/// into an ordinary object, so each option the runtime did not set was
/// read through `Object.prototype`. Each poison below is a
/// plain value there, after the runtime-ready marker:
/// 1. `write`, a function that drops each chunk: node took it for the
///    socket's own `_write`, and the listener read nothing of the "hi" a
///    program wrote. Now the listener reads "hi".
/// 2. `highWaterMark`, `keepAliveInitialDelay` and `blockList`, each not
///    of its type: `net.createServer` threw, and `listen.unix` stopped the
///    program. Now it listens.
#[test]
fn an_option_on_object_prototype_never_reaches_a_socket_or_a_server() {
    if !node_available() {
        return;
    }
    let path = sock_path("option-dial");
    let b = build(
        "option-dial",
        &format!(
            "{HELPERS}\nfn main[net, log]():\n  await dial(\"dial\", \"{path}\")\n",
            path = lsc_literal(&path)
        ),
    );
    let (out, got) = dialed(&b.node, &path);
    assert_eq!(text(&out.stdout), "dial: connected\n", "node: {}", text(&out.stderr));
    assert_eq!(text(&got), "hi", "node: the listener's bytes");
    let script =
        poisoned_with(&b.node, "write", "Object.prototype.write = function (chunk, encoding, cb) { cb(); };");
    let (out, got) = dialed(&script, &path);
    assert_eq!(text(&out.stdout), "dial: connected\n", "write: {}", text(&out.stderr));
    assert!(out.status.success(), "write: {}", text(&out.stderr));
    assert_eq!(text(&got), "hi", "write: the listener's bytes");

    let listened = sock_path("option-listen");
    let b = build("option-listen", &listen_once(&listened));
    assert_eq!(text(&run(node_cmd(&b.node)).stdout), "listen: ok\n", "node");
    for name in ["highWaterMark", "keepAliveInitialDelay", "blockList"] {
        let script = poisoned_with(&b.node, name, &format!("Object.prototype.{name} = \"x\";"));
        let out = run(node_cmd(&script));
        assert_eq!(text(&out.stdout), "listen: ok\n", "{name}: {}", text(&out.stderr));
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
    }
}

/// The node releases whose sources `$sockCopiedNames` and
/// `$serverCopiedNames` come from (compiler/lsc/carried/jsgen-runtime-net.js). A name a later
/// release reads from its copy of the options would be read through
/// `Object.prototype` again, and the test above poisons only four. So on
/// any other release this fails until that release's net.js and stream
/// constructors are read for new names.
const OPTION_NAMES_FROM: [&str; 2] = ["v22.23.3", "v26.4.0"];

#[test]
fn the_copied_option_names_were_read_from_this_node() {
    if !node_available() {
        return;
    }
    let runtime = include_str!("../compiler/lsc/carried/jsgen-runtime-net.js");
    for version in OPTION_NAMES_FROM {
        assert!(
            runtime.contains(version),
            "{version}: not named in compiler/lsc/carried/jsgen-runtime-net.js"
        );
    }
    let version = node_version();
    assert!(
        OPTION_NAMES_FROM.contains(&version.as_str()),
        "node {version}: the copied option names come from {OPTION_NAMES_FROM:?}. Read this \
         release's lib/net.js and stream constructors for the names they read from the options \
         copy, add any new one to compiler/lsc/carried/jsgen-runtime-net.js, and name {version} \
         there and in \
         OPTION_NAMES_FROM"
    );
}

/// A program build's unshaken runtime, emitted directly by
/// `lsc --node-program-runtime` through `node_build.lsc`'s shared
/// `assembleJsRuntime` helper (the exact file order and generated I/O error
/// and errno table splices of `lsc build --target node --main`).
fn program_runtime() -> String {
    static RUNTIME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            let out = lsc(&["--node-program-runtime"]);
            assert!(out.status.success(), "--node-program-runtime: {}", text(&out.stderr));
            String::from_utf8(out.stdout).expect("--node-program-runtime emitted valid UTF-8")
        })
        .clone()
}

#[test]
fn node_program_runtime_command_emits_assembled_tables_and_rejects_extra_args() {
    let runtime = program_runtime();
    for needle in [
        "const $ioMemberOfKind = $ObjectFreeze({",
        "const $ioKindTexts = $ObjectFreeze([",
        "const $ioKindByText = (() => {",
        "const $errnoWords = $ObjectFreeze({",
        "function $sockFailedError(",
    ] {
        assert!(runtime.contains(needle), "--node-program-runtime output missing `{needle}`");
    }
    let bad = lsc(&["--node-program-runtime", "extra"]);
    assert!(!bad.status.success(), "extra arg should be refused");
    assert!(
        text(&bad.stderr).contains("usage: lsc --node-program-runtime"),
        "unexpected stderr: {}",
        text(&bad.stderr)
    );
}

/// A socket write whose peer has gone is a broken pipe (EPIPE, so a
/// `ClosedError`) on node, as on native, however node reports it: a socket
/// closed with no error, or a stream error with no error number. An error
/// that is not a hang-up keeps its own message, even one the runtime has
/// no text for (EHOSTDOWN gives "I/O failed: errno 112" on Linux, an
/// `OtherIoError`, as native's does), so it is
/// never taken for a hang-up. A peer cannot be made to give each of these
/// on loopback, so the runtime's three functions (`$sockFailedError`,
/// `$sockWriteError`, `$sockPendingError`) are called directly. A pending
/// write's own error, when it is not ECANCELED, wins over any stored one
/// (each such case would read otherwise without that guard), and
/// `$sockWrite` is called on failed and ended sockets, so its use of
/// `$sockFailedError` is pinned with each error's member.
#[test]
fn a_write_to_a_gone_peer_is_a_broken_pipe_and_other_errors_keep_theirs() {
    if !node_available() {
        return;
    }
    let mut script = program_runtime();
    script.push_str(
        r#"
;{
  const show = (e) => $osErrorMessage(e);
  const k = (err) => ({ nError: err });
  const cancelled = { code: "ECANCELED" };
  // An IoError value: its member and its message.
  const shown = (v) => $stampKindOf(v) + ": " + v.message;
  // What `$sockWrite` gives a task for a write on socket `sk` that it
  // refuses before writing (the failed or ended socket's branch).
  const written = (sk) => {
    const t = {};
    $sockWrite(t, { sSock: sk, sClosed: false }, { len: 0, buf: { u8: [] } }, null, false);
    return shown(t.input);
  };
  process.stdout.write([
    "failed, no error: " + show($sockFailedError(k(null))),
    "failed, ECONNRESET: " + show($sockFailedError(k({ code: "ECONNRESET" }))),
    "failed, EHOSTDOWN: " + show($sockFailedError(k({ code: "EHOSTDOWN", errno: -112 }))),
    "failed, after end: " + show($sockFailedError(k({ code: "ERR_STREAM_WRITE_AFTER_END" }))),
    "write, EPIPE: " + show($sockWriteError({ code: "EPIPE" })),
    "write, destroyed: " + show($sockWriteError({ code: "ERR_STREAM_DESTROYED" })),
    "write, after end: " + show($sockWriteError({ code: "ERR_STREAM_WRITE_AFTER_END" })),
    "write, socket closed: " + show($sockWriteError({ code: "ERR_SOCKET_CLOSED" })),
    "pending, cancelled, no error: " + show($sockPendingError(k(null), { code: "ECANCELED" })),
    "pending, cancelled after ETIMEDOUT: " + show($sockPendingError(k({ code: "ETIMEDOUT" }), { code: "ECANCELED" })),
    "pending, cancelled after destroyed: " + show($sockPendingError(k({ code: "ERR_STREAM_DESTROYED" }), { code: "ECANCELED" })),
    "pending, EPIPE: " + show($sockPendingError(k(null), { code: "EPIPE" })),
    "pending, cancelled, socket errored ETIMEDOUT: " +
      show($sockPendingError({ nError: null, nSock: { errored: { code: "ETIMEDOUT" } } }, cancelled)),
    "pending, cancelled, socket errored by it: " +
      show($sockPendingError({ nError: null, nSock: { errored: cancelled } }, cancelled)),
    "write, EHOSTDOWN: " + show($sockWriteError({ code: "EHOSTDOWN", errno: -112 })),
    "write, no code: " + show($sockWriteError(new Error("x"))),
    "pending, ETIMEDOUT, nothing stored: " +
      shown($ioErrorOf($sockPendingError({ nError: null, nSock: null }, { code: "ETIMEDOUT" }))),
    "pending, ETIMEDOUT, ECONNRESET stored: " +
      shown($ioErrorOf($sockPendingError(k({ code: "ECONNRESET" }), { code: "ETIMEDOUT" }))),
    "pending, EHOSTDOWN, socket errored ECONNRESET: " +
      shown($ioErrorOf($sockPendingError({ nError: null, nSock: { errored: { code: "ECONNRESET" } } }, { code: "EHOSTDOWN", errno: -112 }))),
    "pending, ECONNRESET, ETIMEDOUT stored: " +
      shown($ioErrorOf($sockPendingError(k({ code: "ETIMEDOUT" }), { code: "ECONNRESET" }))),
    "sockWrite, failed, no error: " + written({ nFailed: true, nCanWrite: false, nError: null }),
    "sockWrite, failed, ECONNRESET: " + written({ nFailed: true, nCanWrite: false, nError: { code: "ECONNRESET" } }),
    "sockWrite, failed, ETIMEDOUT: " + written({ nFailed: true, nCanWrite: false, nError: { code: "ETIMEDOUT" } }),
    "sockWrite, failed, EHOSTDOWN: " + written({ nFailed: true, nCanWrite: false, nError: { code: "EHOSTDOWN", errno: -112 } }),
    "sockWrite, ended, not failed: " + written({ nFailed: false, nCanWrite: false, nError: null }),
  ].join("\n") + "\n");
}
"#,
    );
    let path = fresh("sock-errors").join("sock-errors.mjs");
    std::fs::write(&path, script).unwrap();
    let out = run(node_cmd(&path));
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "failed, no error: I/O failed: broken pipe (EPIPE)\n\
         failed, ECONNRESET: I/O failed: connection reset by peer (ECONNRESET)\n\
         failed, EHOSTDOWN: I/O failed: errno 112\n\
         failed, after end: I/O failed: broken pipe (EPIPE)\n\
         write, EPIPE: I/O failed: broken pipe (EPIPE)\n\
         write, destroyed: I/O failed: broken pipe (EPIPE)\n\
         write, after end: I/O failed: broken pipe (EPIPE)\n\
         write, socket closed: I/O failed: broken pipe (EPIPE)\n\
         pending, cancelled, no error: I/O failed: broken pipe (EPIPE)\n\
         pending, cancelled after ETIMEDOUT: I/O failed: connection timed out (ETIMEDOUT)\n\
         pending, cancelled after destroyed: I/O failed: broken pipe (EPIPE)\n\
         pending, EPIPE: I/O failed: broken pipe (EPIPE)\n\
         pending, cancelled, socket errored ETIMEDOUT: I/O failed: connection timed out (ETIMEDOUT)\n\
         pending, cancelled, socket errored by it: I/O failed: broken pipe (EPIPE)\n\
         write, EHOSTDOWN: I/O failed: errno 112\n\
         write, no code: I/O failed\n\
         pending, ETIMEDOUT, nothing stored: TimedOutError: I/O failed: connection timed out (ETIMEDOUT)\n\
         pending, ETIMEDOUT, ECONNRESET stored: TimedOutError: I/O failed: connection timed out (ETIMEDOUT)\n\
         pending, EHOSTDOWN, socket errored ECONNRESET: OtherIoError: I/O failed: errno 112\n\
         pending, ECONNRESET, ETIMEDOUT stored: ClosedError: I/O failed: connection reset by peer (ECONNRESET)\n\
         sockWrite, failed, no error: ClosedError: I/O failed: broken pipe (EPIPE)\n\
         sockWrite, failed, ECONNRESET: ClosedError: I/O failed: connection reset by peer (ECONNRESET)\n\
         sockWrite, failed, ETIMEDOUT: TimedOutError: I/O failed: connection timed out (ETIMEDOUT)\n\
         sockWrite, failed, EHOSTDOWN: OtherIoError: I/O failed: errno 112\n\
         sockWrite, ended, not failed: OtherIoError: I/O failed\n"
    );
}

/// Stage 3c: `p.sendSignal` on node reads libuv's raw kill answer, a negated errno, and names it as
/// native's `osFailure` does (`$procKillFailure`): its code from node's own table, else by the
/// number; libuv's own numbers (UV_UNKNOWN -4094) read bare. Linux's numbers. A real kill cannot be
/// made to fail with each, so the runtime's function that `$procSendSignal` returns is called
/// directly.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_kill_names_its_errno_on_node() {
    if !node_available() {
        return;
    }
    let mut script = program_runtime();
    script.push_str(
        r#"
;{
  const kill = (r) => $procKillFailure(r).message;
  process.stdout.write([
    "ESRCH: " + kill(-3),
    "EPERM: " + kill(-1),
    "EINVAL: " + kill(-22),
    "none: " + kill(-150),
    "libuv's own: " + kill(-4094),
  ].join("\n") + "\n");
}
"#,
    );
    let path = fresh("kill-errors").join("kill-errors.mjs");
    std::fs::write(&path, script).unwrap();
    let out = run(node_cmd(&path));
    assert_eq!(
        text(&out.stdout),
        "ESRCH: I/O failed: no such process (ESRCH)\nEPERM: I/O failed: operation not permitted (EPERM)\n\
         EINVAL: I/O failed: invalid argument (EINVAL)\nnone: I/O failed: errno 150\nlibuv's own: I/O failed\n"
    );
}

/// An `fs` call's error whose code node has no words or constant for (`$fsCode`): its libuv `errno`
/// names it through node's own table, with words where the number has a name ("Unknown system error
/// -28" is ENOSPC's), else "I/O failed: errno 112", as native's `namedText` does; libuv's own
/// numbers (UV_UNKNOWN -4094), a code with words, and the runtime's own markers keep their texts.
/// Called directly, since no real `fs` call can be made to give such a code.
#[test]
fn an_fs_error_node_has_no_name_for_is_named_by_its_errno() {
    if !node_available() {
        return;
    }
    let mut script = program_runtime();
    script.push_str(
        r#"
;{
  const text = (e) => $fsCodeText($fsCode(e));
  process.stdout.write([
    "EHOSTDOWN: " + text({ code: "EHOSTDOWN", errno: -112 }),
    "UNKNOWN: " + text({ code: "UNKNOWN", errno: -150 }),
    "nameless ENOSPC: " + text({ code: "Unknown system error -28", errno: -28 }),
    "libuv's own: " + text({ code: "UNKNOWN", errno: -4094 }),
    "ENOSPC: " + text({ code: "ENOSPC", errno: -28 }),
    "no errno: " + text({ code: "EHOSTDOWN" }),
    "a marker: " + text($eio),
  ].join("\n") + "\n");
}
"#,
    );
    let path = fresh("fs-errno").join("fs-errno.mjs");
    std::fs::write(&path, script).unwrap();
    let out = run(node_cmd(&path));
    assert_eq!(
        text(&out.stdout),
        "EHOSTDOWN: I/O failed: errno 112\nUNKNOWN: I/O failed: errno 150\n\
         nameless ENOSPC: I/O failed: no space left on device (ENOSPC)\nlibuv's own: I/O failed\n\
         ENOSPC: I/O failed: no space left on device (ENOSPC)\nno errno: I/O failed\na marker: I/O failed\n"
    );
}

/// A write still pending when node destroys its socket gets
/// libuv's ECANCELED, which names no cause; the write gives the socket's
/// own error. On a real loopback socket whose peer never reads, each
/// pending 64 MiB write is cancelled by a `destroy` with a timeout, an
/// error the runtime has no text for, a reset, and no error: the timeout
/// stays a timeout and only the reset and the bare destroy are hang-ups.
/// The order is node's: `error` comes before the cancelled write's
/// callback. A write pending when the program closes its own stream is
/// `a_write_pending_at_the_programs_own_close_fails_as_on_native`.
#[test]
fn a_pending_write_cancelled_by_a_socket_error_gives_that_error() {
    if !node_available() {
        return;
    }
    let mut script = program_runtime();
    script.push_str(
        r#"
;{
  const causes = [
    ["ETIMEDOUT", { code: "ETIMEDOUT", errno: -110 }],
    ["EHOSTDOWN", { code: "EHOSTDOWN", errno: -112 }],
    ["ECONNRESET", { code: "ECONNRESET", errno: -104 }],
    ["no error", null],
  ];
  const lines = [];
  const server = $netCreateServer((peer) => { peer.pause(); });
  server.listen(0, "127.0.0.1", () => {
    const port = server.address().port;
    let left = causes.length;
    causes.forEach(([label, cause], i) => {
      const sock = $netConnect(port, "127.0.0.1");
      const k = { nError: null, nSock: sock };
      const order = [];
      sock.on("error", (err) => { order.push("error"); k.nError = err; });
      sock.on("connect", () => {
        sock.write(Buffer.alloc(64 << 20), (err) => {
          order.push("write");
          lines[i] = label + ": " + String(err && err.code) + ", " + order.join(" then ") + ": " +
            (err ? $osErrorMessage($sockPendingError(k, err)) : "no error");
          if (--left === 0) {
            process.stdout.write(lines.join("\n") + "\n");
            server.close();
            process.exit(0);
          }
        });
        setTimeout(() => {
          if (cause === null) sock.destroy();
          else sock.destroy(Object.assign(new Error(label), cause));
        }, 50);
      });
    });
  });
}
"#,
    );
    let path = fresh("pending").join("pending.mjs");
    std::fs::write(&path, script).unwrap();
    let out = run(node_cmd(&path));
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "ETIMEDOUT: ECANCELED, error then write: I/O failed: connection timed out (ETIMEDOUT)\n\
         EHOSTDOWN: ECANCELED, error then write: I/O failed: errno 112\n\
         ECONNRESET: ECANCELED, error then write: I/O failed: connection reset by peer (ECONNRESET)\n\
         no error: ECANCELED, write: I/O failed: broken pipe (EPIPE)\n"
    );
}

/// A write still pending when the program closes its own
/// stream fails with native's plain "I/O failed" (`closeLocked` fails each
/// pending request so), not a broken pipe: the peer never hung up. Node
/// destroys the socket with no error, and the cancelled write's ECANCELED
/// must not read as a hang-up. One task writes 64 MiB to a peer that never
/// reads; the other closes the stream under it.
#[test]
fn a_write_pending_at_the_programs_own_close_fails_as_on_native() {
    if !node_available() {
        return;
    }
    let (port, _port_lock) = free_port();
    let source = format!(
        "fn shown(r: null | IoError) -> str:
  if r is ClosedError: return \"closed: \" + r.message
  if r is IoError: return \"error: \" + r.message
  \"ok\"

// 64 MiB of x: more than loopback's buffers hold.
fn big() -> Bytes:
  let chunk = \"x\".bytes()
  let i = 0
  while i < 26:
    now chunk = chunk + chunk
    now i = i + 1
  chunk

fn go[listen, net, clock, log, task]() -> null | IoError:
  l <= listen.tcp(Port({port}))
  server = l!
  c <= net.connect(\"127.0.0.1\", Port({port}))
  client = c!
  a <= server.accept()
  peer = a!
  w = task client.write(big())
  await clock.sleepMs(200)
  now client.close()
  r <= w
  print(\"pending write at own close: \" + shown(r))
  now peer.close()
  now server.close()
  null

fn main[listen, net, clock, log, task]():
  r <= go()
  if r is IoError: print(\"go: \" + r.message)
"
    );
    let b = build("own-close", &source);
    let out = same(&b);
    assert_eq!(text(&out.stdout), "pending write at own close: error: I/O failed\n");
}

/// `free_port`'s lock folder moves to /tmp, then TMPDIR, where /var/tmp refuses it (a macOS CI host). lock_dir_in
/// selects the first candidate where a fresh probe file is created and removed successfully, or
/// panics with every candidate's error. This test checks creation failures, writable stale files in
/// read-only directories, first-candidate preference, cleanup in the selected directory, and
/// injected removal failures; also injected probe-name collisions, unique probe names, and
/// `lock_dir`'s candidate order.
#[test]
fn a_port_lock_folder_falls_back_where_the_first_refuses() {
    use std::os::unix::fs::PermissionsExt;
    unsafe extern "C" {
        safe fn geteuid() -> u32;
    }
    if geteuid() == 0 {
        eprintln!("skipped: root ignores the read-only folder");
        return;
    }
    let dir = fresh("port-lock-dir");
    let read_only = dir.join("read-only");
    std::fs::create_dir(&read_only).unwrap();
    std::fs::set_permissions(&read_only, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Made, but no lock file can be created in it.
    let made_read_only = dir.join("made-read-only");
    std::fs::create_dir(&made_read_only).unwrap();
    std::fs::set_permissions(&made_read_only, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Read-only, but holding writable files from an earlier run.
    let stale = dir.join("stale");
    std::fs::create_dir(&stale).unwrap();
    for name in ["stale.lock", "probe.lock"] {
        std::fs::write(stale.join(name), "").unwrap();
        std::fs::set_permissions(stale.join(name), std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    std::fs::set_permissions(&stale, std::fs::Permissions::from_mode(0o555)).unwrap();
    let writable = dir.join("writable").join("ports");

    let refused = [read_only.join("ports"), made_read_only.clone(), stale.clone()];
    let mut tried = refused.to_vec();
    tried.push(writable.clone());
    assert_eq!(port_lock::lock_dir_in(&tried), writable);
    let left: Vec<_> = std::fs::read_dir(&writable).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(left.is_empty(), "the probe stayed: {left:?}");
    // The first usable folder wins.
    assert_eq!(port_lock::lock_dir_in(&[writable.clone(), dir.join("other")]), writable);
    assert!(!dir.join("other").exists());

    let none = std::panic::catch_unwind(|| port_lock::lock_dir_in(&refused)).unwrap_err();
    let message = none.downcast_ref::<String>().unwrap();
    assert!(message.starts_with("no port lock directory: "), "{message}");
    for d in &refused {
        assert!(message.contains(&d.display().to_string()), "{message}");
    }

    // A folder where the probe is made but can't be removed is not chosen: the next folder is chosen; with
    // the stuck folder alone, the panic names it and "probe not removed". The removal failure is injected
    // here so this case does not depend on permission changes or platform-specific controls.
    let stuck = dir.join("stuck");
    let refuse_in_stuck = |probe: &Path| {
        if probe.starts_with(&stuck) {
            Err(std::io::Error::from_raw_os_error(1))
        } else {
            std::fs::remove_file(probe)
        }
    };
    let removing =
        |dirs: &[PathBuf]| port_lock::lock_dir_probing(dirs, port_lock::probe_name, refuse_in_stuck);
    assert_eq!(removing(&[stuck.clone(), writable.clone()]), writable);
    let lone = [stuck.clone()];
    let none = std::panic::catch_unwind(|| removing(&lone)).unwrap_err();
    let message = none.downcast_ref::<String>().unwrap();
    assert!(
        message.starts_with(&format!("no port lock directory: {}: probe not removed: ", stuck.display())),
        "{message}"
    );

    // A name already taken: a file already holds the first
    // name tried, as an older file or another process's probe could. That
    // file is never opened or removed, a fresh name is tried, and the
    // folder is chosen; a folder where every name tried is held is refused.
    let busy = dir.join("busy");
    std::fs::create_dir(&busy).unwrap();
    std::fs::write(busy.join("probe-same.tmp"), "held").unwrap();
    let names = std::cell::RefCell::new(vec!["probe-same.tmp".to_string(), "probe-fresh.tmp".to_string()]);
    let next = || names.borrow_mut().remove(0);
    assert_eq!(
        port_lock::lock_dir_probing(std::slice::from_ref(&busy), next, |p| std::fs::remove_file(p)),
        busy
    );
    assert!(names.borrow().is_empty(), "a fresh name was not tried: {:?}", names.borrow());
    assert_eq!(std::fs::read_to_string(busy.join("probe-same.tmp")).unwrap(), "held");
    assert!(!busy.join("probe-fresh.tmp").exists());
    let held = std::panic::catch_unwind(|| {
        port_lock::lock_dir_probing(
            std::slice::from_ref(&busy),
            || "probe-same.tmp".to_string(),
            |p| std::fs::remove_file(p),
        )
    })
    .unwrap_err();
    let message = held.downcast_ref::<String>().unwrap();
    assert!(message.starts_with(&format!("no port lock directory: {}: ", busy.display())), "{message}");
    assert_eq!(std::fs::read_to_string(busy.join("probe-same.tmp")).unwrap(), "held");
    // `lock_dir`'s candidates: /var/tmp's shared folder first (a sandboxed run's
    // /tmp is its own), then the same name in /tmp, then in the temporary folder.
    assert_eq!(
        port_lock::lock_candidates(1234, Path::new("/t/x")),
        [
            PathBuf::from("/var/tmp/lsc-node-net-ports-1234"),
            PathBuf::from("/tmp/lsc-node-net-ports-1234"),
            PathBuf::from("/t/x/lsc-node-net-ports-1234")
        ]
    );
    // The names never repeat at one time, on one thread or across threads:
    // every name here shares the time 7, so only a
    // process-wide count keeps them apart.
    assert_ne!(port_lock::probe_name_at(7), port_lock::probe_name_at(7));
    let made: Vec<String> = std::thread::scope(|s| {
        let all: Vec<_> = (0..8)
            .map(|_| s.spawn(|| (0..64).map(|_| port_lock::probe_name_at(7)).collect::<Vec<_>>()))
            .collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    let distinct: std::collections::HashSet<_> = made.iter().collect();
    assert_eq!(distinct.len(), made.len(), "a probe name repeated");

    for d in [&read_only, &made_read_only, &stale] {
        std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// A name a directory listing gives that is gone by its `lstat`
/// (the directory being removed meanwhile) is no other file at its path.
/// Kept with no stat it compared as "replaced", so a directory under
/// removal gave a stray "created" before its "removed"
/// (tests/fs_watch.rs, `a_tree_made_and_removed_leaves_nothing_behind`,
/// about 3% under load). The race can't be made to happen on demand, so
/// the watch runtime's functions are called directly:
/// 1. `$watchStatHere`: a missing name is `$watchStatGone`; a name under
///    a regular file (ENOTDIR) is still null.
/// 2. `$watchCompare`, a held `t` and a fresh `t` gone before its stat: no
///    candidate, the held record kept (with its `eSub`), and the
///    directory dirty, so it is listed again and its going is seen.
/// 3. The bound: the kept record's name gone before its stat again, in the
///    next listing, is compared as before it was kept (no stat, so
///    "replaced": two candidates), and the directory is not marked dirty
///    again, so a stale listing is not listed again without end.
/// 4. A new name gone before its stat is still one "created" candidate.
#[test]
fn a_name_gone_before_its_lstat_keeps_its_record_and_is_listed_again() {
    if !node_available() {
        return;
    }
    let dir = fresh("watch-vanished");
    std::fs::write(dir.join("file"), "x").unwrap();
    let mut script = program_runtime();
    script.push_str(&format!("\n;const watchDir = {:?};\n", dir.display().to_string()));
    script.push_str(
        r#"
;{
  process.chdir(watchDir);
  const bytes = (s) => new Uint8Array(Buffer.from(s));
  const entry = (name) => new $WatchEntry(bytes(name), name, true, null);
  const watch = () => {
    const d = new $WatchDir("", -1, 0);
    return [{ wDirs: [d], wCands: [], wCandCount: 0, wDirtyCount: 0 }, d];
  };
  const out = [];
  out.push("missing: " + ($watchStatHere(bytes("absent"), "absent", true) === $watchStatGone));
  out.push("under a file: " + $watchStatHere(bytes("file/x"), "file/x", true));
  let [w, d] = watch();
  const held = entry("t");
  held.eIno = 5n;
  held.eSub = 3;
  d.dEntries = [held];
  d.dCount = 1;
  const gone = entry("t");
  gone.eVanished = true;
  $watchCompare(w, 0, [gone], 1);
  out.push(
    "held: candidates " + w.wCandCount + ", kept " + (d.dEntries[0] === held) + ", sub " +
      d.dEntries[0].eSub + ", dirty " + d.dDirty + ", dirty count " + w.wDirtyCount,
  );
  d.dDirty = false;
  w.wDirtyCount = 0;
  const again = entry("t");
  again.eVanished = true;
  $watchCompare(w, 0, [again], 1);
  out.push("again: candidates " + w.wCandCount + ", dirty " + d.dDirty + ", dirty count " + w.wDirtyCount);
  [w, d] = watch();
  const come = entry("n");
  come.eVanished = true;
  $watchCompare(w, 0, [come], 1);
  out.push("new: candidates " + w.wCandCount + ", kind " + w.wCands[0].cKind);
  process.stdout.write(out.join("\n") + "\n");
}
"#,
    );
    let path = dir.join("watch-vanished.mjs");
    std::fs::write(&path, script).unwrap();
    let out = run(node_cmd(&path));
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "missing: true\n\
         under a file: null\n\
         held: candidates 0, kept true, sub 3, dirty true, dirty count 1\n\
         again: candidates 2, dirty false, dirty count 0\n\
         new: candidates 1, kind 1\n"
    );
}

/// A follow-up: node's `$fsInsidePrefix`, in S1-03's branch (a name
/// that is there and resolves now), resolves the path again as given, its
/// prefix not resolved, so the kernel counts the prefix's links and the
/// name's together, as native's `failsInside` does. `root/alias` links to
/// `root/real`, which holds a chain `f0 -> … -> f39 -> root/file`:
/// `alias/f1` takes 40 links and resolves under `root`, so it fails inside
/// a narrowing to `root`; `alias/f0` takes 41, which the kernel refuses, so
/// it does not. Under a narrowing to `root/real`, `alias/f1` resolves to
/// `root/file`, outside it, so it does not fail inside: the branch still
/// checks its resolve against the narrowing (`$fsAllowed`, which `drive`
/// runs). Before, the name was resolved again after its resolved prefix,
/// from a fresh count, so `alias/f0` resolved too.
#[cfg(target_os = "linux")]
#[test]
fn fails_inside_counts_the_prefixs_links_on_node() {
    if !node_available() {
        return;
    }
    let dir = fresh("fails-inside-links");
    std::fs::write(dir.join("file"), "x").unwrap();
    std::fs::create_dir(dir.join("real")).unwrap();
    std::os::unix::fs::symlink(dir.join("real"), dir.join("alias")).unwrap();
    for i in 0..40 {
        let target = if i == 39 { dir.join("file") } else { dir.join("real").join(format!("f{}", i + 1)) };
        std::os::unix::fs::symlink(target, dir.join("real").join(format!("f{i}"))).unwrap();
    }
    let mut script = program_runtime();
    script.push_str(&format!("\n;const root = {:?};\n", dir.display().to_string()));
    script.push_str(
        r#"
;{
  // Runs the generators `$fsInsidePrefix` yields, such as `$fsAllowed`,
  // and sends back their results, so the narrowing check really runs.
  const drive = (g) => {
    let r = g.next();
    while (!r.done) {
      const v = r.value;
      const nested = v !== null && typeof v === "object" && typeof v.next === "function";
      r = g.next(nested ? drive(v) : v);
    }
    return r.value;
  };
  const inside = (prefix, name) => {
    const op = { fsErr: null, fsVal: undefined, fsCode: 0 };
    return drive($fsInsidePrefix(op, [prefix], root + "/alias/" + name, true));
  };
  process.stdout.write(
    "f1: " + inside(root, "f1") + "\nf0: " + inside(root, "f0") +
      "\nf1 under real: " + inside(root + "/real", "f1") + "\n",
  );
}
"#,
    );
    let path = dir.join("fails-inside-links.mjs");
    std::fs::write(&path, script).unwrap();
    let out = run(node_cmd(&path));
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "f1: true\nf0: false\nf1 under real: false\n");
}

/// `now s.closeWrite()`, the write half-close (Go's `CloseWrite`, node's
/// `socket.end()`), for a Unix-to-TCP bridge: a client
/// writes its request, half-closes, and still reads the server's reply,
/// which the server sends only after it read the end, and late (200 ms).
/// Over TCP and over a Unix socket, natively and on node, byte for byte:
/// 1. the delayed reply arrives in full after the half-close;
/// 2. a write after it is a `ClosedError` ("the stream's write half is
///    closed");
/// 3. `closeWrite` on a closed stream is a `ClosedError`;
/// 4. a second `closeWrite` is a no-op (`null`);
/// 5. a stream with no write half to close, here standard input reached
///    through a name the check can't see through, is a `ClosedError` that
///    says so (the check refuses `stdio.input.closeWrite()` itself:
///    `close_write_on_a_standard_stream_is_refused_at_compile_time`).
#[test]
fn close_write_half_closes_and_the_late_reply_arrives_in_full() {
    if !node_available() {
        return;
    }
    let path = sock_path("close-write");
    let (port, _port_lock) = free_port();
    let source = format!(
        "{HELPERS}
fn shown(r: null | IoError) -> str:
  if r:
    | is null: \"null\"
    | is ClosedError: \"ClosedError: \" + r.message
    | else: \"IoError: \" + r.message

// The server: reads the request to its end, then, 200 ms later, replies
// with what it read, and closes.
fn replied[listen, net, clock](l: Listener) -> null | IoError:
  c <= l.accept()
  conn = c!
  let got = \"\"
  while true:
    chunk <= conn.read(max: 4096)
    piece = chunk!
    if piece is null: break
    now got = got + said(piece)
  await clock.sleepMs(200)
  await conn.write((\"reply to \" + got + \", sent after the end\").bytes())!
  now conn.close()
  null

fn halfClose[log](label: str, s: Stream) -> null | IoError:
  await s.write(\"ping\".bytes())!
  first = now s.closeWrite()
  print(label + \" closeWrite: \" + shown(first))
  second = now s.closeWrite()
  print(label + \" closeWrite again: \" + shown(second))
  late <= s.write(\"late\".bytes())
  print(label + \" write after: \" + shown(late))
  let reply = \"\"
  while true:
    chunk <= s.read(max: 4096)
    piece = chunk!
    if piece is null: break
    now reply = reply + said(piece)
  print(label + \" got: \" + reply)
  now s.close()
  closed = now s.closeWrite()
  print(label + \" closeWrite after close: \" + shown(closed))
  null

fn go[listen, net, log, task, clock, stdio]() -> null | IoError:
  t <= listen.tcp(Port({port}))
  tcp = t!
  served = task replied(tcp)
  c <= net.connect(\"127.0.0.1\", Port({port}))
  if c is IoError: print(\"tcp connect: \" + c.message)
  else:
    h <= halfClose(\"tcp\", c)
    if h is IoError: print(\"tcp: \" + h.message)
  s <= served
  if s is IoError: print(\"tcp server: \" + s.message)
  now tcp.close()
  u <= listen.unix(\"{path}\")
  unix = u!
  served_unix = task replied(unix)
  d <= net.unix(\"{path}\")
  if d is IoError: print(\"unix connect: \" + d.message)
  else:
    hu <= halfClose(\"unix\", d)
    if hu is IoError: print(\"unix: \" + hu.message)
  su <= served_unix
  if su is IoError: print(\"unix server: \" + su.message)
  now unix.close()
  input = stdio.input
  none = now input.closeWrite()
  print(\"stdin closeWrite: \" + shown(none))
  null

fn main[listen, net, log, task, clock, stdio]():
  r <= go()
  if r is IoError: print(\"go: \" + r.message)
"
    );
    let b = build("close-write", &source);
    let out = same(&b);
    assert_eq!(
        text(&out.stdout),
        "tcp closeWrite: null\n\
         tcp closeWrite again: null\n\
         tcp write after: ClosedError: the stream's write half is closed\n\
         tcp got: reply to ping, sent after the end\n\
         tcp closeWrite after close: ClosedError: the stream is closed\n\
         unix closeWrite: null\n\
         unix closeWrite again: null\n\
         unix write after: ClosedError: the stream's write half is closed\n\
         unix got: reply to ping, sent after the end\n\
         unix closeWrite after close: ClosedError: the stream is closed\n\
         stdin closeWrite: ClosedError: the stream has no write half to close: it is no socket\n",
        "{}",
        text(&out.stderr)
    );
}

/// `stdio.input.closeWrite()` and its kin: a standard stream has no write
/// half to close, and where the receiver says so the check refuses it,
/// with help; `closeWrite` changes its receiver, so it takes `now`.
#[test]
fn close_write_on_a_standard_stream_is_refused_at_compile_time() {
    let dir = fresh("close-write-check");
    for (name, source, want) in [
        (
            "stdin",
            "fn main[stdio]():\n  r = now stdio.input.closeWrite()\n  if r is IoError: return\n",
            "`stdio.input` has no write half to close: `closeWrite` half-closes a socket",
        ),
        (
            "stdout",
            "fn main[stdio]():\n  r = now stdio.output.closeWrite()\n  if r is IoError: return\n",
            "`stdio.output` has no write half to close: `closeWrite` half-closes a socket",
        ),
        (
            "no-now",
            "fn main[net]() -> null | IoError:\n  s <= net.unix(\"/tmp/x.sock\")\n  c = s!\n  r = c.closeWrite()\n  r!\n  null\n",
            "`closeWrite` changes its receiver; write `now h.closeWrite()`",
        ),
    ] {
        let src = dir.join(format!("{name}.lsc"));
        std::fs::write(&src, source).unwrap();
        let out = lsc(&["check", src.to_str().unwrap()]);
        assert!(!out.status.success(), "{name}: the check took it");
        assert!(text(&out.stderr).contains(want), "{name}: {}", text(&out.stderr));
    }
}

/// The case a Unix-to-TCP bridge needs: one process opens a
/// Unix listener and a TCP backend. A client of each sends a request and
/// half-closes it with `closeWrite`; the server reads the request to its
/// end, waits 200 ms, then replies with 65,792 bytes (systemd's
/// socket-proxyd gave 0 of them); each client must read all 65,792.
/// Natively and on node, byte for byte. (The test stands up both sockets
/// with no bridge between them: the bridge is a separate change.)
#[test]
fn close_write_then_a_late_65792_byte_reply_arrives_in_full() {
    if !node_available() {
        return;
    }
    let path = sock_path("close-write-big");
    let (port, _port_lock) = free_port();
    let source = format!(
        "{HELPERS}
fn big[listen, net, clock](l: Listener) -> null | IoError:
  c <= l.accept()
  conn = c!
  let got = 0
  while true:
    chunk <= conn.read(max: 4096)
    piece = chunk!
    if piece is null: break
    now got = got.add(piece.length(), saturate)
  await clock.sleepMs(200)
  mut reply = Bytes()
  while reply.length() < 65792:
    now reply.append(\"0123456789abcdef\".bytes())
  await conn.write(reply)!
  now conn.close()
  null

fn ask[log](label: str, s: Stream) -> null | IoError:
  await s.write(\"GET /big\".bytes())!
  half = now s.closeWrite()
  half!
  let total = 0
  while true:
    chunk <= s.read(max: 65536)
    piece = chunk!
    if piece is null: break
    now total = total.add(piece.length(), saturate)
  print(f'${{label}} read ${{total}} bytes after closeWrite')
  now s.close()
  null

fn go[listen, net, log, task, clock]() -> null | IoError:
  u <= listen.unix(\"{path}\")
  unix = u!
  t <= listen.tcp(Port({port}))
  backend = t!
  on_unix = task big(unix)
  on_tcp = task big(backend)
  d <= net.unix(\"{path}\")
  if d is IoError: print(\"unix connect: \" + d.message)
  else:
    a <= ask(\"unix\", d)
    if a is IoError: print(\"unix: \" + a.message)
  c <= net.connect(\"127.0.0.1\", Port({port}))
  if c is IoError: print(\"tcp connect: \" + c.message)
  else:
    b <= ask(\"tcp\", c)
    if b is IoError: print(\"tcp: \" + b.message)
  su <= on_unix
  if su is IoError: print(\"unix server: \" + su.message)
  st <= on_tcp
  if st is IoError: print(\"tcp server: \" + st.message)
  now unix.close()
  now backend.close()
  null

fn main[listen, net, log, task, clock]():
  r <= go()
  if r is IoError: print(\"go: \" + r.message)
"
    );
    let b = build("close-write-big", &source);
    let out = same(&b);
    assert_eq!(
        text(&out.stdout),
        "unix read 65792 bytes after closeWrite\ntcp read 65792 bytes after closeWrite\n",
        "{}",
        text(&out.stderr)
    );
}
