//! Slice S2:
//! `env.with(["NAME=value", ...])`, an `env` value that sees the
//! program's snapshot with those entries changed, passed to the code under
//! test in a call's capability list, as `fs.under(dir)` is
//! (docs/reference.md, "Capabilities" and "Host facts").
//!
//! 1. Natively: `env.get`, `getRaw`, `list`, `homeDir()`, `configDir()`
//!    and `tempDir()` read the changed entries; a `with` of a `with` sees
//!    both, the inner one winning; a value may be computed; a task started
//!    under one sees it too.
//! 2. A child started with `inherit:` while the caller holds a changed
//!    `env` gets the changed entries, never the real ones: `proc.start`
//!    and `proc.output`, `inherit: true` (with `unset:` and `env:`) and an
//!    `inherit:` list, through a nested `with` too.
//! 3. The checker: an entry with no `=`, an empty name, a NUL, a name set
//!    twice, or a list that is not written out is a compile error; so is
//!    `env.with` in a signature, in a function that holds no `env`, and on
//!    `--target node`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused, so no test removes
/// anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("env_with")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `lsc` in `dir`, with a cache of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// `source` built with `lsc build` into `dir`.
fn built(dir: &Path, source: &str) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(dir, &["build", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    dir.join("main")
}

/// `exe` with only the environment this test gives it.
fn run(exe: &Path, args: &[&str]) -> Output {
    Command::new(exe)
        .args(args)
        .env_clear()
        .env("LSC_EW_A", "real")
        .env("LSC_EW_Z", "z")
        .env("HOME", "/real/home")
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap()
}

/// `source` must fail `lsc check` with `message` (and `help`, when given).
fn refused(name: &str, source: &str, message: &str, help: Option<&str>) {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "{name}: the check passed: {stderr}");
    assert!(stderr.contains(message), "{name}: wanted {message:?} in: {stderr}");
    if let Some(help) = help {
        assert!(stderr.contains(help), "{name}: wanted help {help:?} in: {stderr}");
    }
}

const READS: &str = r#"fn show[env, log]() -> null | IoError:
  _ <= log.out(f'A=${env.get("LSC_EW_A")! ?: "unset"}')
  _ <= log.out(f'B=${env.get("LSC_EW_B")! ?: "unset"}')
  raw = env.getRaw("LSC_EW_A")
  _ <= log.out(f'rawA=${raw?.length() ?: -1}')
  for entry in env.list():
    if entry.startsWith("LSC_EW_"): _ <= log.out(f'list ${entry}')
  _ <= log.out(f'home=${env.homeDir()!}')
  _ <= log.out(f'config=${env.configDir()!}')
  _ <= log.out(f'temp=${env.tempDir()}')
  null

fn nested[env, log]() -> null | IoError:
  r <= show[env.with(["LSC_EW_A=inner", "LSC_EW_B=b"]), log]()
  r!
  null

fn computed[env, log](value: str) -> null | IoError:
  r <= show[env.with([f'LSC_EW_A=${value}', f'HOME=/ew/${value}']), log]()
  r!
  null

fn main[env, log, task]() -> null | IoError:
  _ <= log.out("-- real")
  a <= show[env, log]()
  a!
  _ <= log.out("-- with")
  b <= show[env.with(["LSC_EW_A=changed", "HOME=/ew/home", "XDG_CONFIG_HOME=/ew/config", "TMPDIR=/ew/tmp/"]), log]()
  b!
  _ <= log.out("-- nested")
  c <= nested[env.with(["LSC_EW_A=outer", "HOME=/ew/outer"]), log]()
  c!
  _ <= log.out("-- computed")
  d <= computed[env, log]("made")
  d!
  _ <= log.out("-- task")
  h = task show[env.with(["LSC_EW_A=task"]), log]()
  e <= h
  e!
  _ <= log.out("-- after")
  f <= show[env, log]()
  f!
  null
"#;

