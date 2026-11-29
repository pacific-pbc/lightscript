//! L7.4: a TCP port is the built-in `Port`, a struct with one field,
//! `number: int in 0..65535`. An `int` where a `Port` goes is a compile error whose help says
//! to write `Port(...)`, and `lsc fix` wraps each integer literal there, and
//! each name proven in 0..65535, wherever the `Port` is expected: the
//! built-ins `listen.tcp`, `net.connect` and `net.only`, lsc/url, and the
//! program's own functions. It leaves any other expression, which needs its
//! range proved by the author.
//!
//! The error programs are tests/errors/port-*.lsc, and the values
//! tests/programs/port.lsc; both run under lsc2 too
//! (tests/compiler_lsc2_compare.rs).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("l7_ports").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// `lsc run <file>` natively and, where node is on PATH, on node: each
/// prints `want` and exits 0.
fn runs_on_both(dir: &Path, file: &str, want: &str) {
    let native = lsc(dir, &["run", file]);
    assert!(native.status.success(), "native:\n{}", text(&native.stderr));
    assert_eq!(text(&native.stdout), want, "native");
    if node_available() {
        let node = lsc(dir, &["run", "--target", "node", file]);
        assert!(node.status.success(), "node:\n{}", text(&node.stderr));
        assert_eq!(text(&node.stdout), want, "node");
    }
}

const HELP: &str = "a port is a `Port`, not an `int`: write `Port(8080)`";

/// The shapes the other callers write: a literal at each
/// built-in, a parameter of a range type, a literal at the program's own
/// function, and a literal compared with a `Port`, on either side.
const OLD: &str = "import lsc/url

fn serve[listen](port: int in 1..65535) -> Listener | IoError:
  l <= listen.tcp(port)
  l

fn dial[net](host: str) -> Stream | IoError:
  s <= net.connect(host, 9, timeout_ms: 1000)
  s

