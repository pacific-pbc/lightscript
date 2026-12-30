//! `proc.output(path, args:, env:, inherit:, unset:, cwd:, input:,
//! timeout_ms:, max_bytes:)`, one call that runs a program and gives its
//! status, standard output and standard error (docs/m8-processes-sockets.md,
//! "Running a program for its output"; friction log Stdlib item 2). The
//! hidden module `compiler/lsc/carried/proc_output.lsc` implements it for both targets.
//!
//! Each program runs natively, on node, and on node under
//! `tests/golden_node.rs`'s poisoned prelude plus its `PROC_GATES`, as
//! tests/proc_env.rs does; standard output, standard error and the exit
//! status must match byte for byte. Every run starts with an empty
//! environment plus the variables that the test sets.

#[path = "support/ci.rs"]
mod ci;
mod cpu_limit;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

use ci::node_available;
use std::io::Read;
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
/// directory. It is never reused, so no test removes anything.
fn fresh(name: &str) -> PathBuf {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("proc_output").join(format!("{name}-{}", unique()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// A raw string constant from `tests/golden_node.rs`, so that this test
/// poisons exactly the same built-ins.
fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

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
    // The hidden module checks with no warning: each would point into this
    // program's file.
    assert!(!text(&out.stderr).contains("warning"), "{name}: native build warns: {}", text(&out.stderr));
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
    assert!(!text(&out.stderr).contains("warning"), "{name}: node build warns: {}", text(&out.stderr));
    let poisoned = poisoned(&node);
    Built { native, node, poisoned }
}

/// Builds a program of several files, `main.lsc` first, natively, on node
/// and on node poisoned, as `build` does.
fn build_dir(name: &str, files: &[(&str, &str)]) -> Built {
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join("src");
    for (file, text) in files {
        let path = src.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    let native = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: native build warns: {}", text(&out.stderr));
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
    assert!(!text(&out.stderr).contains("warning"), "{name}: node build warns: {}", text(&out.stderr));
    let poisoned = poisoned(&node);
    Built { native, node, poisoned }
}

/// Runs `cmd` with an empty environment plus `vars`, and fails after 30
/// seconds of a quiet box's time (`run_timed`).
fn run(cmd: Command, vars: &[(&str, &str)]) -> Output {
    run_timed(cmd, vars).0
}

/// `run`, and the time the run took on a quiet box's clock: tests/cpu_limit/'s
/// `Backstop`, which counts a second as the share of a core that each
/// runnable thread gets. Node's start and its JavaScript are work for a
/// core, which a loaded box makes slow by the clock: at load 100-180 on
/// a build host (Nov 3) runs that take 1 s took 5 to 10 s.
fn run_timed(mut cmd: Command, vars: &[(&str, &str)]) -> (Output, Duration) {
    cmd.env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (name, value) in vars {
        cmd.env(name, value);
    }
    let mut child = cmd.spawn().unwrap();
    let drain = |mut pipe: Box<dyn std::io::Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            pipe.read_to_end(&mut bytes).ok();
            bytes
        })
    };
    let stdout = drain(Box::new(child.stdout.take().unwrap()));
    let stderr = drain(Box::new(child.stderr.take().unwrap()));
    let mut clock = cpu_limit::Backstop::reading_every(Duration::from_secs(30), Duration::from_millis(10));
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if clock.passed() {
            child.kill().ok();
            child.wait().ok();
            panic!("{}", clock.report());
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    clock.passed();
    (Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }, clock.counted())
}

fn assert_same(label: &str, out: &Output, native: &Output) {
    assert_eq!(
        text(&out.stdout),
        text(&native.stdout),
        "{label}: standard output (stderr: {})",
        text(&out.stderr)
    );
    assert_eq!(out.stderr, native.stderr, "{label}: standard error bytes");
    assert_eq!(out.status.code(), native.status.code(), "{label}: exit status");
    assert_eq!(out.status.signal(), native.status.signal(), "{label}: signal");
}

/// Runs `b` natively, on node and on node poisoned, each with `vars`; every
/// run must match native's, and each must end within `limit` of a quiet
/// box's time (`run_timed`). A program that checks that a call ends at its
/// deadline times the call itself, which leaves out the process's start.
/// Returns native's output.
fn same(b: &Built, vars: &[(&str, &str)], limit: Duration) -> Output {
    let timed = |cmd: Command, label: &str| {
        let start = Instant::now();
        let (out, took) = run_timed(cmd, vars);
        assert!(
            took < limit,
            "{label}: took {took:?} of a quiet box's time ({:?} by the clock), over {limit:?} (stdout: {})",
            start.elapsed(),
            text(&out.stdout)
        );
        out
    };
    let native = timed(Command::new(&b.native), "native");
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let mut cmd = Command::new(node());
        cmd.arg(script);
        let out = timed(cmd, label);
        assert_same(label, &out, &native);
    }
    native
}

