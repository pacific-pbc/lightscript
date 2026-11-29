//! `proc.start(..., nice: n)` and `proc.output(..., nice: n)` (the proc
//! library's start settings): the
//! child starts with nice value `n`, set in the child before it executes
//! (setpriority), so its first instruction already runs at that priority.
//! `nice:` takes an `int | null`; `null`, its default, keeps this
//! program's.
//!
//! 1. Each form: a literal, `null` written and left out, an `int | null`
//!    holding an int and holding `null`, under `proc.only`, and
//!    `proc.output`'s, each read back by the child itself (`ps -o ni=`).
//!    The harness runs the program one above its own nice value, so the
//!    default is seen as that, not as an unchanged value, and each value
//!    asked for is above it: one up from there for each form, each 19 at
//!    most (`values_above`), so five different ones from a nice value of
//!    13 down, fewer above that. At 19 (our CI runs
//!    its tests there) a value given and the default both read 19, so
//!    that run checks only that each form starts its child; item 2's
//!    refusal still shows the child's own step runs.
//! 2. Without privilege a value below this program's is refused: a
//!    `PermissionError` that names `nice:`, and no program runs (its
//!    marker file is never made). As root the kernel allows it, so the
//!    refusal half says so on standard error and passes there.
//! 3. A value outside -20..19, which Linux would clamp, is an
//!    `InvalidError` and starts nothing, a value past int32 too.
//! 4. The checker: `nice:` takes an `int | null`; a misnamed label
//!    (`priority:`) says to write `nice:`; node refuses `nice:` on both
//!    calls by name, and takes `nice: null`.
//! 5. Under `env.with`, a child that inherits gets the changed entry and
//!    its `nice:` together (the start packet holds both, at different
//!    words), and a refused or out-of-range `nice:` still starts nothing.
//! 6. Beside `confine:` the confined child runs at its value; a refused
//!    `nice:` beside `confine:` or `contain: true` names `nice:`, never
//!    the other label, starts nothing, and gives back what it took.
//!
//! Items 1, 2, 3 and 5 run on Linux and macOS (each child, and the
//! harness for its own value, read the nice value with `ps -o ni=`, which
//! procps and BSD `ps` both take); item 6 is Linux only, as `contain:` is.
//! `the_programs_build_for_macos` builds every program for arm64 macOS on
//! any host.
#![cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code, unused_imports))]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, under this test binary's temporary
/// directory. It is never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_start_nice")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built with `lsc build --dev` (and `extra` flags) into `dir`.
fn built(dir: &Path, source: &str, extra: &[&str]) -> Result<PathBuf, String> {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let mut args = vec!["build", "--dev"];
    args.extend_from_slice(extra);
    args.extend_from_slice(&[src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    let out = lsc(&args);
    if out.status.success() { Ok(exe) } else { Err(text(&out.stderr)) }
}

/// `program` run under `nice -n <niced>`, which fails after 60 seconds.
fn run_niced(program: &Path, niced: i32) -> Output {
    let mut cmd = Command::new("nice");
    cmd.arg("-n").arg(niced.to_string()).arg(program);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(60)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 60 seconds");
        }
    }
}

/// The nice value the child wrote to `dir/name`, trimmed.
fn read_nice(dir: &Path, name: &str) -> String {
    let path = dir.join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).trim().to_string()
}

/// This test process's own nice value, as `ps -o ni=` gives it, on Linux
/// and macOS.
fn own_nice() -> i32 {
    let out = Command::new("ps").args(["-o", "ni=", "-p", &std::process::id().to_string()]).output().unwrap();
    text(&out.stdout).trim().parse().unwrap_or_else(|e| panic!("ps -o ni=: {e}: {:?}", text(&out.stdout)))
}

fn is_root() -> bool {
    let out = Command::new("id").arg("-u").output().unwrap();
    text(&out.stdout).trim() == "0"
}

