//! J2 slice C4: the `proc` capability and its `proc.only` narrowing on
//! `--target node` (docs/j1-js-backend.md, "J2 slice C4"). Each parity
//! program runs natively and on node, plain and under
//! `tests/golden_node.rs`'s poisoned prelude plus its `PROC_GATES`; standard
//! output, standard error and the exit status must match byte for byte.
//! Every run starts with an empty environment plus one sentinel variable,
//! which no child may see.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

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
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_proc").join(format!("{name}-{}", unique()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// A TCP port on 127.0.0.1 that was free a moment ago.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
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

/// The poisoned copy of `script`: the prelude, then `PROC_GATES`, as
/// `tests/golden_node.rs` runs a program that grants `proc`.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    let prelude = golden_const("POISON_PRELUDE");
    let gates = golden_const("PROC_GATES");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{gates}\n{after}")).unwrap();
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

/// The variable every run's parent holds and no child may see.
const SENTINEL: (&str, &str) = ("LSC_PROC_PARENT_SENTINEL", "must-not-reach-the-child");

/// Runs `cmd` with an empty environment plus `SENTINEL`, and fails after 30
/// seconds.
fn run(mut cmd: Command) -> Output {
    cmd.env_clear()
        .env(SENTINEL.0, SENTINEL.1)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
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

/// Runs `b` natively, on node and on node poisoned, each through `wrap`,
/// which turns a program path into its command. Every run must match
/// native's; returns native's output.
fn same_via(b: &Built, wrap: impl Fn(&Path, bool) -> Command) -> Output {
    let native = run(wrap(&b.native, false));
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let out = run(wrap(script, true));
        assert_same(label, &out, &native);
    }
    native
}

fn same(b: &Built) -> Output {
    same_via(b, |p, is_node| if is_node { node_cmd(p) } else { Command::new(p) })
}

const HELPERS: &str = "fn said(b: Bytes) -> str:
  t = b.text()
  if t:
    | is Utf8Error: \"bad\"
    | else: t

fn drain[proc](s: Stream) -> Bytes | IoError:
  let out = \"\".bytes()
  while chunk <:= s.read(max: 4096):
    now out = out + chunk!
  out

