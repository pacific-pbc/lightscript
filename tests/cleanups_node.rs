//! L3.5: registered cleanups on `--target node` (the errors lane's
//! cleanups design, "Node"): `fs.removeOnExit(path)`, `p.stopOnExit()`
//! and `now c.cancel()`. The list runs at a normal end and at the runtime's
//! own abort, never after a signal from outside. Each program runs on node,
//! plain and under `tests/golden_node.rs`'s poisoned prelude, and each run
//! is bounded in time. Node's gaps: SIGHUP, SIGINT and SIGTERM end the
//! program without its cleanups, and a stop sends SIGTERM only, with no
//! SIGKILL after it.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/socket_link.rs"]
mod socket_link;

use socket_link::lsc_literal;
use std::io::{BufRead, BufReader};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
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

/// A fresh directory short enough for a Unix socket's path (`s.sock`), as
/// its real path (`fs.under` compares real paths): in the system's
/// temporary folder where that fits, else under /tmp
/// (tests/support/socket_link.rs; a macOS CI host refuses /tmp). It is never
/// reused, and the test removes it at its end.
fn fresh(name: &str) -> PathBuf {
    let temp = std::env::temp_dir().canonicalize().unwrap_or_else(|_| PathBuf::from("/tmp"));
    let dir = socket_link::socket_link(&temp, &format!("lsc-cl-{name}-{}", unique()), "s.sock");
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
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

/// The poisoned copy of `script`, as `tests/golden_node.rs` writes it: the
/// prelude, then `NET_UNPOISON` for a program granted `net` or `listen`,
/// then `PROC_GATES` for one granted `proc`.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let grants = |name: &str| js.lines().any(|l| l.starts_with("$grantRoots([") && l.contains(name));
    let unpoison =
        if grants("\"listen\"") || grants("\"net\"") { golden_const("NET_UNPOISON") } else { String::new() };
    let gates = if grants("\"proc\"") { golden_const("PROC_GATES") } else { String::new() };
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    let prelude = golden_const("POISON_PRELUDE");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{unpoison}\n{gates}\n{after}")).unwrap();
    out
}

/// Text as node's runtime writes it in an error line on stderr: a newline
/// as `\n`, a tab as `\t` and any other character below U+0020, or
/// U+007F, as `\x` and two lowercase hex digits
/// (compiler/lsc2/carried/jsgen-runtime-host.js, `$mainErrorText`). A
/// path from the system's temporary folder may hold one.
fn error_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 32 || c == '\u{7f}' => out.push_str(&format!("\\x{:02x}", u32::from(c))),
            _ => out.push(c),
        }
    }
    out
}

/// Build source for node under CARGO_TARGET_TMPDIR/cleanups_node/<dir's
/// basename>, returning the plain script and its poisoned copy.
fn build(dir: &Path, name: &str, source: &str) -> [PathBuf; 2] {
    // The program and its builds go under this test binary's temporary
    // directory, not in `dir`: node refuses to load a module whose path
    // holds a backslash (ERR_INVALID_MODULE_SPECIFIER), which the system's
    // temporary folder may.
    let built = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("cleanups_node")
        .join(dir.file_name().expect("a test folder's name"));
    std::fs::create_dir_all(&built).unwrap();
    let src = built.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let node = built.join(format!("{name}.mjs"));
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
    [node, poisoned]
}

/// `node script`, with standard output and error piped.
fn start(script: &Path) -> Child {
    Command::new("node")
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// The status of `child`, which must end within 30 seconds; it is killed
/// first if it does not.
fn finish(child: &mut Child) -> ExitStatus {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if start.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            panic!("node took longer than 30 seconds");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `node script` to its end, bounded as `finish` bounds it.
fn run(script: &Path) -> (ExitStatus, String, String) {
    let mut child = start(script);
    let status = finish(&mut child);
    let out = child.wait_with_output().unwrap();
    (status, text(&out.stdout), text(&out.stderr))
}

/// The first line of `child`'s standard output: `pid <n>`, the child it
/// started, written once every cleanup is registered.
fn ready_pid(child: &mut Child) -> String {
    let stdout = child.stdout.take().unwrap();
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    line.trim().strip_prefix("pid ").unwrap_or_else(|| panic!("not a pid line: {line:?}")).to_string()
}

fn signal(pid: &str, name: &str) {
    let ok = Command::new("/bin/kill").args([&format!("-{name}"), pid]).status().unwrap().success();
    assert!(ok, "kill -{name} {pid}");
}

/// Whether process `pid` runs: it exists and is not a zombie.
fn alive(pid: &str) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => !stat.rsplit_once(')').is_some_and(|(_, rest)| rest.trim_start().starts_with('Z')),
        Err(_) if Path::new("/proc/self/stat").exists() => false,
        Err(_) => Command::new("/bin/kill").args(["-0", pid]).output().is_ok_and(|o| o.status.success()),
    }
}