/// The program of item 1: each form of `nice:`, each child writing its
/// own nice value to a file of `dir`; `v` holds the five values asked
/// for, in order: the literal, the held one, under `proc.only`, beside
/// other labels, and `proc.output`'s.
fn forms_program(dir: &Path, v: [i32; 5]) -> String {
    format!(
        r#"
fn report(label: str, started: Process | IoError) -> null:
  if started is IoError:
    print(label + ": " + started.message)
    return null
  null

fn waited[proc](label: str, started: Process | IoError) -> null:
  report(label, started)
  if started is Process:
    s <= started.wait()
    if s is IoError: print(label + ": " + s.message)
  null

fn shown(name: str) -> List<str>:
  ["-c", "ps -o ni= -p $$ > {dir}/" + name]

fn niced[proc](name: str, n: int | null) -> null:
  p <= proc.start("/bin/sh", args: shown(name), nice: n)
  await waited(name, p)

fn main[proc]():
  a <= proc.start("/bin/sh", args: shown("literal"), nice: {v0})
  await waited("literal", a)
  b <= proc.start("/bin/sh", args: shown("omitted"))
  await waited("omitted", b)
  c <= proc.start("/bin/sh", args: shown("null"), nice: null)
  await waited("null", c)
  await niced("held", {v1})
  await niced("held-null", null)
  await niced[proc.only("/bin/sh")]("narrowed", {v2})
  d <= proc.start("/bin/sh", args: shown("labels"), cwd: "/", contain: false, nice: {v3})
  await waited("labels", d)
  out <= proc.output("/bin/sh", args: ["-c", "ps -o ni= -p $$"], timeout_ms: 20000, nice: {v4})
  if out:
    | is IoError: print("output: " + out.message)
    | else: print("output " + out.stdout.textLossy().trim())
  plain <= proc.output("/bin/sh", args: ["-c", "ps -o ni= -p $$"], timeout_ms: 20000)
  if plain:
    | is IoError: print("plain: " + plain.message)
    | else: print("plain " + plain.stdout.textLossy().trim())
"#,
        dir = dir.display(),
        v0 = v[0],
        v1 = v[1],
        v2 = v[2],
        v3 = v[3],
        v4 = v[4],
    )
}

/// The five values item 1 asks for above `base`: `base + 1` up, each 19
/// at most.
fn values_above(base: i32) -> [i32; 5] {
    let mut v = [19; 5];
    for (i, value) in v.iter_mut().enumerate() {
        *value = (base + 1 + i as i32).min(19);
    }
    v
}

/// Item 1.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn nice_sets_the_childs_nice_value_in_each_form() {
    // The program runs one above this test's own nice value, which a
    // build host's runner may already have raised (one runner runs at 10,
    // our CI at 19), and each value it asks for is above that where there
    // is room (`values_above`).
    let own = own_nice();
    let base = (own + 1).min(19);
    let v = values_above(base);
    if base == 19 {
        eprintln!(
            "proc_start_nice: running at nice {own}, so a value given and the default both read 19: \
             this run checks only that each form starts its child"
        );
    }
    let dir = fresh("forms");
    let exe = built(&dir, &forms_program(&dir, v), &[]).unwrap_or_else(|e| panic!("build: {e}"));
    let out = run_niced(&exe, base - own);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    assert_eq!(text(&out.stdout), format!("output {}\nplain {base}\n", v[4]), "{}", text(&out.stderr));
    let base = base.to_string();
    let v = v.map(|n| n.to_string());
    for (name, expected) in [
        ("literal", v[0].as_str()),
        ("omitted", base.as_str()),
        ("null", base.as_str()),
        ("held", v[1].as_str()),
        ("held-null", base.as_str()),
        ("narrowed", v[2].as_str()),
        ("labels", v[3].as_str()),
    ] {
        assert_eq!(read_nice(&dir, name), expected, "{name}");
    }
}

/// The program of items 2 and 3: each start would make a marker file of
/// `dir`; none may.
fn refused_program(dir: &Path) -> String {
    format!(
        r#"
fn tried[proc](name: str, n: int | null) -> null:
  p <= proc.start("/bin/sh", args: ["-c", "touch {dir}/" + name], nice: n)
  if p:
    | is PermissionError: print(name + " permission: " + p.message)
    | is InvalidError: print(name + " invalid: " + p.message)
    | is IoError: print(name + " other: " + p.message)
    | else:
      _ <= p.wait()
      print(name + " started")
  null

fn main[proc]():
  await tried("below", 1)
  await tried("high", 20)
  await tried("low", -21)
  await tried("huge", 1.shiftLeft(40, wrap))
  out <= proc.output("/bin/sh", args: ["-c", "touch {dir}/output"], timeout_ms: 20000, nice: 1)
  if out is IoError: print("output: " + out.message)
"#,
        dir = dir.display(),
    )
}