fn show[proc, log](label: str, path: str, args: List<str>, env: List<str>) -> null | IoError:
  p <= proc.start(path, args: args, env: env)
  if p:
    | is IoError: print(label + \": \" + p.message)
    | else:
      out <= drain(p.stdout)
      err <= drain(p.stderr)
      print(label + \" out: \" + said(out!))
      print(label + \" err: \" + said(err!))
      code <= p.wait()
      print(label + f' code: ${code!}')
  null

fn report[log](label: str, c: int | IoError):
  if c:
    | is IoError: print(label + \": \" + c.message)
    | else: print(label + f': ${c}')
";

/// Arguments with spaces, quotes, a tab, unicode, the empty string, and
/// text a shell would expand, each reaching the child as one argument; no
/// `PATH` lookup in an empty environment (`sh`, `./sh`), and a missing
/// executable, each "not found" with its name; and a NUL in an argument,
/// the path or an environment entry, each refused with "I/O failed" before
/// anything starts. The empty path is "the path is empty" (S1-01).
#[test]
fn argv_and_nul_refusals_match_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, log]():
  quote = \"\\\"\"
  _ <= show(\"argv\", \"/bin/sh\", [\"-c\", \"printf '[%s]\\\\n' \\\"$0\\\" \\\"$@\\\"\", \"sp ace\", \"it's\", quote + \"dq\" + quote, \"\u{fc}n\u{ef}\u{1f600}\", \"\", \"$HOME\", \"*\", \"a\\tb\", \"'\"], [])
  _ <= show(\"relative\", \"sh\", [\"-c\", \"echo ran\"], [])
  _ <= show(\"dot\", \"./sh\", [\"-c\", \"echo ran\"], [])
  _ <= show(\"empty\", \"\", [], [])
  _ <= show(\"missing\", \"/no-such-lsc-node-proc-executable\", [], [])
  _ <= show(\"nul arg\", \"/bin/echo\", [\"a\\u{{0}}b\"], [])
  _ <= show(\"nul path\", \"/bin/echo\\u{{0}}x\", [], [])
  _ <= show(\"nul env\", \"/usr/bin/env\", [], [\"A=\\u{{0}}\"])
  _ <= show(\"no name\", \"/usr/bin/env\", [], [\"=x\"])
  _ <= show(\"no equals\", \"/usr/bin/env\", [], [\"NOEQUALS\"])
"
    );
    let native = same(&build("argv", &source));
    let out = text(&native.stdout);
    assert!(
        out.starts_with(
            "argv out: [sp ace]\n[it's]\n[\"dq\"]\n[\u{fc}n\u{ef}\u{1f600}]\n[]\n[$HOME]\n[*]\n[a\tb]\n[']\n\nargv err: \nargv code: 0\n"
        ),
        "{out}"
    );
    for line in [
        "relative: proc.start \"sh\": not found: the child's environment has no PATH; \
give an absolute path, or env: [\"PATH=/usr/bin:/bin\"]\n",
        "dot: proc.start \"./sh\": not found\n",
        "missing: proc.start \"/no-such-lsc-node-proc-executable\": not found\n",
    ] {
        assert!(out.contains(line), "{line}: {out}");
    }
    for label in ["nul arg", "nul path", "nul env", "no name", "no equals"] {
        assert!(out.contains(&format!("{label}: I/O failed\n")), "{label}: {out}");
    }
    assert!(out.contains("empty: the path is empty\n"), "empty: {out}");
}

/// The child's environment is exactly `env:`: empty by default, never the
/// parent's (which holds `SENTINEL`), and duplicates kept in order.
#[test]
fn child_environment_is_exactly_env_and_never_the_parents() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, log]():
  _ <= show(\"default\", \"/usr/bin/env\", [], [])
  _ <= show(\"explicit\", \"/usr/bin/env\", [], [\"A=1\", \"B= spaced \", \"A=2\", \"EMPTY=\"])
"
    );
    let native = same(&build("environment", &source));
    assert_eq!(
        text(&native.stdout),
        "default out: \ndefault err: \ndefault code: 0\n\
explicit out: A=1\nB= spaced \nA=2\nEMPTY=\n\nexplicit err: \nexplicit code: 0\n"
    );
}

/// Exit status and signals: an exit code, one over 255, and death by
/// SIGTERM, SIGKILL, SIGHUP and SIGUSR1 (128 plus the platform's number);
/// `kill()` and `kill(force: true)`; a `kill` and a second `wait` after the
/// child is reaped; `close`; and a detached child, whose `wait` and streams
/// are "I/O failed".
#[test]
fn exit_status_and_signals_match_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn stat[proc, log](label: str, script: str):
  p <= proc.start(\"/bin/sh\", args: [\"-c\", script])
  if p is Process:
    code <= p.wait()
    report(label, code)

fn main[proc, log]():
  <= stat(\"zero\", \"exit 0\")
  <= stat(\"seven\", \"exit 7\")
  <= stat(\"wrapped\", \"exit 300\")
  <= stat(\"term\", \"kill -TERM $$\")
  <= stat(\"kill\", \"kill -KILL $$\")
  <= stat(\"hup\", \"kill -HUP $$\")
  <= stat(\"usr1\", \"kill -USR1 $$\")
  sleeper <= proc.start(\"/bin/sleep\", args: [\"10\"])
  if sleeper is Process:
    now sleeper.kill()
    code <= sleeper.wait()
    report(\"killed\", code)
    now sleeper.kill(force: true)
    again <= sleeper.wait()
    report(\"again\", again)
  stopped <= proc.start(\"/bin/sh\", args: [\"-c\", \"kill -STOP $$; sleep 10\"])
  if stopped is Process:
    now stopped.kill(force: true)
    code <= stopped.wait()
    report(\"forced\", code)
  cat <= proc.start(\"/bin/cat\", args: [])
  if cat is Process:
    now cat.close()
    now cat.close()
    code <= cat.wait()
    report(\"closed\", code)
    wrote <= cat.stdin.write(\"late\".bytes())
    if wrote is IoError: print(\"write after close: \" + wrote.message)
  detached <= proc.start(\"/bin/echo\", args: [\"x\"], env: [], detach: true)
  if detached:
    | is IoError: print(\"detached: \" + detached.message)
    | else:
      wrote <= detached.stdin.write(\"x\".bytes())
      if wrote is IoError: print(\"detached write: \" + wrote.message)
      chunk <= detached.stdout.read(max: 16)
      if chunk is IoError: print(\"detached read: \" + chunk.message)
"
    );
    let native = same(&build("status", &source));
    let out = text(&native.stdout);
    let usr1 = if cfg!(target_os = "macos") { 128 + 30 } else { 128 + 10 };
    assert_eq!(
        out,
        format!(
            "zero: 0\nseven: 7\nwrapped: 44\nterm: 143\nkill: 137\nhup: 129\nusr1: {usr1}\n\
killed: 143\nagain: 143\nforced: 137\nclosed: 0\nwrite after close: I/O failed\n\
detached write: I/O failed\ndetached read: I/O failed\n"
        )
    );
}

/// Standard output and standard error are separate pipes; `stdin` only
/// writes and `stdout` only reads.
#[test]
fn stdout_and_stderr_pipes_match_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, log]():
  _ <= show(\"both\", \"/bin/sh\", [\"-c\", \"echo out; echo err >&2; echo out2; exit 3\"], [])
  p <= proc.start(\"/bin/cat\", args: [])
  if p is Process:
    back <= p.stdin.read(max: 4)
    if back is IoError: print(\"read stdin: \" + back.message)
    wrote <= p.stdout.write(\"x\".bytes())
    if wrote is IoError: print(\"write stdout: \" + wrote.message)
    _ <= p.stdin.write(\"echoed\".bytes())
    now p.stdin.close()
    out <= drain(p.stdout)
    if out is Bytes: print(\"cat: \" + said(out))
    code <= p.wait()
    report(\"cat code\", code)
"
    );
    let native = same(&build("pipes", &source));
    assert_eq!(
        text(&native.stdout),
        "both out: out\nout2\n\nboth err: err\n\nboth code: 3\n\
read stdin: I/O failed: bad file descriptor (EBADF)\nwrite stdout: I/O failed: bad file descriptor (EBADF)\n\
cat: echoed\ncat code: 0\n"
    );
}

/// `now p.stdin.closeWrite()` and `now p.stdout.closeWrite()` on a child's
/// pipes: a pipe has no write half to close, so each is the no-write-half
/// `ClosedError` (native: shutdown(2)'s ENOTSOCK; node: the one-way
/// pipe), and the pipe still works after it.
#[test]
fn close_write_on_a_childs_pipes_is_the_no_write_half_closed_error() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn shown(r: null | IoError) -> str:
  if r:
    | is null: \"null\"
    | is ClosedError: \"ClosedError: \" + r.message
    | else: \"IoError: \" + r.message

fn main[proc, log]():
  p <= proc.start(\"/bin/cat\", args: [])
  if p is Process:
    i = now p.stdin.closeWrite()
    print(\"stdin closeWrite: \" + shown(i))
    o = now p.stdout.closeWrite()
    print(\"stdout closeWrite: \" + shown(o))
    _ <= p.stdin.write(\"still\".bytes())
    now p.stdin.close()
    out <= drain(p.stdout)
    if out is Bytes: print(\"cat: \" + said(out))
    code <= p.wait()
    report(\"cat code\", code)
"
    );
    let native = same(&build("close-write-pipes", &source));
    assert_eq!(
        text(&native.stdout),
        "stdin closeWrite: ClosedError: the stream has no write half to close: it is no socket\n\
stdout closeWrite: ClosedError: the stream has no write half to close: it is no socket\n\
cat: still\ncat code: 0\n",
        "{}",
        text(&native.stderr)
    );
}

/// Four MiB from a child's standard output, read before `wait`, and one
/// MiB written to `cat` by a task while `main` reads it back: neither
/// deadlocks, and every byte arrives.
#[test]
fn a_large_stdout_does_not_deadlock() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn feed[proc](s: Stream, block: Bytes, times: int) -> null | IoError:
  let i = 0
  while i < times:
    <= s.write(block)!
    now i = i + 1
  now s.close()
  null

fn main[proc, task, log]():
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"head -c 4194304 /dev/zero\"])
  if p is Process:
    out <= drain(p.stdout)
    if out is Bytes: print(f'read: ${{out.length()}}')
    code <= p.wait()
    report(\"code\", code)
  let block = \"0123456789abcdef\".bytes()
  let i = 0
  while i < 12:
    now block = block + block
    now i = i + 1
  c <= proc.start(\"/bin/cat\", args: [])
  if c is Process:
    writer = task feed(c.stdin, block, 16)
    back <= drain(c.stdout)
    if back is Bytes: print(f'echoed: ${{back.length()}}')
    fed <= writer
    print(f'fed: ${{fed == null}}')
    code <= c.wait()
    report(\"cat code\", code)
"
    );
    let native = same(&build("large", &source));
    assert_eq!(text(&native.stdout), "read: 4194304\ncode: 0\nechoed: 1048576\nfed: true\ncat code: 0\n");
}

/// `proc.only(path)` holds exactly its text: another spelling of the same
/// file, another file, and a nested narrowing that disagrees are each
/// "permission denied"; the exact path starts. A bare name that the grant
/// holds is still not found with no `PATH`.
#[test]
fn proc_only_matches_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn go[proc, log](label: str, path: str):
  _ <= show(label, path, [\"hi\"], [])

fn nest[proc, log](label: str, path: str):
  <= go[proc.only(\"/bin/echo\"), log](label, path)

fn main[proc, log]():
  <= go[proc.only(\"/bin/echo\"), log](\"exact\", \"/bin/echo\")
  <= go[proc.only(\"/bin/echo\"), log](\"double slash\", \"/bin//echo\")
  <= go[proc.only(\"/bin/echo\"), log](\"trailing slash\", \"/bin/echo/\")
  <= go[proc.only(\"/bin/echo\"), log](\"dot dot\", \"/bin/../bin/echo\")
  <= go[proc.only(\"/bin/echo\"), log](\"other\", \"/bin/cat\")
  <= go[proc.only(\"/bin/echo\"), log](\"relative\", \"echo\")
  <= go[proc.only(\"echo\"), log](\"relative grant\", \"echo\")
  <= nest[proc.only(\"/bin/cat\"), log](\"nested echo\", \"/bin/echo\")
  <= nest[proc.only(\"/bin/cat\"), log](\"nested cat\", \"/bin/cat\")
  <= nest[proc.only(\"/bin/echo\"), log](\"nested same\", \"/bin/echo\")
"
    );
    let b = build("only", &source);
    let native = same(&b);
    assert_eq!(
        text(&native.stdout),
        "exact out: hi\n\nexact err: \nexact code: 0\n\
double slash: permission denied\ntrailing slash: permission denied\ndot dot: permission denied\n\
other: permission denied\nrelative: permission denied\n\
relative grant: proc.start \"echo\": not found: the child's environment has no PATH; \
give an absolute path, or env: [\"PATH=/usr/bin:/bin\"]\n\
nested echo: permission denied\nnested cat: permission denied\n\
nested same out: hi\n\nnested same err: \nnested same code: 0\n"
    );
}

/// A child sees no descriptor above 2 that the parent held. The parent is
/// started with descriptor 7 open (not close-on-exec). Before the child
/// starts, the program opens a TCP listener, a connected socket and its
/// accepted end, and a running `cat` with three pipes. The child is
/// `/bin/ls /dev/fd`, which lists every descriptor it has: 0 to 2, and those
/// that `ls` itself opens to walk the directory (3 and 4 on macOS, 3 on
/// Linux). On macOS both targets start children with
/// `POSIX_SPAWN_CLOEXEC_DEFAULT`. On Linux native marks every descriptor
/// from 3 up close-on-exec before the start (`close_range`, or a walk of
/// /proc/self/fd: runtime/processes.lsc), and node closes, before the
/// start, each inherited one that is not close-on-exec, such as those the
/// test runner passes. Elsewhere the two targets must agree.
#[test]
fn a_child_does_not_inherit_descriptors() {
    if !node_available() {
        return;
    }
    let port = free_port();
    let source = format!(
        "{HELPERS}
fn main[proc, net, listen, log]():
  l <= listen.tcp(Port({port}))
  if l is Listener:
    s <= net.connect(\"127.0.0.1\", Port({port}))
    c <= l.accept()
    cat <= proc.start(\"/bin/cat\", args: [])
    _ <= show(\"fds\", \"/bin/ls\", [\"/dev/fd\"], [])
    if cat is Process:
      now cat.close()
      code <= cat.wait()
      report(\"cat\", code)
    if s is Stream: now s.close()
    if c is Stream: now c.close()
    now l.close()
"
    );
    let b = build("fds", &source);
    let node = node();
    let native = same_via(&b, |p, is_node| {
        let mut c = Command::new("/bin/sh");
        c.arg("-c").arg("exec 7</dev/null; exec \"$0\" \"$@\"");
        if is_node {
            c.arg(&node);
        }
        c.arg(p);
        c
    });
    if cfg!(target_os = "macos") {
        assert_eq!(text(&native.stdout), "fds out: 0\n1\n2\n3\n4\n\nfds err: \nfds code: 0\ncat: 0\n");
    } else if cfg!(target_os = "linux") {
        assert_eq!(text(&native.stdout), "fds out: 0\n1\n2\n3\n\nfds err: \nfds code: 0\ncat: 0\n");
    }
}

/// The command `lsc caps --target node` prints runs a `proc` program
/// under node's permission model with native's output; without
/// `--allow-child-process`, the start is "I/O failed".
#[test]
fn lsc_caps_command_runs_proc_under_permission() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, log]():
  _ <= show(\"echo\", \"/bin/echo\", [\"hi\"], [])
"
    );
    let b = build("permission", &source);
    let src = b.node.with_file_name("permission.lsc");
    let caps = lsc(&["caps", "--target", "node", src.to_str().unwrap()]);
    assert!(caps.status.success(), "{}", text(&caps.stderr));
    assert!(text(&caps.stdout).contains("proc: runs on node\n"), "{}", text(&caps.stdout));
    assert!(
        text(&caps.stdout).contains(
            "node: node --permission --allow-fs-read=<real path of program.mjs> --allow-fs-read=/proc/self/fdinfo --allow-child-process <real path of program.mjs>\n"
        ),
        "{}",
        text(&caps.stdout)
    );
    assert!(
        text(&caps.stdout)
            .contains("node: --allow-child-process voids node's permission model for this program"),
        "{}",
        text(&caps.stdout)
    );
    let native = run(Command::new(&b.native));
    let real = b.node.canonicalize().unwrap();
    let mut cmd = Command::new(node());
    cmd.arg("--permission")
        .arg(format!("--allow-fs-read={}", real.display()))
        .arg("--allow-fs-read=/proc/self/fdinfo")
        .arg("--allow-child-process")
        .arg(&real);
    let out = run(cmd);
    // Node itself warns that the flag weakens its model (a recorded
    // deviation): standard error is that warning and nothing else.
    assert_eq!(text(&out.stdout), text(&native.stdout), "stderr: {}", text(&out.stderr));
    assert_eq!(out.status.code(), native.status.code());
    let warning = text(&out.stderr);
    assert!(warning.contains("SecurityWarning: The flag --allow-child-process"), "{warning}");
    assert!(!warning.contains("lsc:"), "{warning}");
    assert_eq!(text(&native.stdout), "echo out: hi\n\necho err: \necho code: 0\n");
    let mut cmd = Command::new(node());
    cmd.arg("--permission").arg(format!("--allow-fs-read={}", real.display())).arg(&real);
    let out = run(cmd);
    assert_eq!(text(&out.stdout), "echo: I/O failed\n", "stderr: {}", text(&out.stderr));
    assert!(out.status.success());
}

/// A preload that replaces `ChildProcess.prototype.spawn` before the
/// program loads, as a node release that renamed `envPairs` would. `body`
/// is the replacement's body; `real` is node's own `spawn`.
fn spawn_preload(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(format!("{name}.mjs"));
    std::fs::write(
        &path,
        format!(
            "import {{ ChildProcess }} from \"node:child_process\";\n\
const real = ChildProcess.prototype.spawn;\n\
ChildProcess.prototype.spawn = function spawn(options) {{\n{body}\n}};\n"
        ),
    )
    .unwrap();
    path
}

/// The child's environment fails closed. Node's host call passes libuv an
/// environment only when `envPairs` is an array; without one, the child
/// inherits the parent's. Each preload stands in for a node whose `spawn`
/// no longer reads `envPairs`:
/// 1. `dropped`: a `spawn` whose source never names `envPairs` (the load
///    check refuses it);
/// 2. `unread`: a `spawn` that names `envPairs` only in a comment and never
///    reads it (the probe refuses it).
///
/// Every start is then "I/O failed", plain and poisoned. The `dropped`
/// preload, run by a plain script that passes `envPairs`, shows the leak
/// that this refusal prevents. A third preload, `reads`, wraps `spawn` and
/// reads `envPairs`, and the program runs as without it.
#[test]
fn the_environment_fails_closed_if_spawn_stops_reading_env_pairs() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, log]():
  _ <= show(\"env\", \"/usr/bin/env\", [], [\"A=1\"])
"
    );
    let b = build("envpairs", &source);
    let dir = b.node.parent().unwrap().to_path_buf();
    let copy = "  const o = { __proto__: null, file: options.file, args: options.args, stdio: options.stdio, detached: options.detached };\n  return Reflect.apply(real, this, [o]);";
    let dropped = spawn_preload(&dir, "dropped", copy);
    let unread = spawn_preload(&dir, "unread", &format!("  // envPairs is not passed on.\n{copy}"));
    let reads = spawn_preload(
        &dir,
        "reads",
        "  const pairs = options.envPairs;\n  return Reflect.apply(real, this, [options]);",
    );
    let with_preload = |preload: &Path, script: &Path| {
        let mut c = Command::new(node());
        c.arg("--import").arg(preload).arg(script);
        run(c)
    };
    for preload in [&dropped, &unread] {
        for script in [&b.node, &b.poisoned] {
            let out = with_preload(preload, script);
            assert_eq!(
                text(&out.stdout),
                "env: I/O failed\n",
                "{} {}: stderr: {}",
                preload.display(),
                script.display(),
                text(&out.stderr)
            );
            assert!(out.status.success());
        }
    }
    for script in [&b.node, &b.poisoned] {
        let out = with_preload(&reads, script);
        assert_eq!(
            text(&out.stdout),
            "env out: A=1\n\nenv err: \nenv code: 0\n",
            "stderr: {}",
            text(&out.stderr)
        );
    }
    // What the refusal prevents: through the `dropped` preload, node's own
    // `spawn` gets no `envPairs`, and the child sees the parent's sentinel.
    let leak = dir.join("leak.mjs");
    std::fs::write(
        &leak,
        "import { ChildProcess } from \"node:child_process\";\n\
const c = new ChildProcess();\n\
c.spawn({ file: \"/usr/bin/env\", args: [\"/usr/bin/env\"], envPairs: [\"A=1\"], stdio: [\"ignore\", \"inherit\", \"inherit\"] });\n",
    )
    .unwrap();
    let out = with_preload(&dropped, &leak);
    assert!(text(&out.stdout).contains(&format!("{}={}", SENTINEL.0, SENTINEL.1)), "{}", text(&out.stdout));
}

/// `proc` at a library export stays a compile error.
#[test]
fn proc_at_a_library_export_is_a_compile_error() {
    let dir = fresh("export");
    let src = dir.join("lib.lsc");
    std::fs::write(
        &src,
        "pub fn run[proc](path: str) -> Process | IoError:\n  p <= proc.start(path, args: [])\n  p\n",
    )
    .unwrap();
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        src.to_str().unwrap(),
        "-o",
        dir.join("lib.mjs").to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("which takes the capability `proc`"), "{}", text(&out.stderr));
}

/// `confine:` reaches node as the
/// String carried/proc_grants.lsc's `grantsText` packs (the grants' bits
/// in decimal, then their paths), which jsgen-runtime-proc.js reads the
/// bits of. Node holds no OS rules, so a path grant with `best_effort:
/// true` starts the child with the language's checks alone, and one
/// without it fails the start as unsupported. Before the review's fix the
/// String reached node through `Number()`, as NaN, which dropped
/// `best_effort` and refused both.
#[test]
fn a_path_grant_with_best_effort_starts_the_child_on_node() {
    if !node_available() {
        return;
    }
    let dir = fresh("confine-path");
    let src = dir.join("confine.lsc");
    std::fs::write(
        &src,
        format!(
            "{HELPERS}
fn main[proc, log]() -> null | IoError:
  for best in [true, false]:
    grants = proc.grantsOf([\"fs.under=/tmp\", \"log\"], best_effort: best)!
    p <= proc.start(\"/bin/echo\", args: [\"ran\"], env: [], confine: grants)
    if p:
      | is IoError: print(f'${{best}}: ' + p.message)
      | else:
        out <= drain(p.stdout)
        code <= p.wait()
        print(f'${{best}}: ' + said(out!).trim() + f' ${{code!}}')
  null
"
        ),
    )
    .unwrap();
    let script = dir.join("confine.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        script.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let out = run(node_cmd(&script));
    let said = text(&out.stdout);
    assert!(said.starts_with("true: ran 0\n"), "best_effort starts the child: {said} {}", text(&out.stderr));
    assert!(
        said.contains("false: ") && said.contains("built for Linux only so far"),
        "without best_effort the start fails as unsupported: {said} {}",
        text(&out.stderr)
    );
}