/// Whether process `pid` has stopped running, waiting up to 10 seconds.
fn stops(pid: &str) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if !alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// A program that listens on `dir/s.sock`, writes `dir/pid.txt`, starts
/// `/bin/sleep 30` and registers all three, prints the child's pid, then
/// runs `rest`.
fn lifecycle(dir: &Path, rest: &str) -> String {
    let dl = lsc_literal(&dir.display().to_string());
    format!(
        "fn main[fs, listen, proc, clock, log]() -> null | IoError:
  made <= listen.unix(\"{dl}/s.sock\")
  l = made!
  sock = fs.removeOnExit(\"{dl}/s.sock\")!
  await fs.writeText(\"{dl}/pid.txt\", \"x\\n\")!
  file = fs.removeOnExit(\"{dl}/pid.txt\")!
  p <= proc.start(\"/bin/sleep\", args: [\"30\"])
  child = p!
  stop = child.stopOnExit()
  _ <= log.out(f'pid ${{child.pid}}')
{rest}  null
"
    )
}

/// When `main` returns, the list runs from node's `exit` event: the socket
/// and the file are gone, and the child is stopped. The status stays 0.
#[test]
fn main_returning_removes_the_paths_and_stops_the_child() {
    if !node_available() {
        return;
    }
    let dir = fresh("return");
    for script in build(&dir, "ret", &lifecycle(&dir, "")) {
        let (status, stdout, stderr) = run(&script);
        assert_eq!(status.code(), Some(0), "{stdout}{stderr}");
        assert_eq!(stderr, "");
        let pid = stdout.trim().strip_prefix("pid ").unwrap_or_else(|| panic!("{stdout:?}")).to_string();
        assert!(!dir.join("s.sock").exists(), "{}: the socket is still there", script.display());
        assert!(!dir.join("pid.txt").exists(), "{}: the file is still there", script.display());
        assert!(stops(&pid), "{}: child {pid} still runs", script.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Node's gap: SIGTERM, SIGINT and SIGHUP end a node program at once, as
/// they did before cleanups, even one busy in a loop, and its cleanups do
/// not run. Node runs a signal's listener only between turns of its event
/// loop, so a listener that ran the list would keep a busy program from
/// ending at all.
#[test]
fn a_signal_ends_a_busy_node_program_at_once_without_its_cleanups() {
    if !node_available() {
        return;
    }
    let dir = fresh("term");
    let busy = "  let i = 0\n  while i >= 0:\n    now i = i.add(1, wrap)\n";
    let scripts = build(&dir, "term", &lifecycle(&dir, busy));
    for (script, name, number) in [
        (&scripts[0], "TERM", 15),
        (&scripts[1], "TERM", 15),
        (&scripts[0], "INT", 2),
        (&scripts[0], "HUP", 1),
    ] {
        let mut node = start(script);
        let pid = ready_pid(&mut node);
        signal(&node.id().to_string(), name);
        let status = finish(&mut node);
        let alive_after = alive(&pid);
        signal(&pid, "KILL");
        assert_eq!(status.signal(), Some(number), "{} SIG{name}: {status:?}", script.display());
        assert!(dir.join("s.sock").exists(), "{} SIG{name}: the socket went", script.display());
        assert!(dir.join("pid.txt").exists(), "{} SIG{name}: the file went", script.display());
        assert!(alive_after, "{} SIG{name}: child {pid} was stopped", script.display());
        std::fs::remove_file(dir.join("s.sock")).unwrap();
        std::fs::remove_file(dir.join("pid.txt")).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// SIGKILL from outside runs nothing: the paths stay, and the child runs on
/// (this test stops it).
#[test]
fn sigkill_from_outside_leaves_the_paths() {
    if !node_available() {
        return;
    }
    let dir = fresh("kill");
    let [script, _] = build(&dir, "kill", &lifecycle(&dir, "  await clock.sleepMs(30000)\n"));
    let mut node = start(&script);
    let pid = ready_pid(&mut node);
    signal(&node.id().to_string(), "KILL");
    let status = finish(&mut node);
    let alive_after = alive(&pid);
    signal(&pid, "KILL");
    assert_eq!(status.signal(), Some(9), "{status:?}");
    assert!(dir.join("s.sock").exists(), "the socket went");
    assert!(dir.join("pid.txt").exists(), "the file went");
    assert!(alive_after, "child {pid} was stopped");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `now c.cancel()` takes a registration back, and a second cancel does
/// nothing: the cancelled file stays and its child runs on, while the
/// others still run.
#[test]
fn a_cancelled_cleanup_never_runs() {
    if !node_available() {
        return;
    }
    let dir = fresh("cancel");
    let d = dir.display();
    let dl = lsc_literal(&d.to_string());
    let source = format!(
        "fn main[fs, proc, log]() -> null | IoError:
  await fs.writeText(\"{dl}/keep\", \"x\\n\")!
  await fs.writeText(\"{dl}/drop\", \"x\\n\")!
  keep = fs.removeOnExit(\"{dl}/keep\")!
  drop = fs.removeOnExit(\"{dl}/drop\")!
  p <= proc.start(\"/bin/sleep\", args: [\"30\"])
  child = p!
  stop = child.stopOnExit()
  now keep.cancel()
  now keep.cancel()
  now stop.cancel()
  _ <= log.out(f'pid ${{child.pid}}')
  null
"
    );
    for script in build(&dir, "cancel", &source) {
        let (status, stdout, stderr) = run(&script);
        let pid =
            stdout.trim().strip_prefix("pid ").unwrap_or_else(|| panic!("{stdout:?} {stderr}")).to_string();
        let alive_after = alive(&pid);
        signal(&pid, "KILL");
        assert_eq!(status.code(), Some(0), "{stdout}{stderr}");
        assert!(dir.join("keep").exists(), "{}: the cancelled file went", script.display());
        assert!(!dir.join("drop").exists(), "{}: the other file stayed", script.display());
        assert!(alive_after, "{}: the cancelled stop ran", script.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Registration does no I/O, and refuses as `fs.remove` does: an empty
/// path and one with a NUL, and under `fs.under(dir)` a path whose text
/// lies outside `dir` (`..` included), with the sandbox `IoError`. A path
/// inside, which need not exist, is taken, and its absence at exit is no
/// failure.
#[test]
fn registration_refuses_as_fs_remove_does() {
    if !node_available() {
        return;
    }
    let dir = fresh("narrow");
    // `fs.remove` resolves the parent, which must exist for its refusal to
    // be the narrowing's, as the text's is.
    std::fs::create_dir(dir.join("sub")).unwrap();
    let d = dir.display();
    let dl = lsc_literal(&d.to_string());
    let source = format!(
        "fn kindOf(e: IoError) -> str:
  if e:
    | is NotFoundError: \"notFound\"
    | is SandboxError: \"sandbox\"
    | else: \"other\"

fn show[log](label: str, r: Cleanup | IoError):
  if r:
    | is IoError: _ <= log.out(f'${{label}}: ${{r.message}} (${{kindOf(r)}}) ${{r.path ?: \"-\"}}')
    | else: _ <= log.out(f'${{label}}: registered')

fn removed[log](label: str, r: null | IoError):
  if r is IoError: _ <= log.out(f'${{label}}: ${{r.message}} (${{kindOf(r)}}) ${{r.path ?: \"-\"}}')

fn both[fs.write, log](label: str, path: str):
  await show(label, fs.removeOnExit(path))
  r <= fs.remove(path)
  await removed(label, r)

fn main[fs, log]():
  nul = \"{dl}/a\\u{{0}}b\"
  <= both(\"empty\", \"\")
  <= both(\"nul\", nul)
  <= both[fs.under(\"{dl}\"), log](\"under empty\", \"\")
  <= both[fs.under(\"{dl}\"), log](\"under nul\", nul)
  <= both[fs.under(\"{dl}\"), log](\"outside\", \"/tmp\")
  <= both[fs.under(\"{dl}\"), log](\"dot dot\", \"{dl}/sub/../../x\")
  <= both[fs.under(\"{dl}/sub\"), log](\"sibling\", \"{dl}/subway\")
  <= both[fs.under(\"{dl}\"), log](\"inside\", \"{dl}/sub/../missing\")
"
    );
    let want = format!(
        "empty: the path is empty (notFound) \nempty: the path is empty (notFound) \n\
nul: I/O failed (other) {d}/a\u{0}b\nnul: I/O failed (other) {d}/a\u{0}b\n\
under empty: the path is empty (notFound) \nunder empty: the path is empty (notFound) \n\
under nul: permission denied (sandbox) {d}/a\u{0}b\nunder nul: permission denied (sandbox) {d}/a\u{0}b\n\
outside: permission denied (sandbox) /tmp\noutside: permission denied (sandbox) /tmp\n\
dot dot: permission denied (sandbox) {d}/sub/../../x\ndot dot: permission denied (sandbox) {d}/sub/../../x\n\
sibling: permission denied (sandbox) {d}/subway\nsibling: permission denied (sandbox) {d}/subway\n\
inside: registered\ninside: not found (notFound) {d}/sub/../missing\n"
    );
    for script in build(&dir, "narrow", &source) {
        let (status, stdout, stderr) = run(&script);
        assert_eq!(stdout, want, "{}: {stderr}", script.display());
        assert_eq!((status.code(), stderr.as_str()), (Some(0), ""), "{}", script.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A removal that fails at a normal end writes one line on standard error,
/// newest registration first, and a 0 status becomes 1; a nonzero status
/// stays. A directory is never removed. A Unix listener opened after the
/// registrations puts its own `exit` listener after the list's, which
/// ends the process (jsgen-runtime-net.js, `$listenExitHook`): the status
/// is still 1.
#[test]
fn a_failed_removal_writes_its_line_and_makes_the_status_1() {
    if !node_available() {
        return;
    }
    let dir = fresh("fail");
    let d = dir.display();
    let dl = lsc_literal(&d.to_string());
    let source = |listens: bool, end: &str, ret: &str| {
        let (caps, listen) = if listens {
            ("fs, listen", format!("  made <= listen.unix(\"{dl}/s.sock\")\n  l = made!\n"))
        } else {
            ("fs", String::new())
        };
        format!(
            "fn main[{caps}]() -> {ret}:
  a = fs.removeOnExit(\"{dl}/a\")
  b = fs.removeOnExit(\"{dl}/b\")
  if a is IoError: return a
  if b is IoError: return b
{listen}  await fs.makeDir(\"{dl}/a\", mode: 0o755)!
  await fs.makeDir(\"{dl}/b\", mode: 0o755)!
  {end}
"
        )
    };
    let shown = error_text(&d.to_string());
    let lines = format!(
        "lsc: cleanup failed: remove {shown}/b: is a directory\nlsc: cleanup failed: remove {shown}/a: is a directory\n"
    );
    for (name, listens, end, ret, code) in [
        ("zero", false, "null", "null | IoError", 1),
        ("three", false, "3", "int in 0..255 | IoError", 3),
        ("listening", true, "null", "null | IoError", 1),
    ] {
        for script in build(&dir, name, &source(listens, end, ret)) {
            let (status, stdout, stderr) = run(&script);
            assert_eq!(stderr, lines, "{}: {stdout}", script.display());
            assert_eq!(status.code(), Some(code), "{}", script.display());
            assert!(dir.join("a").is_dir() && dir.join("b").is_dir());
            assert!(!dir.join("s.sock").exists(), "{}: the socket is still there", script.display());
            std::fs::remove_dir(dir.join("a")).unwrap();
            std::fs::remove_dir(dir.join("b")).unwrap();
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The node runtime's own abort, a deadlock here: its line, then the list,
/// then SIGKILL.
#[test]
fn an_abort_runs_the_list_before_its_sigkill() {
    if !node_available() {
        return;
    }
    let dir = fresh("abort");
    let d = dir.display();
    let dl = lsc_literal(&d.to_string());
    let source = format!(
        "fn main[fs, proc, log]() -> null | IoError:
  await fs.writeText(\"{dl}/f\", \"x\\n\")!
  file = fs.removeOnExit(\"{dl}/f\")!
  p <= proc.start(\"/bin/sleep\", args: [\"30\"])
  child = p!
  stop = child.stopOnExit()
  _ <= log.out(f'pid ${{child.pid}}')
  ch = Channel<int>(capacity: 1)
  v <= ch.receive()
  _ <= log.out(f'got ${{v ?: 0}}')
  null
"
    );
    for script in build(&dir, "abort", &source) {
        std::fs::write(dir.join("f"), "x\n").unwrap();
        let (status, stdout, stderr) = run(&script);
        let pid =
            stdout.trim().strip_prefix("pid ").unwrap_or_else(|| panic!("{stdout:?} {stderr}")).to_string();
        assert_eq!(status.signal(), Some(9), "{}: {status:?} {stderr}", script.display());
        assert_eq!(stderr, "deadlock: every task is waiting\n", "{}", script.display());
        assert!(!dir.join("f").exists(), "{}: the file is still there", script.display());
        assert!(stops(&pid), "{}: child {pid} still runs", script.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