fn local[net]() -> Stream | IoError:
  s <= dial[net.only(\"127.0.0.1\", 9)](\"127.0.0.1\")
  s

fn label(p: Port | null) -> str:
  if p is Port: return p.number.text()
  \"none\"

fn secure(p: Port) -> bool:
  443 == p

fn main[log]():
  _ <= log.out(label(8080))
  _ <= log.out(label(url.defaultPort(\"mailto\")))
  _ <= log.out(url.defaultPort(\"https\") == 443)
  _ <= log.out(secure(Port(443)))
";

#[test]
fn lsc_fix_wraps_each_literal_and_proven_name_where_a_port_goes() {
    let dir = workspace("wraps", &[("main.lsc", OLD)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(!check.status.success(), "the old program checks");
    let stderr = text(&check.stderr);
    assert!(stderr.contains("expected `Port`, found `int`") && stderr.contains(HELP), "{stderr}");
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        OLD.replace("listen.tcp(port)", "listen.tcp(Port(port))")
            .replace("net.connect(host, 9,", "net.connect(host, Port(9),")
            .replace("net.only(\"127.0.0.1\", 9)", "net.only(\"127.0.0.1\", Port(9))")
            .replace("label(8080)", "label(Port(8080))")
            .replace("== 443", "== Port(443)")
            .replace("443 == p", "Port(443) == p")
    );
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    runs_on_both(&dir, "main.lsc", "8080\nnone\ntrue\ntrue\n");
}

#[test]
fn lsc_fix_leaves_an_int_it_cannot_prove_and_the_error_says_what_to_write() {
    // An `int` parameter needs its range proved, and a sum is not a literal:
    // both are the author's call, which the help shows.
    let old = "fn wide[net](host: str, port: int) -> Stream | IoError:
  s <= net.connect(host, port)
  s

fn sum[listen]() -> Listener | IoError:
  l <= listen.tcp(8000 + 80)
  l

fn main[log]():
  _ <= log.out(Port(80).number)
";
    let dir = workspace("leaves", &[("main.lsc", old)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fixed.status.success(), "`lsc fix` succeeded:\n{}", text(&fixed.stderr));
    let stderr = text(&fixed.stderr);
    assert_eq!(stderr.matches("expected `Port`, found `int`").count(), 2, "{stderr}");
    assert!(stderr.contains(HELP) && stderr.contains("if n >= 0 and n <= 65535: Port(n)"), "{stderr}");
    assert_eq!(read(&dir, "main.lsc"), old);
}

#[test]
fn a_port_from_text_is_parsed_and_guarded() {
    // The idiom the help and docs/reference.md ("Ports") show for a flag or
    // an environment value: `int.parse`, a guard, then `Port(n)`.
    let main = "fn portOf(text: str) -> Port | null:
  n = int.parse(text)
  if n is int and n >= 1 and n <= 65535: return Port(n)
  null

fn main[log]():
  for t in [\"8080\", \"0\", \"65536\", \"x\"]:
    p = portOf(t)
    if p is Port: _ <= log.out(p.number)
    else: _ <= log.out(\"not a port: \" + t)
";
    let dir = workspace("parse", &[("main.lsc", main)]);
    runs_on_both(&dir, "main.lsc", "8080\nnot a port: 0\nnot a port: 65536\nnot a port: x\n");
}

#[test]
fn a_port_reaches_each_socket_operation_on_both_targets() {
    // `listen.tcp`, `net.connect` with and without `timeout_ms:`, and
    // `net.only`'s grant, which refuses another port: each back end passes
    // the `Port`'s number where it passed the int.
    let main = "fn serve[listen, random]() -> (Listener, Port) | IoError:
  let tries = 0
  while tries < 20:
    now tries = tries + 1
    n <= random.int(20000, 60000)!
    l <= listen.tcp(Port(n))
    if l is Listener: return (l, Port(n))
  OtherIoError(message: \"no free port\")

fn dial[net](port: Port) -> Stream | IoError:
  s <= net.connect(\"127.0.0.1\", port, timeout_ms: 5000)
  s

fn main[listen, net, random, log]():
  served <= serve()
  if served is IoError:
    _ <= log.out(served.message)
    return
  (l, port) = served
  s <= dial[net.only(\"127.0.0.1\", port)](port)
  if s is IoError:
    _ <= log.out(s.message)
    return
  c <= l.accept(timeout_ms: 5000)
  if c is IoError:
    _ <= log.out(c.message)
    return
  wrote <= s.write(\"hi\".bytes())
  if wrote is IoError:
    _ <= log.out(wrote.message)
    return
  got <= c.read(max: 2, timeout_ms: 5000)
  if got is Bytes: _ <= log.out(got.length())
  other = port.number.add(1, wrap)
  if other >= 0 and other <= 65535:
    refused <= dial[net.only(\"127.0.0.1\", port)](Port(other))
    if refused is IoError: _ <= log.out(if refused is SandboxError: \"sandbox\" else: refused.message)
  plain <= net.connect(\"127.0.0.1\", port)
  if plain is Stream: _ <= log.out(\"connected\")
";
    let dir = workspace("sockets", &[("main.lsc", main)]);
    runs_on_both(&dir, "main.lsc", "2\nsandbox\nconnected\n");
}

#[test]
fn listen_on_port_zero_gives_a_free_port_that_l_port_names_on_both_targets() {
    // The port-type doc's Nov 24 amendment: a literal
    // `Port(0)` compiles, and it and a computed 0 each listen on a port the
    // system picks, which `l.port()` gives; a client reaches it and a byte
    // goes each way. A closed TCP listener's port, and a Unix listener's,
    // open or closed, is `Port(0)`: no bound TCP socket has port 0, so it
    // reads as "no port". Native goes through
    // `familyOf`'s AF_UNIX branch (runtime/streams.lsc) and a closed
    // descriptor; node through `lPath` and `lClosed` (jsgen-runtime-net.js).
    let main = "fn open[listen](port: Port) -> Listener | IoError:
  l <= listen.tcp(port)
  l

fn main[listen, net, log]():
  l <= listen.tcp(Port(0))
  if l is IoError:
    _ <= log.out(l.message)
    return
  port = l.port()
  _ <= log.out(port.number > 0)
  other <= open(Port(0))
  if other is IoError:
    _ <= log.out(other.message)
    return
  _ <= log.out(other.port().number > 0 and other.port() != port)
  now other.close()
  _ <= log.out(other.port().number)
  s <= net.connect(\"127.0.0.1\", port, timeout_ms: 5000)
  if s is IoError:
    _ <= log.out(s.message)
    return
  c <= l.accept(timeout_ms: 5000)
  if c is IoError:
    _ <= log.out(c.message)
    return
  wrote <= s.write(\"a\".bytes())
  if wrote is IoError:
    _ <= log.out(wrote.message)
    return
  got <= c.read(max: 1, timeout_ms: 5000)
  if got is Bytes: _ <= log.out(got.textLossy())
  back <= c.write(\"b\".bytes())
  if back is IoError:
    _ <= log.out(back.message)
    return
  answer <= s.read(max: 1, timeout_ms: 5000)
  if answer is Bytes: _ <= log.out(answer.textLossy())
  u <= listen.unix(\"s.sock\")
  if u is IoError:
    _ <= log.out(u.message)
    return
  _ <= log.out(u.port().number)
  now u.close()
  _ <= log.out(u.port().number)
";
    let dir = workspace("port_zero", &[("main.lsc", main)]);
    runs_on_both(&dir, "main.lsc", "true\ntrue\n0\na\nb\n0\n0\n");
}
