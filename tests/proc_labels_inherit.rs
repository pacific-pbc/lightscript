//! S1-11: `proc.start`'s labels in any order, `inherit:` as a list of
//! names (an allowlist), a child's `p.pid`, and `proc.selfPid()` for this
//! program's own, which `proc.pid()` was (docs/reference.md,
//! "Capabilities"). Each program runs natively, on node, and on node under
//! `tests/golden_node.rs`'s poisoned prelude plus its `PROC_GATES`, as
//! tests/proc_env.rs does; standard output, standard error and the exit
//! status must match byte for byte. Every run starts with an empty
//! environment plus the variables that the test sets.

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
/// directory. It is never reused, so no test removes anything.
fn fresh(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_labels_inherit")
        .join(format!("{name}-{}", unique()));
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

/// Runs `cmd` with an empty environment plus `vars`, and fails after 30
/// seconds.
fn run(mut cmd: Command, vars: &[(&str, &str)]) -> Output {
    cmd.env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (name, value) in vars {
        cmd.env(name, value);
    }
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
/// run must match native's. Returns native's output.
fn same(b: &Built, vars: &[(&str, &str)]) -> Output {
    let native = run(Command::new(&b.native), vars);
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let mut cmd = Command::new(node());
        cmd.arg(script);
        let out = run(cmd, vars);
        assert_same(label, &out, &native);
    }
    native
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

fn report[proc, log](label: str, p: Process | IoError) -> null | IoError:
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
";

/// The labels come in any order after the path, each operand where the
/// fixed order put it: a call with four operands, one with seven, and one
/// that leaves `args:` to last. The values are computed in the order
/// written, as a struct literal's fields are, and each still goes to its
/// slot: with three operands (the path first), with seven (`cwd:` first),
/// and in the slots' own order.
#[test]
fn labels_come_in_any_order() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn noted(label: str, xs: List<str>) -> List<str>:
  print(\"computed \" + label)
  xs

fn named(label: str, s: str) -> str:
  print(\"computed \" + label)
  s

fn flagged(label: str, b: bool) -> bool:
  print(\"computed \" + label)
  b

fn main[proc, env, log]():
  dir = env.get(\"LSC_DIR\") catch null ?: \"/\"
  p <= proc.start(\"/bin/sh\", cwd: dir, env: [\"LSC_A=given\"], args: [\"-c\", \"pwd -P; echo a=$LSC_A\"])
  _ <= report(\"seven\", p)
  q <= proc.start(\"/bin/echo\", detach: false, args: [\"four\"])
  _ <= report(\"four\", q)
  r <= proc.start(\"/usr/bin/env\", inherit: false, unset: [], env: [\"LSC_B=last\"], cwd: null, args: [])
  _ <= report(\"args last\", r)
  s <= proc.start(named(\"path\", \"/bin/echo\"), env: noted(\"env\", []), args: noted(\"args\", [\"order\"]))
  _ <= report(\"order\", s)
  t <= proc.start(\"/bin/sh\", cwd: named(\"cwd\", dir), detach: flagged(\"detach\", false), env: noted(\"env\", [\"LSC_C=c\"]), inherit: flagged(\"inherit\", false), args: noted(\"args\", [\"-c\", \"pwd -P; echo c=$LSC_C\"]))
  _ <= report(\"seven order\", t)
  u <= proc.start(\"/bin/echo\", args: noted(\"args\", [\"kept\"]), env: noted(\"env\", []))
  _ <= report(\"written order\", u)
"
    );
    let dir = fresh("cwd");
    let native = same(&build("anyorder", &source), &[("LSC_DIR", dir.to_str().unwrap())]);
    assert_eq!(
        text(&native.stdout),
        format!(
            "seven out: {dir}\na=given\n\nseven err: \nseven code: 0\n\
four out: four\n\nfour err: \nfour code: 0\n\
args last out: LSC_B=last\n\nargs last err: \nargs last code: 0\n\
computed path\ncomputed env\ncomputed args\n\
order out: order\n\norder err: \norder code: 0\n\
computed cwd\ncomputed detach\ncomputed env\ncomputed inherit\ncomputed args\n\
seven order out: {dir}\nc=c\n\nseven order err: \nseven order code: 0\n\
computed args\ncomputed env\n\
written order out: kept\n\nwritten order err: \nwritten order code: 0\n",
            dir = dir.display()
        )
    );
}

/// The redirect labels, which node refuses, in any order too: `append:`
/// and `stderr:` before `args:`, and `stdout:` last.
#[test]
fn redirect_labels_come_in_any_order_natively() {
    let dir = fresh("redirect");
    let log = dir.join("log.txt");
    std::fs::write(&log, "first\n").unwrap();
    let source = format!(
        "fn main[proc, fs, log]():
  p <= proc.start(\"/bin/sh\", append: true, stderr: \"/dev/null\", args: [\"-c\", \"echo second; echo hidden >&2\"], stdout: \"{}\")
  if p is Process:
    code <= p.wait()
    print(code)
",
        log.display()
    );
    let src = dir.join("redirect.lsc");
    std::fs::write(&src, &source).unwrap();
    let exe = dir.join("redirect");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let ran = run(Command::new(&exe), &[]);
    assert_eq!(text(&ran.stdout), "0\n", "{}", text(&ran.stderr));
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "first\nsecond\n");
    // C7: node refuses the redirect with a compile error that names it.
    let js = dir.join("redirect.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        js.to_str().unwrap(),
    ]);
    assert!(!out.status.success(), "node build of a redirect");
    assert!(text(&out.stderr).contains("not yet on the node target"), "{}", text(&out.stderr));
}

/// An `inherit:` list with the fourteen operands that a redirect or
/// `group:` brings (`process_start_redirect`'s `inherit_operands`), with
/// the values computed as written: natively only, as node refuses both.
#[test]
fn inherit_list_with_a_redirect_or_a_group_natively() {
    let dir = fresh("redirect-inherit");
    let log = dir.join("env.txt");
    let source = format!(
        "{HELPERS}
fn noted(label: str, xs: List<str>) -> List<str>:
  print(\"computed \" + label)
  xs

fn named(label: str, s: str) -> str:
  print(\"computed \" + label)
  s

fn main[proc, env, fs, log]():
  p <= proc.start(\"/usr/bin/env\", stdout: named(\"stdout\", \"{}\"), inherit: noted(\"inherit\", [\"LSC_A\"]), env: noted(\"env\", [\"LSC_D=added\"]), args: noted(\"args\", []))
  if p is Process:
    code <= p.wait()
    print(code)
  q <= proc.start(\"/usr/bin/env\", group: true, inherit: [\"LSC_B\"], args: [])
  _ <= report(\"group\", q)
",
        log.display()
    );
    let src = dir.join("inherit.lsc");
    std::fs::write(&src, &source).unwrap();
    let exe = dir.join("inherit");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let ran = run(Command::new(&exe), &[("LSC_A", "parent-a"), ("LSC_B", "parent-b"), ("LSC_C", "parent-c")]);
    assert_eq!(
        text(&ran.stdout),
        "computed stdout\ncomputed inherit\ncomputed env\ncomputed args\n0\n\
group out: LSC_B=parent-b\n\ngroup err: \ngroup code: 0\n",
        "{}",
        text(&ran.stderr)
    );
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "LSC_A=parent-a\nLSC_D=added\n");
}

/// An `inherit:` list with `terminal:`, which node runs too: the child
/// writes its environment to this program's own standard output.
#[test]
fn inherit_list_with_terminal() {
    if !node_available() {
        return;
    }
    let source = "fn main[proc, env, stdio, log]():
  print(\"before\")
  p <= proc.start(\"/usr/bin/env\", terminal: true, inherit: [\"LSC_A\", \"LSC_MISSING\"], env: [\"LSC_D=added\"], args: [])
  if p is Process:
    code <= p.wait()
    print(code)
";
    let native = same(&build("terminal", source), &[("LSC_A", "parent-a"), ("LSC_B", "parent-b")]);
    assert_eq!(text(&native.stdout), "before\nLSC_A=parent-a\nLSC_D=added\n0\n");
}

/// `inherit:` with a list passes only the names listed that are set, then
/// `env:`'s entries, which replace one of the same name. A name not set is
/// skipped; the list may be a variable or empty; a bare name is found on
/// the `PATH` that the list passes. A name built at run time that is empty
/// or holds `=` gives a message that quotes it. `inherit:` as a `bool`
/// variable is the whole environment, as `true` is.
#[test]
fn inherit_list_passes_only_the_names_listed() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, env, log]():
  p <= proc.start(\"/usr/bin/env\", args: [], inherit: [\"LSC_A\", \"LSC_B\", \"LSC_MISSING\"], env: [\"LSC_B=override\", \"LSC_D=added\"])
  _ <= report(\"list\", p)
  names = [\"LSC_C\"]
  q <= proc.start(\"/usr/bin/env\", inherit: names, args: [])
  _ <= report(\"variable\", q)
  r <= proc.start(\"/usr/bin/env\", args: [], inherit: [], env: [\"LSC_E=only\"])
  _ <= report(\"empty list\", r)
  s <= proc.start(\"env\", args: [], inherit: [\"PATH\"])
  _ <= report(\"path\", s)
  bad = [\"BAD=NAME\"]
  t <= proc.start(\"/usr/bin/env\", args: [], inherit: bad)
  _ <= report(\"bad name\", t)
  blank = [\"\"]
  u <= proc.start(\"/usr/bin/env\", args: [], inherit: blank)
  _ <= report(\"empty name\", u)
  flag = (env.get(\"LSC_FLAG\") catch null) == \"yes\"
  v <= proc.start(\"/usr/bin/env\", args: [], inherit: flag, unset: [\"LSC_A\", \"LSC_B\", \"LSC_FLAG\", \"PATH\", \"__CF_USER_TEXT_ENCODING\"])
  _ <= report(\"flag\", v)
"
    );
    let vars = [
        ("LSC_A", "parent-a"),
        ("LSC_B", "parent-b"),
        ("LSC_C", "parent-c"),
        ("LSC_FLAG", "yes"),
        ("PATH", "/usr/bin:/bin"),
    ];
    let native = same(&build("allowlist", &source), &vars);
    assert_eq!(
        text(&native.stdout),
        "list out: LSC_A=parent-a\nLSC_B=override\nLSC_D=added\n\nlist err: \nlist code: 0\n\
variable out: LSC_C=parent-c\n\nvariable err: \nvariable code: 0\n\
empty list out: LSC_E=only\n\nempty list err: \nempty list code: 0\n\
path out: PATH=/usr/bin:/bin\n\npath err: \npath code: 0\n\
bad name: inherit: \"BAD=NAME\" is not a variable name\n\
empty name: inherit: \"\" is not a variable name\n\
flag out: LSC_C=parent-c\n\nflag err: \nflag code: 0\n"
    );
}

/// `p.pid` is the child's own process id, the `$$` it prints, and this
/// program's `proc.selfPid()` is the child's `$PPID`. `p?.pid` reads it
/// through a `Process | null`, and it stays after the child ends and the
/// handle closes.
#[test]
fn a_child_pid_is_its_own() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, log]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"echo $$ $PPID\"])
  child = p!
  out <= drain(child.stdout)
  code <= child.wait()
  print(code!)
  print(said(out!) == child.pid.text() + \" \" + proc.selfPid().text() + \"\\n\")
  print(child.pid > 0)
  maybe: Process | null = child
  print(maybe?.pid == child.pid)
  none: Process | null = null
  print(none?.pid == null)
  before = child.pid
  now child.close()
  print(child.pid == before)
  null
"
    );
    let native = same(&build("pid", &source), &[]);
    assert_eq!(text(&native.stdout), "0\ntrue\ntrue\ntrue\ntrue\ntrue\n");
}

/// `proc.pid()`, the old spelling of `proc.selfPid()`, is a compile error
/// that names the new spelling, natively and on node, and `lsc fix`
/// rewrites it.
#[test]
fn the_old_self_pid_spelling_is_an_error_and_fix_rewrites_it() {
    let dir = fresh("rename");
    let src = dir.join("old.lsc");
    std::fs::write(&src, "fn main[proc, log]():\n  _ <= log.out(proc.pid() > 0)\n").unwrap();
    let out = lsc(&["check", src.to_str().unwrap()]);
    assert!(!out.status.success());
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("old.lsc:2:") && stderr.contains(": error: `proc.pid` is now `proc.selfPid`"),
        "{stderr}"
    );
    assert!(stderr.contains("help: `lsc fix` rewrites it"), "{stderr}");
    let exe = dir.join("old");
    let out = lsc(&["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("error: `proc.pid` is now `proc.selfPid`"), "{}", text(&out.stderr));
    let js = dir.join("old.mjs");
    let out =
        lsc(&["build", "--target", "node", "--main", src.to_str().unwrap(), "-o", js.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("error: `proc.pid` is now `proc.selfPid`"), "{}", text(&out.stderr));
    let out = lsc(&["fix", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(&src).unwrap(),
        "fn main[proc, log]():\n  _ <= log.out(proc.selfPid() > 0)\n"
    );
    let out = lsc(&["check", src.to_str().unwrap()]);
    assert!(out.status.success() && out.stderr.is_empty(), "{}", text(&out.stderr));
    assert!(!exe.exists(), "no binary was built");
}

fn start(arguments: &str) -> String {
    format!("fn main[proc, env]():\n  p <= proc.start({arguments})\n")
}

/// A misuse of `inherit:` names the topic that holds the table of labels.
/// The checks of each label's diagnostic, which asked the Rust lsc's
/// library, went with its sources.
#[test]
fn inherit_takes_a_bool_or_a_list_of_names() {
    let dir = fresh("topic");
    let src = dir.join("topic.lsc");
    std::fs::write(&src, start(r#""/bin/true", args: [], inherit: ["LANG=C"]"#)).unwrap();
    let out = lsc(&["check", src.to_str().unwrap()]);
    assert!(text(&out.stderr).contains("`lsc doc processes`"), "{}", text(&out.stderr));
}

/// `lsc doc processes` holds every label's default, the `inherit:` list,
/// and `proc.only`'s run-time refusal (friction log, Docs items 3 and 4);
/// `lsc doc capabilities` lists `p.pid` and `proc.selfPid()` and points
/// at it.
#[test]
fn the_processes_topic_documents_the_labels() {
    let out = lsc(&["doc", "capabilities"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let doc = text(&out.stdout);
    for phrase in ["`p.pid` on a Process", "`proc.selfPid()`", "`lsc doc processes`"] {
        assert!(doc.contains(phrase), "`lsc doc capabilities` lacks {phrase:?}");
    }
    let out = lsc(&["doc", "processes"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let doc = text(&out.stdout);
    for label in [
        "args", "env", "detach", "inherit", "unset", "cwd", "stdin", "stdout", "stderr", "append", "group",
        "terminal", "session",
    ] {
        assert!(doc.contains(&format!("| `{label}:`")) || doc.contains(&format!(", `{label}:`")), "{label}");
    }
    for phrase in [
        "then labels in",
        "any order",
        "| `inherit:` | `false` |",
        "`inherit: [\"HOME\", \"PATH\"]`",
        "`p.pid` is the child's process id",
        "`proc.selfPid()`",
        "`SandboxError(\"permission denied\")`",
    ] {
        assert!(doc.contains(phrase), "`lsc doc processes` lacks {phrase:?}");
    }
}