const HELPERS: &str = concat!(
    "fn said(b: Bytes) -> str:
  t = b.text()
  if t:
    | is Utf8Error: \"bad\"
    | else: t

fn show[log](label: str, out: ProcessOutput | IoError):
  if out:
    | is IoError: log(label + \": \" + out.message)
    | else:
      log(label + f' status: ${out.status}')
      log(label + \" out: \" + said(out.stdout))
      log(label + \" err: \" + said(out.stderr))
",
    kind_of!()
);

/// The status, standard output and standard error of one call; `input:`
/// as standard input; `cwd:`; `env:` as the whole environment, and
/// `inherit:` with `env`; a missing program is the error `proc.start`
/// gives.
#[test]
fn gives_status_output_and_error() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, env, log]():
  a <= proc.output(\"/bin/sh\", args: [\"-c\", \"echo hi; echo oops >&2; exit 3\"], timeout_ms: 10000)
  show(\"sh\", a)
  b <= proc.output(\"/bin/cat\", args: [], input: \"fed in\".bytes(), timeout_ms: 10000)
  show(\"cat\", b)
  c <= proc.output(\"/bin/pwd\", args: [], cwd: \"/\", timeout_ms: 10000)
  show(\"pwd\", c)
  d <= proc.output(\"/bin/sh\", args: [\"-c\", \"echo home=$HOME probe=$LSC_PROBE\"], env: [\"LSC_PROBE=given\"], timeout_ms: 10000)
  show(\"env\", d)
  e <= proc.output(\"/bin/sh\", args: [\"-c\", \"echo probe=$LSC_PROBE\"], inherit: true, timeout_ms: 10000)
  show(\"inherit\", e)
  f <= proc.output(\"/no/such/program\", args: [], timeout_ms: 10000)
  show(\"missing\", f)
  g <= proc.output(\"/bin/cat\", args: [], timeout_ms: 10000)
  show(\"no input\", g)
  h <= proc.output(\"/bin/sh\", args: [\"-c\", \"echo probe=$LSC_PROBE\"], inherit: true, unset: [\"LSC_PROBE\"], timeout_ms: 10000)
  show(\"unset\", h)
  i <= proc.output(\"/bin/sh\", args: [\"-c\", \"echo probe=$LSC_PROBE\"], inherit: true, unset: [\"LSC_PROBE\"], cwd: \"/\", timeout_ms: 10000)
  show(\"unset cwd\", i)
  j <= proc.output(\"/bin/echo\", args: [], unset: [\"A=B\"], timeout_ms: 10000)
  show(\"bad unset\", j)
  k <= proc.output(\"/bin/echo\", args: [], unset: [\"A=B\"], cwd: \"/\", timeout_ms: 10000)
  show(\"bad unset cwd\", k)
  l <= proc.start(\"/bin/echo\", args: [], unset: [\"A=B\"])
  if l is IoError: log(\"start bad unset: \" + l.message)
"
    );
    let native = same(
        &build("basic", &source),
        &[("LSC_PROBE", "parent"), ("HOME", "/home/x")],
        Duration::from_secs(20),
    );
    assert_eq!(
        text(&native.stdout),
        "sh status: 3\nsh out: hi\n\nsh err: oops\n\n\
cat status: 0\ncat out: fed in\ncat err: \n\
pwd status: 0\npwd out: /\n\npwd err: \n\
env status: 0\nenv out: home= probe=given\n\nenv err: \n\
inherit status: 0\ninherit out: probe=parent\n\ninherit err: \n\
missing: proc.start \"/no/such/program\": not found\n\
no input status: 0\nno input out: \nno input err: \n\
unset status: 0\nunset out: probe=\n\nunset err: \n\
unset cwd status: 0\nunset cwd out: probe=\n\nunset cwd err: \n\
bad unset: unset: \"A=B\" is not a variable name\n\
bad unset cwd: unset: \"A=B\" is not a variable name\n\
start bad unset: unset: \"A=B\" is not a variable name\n"
    );
}

/// S1-11's label rules, as `proc.start`'s: the labels come in any order,
/// and their values run in the order written, whatever their slots; an
/// `inherit:` list passes only the names listed, then `env:`'s entries, and
/// is kept apart from `unset:`. Each failure the call makes has its kind
/// (S1-01): `timedOut`, `tooLarge`, and `invalid` for a deadline or cap
/// below 1 that is not a literal.
#[test]
fn labels_come_in_any_order_and_run_as_written() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn note[log](label: str, value: int) -> int:
  log(\"ran \" + label)
  value

fn words[log](label: str, out: List<str>) -> List<str>:
  log(\"ran \" + label)
  out

fn failed[log](label: str, out: ProcessOutput | IoError):
  if out is IoError: log(label + \": \" + kindOf(out) + \" \" + out.message)

fn main[proc, env, log]():
  a <= proc.output(\"/bin/sh\", timeout_ms: note(\"timeout_ms\", 10000), env: words(\"env\", [\"LANG=C\"]), args: words(\"args\", [\"-c\", \"echo $LANG\"]))
  show(\"any order\", a)
  b <= proc.output(\"/bin/sh\", inherit: [\"HOME\", \"LSC_UNSET_PROBE\"], args: [\"-c\", \"echo home=$HOME probe=$LSC_PROBE lang=$LANG\"], env: [\"LANG=C\"], timeout_ms: 10000)
  show(\"allowlist\", b)
  names = [\"LSC_PROBE\"]
  c <= proc.output(\"/bin/sh\", cwd: \"/\", inherit: names, timeout_ms: 10000, args: [\"-c\", \"echo probe=$LSC_PROBE home=$HOME; pwd\"])
  show(\"allowlist cwd\", c)
  d <= proc.output(\"/bin/echo\", args: [], inherit: [\"A=B\".slice(0, 3) ?: \"\"], timeout_ms: 10000)
  failed(\"bad name\", d)
  e <= proc.output(\"/bin/sleep\", args: [\"5\"], timeout_ms: 200)
  failed(\"late\", e)
  f <= proc.output(\"/bin/sh\", max_bytes: 10, args: [\"-c\", \"echo 0123456789abcdef\"], timeout_ms: 10000)
  failed(\"big\", f)
  zero = note(\"zero\", 0)
  g <= proc.output(\"/bin/echo\", args: [], timeout_ms: zero)
  failed(\"zero\", g)
"
    );
    let native = same(
        &build("order", &source),
        &[("LSC_PROBE", "parent"), ("HOME", "/home/x"), ("LANG", "en_US.UTF-8")],
        Duration::from_secs(20),
    );
    assert_eq!(
        text(&native.stdout),
        "ran timeout_ms\nran env\nran args\n\
any order status: 0\nany order out: C\n\nany order err: \n\
allowlist status: 0\nallowlist out: home=/home/x probe= lang=C\n\nallowlist err: \n\
allowlist cwd status: 0\nallowlist cwd out: probe=parent home=\n/\n\nallowlist cwd err: \n\
bad name: invalid inherit: \"A=B\" is not a variable name\n\
late: timedOut timed out\n\
big: tooLarge output too large\n\
ran zero\n\
zero: invalid timeout_ms must be at least 1\n"
    );
}

/// Standard output and standard error are read at once: a child that
/// writes far more than a pipe holds to standard error before it writes
/// standard output, and a megabyte through `cat`, which writes as it reads,
/// both finish well before their deadline.
#[test]
fn reads_both_streams_at_once() {
    if !node_available() {
        return;
    }
    let source = "fn main[proc, log]():
  a <= proc.output(\"/bin/sh\", args: [\"-c\", \"head -c 1000000 /dev/zero >&2; echo done\"], timeout_ms: 20000)
  if a is ProcessOutput:
    log(f'chatty: ${a.status} ${a.stdout.length()} ${a.stderr.length()}')
  else:
    log(\"chatty: \" + a.message)
  mut big = Bytes.withCapacity(1048576)
  while big.length() < 1048576:
    now big.push(120)
  b <= proc.output(\"/bin/cat\", args: [], input: big, timeout_ms: 20000)
  if b is ProcessOutput:
    log(f'echoed: ${b.status} ${b.stdout.length()} ${b.stdout == big}')
  else:
    log(\"echoed: \" + b.message)
";
    let native = same(&build("both", source), &[], Duration::from_secs(15));
    assert_eq!(text(&native.stdout), "chatty: 0 5 1000000\nechoed: 0 1048576 true\n");
}

/// `timeout_ms:` bounds the whole call, not each read: a child that writes
/// a line every 50 ms never lets one read wait long, and still times out.
/// A child that closes both pipes and keeps running times out too, at the
/// deadline. The program times each call, which must end within 3 s: the
/// child with closed pipes sleeps 30 s. Each timed-out child is killed:
/// the one that would touch a file after a second never does.
#[test]
fn the_deadline_covers_the_whole_call() {
    if !node_available() {
        return;
    }
    let dir = fresh("deadline");
    let marker = dir.join("marker");
    let source = format!(
        "fn inTime[clock](t0: int) -> bool:
  clock.monoNs().sub(t0, saturate) < 3000000000

fn main[proc, log, clock]():
  t0 = clock.monoNs()
  a <= proc.output(\"/bin/sh\", args: [\"-c\", \"while true; do echo tick; sleep 0.05; done\"], timeout_ms: 400)
  if a is IoError: log(f'trickle: ${{a.message}}, within 3 s: ${{inTime(t0)}}')
  t1 = clock.monoNs()
  b <= proc.output(\"/bin/sh\", args: [\"-c\", \"exec >&- 2>&-; sleep 30\"], timeout_ms: 400)
  if b is IoError: log(f'closed: ${{b.message}}, within 3 s: ${{inTime(t1)}}')
  t2 = clock.monoNs()
  c <= proc.output(\"/bin/sh\", args: [\"-c\", \"sleep 1; touch {}\"], timeout_ms: 200)
  if c is IoError: log(f'killed: ${{c.message}}, within 3 s: ${{inTime(t2)}}')
",
        marker.display()
    );
    let native = same(&build("deadline", &source), &[], Duration::from_secs(5));
    assert_eq!(
        text(&native.stdout),
        "trickle: timed out, within 3 s: true\nclosed: timed out, within 3 s: true\n\
         killed: timed out, within 3 s: true\n"
    );
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!marker.exists(), "a timed-out child kept running");
}

/// More than `max_bytes` from either stream is `IoError(\"output too
/// large\")`, and the child is killed: `yes` would write forever.
#[test]
fn max_bytes_caps_each_stream() {
    if !node_available() {
        return;
    }
    let source = "fn main[proc, log]():
  a <= proc.output(\"/usr/bin/yes\", args: [], timeout_ms: 10000, max_bytes: 4096)
  if a is IoError: log(\"stdout: \" + a.message)
  b <= proc.output(\"/bin/sh\", args: [\"-c\", \"yes >&2\"], timeout_ms: 10000, max_bytes: 4096)
  if b is IoError: log(\"stderr: \" + b.message)
  c <= proc.output(\"/bin/sh\", args: [\"-c\", \"printf 1234\"], timeout_ms: 10000, max_bytes: 4)
  if c is ProcessOutput: log(f'exact: ${c.stdout.length()}')
  d <= proc.output(\"/bin/sh\", args: [\"-c\", \"printf 12345\"], timeout_ms: 10000, max_bytes: 4)
  if d is IoError: log(\"one over: \" + d.message)
";
    let native = same(&build("max", source), &[], Duration::from_secs(8));
    assert_eq!(
        text(&native.stdout),
        "stdout: output too large\nstderr: output too large\nexact: 4\none over: output too large\n"
    );
}

/// `proc.only(path)` holds for `proc.output` as for `proc.start`: another
/// program is `IoError(\"permission denied\")` at run time, the way a test
/// keeps code away from a real helper such as `security`.
#[test]
fn proc_only_refuses_another_program() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn lookup[proc, log]():
  a <= proc.output(\"/usr/bin/security\", args: [\"find-generic-password\", \"-w\"], timeout_ms: 10000)
  show(\"security\", a)
  b <= proc.output(\"/bin/echo\", args: [\"allowed\"], timeout_ms: 10000)
  show(\"echo\", b)

fn main[proc, log]():
  await lookup[proc.only(\"/bin/echo\"), log]()
"
    );
    let native = same(&build("only", &source), &[], Duration::from_secs(10));
    assert_eq!(
        text(&native.stdout),
        "security: permission denied\necho status: 0\necho out: allowed\n\necho err: \n"
    );
}

/// Each misuse fails to compile with what to write instead.
#[test]
fn misuse_says_what_to_write() {
    let dir = fresh("errors");
    let cases = [
        (
            "fn main[log]():\n  o <= proc.output(\"/bin/echo\", args: [], timeout_ms: 100)\n",
            "`proc.output` needs `proc`; `main` does not hold it",
        ),
        (
            "fn main[proc]():\n  o = proc.output(\"/bin/echo\", args: [], timeout_ms: 100)\n",
            "`proc.output` waits for I/O; write `x <= proc.output(...)`",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [], inherit: true, timeout_ms: 100)\n",
            "`proc.output` with `inherit:` needs `env`; `main` does not hold it",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [], stdin: \"x\", timeout_ms: 100)\n",
            "`proc.output` takes the child's standard input as `input:` Bytes",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [], stdout: \"/dev/null\", timeout_ms: 100)\n",
            "start the child with `proc.start` to use `stdout:`",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [])\n",
            "`proc.output` needs a deadline for normal collection, `timeout_ms: n`",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", timeout_ms: 100)\n",
            "`proc.output` needs the program's arguments, `args: [...]`",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", [\"x\"], timeout_ms: 100)\n",
            "`proc.output` takes the path, then labels: write `args: [...]`",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [], timeout: 100)\n",
            "write `timeout_ms:`",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", env: [], args: [], timeout_ms: 100, env: [])\n",
            "`env:` is given twice",
        ),
        (
            "fn main[proc, env]():\n  o <= proc.output(\"/bin/echo\", args: [], inherit: [\"HOME=x\"], timeout_ms: 100)\n",
            "`inherit:` takes names, not `NAME=value` entries",
        ),
        (
            "fn main[proc, env]():\n  o <= proc.output(\"/bin/echo\", args: [], inherit: [\"HOME\"], unset: [\"X\"], timeout_ms: 100)\n",
            "with an `inherit:` list, leave the name out of the list instead",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [], inherit: [\"HOME\"], timeout_ms: 100)\n",
            "`proc.output` with `inherit:` needs `env`; `main` does not hold it",
        ),
        (
            "fn main[proc, env]():\n  o <= proc.output(\"/bin/echo\", args: [], inherit: 1, timeout_ms: 100)\n",
            "`inherit:` takes `true`, `false` or a `List<str>` of names",
        ),
        // Either form, decided at run time: refused with `proc.start`'s
        // message, never run with `unset:` dropped.
        (
            "fn pick(list: bool) -> bool | List<str>:\n  if list: [\"HOME\"] else: true\n\nfn main[proc, env]():\n  u = pick(true)\n  o <= proc.output(\"/bin/echo\", args: [], inherit: u, unset: [\"HOME\"], timeout_ms: 100)\n",
            "`inherit:` takes `true`, `false` or a `List<str>` of names, found `List<str> | bool`\n  help: the call takes one form or the other: narrow the value first",
        ),
        (
            "fn go[proc, env](names: List<str>):\n  o <= proc.output(\"/bin/echo\", args: [], inherit: names, unset: [\"X\"], timeout_ms: 100)\n\nfn main(): pass\n",
            "with an `inherit:` list, leave the name out of the list instead",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [], input: \"x\", timeout_ms: 100)\n",
            "write `input: text.bytes()`",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [], timeout_ms: 100)\n  t = clock.monoNs()\n",
            "`clock.monoNs` needs `clock`; `main` does not hold it",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [], timeout_ms: 0)\n",
            "`proc.output`'s `timeout_ms:` must be at least 1",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [], timeout_ms: 10, max_bytes: -1)\n",
            "`proc.output`'s `max_bytes:` must be at least 1",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [], timeout_ms: 10, group: 1)\n",
            "`group:` takes a bool: `group: true` starts the child in a process group of its own",
        ),
        (
            "fn main[proc]():\n  o <= proc.output(\"/bin/echo\", args: [], timeout_ms: 10, session: true)\n",
            "start the child with `proc.start` to use `session:`",
        ),
    ];
    for (index, (source, expected)) in cases.iter().enumerate() {
        let path = dir.join(format!("case{index}.lsc"));
        std::fs::write(&path, source).unwrap();
        let out = lsc(&["check", "--dev", path.to_str().unwrap()]);
        assert!(!out.status.success(), "case {index} compiled:\n{source}");
        let stderr = text(&out.stderr);
        assert!(stderr.contains(expected), "case {index}: expected `{expected}` in:\n{stderr}");
        assert!(!stderr.contains("lsc-builtin"), "case {index} shows a hidden name:\n{stderr}");
    }
}

/// A program that does not call `proc.output` names none of the hidden
/// module: `ProcessOutput` is still a builtin, and cannot be redefined.
#[test]
fn process_output_is_a_builtin_name() {
    let dir = fresh("builtin");
    let path = dir.join("redefine.lsc");
    std::fs::write(&path, "struct ProcessOutput:\n  x: int\n\nfn main(): pass\n").unwrap();
    let out = lsc(&["check", "--dev", path.to_str().unwrap()]);
    assert!(!out.status.success(), "a struct named ProcessOutput compiled");
}

/// `p.wait(timeout_ms: t)` gives `IoError("timed out")` when the child has
/// not ended by then, and the child runs on: a later wait gives its status.
/// A child that has ended gives its status at once, from a task too.
#[test]
fn wait_takes_a_timeout() {
    if !node_available() {
        return;
    }
    let source = "fn main[proc, log, clock, task]():
  started <= proc.start(\"/bin/sleep\", args: [\"5\"])
  if started is IoError: return
  child = started
  t0 = clock.monoNs()
  a <= child.wait(timeout_ms: 200)
  ms = clock.monoNs().sub(t0, saturate) / 1000000
  if a is IoError: log(\"running: \" + a.message)
  log(f'waited about 200 ms: ${ms >= 150 and ms < 2000}')
  now child.kill(force: true)
  b <= child.wait(timeout_ms: 5000)
  if b is int: log(f'killed: ${b}')
  c <= child.wait()
  if c is int: log(f'again: ${c}')
  now child.close()
  quick <= proc.start(\"/bin/sh\", args: [\"-c\", \"exit 7\"])
  if quick is IoError: return
  q = quick
  now q.stdin.close()
  d <= q.wait(timeout_ms: 5000)
  if d is int: log(f'quick: ${d}')
  e = task q.wait(timeout_ms: 10)
  f <= e
  if f is int: log(f'task: ${f}')
  now q.close()
";
    let native = same(&build("wait", source), &[], Duration::from_secs(5));
    assert_eq!(
        text(&native.stdout),
        "running: timed out\nwaited about 200 ms: true\nkilled: 137\nagain: 137\nquick: 7\ntask: 7\n"
    );
}

/// A child that leaves a grandchild in the background on its pipes holds
/// the call to its deadline: the call times out, and the grandchild
/// outlives it (docs/m8-processes-sockets.md, "Running a program for its
/// output", item 5.6). With the grandchild's output redirected, the call
/// ends when the child does. Each grandchild sleeps 6 s, and the program
/// times the first call, which must end within 3 s, so a call that waited
/// for its grandchild fails; one that waited for the second's ends at its
/// 5 s deadline instead. Each run ends within 4 s of a quiet box's time. A
/// 1 s grandchild and a 900 ms limit on the whole run, node's start
/// included, failed on a loaded box (wave 2, Nov 2).
#[test]
fn a_background_grandchild_on_the_pipes_holds_the_call() {
    if !node_available() {
        return;
    }
    let dir = fresh("grandchild");
    let marker = dir.join("marker");
    let source = format!(
        "{HELPERS}
fn main[proc, log, clock]():
  t0 = clock.monoNs()
  a <= proc.output(\"/bin/sh\", args: [\"-c\", \"(sleep 6; touch {}) & echo started\"], timeout_ms: 300)
  show(\"held\", a)
  log(f'held within 3 s: ${{clock.monoNs().sub(t0, saturate) < 3000000000}}')
  b <= proc.output(\"/bin/sh\", args: [\"-c\", \"sleep 6 >/dev/null 2>&1 & echo started\"], timeout_ms: 5000)
  show(\"redirected\", b)
",
        marker.display()
    );
    let native = same(&build("grandchild", &source), &[], Duration::from_secs(4));
    assert_eq!(
        text(&native.stdout),
        "held: timed out\nheld within 3 s: true\nredirected status: 0\nredirected out: started\n\nredirected err: \n"
    );
    // The first grandchild touches the marker 6 s after the native run
    // started it, past every run above.
    let deadline = Instant::now() + Duration::from_secs(30);
    while !marker.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(marker.exists(), "the grandchild did not outlive the call");
}

/// S1-13: with `group: true` the child leads a process group of its own,
/// and a timeout kills the whole group, so the grandchild on the pipes
/// dies with the child: the call ends at its deadline and nothing outlives
/// it (docs/m8-processes-sockets.md, "Running a program for its output",
/// item 5.6). A grouped call that succeeds gives what an ungrouped one
/// does. Native only: node has no `group:` yet, and refuses the call. The
/// grandchild sleeps 3 s, and the program times the call, which must end
/// within 3 s, so a call that waited for the grandchild fails; the run
/// must end within 4 s of a quiet box's time. This is how
/// `a_background_grandchild_on_the_pipes_holds_the_call` times its runs,
/// since a 900 ms limit on its whole run by the clock failed on a loaded
/// box.
#[test]
fn group_kills_the_grandchild_on_a_timeout() {
    let dir = fresh("grouped");
    let marker = dir.join("marker");
    let source = format!(
        "{HELPERS}
fn main[proc, log, clock]():
  t0 = clock.monoNs()
  a <= proc.output(\"/bin/sh\", args: [\"-c\", \"(sleep 3; touch {}) & echo started\"], timeout_ms: 300, group: true)
  show(\"grouped\", a)
  log(f'grouped within 3 s: ${{clock.monoNs().sub(t0, saturate) < 3000000000}}')
  b <= proc.output(\"/bin/sh\", group: true, args: [\"-c\", \"echo hi; echo oops >&2; exit 3\"], timeout_ms: 5000)
  show(\"done\", b)
",
        marker.display()
    );
    let src = dir.join("grouped.lsc");
    std::fs::write(&src, &source).unwrap();
    let exe = dir.join("grouped");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "native build warns: {}", text(&out.stderr));
    let start = Instant::now();
    let (native, took) = run_timed(Command::new(&exe), &[]);
    assert!(
        took < Duration::from_secs(4),
        "took {took:?} of a quiet box's time ({:?} by the clock)",
        start.elapsed()
    );
    assert_eq!(
        text(&native.stdout),
        "grouped: timed out\ngrouped within 3 s: true\ndone status: 3\ndone out: hi\n\ndone err: oops\n\n",
        "stderr: {}",
        text(&native.stderr)
    );
    // Had it lived, the grandchild would have touched the marker 3 s after
    // the run started it.
    std::thread::sleep((start + Duration::from_millis(3500)).saturating_duration_since(Instant::now()));
    assert!(!marker.exists(), "the grandchild outlived the call");
}

/// Node refuses a `proc.output` call whose `group:` is not the literal
/// `false`, at the call, and builds one with `group: false`.
#[test]
fn node_refuses_group() {
    let dir = fresh("grouped-node");
    for (name, group, refused) in
        [("literal", "true", true), ("value", "grouped()", true), ("off", "false", false)]
    {
        let src = dir.join(format!("{name}.lsc"));
        let source = format!(
            "fn main[proc, log]():\n  o <= proc.output(\"/bin/echo\", args: [], timeout_ms: 100, group: {group})\n  if o is ProcessOutput: log(f'${{o.status}}')\n\nfn grouped() -> bool: true\n"
        );
        std::fs::write(&src, source).unwrap();
        let js = dir.join(format!("{name}.mjs"));
        let out =
            lsc(&["build", "--target", "node", "--main", src.to_str().unwrap(), "-o", js.to_str().unwrap()]);
        let stderr = text(&out.stderr);
        if refused {
            assert!(!out.status.success(), "{name}: node built a grouped call");
            assert!(stderr.contains(":2:"), "{name}: the error points at the call's line in:\n{stderr}");
            assert!(
                stderr.contains("`proc.output` with `group:`: not yet on the node target"),
                "{name}: {stderr}"
            );
            assert!(stderr.contains("leave `group:` out on node"), "{name}: {stderr}");
            assert!(!stderr.contains("lsc-builtin"), "{name} shows a hidden name:\n{stderr}");
        } else {
            assert!(out.status.success(), "{name}: {stderr}");
            assert!(!stderr.contains("warning"), "{name}: node build warns:\n{stderr}");
        }
    }
}

/// With `carried/proc_output.lsc` linked unchanged across all programs, node
/// still refuses `proc.output` with non-default `contain:`, `nice:` or
/// `stop_grace_ms:` at the user call, accepts their literal defaults with zero
/// warnings, and refuses direct user `proc.start` flags and `killGroup`,
/// `killTree` and `waitTree` even when the program also calls `proc.output`.
#[test]
fn node_refuses_flagged_output_and_direct_user_proc_methods_alongside_proc_output() {
    let dir = fresh("proc-output-node-guards");
    let defaults_src = dir.join("defaults.lsc");
    std::fs::write(
        &defaults_src,
        "fn main[proc, log]():\n  o <= proc.output(\"/bin/echo\", args: [\"ok\"], timeout_ms: 1000, group: false, contain: false, nice: null, stop_grace_ms: 0)\n  if o is ProcessOutput: log(f'${o.status}')\n",
    )
    .unwrap();
    let defaults_js = dir.join("defaults.mjs");
    let out = lsc(&[
        "build",
        "--target",
        "node",
        "--main",
        defaults_src.to_str().unwrap(),
        "-o",
        defaults_js.to_str().unwrap(),
    ]);
    let stderr = text(&out.stderr);
    assert!(out.status.success(), "defaults node build failed:\n{stderr}");
    assert!(!stderr.contains("warning"), "defaults node build warned:\n{stderr}");

    let flagged_cases = [
        (
            "output-contain",
            "fn main[proc]():\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 100, contain: true)\n",
            "`proc.output` with `contain:` is native only",
        ),
        (
            "output-nice",
            "fn main[proc]():\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 100, nice: 5)\n",
            "`nice:` is native only",
        ),
        (
            "output-stop-grace",
            "fn main[proc]():\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 100, stop_grace_ms: 100)\n",
            "`stop_grace_ms:` is native only",
        ),
        (
            "start-group",
            "fn main[proc]():\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 100)\n  _ <= proc.start(\"/bin/true\", args: [], group: true)\n",
            "`proc.start` with `stdin:`, `stdout:`, `stderr:`, `append:`, `group:` or `session:`",
        ),
        (
            "start-contain",
            "fn main[proc]():\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 100)\n  _ <= proc.start(\"/bin/true\", args: [], contain: true)\n",
            "`proc.start` with `contain:` is native only",
        ),
        (
            "start-nice",
            "fn main[proc]():\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 100)\n  _ <= proc.start(\"/bin/true\", args: [], nice: 5)\n",
            "`nice:` is native only",
        ),
        (
            "start-stop-grace",
            "fn main[proc]():\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 100)\n  _ <= proc.start(\"/bin/true\", args: [], stop_grace_ms: 100)\n",
            "`stop_grace_ms:` is native only",
        ),
        (
            "user-kill-group",
            "fn main[proc]() -> null | IoError:\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 100)\n  p <= proc.start(\"/bin/true\", args: [])\n  q = p!\n  now q.killGroup(force: true)\n  null\n",
            "killGroup",
        ),
        (
            "user-kill-tree",
            "fn main[proc]() -> null | IoError:\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 100)\n  p <= proc.start(\"/bin/true\", args: [])\n  q = p!\n  now q.killTree(force: true)!\n  null\n",
            "`p.killTree` is native only",
        ),
        (
            "user-wait-tree",
            "fn main[proc]() -> null | IoError:\n  _ <= proc.output(\"/bin/true\", args: [], timeout_ms: 100)\n  p <= proc.start(\"/bin/true\", args: [])\n  q = p!\n  r <= q.waitTree(timeout_ms: 100)\n  r\n",
            "`p.waitTree` is native only",
        ),
    ];
    for (name, source, expected) in flagged_cases {
        let src = dir.join(format!("{name}.lsc"));
        let js = dir.join(format!("{name}.mjs"));
        std::fs::write(&src, source).unwrap();
        let out =
            lsc(&["build", "--target", "node", "--main", src.to_str().unwrap(), "-o", js.to_str().unwrap()]);
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "{name}: node unexpectedly built:\n{stderr}");
        assert!(stderr.contains(expected), "{name}: expected `{expected}` in:\n{stderr}");
        assert!(!stderr.contains("lsc-builtin"), "{name} shows a hidden name:\n{stderr}");
    }
}

/// A `timeout_ms:` or `max_bytes:` below 1 that is no literal is an
/// `IoError` at run time, and starts no child.
#[test]
fn a_deadline_or_cap_below_one_starts_nothing() {
    if !node_available() {
        return;
    }
    let dir = fresh("below-one");
    let marker = dir.join("marker");
    let source = format!(
        "{HELPERS}
fn main[proc, log]():
  zero = \"\".length()
  a <= proc.output(\"/bin/sh\", args: [\"-c\", \"touch {0}\"], timeout_ms: zero)
  show(\"timeout 0\", a)
  b <= proc.output(\"/bin/sh\", args: [\"-c\", \"touch {0}\"], timeout_ms: zero.sub(5, saturate))
  show(\"timeout -5\", b)
  c <= proc.output(\"/bin/sh\", args: [\"-c\", \"touch {0}\"], timeout_ms: 1000, max_bytes: zero)
  show(\"max 0\", c)
",
        marker.display()
    );
    let native = same(&build("below", &source), &[], Duration::from_secs(5));
    assert_eq!(
        text(&native.stdout),
        "timeout 0: timeout_ms must be at least 1\ntimeout -5: timeout_ms must be at least 1\nmax 0: max_bytes must be at least 1\n"
    );
    assert!(!marker.exists(), "a refused call started its child");
}

/// `proc.output` from several tasks at once, and from a function of an
/// imported module: each call gets its own child's output.
#[test]
fn calls_from_tasks_and_from_a_module() {
    if !node_available() {
        return;
    }
    let main = "import helper

fn main[proc, log, task]():
  a = task helper.run(\"one\")
  b = task helper.run(\"two\")
  c = task helper.run(\"three\")
  x <= a
  y <= b
  z <= c
  log(x)
  log(y)
  log(z)
";
    let helper = "pub fn run[proc](word: str) -> str:
  out <= proc.output(\"/bin/sh\", args: [\"-c\", \"sleep 0.2; echo $0; echo $0 >&2\", word], timeout_ms: 10000)
  if out is IoError: return out.message
  said = out.stdout.text()
  if said is Utf8Error: return \"bad\"
  heard = out.stderr.text()
  if heard is Utf8Error: return \"bad\"
  f'${out.status} ${said.trim()} ${heard.trim()}'
";
    let built = build_dir("modules", &[("main.lsc", main), ("helper/helper.lsc", helper)]);
    let native = same(&built, &[], Duration::from_secs(5));
    assert_eq!(text(&native.stdout), "0 one one\n0 two two\n0 three three\n");
}

/// `input:` that the child never reads to its end is no error: the call
/// gives the child's status and output, not the failed write (EPIPE).
/// Each child here is fed a megabyte, far more than a pipe holds, and
/// exits without reading all of it.
#[test]
fn input_the_child_does_not_read_gives_its_status() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, log]():
  mut big = Bytes.withCapacity(1048576)
  while big.length() < 1048576:
    now big.push(120)
  a <= proc.output(\"/usr/bin/true\", args: [], input: big, timeout_ms: 10000)
  show(\"true\", a)
  b <= proc.output(\"/usr/bin/head\", args: [\"-c\", \"5\"], input: big, timeout_ms: 10000)
  show(\"head\", b)
  c <= proc.output(\"/bin/sh\", args: [\"-c\", \"echo early; exit 4\"], input: big, timeout_ms: 10000)
  show(\"exit\", c)
"
    );
    let native = same(&build("unread", &source), &[], Duration::from_secs(10));
    assert_eq!(
        text(&native.stdout),
        "true status: 0\ntrue out: \ntrue err: \n\
head status: 0\nhead out: xxxxx\nhead err: \n\
exit status: 4\nexit out: early\n\nexit err: \n"
    );
}

/// A write of `input:` still unfinished at the deadline is a timeout, and
/// the child is killed: `sleep` never reads its standard input, and the
/// second child closes its outputs first, so only the write is left
/// waiting. That child would touch a file after a second; it never does.
#[test]
fn input_unwritten_at_the_deadline_times_out() {
    if !node_available() {
        return;
    }
    let dir = fresh("unwritten");
    let marker = dir.join("marker");
    let source = format!(
        "{HELPERS}
fn main[proc, log, clock]():
  mut big = Bytes.withCapacity(1048576)
  while big.length() < 1048576:
    now big.push(120)
  t0 = clock.monoNs()
  a <= proc.output(\"/bin/sleep\", args: [\"30\"], input: big, timeout_ms: 300)
  show(\"sleep\", a)
  log(f'sleep within 3 s: ${{clock.monoNs().sub(t0, saturate) < 3000000000}}')
  b <= proc.output(\"/bin/sh\", args: [\"-c\", \"exec >&- 2>&-; sleep 1; touch {}\"], input: big, timeout_ms: 300)
  show(\"closed\", b)
",
        marker.display()
    );
    // The program times the call: one held to its child's end takes 30 s.
    let native = same(&build("unwritten", &source), &[], Duration::from_secs(4));
    assert_eq!(text(&native.stdout), "sleep: timed out\nsleep within 3 s: true\nclosed: timed out\n");
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!marker.exists(), "a child whose input was still unwritten kept running");
}

/// Calls that fail leak nothing. Three hundred calls that time out or give
/// too much output run under a low limit on open files, 64 natively and
/// 256 on node, which needs more for itself (`ulimit -n` lowers the hard
/// limit too, so node cannot raise it). A call that left one pipe open
/// would exhaust it: the call after them still succeeds, and no child is
/// left a zombie (`ps`, counting this program's children in state `Z`).
#[test]
fn failed_calls_leak_no_descriptor_or_child() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, log]():
  let timed = 0
  let large = 0
  let i = 0
  while i < 150:
    a <= proc.output(\"/bin/sleep\", args: [\"5\"], timeout_ms: 10)
    if a is IoError and a.message == \"timed out\": now timed = timed + 1
    b <= proc.output(\"/usr/bin/yes\", args: [], timeout_ms: 10000, max_bytes: 100)
    if b is IoError and b.message == \"output too large\": now large = large + 1
    now i = i + 1
  log(f'timed out: ${{timed}}, too large: ${{large}}')
  c <= proc.output(\"/bin/echo\", args: [\"still\"], timeout_ms: 10000)
  show(\"after\", c)
  count = \"/bin/ps -A -o ppid=,stat= | /usr/bin/awk -v p=\\\"$0\\\" '$1 == p && $2 ~ /^Z/ {{n++}} END {{print n + 0}}'\"
  z <= proc.output(\"/bin/sh\", args: [\"-c\", count, f'${{proc.selfPid()}}'], timeout_ms: 10000)
  show(\"zombies\", z)
"
    );
    let b = build("leaks", &source);
    let limited = |limit: u32, program: &[&PathBuf]| {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c").arg(format!("ulimit -n {limit} && exec \"$@\"")).arg("sh");
        cmd.args(program);
        run(cmd, &[])
    };
    let native = limited(64, &[&b.native]);
    assert_eq!(
        text(&native.stdout),
        "timed out: 150, too large: 150\nafter status: 0\nafter out: still\n\nafter err: \n\
zombies status: 0\nzombies out: 0\n\nzombies err: \n",
        "native (stderr: {})",
        text(&native.stderr)
    );
    let node = node();
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let out = limited(256, &[&node, script]);
        assert_same(label, &out, &native);
    }
}

/// A `ProcessOutput(...)` literal takes its fields in any order on node,
/// as natively, and evaluates them in the order written.
#[test]
fn a_process_output_literal_takes_its_fields_in_any_order() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn noted[log](name: str) -> Bytes:
  log(name)
  name.bytes()

fn main[log]():
  a = ProcessOutput(stderr: noted(\"err\"), status: 3, stdout: noted(\"out\"))
  log(f'${{a.status}} ${{said(a.stdout)}} ${{said(a.stderr)}}')
  b = ProcessOutput(stdout: \"o\".bytes(), stderr: \"e\".bytes(), status: 0)
  log(f'${{b == ProcessOutput(status: 0, stdout: \"o\".bytes(), stderr: \"e\".bytes())}}')
"
    );
    let native = same(&build("order", &source), &[], Duration::from_secs(10));
    assert_eq!(text(&native.stdout), "err\nout\n3 out err\ntrue\n");
}

/// A node library (a build without `--main`) holds no `proc`, and its
/// runtime builds no `ProcessOutput`: a literal in its code is a compile
/// error, not an internal error when an export runs it. A library whose
/// `main` calls `proc.output` still builds, and names no `stderr`
/// (tests/node_boundary.rs).
#[test]
fn a_node_library_refuses_a_process_output_literal() {
    let dir = fresh("library");
    let fake = dir.join("libfake.lsc");
    std::fs::write(
        &fake,
        "fn fake(code: int) -> ProcessOutput:
  ProcessOutput(status: code, stdout: \"out\".bytes(), stderr: \"\".bytes())

pub fn status(code: int) -> int:
  fake(code).status
",
    )
    .unwrap();
    let js = dir.join("libfake.mjs");
    let out =
        lsc(&["build", "--dev", "--target", "node", fake.to_str().unwrap(), "-o", js.to_str().unwrap()]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "the library built: {stderr}");
    assert!(
        stderr.contains(
            "libfake.lsc:2:3: error: `ProcessOutput(...)` in a node library (a build without `--main`): not yet on the node target"
        ),
        "{stderr}"
    );
    assert!(stderr.contains("build a program with `--main`"), "{stderr}");
    let calls = dir.join("libcall.lsc");
    std::fs::write(
        &calls,
        "pub fn plus(a: int32, b: int32) -> int32:
  a.add(b, wrap)

fn main[proc, log]():
  out <= proc.output(\"/bin/echo\", args: [\"hi\"], timeout_ms: 1000)
  if out is ProcessOutput: log(f'${out.status}')
",
    )
    .unwrap();
    let js = dir.join("libcall.mjs");
    let out =
        lsc(&["build", "--dev", "--target", "node", calls.to_str().unwrap(), "-o", js.to_str().unwrap()]);
    assert!(out.status.success(), "a library whose main calls proc.output: {}", text(&out.stderr));
    // The capability name `log.stderr` is in every library's runtime
    // (`caps`); any other `stderr` would be the process's.
    let built = std::fs::read_to_string(&js).unwrap().replace("log.stderr", "log.<err>");
    assert!(!built.contains("stderr"), "the library names `stderr`");
}

/// The middle value of `xs`.
fn median(mut xs: Vec<u64>) -> u64 {
    xs.sort_unstable();
    xs[xs.len() / 2]
}

/// A call that succeeds costs about what `proc.start`, `p.wait()` and
/// `close` cost: no timer or watchdog task to join (review of the first
/// draft, whose 10 ms watchdog doubled a short helper's time natively and
/// made it ten times slower on node). Calls of `/usr/bin/true` alternate,
/// and the medians are compared, so a loaded machine slows both. Not
/// alike: a call's pipes and their reads wake more threads, and on a box
/// with more runnable threads than cores each wake waits for a core, so
/// the 5 ms margin grows by the load over the cores
/// (`cpu_limit::load_factor`). At load 100-180 on a 64-core host the
/// medians were 12.0 ms and 17.9 ms natively (Nov 3), past a plain 5 ms.
/// On a box with no more load than cores the margin is 5 ms.
#[test]
fn success_costs_what_start_and_wait_cost() {
    if !node_available() {
        return;
    }
    let source = "fn plain[proc]() -> int:
  started <= proc.start(\"/usr/bin/true\", args: [])
  if started is IoError: return -1
  child = started
  now child.stdin.close()
  status <= child.wait()
  now child.close()
  if status is IoError: return -1
  status

fn captured[proc]() -> int:
  out <= proc.output(\"/usr/bin/true\", args: [], timeout_ms: 10000)
  if out is IoError: return -1
  out.status

fn main[proc, log, clock]():
  await plain()
  await captured()
  let i = 0
  while i < 25:
    t0 = clock.monoNs()
    a <= plain()
    t1 = clock.monoNs()
    b <= captured()
    t2 = clock.monoNs()
    log(f'${a} ${b} ${t1.sub(t0, saturate) / 1000} ${t2.sub(t1, saturate) / 1000}')
    now i = i + 1
";
    let b = build("latency", source);
    let mut runs = vec![("native", Command::new(&b.native))];
    let mut node_cmd = Command::new(node());
    node_cmd.arg(&b.node);
    runs.push(("node", node_cmd));
    for (label, cmd) in runs {
        let before = cpu_limit::load_factor();
        let out = run(cmd, &[]);
        let factor = before.max(cpu_limit::load_factor());
        assert!(out.status.success(), "{label}: {}", text(&out.stderr));
        let (mut plain, mut captured) = (Vec::new(), Vec::new());
        for line in text(&out.stdout).lines() {
            let parts: Vec<&str> = line.split(' ').collect();
            assert_eq!(&parts[..2], ["0", "0"], "{label}: a call failed: {line}");
            plain.push(parts[2].parse::<u64>().unwrap());
            captured.push(parts[3].parse::<u64>().unwrap());
        }
        assert_eq!(plain.len(), 25, "{label}: {}", text(&out.stdout));
        let (p, c) = (median(plain), median(captured));
        let margin = (5000.0 * factor) as u64;
        println!("{label}: median start+wait {p} us, proc.output {c} us, margin {margin} us");
        assert!(
            c <= p + margin,
            "{label}: proc.output took {c} us against {p} us for proc.start and p.wait(), \
             over a margin of {margin} us at {factor:.1} times as many runnable threads as cores"
        );
    }
}