/// Items 2 and 3.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn nice_refuses_below_ours_and_out_of_range_and_starts_nothing() {
    let dir = fresh("refused");
    let exe = built(&dir, &refused_program(&dir), &[]).unwrap_or_else(|e| panic!("build: {e}"));
    let out = run_niced(&exe, 5);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let stdout = text(&out.stdout);
    let range = "nice: the nice value must be in -20..19";
    for name in ["high", "low", "huge"] {
        let line = format!("{name} invalid: proc.start \"/bin/sh\": {range}\n");
        assert!(stdout.contains(&line), "{name}: {stdout}");
        assert!(!dir.join(name).exists(), "{name} ran");
    }
    if is_root() {
        eprintln!(
            "proc_start_nice: running as root, which may lower a nice value: the refusal is not checked"
        );
        return;
    }
    let denied = "proc.start \"/bin/sh\": nice: a value below this process's nice value needs privilege (setpriority: permission denied)";
    assert!(stdout.contains(&format!("below permission: {denied}\n")), "{stdout}");
    assert!(stdout.contains(&format!("output: {denied}\n")), "{stdout}");
    assert!(!dir.join("below").exists(), "the refused child ran");
    assert!(!dir.join("output").exists(), "proc.output's refused child ran");
}

/// The program of item 5: under an `env.with` link, each child that
/// inherits gets both the changed entry and its `nice:`; `v` is the value
/// asked for (`values_above`), `below` one under the program's own.
fn with_env_program(dir: &Path, v: i32, below: i32) -> String {
    format!(
        r#"
fn shown(name: str) -> List<str>:
  ["-c", "n=$(ps -o ni= -p $$); echo \"$LSC_NICE_ENV\" $n > {dir}/" + name]

fn tried[proc](name: str, started: Process | IoError) -> null:
  if started:
    | is PermissionError: print(name + " permission: " + started.message)
    | is InvalidError: print(name + " invalid: " + started.message)
    | is IoError: print(name + " other: " + started.message)
    | else:
      s <= started.wait()
      if s is IoError: print(name + ": " + s.message)
  null

fn children[env, proc]() -> null:
  a <= proc.start("/bin/sh", args: shown("niced"), inherit: true, nice: {v})
  await tried("niced", a)
  b <= proc.start("/bin/sh", args: shown("plain"), inherit: true)
  await tried("plain", b)
  c <= proc.start("/bin/sh", args: shown("labels"), inherit: true, cwd: "/", contain: false, nice: {v})
  await tried("labels", c)
  d <= proc.start("/bin/sh", args: shown("below"), inherit: true, nice: {below})
  await tried("below", d)
  e <= proc.start("/bin/sh", args: shown("high"), inherit: true, nice: 20)
  await tried("high", e)
  out <= proc.output("/bin/sh", args: ["-c", "n=$(ps -o ni= -p $$); echo \"$LSC_NICE_ENV\" $n"], timeout_ms: 20000, inherit: true, nice: {v})
  if out:
    | is IoError: print("output: " + out.message)
    | else: print("output " + out.stdout.textLossy().trim())
  null

fn main[env, proc]():
  await children[env.with(["LSC_NICE_ENV=changed"]), proc]()
"#,
        dir = dir.display(),
        v = v,
        below = below,
    )
}

/// Item 5: `nice:` and an `env.with` change reach the same child
/// together, through `proc.start` with `nice:` alone and beside other
/// labels, and `proc.output`; a refused or out-of-range `nice:` under
/// `env.with` still starts nothing. The start packet holds the `env`
/// value at 128 and the nice value at 136 (runtime/processes.lsc,
/// `startPacket`): read at the wrong place, one would be taken for the
/// other.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn nice_and_a_changed_env_reach_the_child_together() {
    let own = own_nice();
    let base = (own + 1).min(19);
    let v = values_above(base)[0];
    let dir = fresh("with-env");
    // The program runs at `base`, 1 or more, so `base - 1` is below it.
    let exe = built(&dir, &with_env_program(&dir, v, base - 1), &[]).unwrap_or_else(|e| panic!("build: {e}"));
    let out = run_niced(&exe, base - own);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains(&format!("output changed {v}\n")), "{stdout}");
    assert_eq!(read_nice(&dir, "niced"), format!("changed {v}"));
    assert_eq!(read_nice(&dir, "plain"), format!("changed {base}"));
    assert_eq!(read_nice(&dir, "labels"), format!("changed {v}"));
    let range = "nice: the nice value must be in -20..19";
    assert!(stdout.contains(&format!("high invalid: proc.start \"/bin/sh\": {range}\n")), "{stdout}");
    assert!(!dir.join("high").exists(), "the out-of-range child ran");
    if is_root() {
        eprintln!(
            "proc_start_nice: running as root, which may lower a nice value: the refusal is not checked"
        );
        return;
    }
    let denied = "proc.start \"/bin/sh\": nice: a value below this process's nice value needs privilege (setpriority: permission denied)";
    assert!(stdout.contains(&format!("below permission: {denied}\n")), "{stdout}");
    assert!(!dir.join("below").exists(), "the refused child ran");
}