const REAL: &str = "A=real\nB=unset\nrawA=4\nlist LSC_EW_A=real\nlist LSC_EW_Z=z\nhome=/real/home\nconfig=/real/home/.config\ntemp=/tmp\n";

#[test]
fn the_reads_see_the_changed_entries() {
    let dir = fresh("reads");
    let exe = built(&dir, READS);
    let out = run(&exe, &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let want = [
        "-- real\n",
        REAL,
        "-- with\n",
        // A changed name leaves its place in the snapshot and comes after
        // the entries the `with` leaves alone, as `proc.start`'s `env:`
        // entries do.
        "A=changed\nB=unset\nrawA=7\nlist LSC_EW_Z=z\nlist LSC_EW_A=changed\n",
        "home=/ew/home\nconfig=/ew/config\ntemp=/ew/tmp\n",
        "-- nested\n",
        "A=inner\nB=b\nrawA=5\nlist LSC_EW_Z=z\nlist LSC_EW_A=inner\nlist LSC_EW_B=b\n",
        "home=/ew/outer\nconfig=/ew/outer/.config\ntemp=/tmp\n",
        "-- computed\n",
        "A=made\nB=unset\nrawA=4\nlist LSC_EW_Z=z\nlist LSC_EW_A=made\n",
        "home=/ew/made\nconfig=/ew/made/.config\ntemp=/tmp\n",
        "-- task\n",
        "A=task\nB=unset\nrawA=4\nlist LSC_EW_Z=z\nlist LSC_EW_A=task\n",
        "home=/real/home\nconfig=/real/home/.config\ntemp=/tmp\n",
        "-- after\n",
        REAL,
    ]
    .concat();
    assert_eq!(text(&out.stdout), want, "{}", text(&out.stderr));
}

const CHILDREN: &str = r#"fn relevant(out: Bytes) -> str:
  let kept = ""
  for line in out.textLossy().split("\n"):
    if line.startsWith("LSC_EW_") or line.startsWith("HOME="):
      now kept = kept + line + ";"
  kept

fn children[env, proc, log](file: str) -> null | IoError:
  // proc.start with `inherit: true`: the child writes what it got to `file`.
  started <= proc.start(
    "/bin/sh"
    args: ["-c", "echo \"$LSC_EW_A $HOME\" > \"$0\"", file]
    inherit: true
  )
  p = started!
  status <= p.wait()
  _ <= log.out(f'start ${status!}')
  all <= proc.output("/usr/bin/env", args: [], timeout_ms: 10000, inherit: true)
  _ <= log.out(f'all ${relevant(all!.stdout)}')
  cut <= proc.output(
    "/usr/bin/env"
    args: []
    timeout_ms: 10000
    inherit: true
    unset: ["LSC_EW_Z"]
    env: ["LSC_EW_C=given", "HOME=/given"]
  )
  _ <= log.out(f'cut ${relevant(cut!.stdout)}')
  listed <= proc.output("/usr/bin/env", args: [], timeout_ms: 10000, inherit: ["LSC_EW_A", "HOME"])
  _ <= log.out(f'listed ${listed!.stdout.textLossy()}')
  null

fn nested[env, proc, log](file: str) -> null | IoError:
  r <= children[env.with(["LSC_EW_A=inner"]), proc, log](file)
  r!
  null

fn main[env, proc, log, args]() -> null | IoError:
  given = args.list()
  r <= nested[env.with(["LSC_EW_A=outer", "HOME=/ew/child"]), proc, log](given.get(0) ?: "")
  r!
  real <= proc.output("/usr/bin/env", args: [], timeout_ms: 10000, inherit: true)
  _ <= log.out(f'real ${relevant(real!.stdout)}')
  null
"#;

#[test]
fn a_child_that_inherits_gets_the_changed_entries() {
    let dir = fresh("children");
    let exe = built(&dir, CHILDREN);
    let file = dir.join("child.txt");
    let out = run(&exe, &[file.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let want = [
        "start 0\n",
        "all LSC_EW_Z=z;HOME=/ew/child;LSC_EW_A=inner;\n",
        // `env:`'s entries come last, in their order.
        "cut LSC_EW_A=inner;LSC_EW_C=given;HOME=/given;\n",
        "listed HOME=/ew/child\nLSC_EW_A=inner\n\n",
        // The snapshot keeps the order this test's `Command` gave it.
        "real HOME=/real/home;LSC_EW_A=real;LSC_EW_Z=z;\n",
    ]
    .concat();
    assert_eq!(text(&out.stdout), want, "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "inner /ew/child\n");
}

const OTHER_PATHS: &str = r#"fn startTo[env, proc, fs.write](file: str) -> null | IoError:
  started <= proc.start("/usr/bin/env", args: [], inherit: ["LSC_EW_A", "HOME"], stdout: file)
  p = started!
  status <= p.wait()
  _ = status!
  null

fn mapped[env, proc, log]() -> null | IoError:
  outs = ["LSC_EW_A"].map(name => proc.output("/usr/bin/env", args: [], timeout_ms: 10000, inherit: [name]).await)
  for out in outs:
    _ <= log.out(f'closure ${out!.stdout.textLossy().trim()}')
  null

fn nul[env, proc, log]() -> null | IoError:
  _ <= log.out(f'value ${(env.get("LSC_EW_A")! ?: "").length()}')
  r <= proc.output("/usr/bin/env", args: [], timeout_ms: 10000, inherit: true)
  _ <= log.out(f'start fails ${r is IoError}')
  null

fn nulText() -> str:
  "\u{0}"

fn main[env, proc, log, fs.write, args, task]() -> null | IoError:
  dir = args.list().get(0) ?: ""
  a <= startTo[env.with(["LSC_EW_A=redirected"]), proc, fs.write.under(dir)](dir + "/out.txt")
  a!
  b <= mapped[env.with(["LSC_EW_A=closure"]), proc, log]()
  b!
  t = task mapped[env.with(["LSC_EW_A=tasked"]), proc, log]()
  c <= t
  c!
  d <= nul[env.with([f'LSC_EW_A=a${nulText()}b']), proc, log]()
  d!
  null
"#;

/// The `env` value reaches a start through a redirect checked by a
/// narrowed `fs.write` (its value comes after `env`'s), a closure, and a
/// task; a value computed with a NUL reads back whole, and a child that
/// would inherit it does not start.
#[test]
fn the_changed_entries_reach_children_on_other_paths() {
    let dir = fresh("other-paths");
    let exe = built(&dir, OTHER_PATHS);
    let out = run(&exe, &[dir.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let want = "closure LSC_EW_A=closure\nclosure LSC_EW_A=tasked\nvalue 3\nstart fails true\n";
    assert_eq!(text(&out.stdout), want, "{}", text(&out.stderr));
    let got = std::fs::read_to_string(dir.join("out.txt")).unwrap();
    assert_eq!(got, "HOME=/real/home\nLSC_EW_A=redirected\n");
}

const LOWERING_PATHS: &str = r#"fn relevant(out: Bytes) -> str:
  let kept = ""
  for line in out.textLossy().split("\n"):
    if line.startsWith("LSC_EW_") or line.startsWith("HOME="):
      now kept = kept + line + ";"
  kept

fn childA[env, proc]() -> str | IoError:
  out <= proc.output("/usr/bin/env", args: [], timeout_ms: 10000, inherit: ["LSC_EW_A"])
  out!.stdout.textLossy().trim()

interface Runner:
  fn run[env, proc](self) -> str | IoError

struct Child impl Runner:
  name: str

  fn run[env, proc](self) -> str | IoError:
    got <= childA()
    self.name + " " + got!

fn viaInterface[env, proc](r: Runner) -> str | IoError:
  got <= r.run()
  got

fn viaBound<T fits Runner>[env, proc](r: T) -> str | IoError:
  got <= r.run()
  got

fn withChild[env, proc](body: (str) -> str) -> str | IoError:
  got <= childA()
  body(got!)

fn readA[env]() -> str:
  value = env.get("LSC_EW_A") catch null
  if value is str: return value
  "unset"

fn withEnv[env](body: (str) -> str) -> str:
  body(readA())

fn values[env]() -> Seq<str>:
  yield readA()

fn flagged[env, proc](flag: bool) -> str | IoError:
  out <= proc.output("/usr/bin/env", args: [], timeout_ms: 10000, inherit: flag, env: ["LSC_EW_C=given"])
  relevant(out!.stdout)

fn main[env, proc, log]() -> null | IoError:
  a <= viaInterface[env.with(["LSC_EW_A=iface"]), proc](Child(name: "interface") as Runner)
  _ <= log.out(a!)
  b <= viaBound[env.with(["LSC_EW_A=bound"]), proc](Child(name: "bound"))
  _ <= log.out(b!)
  c <= withChild[env.with(["LSC_EW_A=block"]), proc](): text => "block " + text
  _ <= log.out(c!)
  d = withEnv[env.with(["LSC_EW_A=region"])](): text => "region " + text
  _ <= log.out(d)
  let generated = ""
  for v in values[env.with(["LSC_EW_A=generated"])]():
    now generated = generated + v
  _ <= log.out("generator " + generated)
  flag = env.list().length() >= 0
  e <= flagged[env.with(["LSC_EW_A=flag"]), proc](flag)
  _ <= log.out(f'flag true ${e!}')
  f <= flagged[env.with(["LSC_EW_A=flag"]), proc](not flag)
  _ <= log.out(f'flag false ${f!}')
  null
"#;

/// The `env` value reaches a child, or a read, through an interface
/// value's method, a type parameter's bound, a block call's region, a
/// generator, and an `inherit:` whose `bool` is known only at run time.
#[test]
fn the_changed_entries_reach_every_lowering_path() {
    let dir = fresh("lowering-paths");
    let exe = built(&dir, LOWERING_PATHS);
    let out = run(&exe, &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let want = [
        "interface LSC_EW_A=iface\n",
        "bound LSC_EW_A=bound\n",
        "block LSC_EW_A=block\n",
        "region region\n",
        "generator generated\n",
        "flag true HOME=/real/home;LSC_EW_Z=z;LSC_EW_A=flag;LSC_EW_C=given;\n",
        "flag false LSC_EW_C=given;\n",
    ]
    .concat();
    assert_eq!(text(&out.stdout), want, "{}", text(&out.stderr));
}

const OPTIONAL_CALLS: &str = r#"struct Probe:
  name: str

  fn seen[env](self) -> int:
    value = env.get("LSC_EW_A") catch null
    if value is str: return value.length()
    0

  fn missing[fs.read](self, path: str) -> bool:
    info <= fs.info(path)
    info is IoError

fn main[env, fs.read, log]():
  pad = "x".repeat(200)
  let n = 0
  let gone = 0
  let i = 0
  while i < 2000:
    r: Probe | null = if i % 2 == 0: Probe(name: "p") else: null
    got = r?.seen[env.with([f'LSC_EW_A=${i}-${pad}'])]()
    if got is int: now n = n.add(got, saturate)
    m <= r?.missing[fs.read.under(f'/lsc-ew-none-${i}-${pad}')](f'/lsc-ew-none-${i}-${pad}/x')
    if m is bool and m: now gone = gone.add(1, saturate)
    now i = i + 1
  _ <= log.out(f'done ${n} ${gone}')
"#;

/// A `?.` call's narrowings run only where its receiver is present, so
/// their new operands are released there, never where it is null (a release on
/// the null path once freed a block twice).
/// Under `--checked-heap` such a release stops the program.
#[cfg(target_os = "linux")]
#[test]
fn a_null_receivers_narrowing_releases_nothing() {
    let dir = fresh("optional-calls");
    std::fs::write(dir.join("main.lsc"), OPTIONAL_CALLS).unwrap();
    let out =
        lsc(&dir, &["--scheduled", "--target", "x86_64-linux", "--checked-heap", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "checked build: {}", text(&out.stderr));
    let ran = run(&dir.join("main"), &[]);
    assert!(ran.status.success(), "{:?}: {}", ran.status, text(&ran.stderr));
    let n: usize = (0..2000).step_by(2).map(|i: usize| i.to_string().len() + 1 + 200).sum();
    assert_eq!(text(&ran.stdout), format!("done {n} 1000\n"), "{}", text(&ran.stderr));
}

const SERVICE: &str = r#"service HomeReader:
  fn home[env]() -> str:
    value = env.get("HOME") catch null
    if value is str: return value
    "unset"

fn ask[env, log](r: HomeReader):
  h <= r.home()
  _ <= log.out("service " + h)

fn main[env, log, task]():
  r = HomeReader()
  await ask[env.with(["HOME=/ew/service"]), log](r)
  t = task r.home()
  h <= t
  _ <= log.out("whole " + h)
"#;

/// A service method that holds `env` gets the caller's value with each
/// request, as one that holds `fs.write` does
/// (tests/programs/service-method-capability.lsc).
#[test]
fn a_service_method_sees_its_callers_env() {
    let dir = fresh("service");
    let exe = built(&dir, SERVICE);
    let out = run(&exe, &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "service /ew/service\nwhole /real/home\n", "{}", text(&out.stderr));
}

/// The use the feature is for: an `it` block of `lsc test` gives the code
/// under test a changed `HOME` or `XDG_CONFIG_HOME`.
#[test]
fn lsc_test_gives_code_under_test_a_changed_env() {
    let dir = fresh("lsc-test");
    std::fs::write(
        dir.join("config.lsc"),
        "fn configPath[env](app: str) -> str | IoError:\n  dir = env.configDir()!\n  dir + \"/\" + app + \"/config.json\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("config.test.lsc"),
        r#"import lsc/testing.{expectEqual}

it "reads XDG_CONFIG_HOME" [env]:
  path = configPath[env.with(["XDG_CONFIG_HOME=/tmp/lsc-ew-config"])]("app")!
  expectEqual(path, "/tmp/lsc-ew-config/app/config.json")!

it "falls back to HOME" [env]:
  path = configPath[env.with(["HOME=/tmp/lsc-ew-home", "XDG_CONFIG_HOME="])]("app")!
  expectEqual(path, "/tmp/lsc-ew-home/.config/app/config.json")!
"#,
    )
    .unwrap();
    let out = lsc(&dir, &["test", "."]);
    let all = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "{all}");
    // Both ran: `--list` names them.
    let listed = lsc(&dir, &["test", "--list", "."]);
    let names = text(&listed.stdout);
    assert!(names.contains("reads XDG_CONFIG_HOME") && names.contains("falls back to HOME"), "{names}");
}

/// A program that makes no `env.with` passes `env` as no value, as before
/// it: a closure in a program that splits `mem` still calls a helper that
/// reads `env`, and carries no `env` value for it.
#[test]
fn a_program_without_env_with_builds_as_before() {
    let dir = fresh("no-with");
    let source = r#"fn envLength[env](name: str) -> int:
  value = env.get(name) catch null
  if value is str: value.length() else: 0

fn lengths[env](names: List<str>) -> List<int>:
  names.map(name => envLength(name))

fn quota[mem]() -> int:
  mem.budget()

fn main[env, mem, log]():
  _ = quota[mem.split(1024)]()
  _ <= log.out(lengths(["HOME"]).get(0) ?: -1)
"#;
    let exe = built(&dir, source);
    let out = run(&exe, &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "10\n");
}

/// A closure in a program that splits `mem` carries its own copy
/// of a changed `env`: the helper it calls sees the `env.with`'s entry.
#[test]
fn a_closure_in_a_program_that_splits_mem_sees_the_changed_env() {
    let dir = fresh("split-with");
    let source = r#"fn envValue[env](name: str) -> str:
  value = env.get(name) catch null
  if value is str: value else: "unset"

fn values[env](names: List<str>) -> List<str>:
  names.map(name => envValue(name))

fn quota[mem]() -> int:
  mem.budget()

fn main[env, mem, log]():
  _ = quota[mem.split(1024)]()
  _ <= log.out(values[env.with(["LSC_EW_A=split"])](["LSC_EW_A"]).get(0) ?: "none")
"#;
    let exe = built(&dir, source);
    let out = run(&exe, &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "split\n");
}

fn caller(entries: &str) -> String {
    format!(
        "fn show[env, log]():\n  _ <= log.out(env.list().length())\n\nfn main[env, log]():\n  await show[env.with({entries}), log]()\n"
    )
}

#[test]
fn the_checker_refuses_an_entry_that_is_no_name_and_value() {
    let help = Some("help: write each entry as `\"NAME=value\"`");
    refused("no-equals", &caller(r#"["NOEQUALS"]"#), "`env.with` entry \"NOEQUALS\" has no `=`", help);
    refused("empty-name", &caller(r#"["=x"]"#), "`env.with` entry \"=x\" has an empty name", help);
    refused(
        "nul",
        &caller(r#"["A\u{0}B=1"]"#),
        "`env.with` entry holds a NUL byte, which no environment entry can hold",
        None,
    );
    refused(
        "nul-value",
        &caller(r#"["A=1\u{0}2"]"#),
        "`env.with` entry holds a NUL byte, which no environment entry can hold",
        None,
    );
    refused("twice", &caller(r#"["A=1", "B=2", "A=3"]"#), "`env.with` sets `A` twice", None);
}

#[test]
fn the_checker_refuses_entries_that_are_not_written_out() {
    let help = Some("write the entries in the call, as `env.with([\"HOME=/tmp/x\", f'TMPDIR=${dir}'])`");
    let message = "`env.with` takes its entries written out as a list";
    let listed = "fn show[env, log]():\n  _ <= log.out(env.list().length())\n\nfn main[env, log]():\n  entries = [\"A=1\"]\n  await show[env.with(entries), log]()\n";
    refused("variable", listed, message, help);
    refused("spread", &caller(r#"["A=1", ...["B=2"]]"#), message, help);
    refused(
        "computed-name",
        &caller(r#"[f'${"A"}=1']"#),
        "`env.with` entry has no `NAME=` written before its first `${`",
        help,
    );
    refused("not-text", &caller("[1]"), message, help);
}

#[test]
fn env_with_needs_the_whole_env_in_a_call_list() {
    refused(
        "signature",
        "fn show[env.with([\"A=1\"])]():\n  pass\n\nfn main():\n  pass\n",
        "`env.with(...)` is only allowed in a call's capability list",
        None,
    );
    refused(
        "not-held",
        "fn show[env, log]():\n  _ <= log.out(env.list().length())\n\nfn pass_on[log]():\n  await show[env.with([\"A=1\"]), log]()\n\nfn main[log]():\n  await pass_on[log]()\n",
        "`pass_on` does not hold `env`",
        None,
    );
    // A `with` of a `with` is a whole `env` too: it compiles.
    let dir = fresh("nested-check");
    let source = "fn show[env, log]():\n  _ <= log.out(env.list().length())\n\nfn inner[env, log]():\n  await show[env.with([\"A=2\"]), log]()\n\nfn main[env, log]():\n  await inner[env.with([\"A=1\"]), log]()\n";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}

#[test]
fn the_node_target_refuses_it_at_compile_time() {
    let dir = fresh("node");
    std::fs::write(dir.join("main.lsc"), caller(r#"["A=1"]"#)).unwrap();
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.js"]);
    assert!(!out.status.success(), "the node build succeeded");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("`env.with` is native only for now"), "{stderr}");
    assert!(stderr.contains("help: build for native Linux or macOS"), "{stderr}");
    assert!(!dir.join("main.js").exists(), "the node build wrote main.js");
}