/// The program of item 6: `nice:` beside `confine:` and `contain:`, the
/// labels whose own failure codes the parent tells apart from `nice:`'s
/// (runtime/processes.lsc, `startCall`). `v` is asked for and allowed,
/// `below` is under the program's own and refused; `rounds` refused
/// contained starts then show that each gives back what it took.
fn beside_program(dir: &Path, v: i32, below: i32, rounds: i32) -> String {
    format!(
        r#"
fn tried[proc](name: str, started: Process | IoError) -> null:
  if started:
    | is PermissionError: print(name + " permission: " + started.message)
    | is IoError: print(name + " other: " + started.message)
    | else:
      s <= started.wait()
      if s is IoError:
        print(name + ": " + s.message)
      else:
        print(name + " ran")
  null

fn refusedMany[proc](rounds: int) -> int:
  let refused = 0
  let i = 0
  while i < rounds:
    c <= proc.start("/bin/true", args: [], contain: true, nice: {below})
    if c is PermissionError: now refused = refused.add(1, saturate)
    now i = i.add(1, saturate)
  refused

fn main[proc, mem]():
  grants = proc.grantsOf(["fs", "proc", "env"], best_effort: true)
  if grants is IoError:
    print("grants: " + grants.message)
    return
  a <= proc.start("/bin/sh", args: ["-c", "n=$(ps -o ni= -p $$); echo $n > {dir}/confined"], confine: grants, nice: {v})
  await tried("confined", a)
  b <= proc.start("/bin/sh", args: ["-c", "touch {dir}/confined-below"], confine: grants, nice: {below})
  await tried("confined-below", b)
  c <= proc.start("/bin/sh", args: ["-c", "touch {dir}/contained-below"], contain: true, nice: {below})
  await tried("contained-below", c)
  _ <= refusedMany(50)
  before = mem.taken()
  refused <= refusedMany({rounds})
  grew = mem.taken().sub(before, saturate)
  print(f'refused ${{refused}} of {rounds}, grew under 2 MiB ${{grew < 2097152}}')
"#,
        dir = dir.display(),
        v = v,
        below = below,
        rounds = rounds,
    )
}

/// Item 6: `nice:` beside `confine:` runs the confined child at its value;
/// a refused `nice:` beside `confine:` or `contain: true` is the
/// `PermissionError` that names `nice:`, never the other label's failure,
/// and starts nothing; and refused contained starts give back the heap
/// they took (the cgroup path), so 1,000 of them grow it by less than 2
/// MiB where each kept 4 KiB would grow it by about 4.
#[cfg(target_os = "linux")]
#[test]
fn nice_beside_confine_and_contain() {
    let own = own_nice();
    let base = (own + 1).min(19);
    let v = values_above(base)[1];
    let dir = fresh("beside");
    let exe =
        built(&dir, &beside_program(&dir, v, base - 1, 1000), &[]).unwrap_or_else(|e| panic!("build: {e}"));
    let out = run_niced(&exe, base - own);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("confined ran\n"), "{stdout}");
    assert_eq!(read_nice(&dir, "confined"), v.to_string());
    if is_root() {
        eprintln!(
            "proc_start_nice: running as root, which may lower a nice value: the refusals are not checked"
        );
        return;
    }
    let denied = "proc.start \"/bin/sh\": nice: a value below this process's nice value needs privilege (setpriority: permission denied)";
    assert!(stdout.contains(&format!("confined-below permission: {denied}\n")), "{stdout}");
    assert!(!dir.join("confined-below").exists(), "the refused confined child ran");
    assert!(!dir.join("contained-below").exists(), "the refused contained child ran");
    if stdout.contains("contained-below other: proc.start \"/bin/sh\": contain: ") {
        let required = std::env::var_os("LSC_REQUIRE_CGROUP").is_some_and(|v| v == "1");
        assert!(!required, "contain: is not available here, and LSC_REQUIRE_CGROUP=1 is set: {stdout}");
        eprintln!("proc_start_nice: contain: is not available here: the contained refusal is not checked");
        return;
    }
    assert!(stdout.contains(&format!("contained-below permission: {denied}\n")), "{stdout}");
    assert!(stdout.contains("refused 1000 of 1000, grew under 2 MiB true\n"), "{stdout}");
}

fn checked(name: &str, source: &str) -> (bool, String) {
    let dir = fresh(name);
    let src = dir.join("check.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    (out.status.success(), text(&out.stderr))
}

fn refused(name: &str, source: &str, expected: &str) {
    let (passed, stderr) = checked(name, source);
    assert!(!passed && stderr.contains(expected), "{source}\nexpected {expected:?}, got:\n{stderr}");
}

fn passed(name: &str, source: &str) {
    let (passed, stderr) = checked(name, source);
    assert!(passed, "{source}\n{stderr}");
}

fn start(rest: &str) -> String {
    format!(
        "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: []{rest})\n  _ <= p!.wait()\n  null\n"
    )
}

fn output(rest: &str) -> String {
    format!(
        "fn main[proc]() -> null | IoError:\n  o <= proc.output(\"/bin/true\", args: [], timeout_ms: 1000{rest})\n  _ = o!\n  null\n"
    )
}

/// Item 4, the checker.
#[test]
fn the_checker_holds_nice() {
    passed("start", &start(", nice: 10"));
    passed("start-null", &start(", nice: null"));
    passed("start-negative", &start(", nice: -5"));
    passed(
        "start-held",
        "fn f[proc](n: int | null) -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: [], nice: n)\n  _ <= p!.wait()\n  null\nfn main(): pass\n",
    );
    passed("output", &output(", nice: 10"));
    refused("start-text", &start(", nice: \"10\""), "`nice:` takes an `int | null`");
    refused("start-bool", &start(", nice: true"), "`nice:` takes an `int | null`");
    refused("output-text", &output(", nice: \"10\""), "`nice:` takes an `int | null`");
    refused("start-priority", &start(", priority: 10"), "write `nice: 10`");
    refused("output-priority", &output(", priority: 10"), "write `nice: 10`");
    refused("start-twice", &start(", nice: 1, nice: 2"), "`nice:` is given twice");
}

/// `source` built for node: whether it built, and its standard error.
fn node_built(name: &str, source: &str) -> (bool, String) {
    let dir = fresh(name);
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let script = dir.join("main.mjs");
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
    (out.status.success(), text(&out.stderr))
}

/// Item 4, node: `nice:` is refused by name with a help line on both
/// calls, and `nice: null`, or none, builds.
#[test]
fn node_refuses_nice_by_name() {
    let refusal = "`nice:` is native only: node cannot set it on a child before the child runs";
    let help =
        "help: build for native Linux or macOS, or keep `nice:` out of the code the node target builds";
    for (name, source) in [("node-start", start(", nice: 10")), ("node-output", output(", nice: 10"))] {
        let (ok, stderr) = node_built(name, &source);
        assert!(!ok && stderr.contains(refusal) && stderr.contains(help), "{name}: {stderr}");
        // The error points at the user's call on line 2, not into
        // `proc.output`'s hidden module (compiler/lsc2/js.lsc,
        // `jsFlaggedOutput`).
        assert!(stderr.contains("main.lsc:2:"), "{name}: {stderr}");
    }
    for (name, source) in [
        ("node-start-null", start(", nice: null")),
        ("node-start-none", start("")),
        ("node-output-null", output(", nice: null")),
        ("node-output-none", output("")),
    ] {
        let (ok, stderr) = node_built(name, &source);
        assert!(ok, "{name}: {stderr}");
    }
}

/// macOS runs the same child step; its programs build for arm64 macOS
/// (`nice:` on both calls, each form).
#[test]
fn the_programs_build_for_macos() {
    for (name, source) in [
        ("mac-forms", forms_program(Path::new("/tmp"), values_above(0))),
        ("mac-refused", refused_program(Path::new("/tmp"))),
        ("mac-with-env", with_env_program(Path::new("/tmp"), 5, 0)),
        ("mac-beside", beside_program(Path::new("/tmp"), 5, 0, 10)),
    ] {
        let dir = fresh(name);
        built(&dir, &source, &["--target", "arm64-macos"]).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}
