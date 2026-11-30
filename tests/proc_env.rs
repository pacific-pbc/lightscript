//! The port gaps for bash rewrites: `env.list()`, `proc.start` with
//! `inherit:`, `unset:`, `cwd:` and a bare name looked up on `PATH`, and
//! standard error's byte write, here `stdio.error.write(b)`
//! (docs/m8-processes-sockets.md, "Ports from bash", item 6, which names it
//! `log.errBytes`).
//! Each program runs natively, on node, and on node under
//! `tests/golden_node.rs`'s poisoned prelude plus its `PROC_GATES`, as
//! tests/node_proc.rs does; standard output, standard error and the exit
//! status must match byte for byte. Every run starts with an empty
//! environment plus the variables that the test sets, so no output holds a
//! real environment value.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

#[path = "support/readable.rs"]
mod readable;

use std::os::unix::fs::PermissionsExt;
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
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("proc_env").join(format!("{name}-{}", unique()));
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
    same_in(b, vars, None)
}

/// `same`, with each run started in `dir` when it is given.
fn same_in(b: &Built, vars: &[(&str, &str)], dir: Option<&Path>) -> Output {
    let located = |mut cmd: Command| {
        if let Some(dir) = dir {
            cmd.current_dir(dir);
        }
        cmd
    };
    let native = run(located(Command::new(&b.native)), vars);
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let mut cmd = Command::new(node());
        cmd.arg(script);
        let out = run(located(cmd), vars);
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
",
    kind_of!()
);

/// `env.list()` holds a variable that the test set, as `NAME=value`, and
/// every entry has a `=`.
#[test]
fn env_list_holds_a_variable_the_test_set() {
    if !node_available() {
        return;
    }
    let source = "fn main[env, log]():
  let found = false
  let empty = false
  let bad = false
  for entry in env.list():
    if entry == \"LSC_ENV_LIST_PROBE=probe value=with equals\":
      now found = true
    if entry == \"LSC_ENV_LIST_OTHER=\":
      now empty = true
    if not entry.contains(\"=\"):
      now bad = true
  print(f'found: ${found}')
  print(f'empty: ${empty}')
  print(f'bad: ${bad}')
";
    let vars = [("LSC_ENV_LIST_PROBE", "probe value=with equals"), ("LSC_ENV_LIST_OTHER", "")];
    let native = same(&build("envlist", source), &vars);
    assert_eq!(text(&native.stdout), "found: true\nempty: true\nbad: false\n");
}

/// `inherit: true`: the child gets this process's environment, with an
/// `env:` entry replacing the inherited one of the same name and `unset:`
/// removing one. Without `inherit:`, the child still gets only `env:`. A
/// name in `unset:` built at run time that is empty or holds `=` or NUL is
/// kind `invalid`, with a message that quotes it, checked before the
/// program's path.
#[test]
fn inherit_overrides_and_unsets() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, env, log]():
  // node on macOS: CoreFoundation sets __CF_USER_TEXT_ENCODING in node's own
  // environment (docs/m8-processes-sockets.md); the parent here has none.
  p <= proc.start(\"/usr/bin/env\", args: [], env: [\"LSC_B=override\", \"LSC_D=added\"], inherit: true, unset: [\"LSC_C\", \"__CF_USER_TEXT_ENCODING\"])
  _ <= report(\"inherit\", p)
  q <= proc.start(\"/usr/bin/env\", args: [], env: [\"LSC_B=only\"])
  _ <= report(\"default\", q)
  r <= proc.start(\"/usr/bin/env\", args: [], inherit: true, unset: [\"LSC_A\", \"LSC_B\", \"LSC_C\", \"LSC_MISSING\", \"__CF_USER_TEXT_ENCODING\"])
  _ <= report(\"unset all\", r)
  s <= proc.start(\"/usr/bin/env\", args: [], inherit: true, unset: [\"BAD=NAME\"])
  _ <= report(\"bad unset\", s)
  t <= proc.start(\"/usr/bin/env\", args: [], inherit: true, unset: [\"LSC_A\", \"X\\u{{0}}Y\"])
  if t is IoError: print(\"nul unset: \" + kindOf(t) + \" \" + t.message)
  u <= proc.start(\"/no/such/lsc/program\", args: [], unset: [\"LSC_A\", \"\"])
  if u is IoError: print(\"empty unset: \" + kindOf(u) + \" \" + u.message)
"
    );
    let vars = [("LSC_A", "parent-a"), ("LSC_B", "parent-b"), ("LSC_C", "parent-c")];
    let native = same(&build("inherit", &source), &vars);
    assert_eq!(
        text(&native.stdout),
        "inherit out: LSC_A=parent-a\nLSC_B=override\nLSC_D=added\n\ninherit err: \ninherit code: 0\n\
default out: LSC_B=only\n\ndefault err: \ndefault code: 0\n\
unset all out: \nunset all err: \nunset all code: 0\n\
bad unset: unset: \"BAD=NAME\" is not a variable name\n\
nul unset: invalid unset: \"X\\u{0}Y\" is not a variable name\n\
empty unset: invalid unset: \"\" is not a variable name\n"
    );
}

/// A bare name is looked up on the child's `PATH`: the inherited one with
/// `inherit: true`, or the one that `env:` gives. Without either, this
/// process's own `PATH` is never read, and the name is not found. A
/// relative entry and a file that is not executable are skipped. Under
/// `proc.only`, the file found (or the name itself) must be the one held.
/// A name found nowhere names itself and says whether the child had a `PATH`
#[test]
fn a_bare_name_is_found_on_path() {
    if !node_available() {
        return;
    }
    let dir = fresh("path");
    let first = dir.join("first");
    let second = dir.join("second");
    let skipped = dir.join("skipped");
    for (folder, mode, said) in
        [(&skipped, 0o644, "skipped"), (&first, 0o755, "first"), (&second, 0o755, "second")]
    {
        std::fs::create_dir_all(folder).unwrap();
        let stub = folder.join("lsc-path-stub");
        std::fs::write(&stub, format!("#!/bin/sh\necho {said} \"$@\"\n")).unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    let source = format!(
        "{HELPERS}
fn go[proc, env, log](label: str) -> null | IoError:
  p <= proc.start(\"lsc-path-stub\", args: [label], inherit: true)
  <= report(label, p)

fn main[proc, env, log]():
  p <= proc.start(\"lsc-path-stub\", args: [\"inherited\"], inherit: true)
  _ <= report(\"inherited\", p)
  second = env.get(\"LSC_SECOND\") catch null ?: \"\"
  q <= proc.start(\"lsc-path-stub\", args: [\"child\"], env: [\"PATH=\" + second])
  _ <= report(\"child\", q)
  o <= proc.start(\"lsc-path-stub\", args: [\"override\"], env: [\"PATH=\" + second], inherit: true)
  _ <= report(\"override\", o)
  n <= proc.start(\"lsc-path-stub\", args: [\"own\"])
  _ <= report(\"own\", n)
  r <= proc.start(\"lsc-no-such-path-stub\", args: [], inherit: true)
  _ <= report(\"missing\", r)
  allowed = (env.get(\"LSC_FIRST\") catch null ?: \"\") + \"/lsc-path-stub\"
  _ <= go[proc.only(allowed), env, log](\"only found\")
  _ <= go[proc.only(\"lsc-path-stub\"), env, log](\"only name\")
  _ <= go[proc.only(\"/bin/echo\"), env, log](\"only other\")
"
    );
    let search = format!("relative/dir:{}:{}", skipped.display(), first.display());
    let vars = [
        ("PATH", search.as_str()),
        ("LSC_FIRST", first.to_str().unwrap()),
        ("LSC_SECOND", second.to_str().unwrap()),
    ];
    let native = same(&build("path", &source), &vars);
    assert_eq!(
        text(&native.stdout),
        "inherited out: first inherited\n\ninherited err: \ninherited code: 0\n\
child out: second child\n\nchild err: \nchild code: 0\n\
override out: second override\n\noverride err: \noverride code: 0\n\
own: proc.start \"lsc-path-stub\": not found: the child's environment has no PATH; \
give an absolute path, or env: [\"PATH=/usr/bin:/bin\"]\n\
missing: proc.start \"lsc-no-such-path-stub\": not found on the child's PATH\n\
only found out: first only found\n\nonly found err: \nonly found code: 0\n\
only name out: first only name\n\nonly name err: \nonly name code: 0\n\
only other: permission denied\n"
    );
}

/// `cwd:` sets the child's working directory, which `pwd` prints; a folder
/// that does not exist, and the empty string, are an IoError that names the
/// executable and `cwd:`.
#[test]
fn cwd_is_applied() {
    if !node_available() {
        return;
    }
    let dir = fresh("cwd");
    let source = format!(
        "{HELPERS}
fn main[proc, env, log]():
  folder = env.get(\"LSC_CWD\") catch null ?: \"\"
  p <= proc.start(\"/bin/pwd\", args: [\"-P\"], cwd: folder)
  _ <= report(\"cwd\", p)
  q <= proc.start(\"/bin/pwd\", args: [\"-P\"], cwd: folder + \"/missing\")
  _ <= report(\"missing\", q)
  r <= proc.start(\"/bin/pwd\", args: [\"-P\"], cwd: \"\")
  _ <= report(\"empty\", r)
  s <= proc.start(\"/bin/sh\", args: [\"-c\", \"/bin/pwd -P; echo $LSC_CWD_CHILD\"], env: [\"LSC_CWD_CHILD=set\"], cwd: folder)
  _ <= report(\"with env\", s)
"
    );
    let vars = [("LSC_CWD", dir.to_str().unwrap())];
    let native = same(&build("cwd", &source), &vars);
    let shown = dir.display();
    assert_eq!(
        text(&native.stdout),
        format!(
            "cwd out: {shown}\n\ncwd err: \ncwd code: 0\n\
missing: proc.start \"/bin/pwd\": cwd: missing or not a directory\n\
empty: proc.start \"/bin/pwd\": cwd: missing or not a directory\n\
with env out: {shown}\nset\n\nwith env err: \nwith env code: 0\n"
        )
    );
}

/// A relative path with a `/` resolves against this program's working
/// directory, never `cwd:`: `./x` runs `x` from the program's folder while
/// the child's `pwd` is `cwd:`. `.` and `..` components resolve lexically;
/// a missing file is "not found", and a path ending in `/` is "I/O failed".
/// Under `proc.only`, only the resolved absolute path is held, never the
/// text `./x` (docs/m8-processes-sockets.md, "Processes" item 4).
#[test]
fn a_relative_path_resolves_against_the_working_directory() {
    if !node_available() {
        return;
    }
    let dir = fresh("relative");
    let other = dir.join("other");
    let sub = dir.join("sub");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::create_dir_all(&sub).unwrap();
    for (path, said) in [(dir.join("x"), "x"), (sub.join("y"), "y"), (other.join("x"), "decoy")] {
        std::fs::write(&path, format!("#!/bin/sh\necho {said} \"$@\"\n/bin/pwd -P\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let source = format!(
        "{HELPERS}
fn go[proc, log](label: str, path: str) -> null | IoError:
  p <= proc.start(path, args: [label])
  <= report(label, p)

fn main[proc, env, log]():
  here = env.get(\"LSC_HERE\") catch null ?: \"\"
  p <= proc.start(\"./x\", args: [\"dot\"])
  _ <= report(\"dot\", p)
  q <= proc.start(\"sub/y\", args: [\"sub\"])
  _ <= report(\"sub\", q)
  r <= proc.start(\"./x\", args: [\"cwd\"], cwd: here + \"/other\")
  _ <= report(\"cwd\", r)
  s <= proc.start(\"sub/.././x\", args: [\"dots\"])
  _ <= report(\"dots\", s)
  t <= proc.start(\"./missing\", args: [])
  _ <= report(\"missing\", t)
  u <= proc.start(\"./sub/\", args: [])
  _ <= report(\"slash\", u)
  _ <= go[proc.only(here + \"/x\"), log](\"only absolute\", \"./x\")
  _ <= go[proc.only(\"./x\"), log](\"only relative\", \"./x\")
  _ <= go[proc.only(here + \"/sub/y\"), log](\"only other\", \"./x\")
"
    );
    let vars = [("LSC_HERE", dir.to_str().unwrap())];
    let native = same_in(&build("relative", &source), &vars, Some(&dir));
    let here = dir.display();
    assert_eq!(
        text(&native.stdout),
        format!(
            "dot out: x dot\n{here}\n\ndot err: \ndot code: 0\n\
sub out: y sub\n{here}\n\nsub err: \nsub code: 0\n\
cwd out: x cwd\n{here}/other\n\ncwd err: \ncwd code: 0\n\
dots out: x dots\n{here}\n\ndots err: \ndots code: 0\n\
missing: proc.start \"./missing\": not found\n\
slash: I/O failed\n\
only absolute out: x only absolute\n{here}\n\nonly absolute err: \nonly absolute code: 0\n\
only relative: permission denied\n\
only other: permission denied\n"
        )
    );
}

/// A start that fails says `proc.start`, the executable as given, and the
/// cause, with the fix where there is one. It
/// never shows an argument or an `env:` value: each start here passes
/// `SECRET_MARKER_574` in both, and no output holds it.
#[test]
fn a_failed_start_names_the_executable_and_the_cause() {
    if !node_available() {
        return;
    }
    let dir = fresh("failed");
    let plain = dir.join("plain");
    std::fs::write(&plain, "not a program\n").unwrap();
    std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).unwrap();
    let shebang = dir.join("shebang");
    std::fs::write(&shebang, "#!/no/such/lsc-interpreter\n").unwrap();
    std::fs::set_permissions(&shebang, std::fs::Permissions::from_mode(0o755)).unwrap();
    let source = format!(
        "{HELPERS}
fn main[proc, env, log]():
  dir = env.get(\"LSC_DIR\") catch null ?: \"\"
  secret = [\"SECRET_MARKER_574\"]
  hidden = [\"TOKEN=SECRET_MARKER_574\"]
  a <= proc.start(\"true\", args: secret, env: hidden)
  _ <= report(\"no path\", a)
  b <= proc.start(\"lsc-no-such-start\", args: secret, env: [\"PATH=/usr/bin:/bin\", \"TOKEN=SECRET_MARKER_574\"])
  _ <= report(\"not on path\", b)
  c <= proc.start(dir + \"/missing\", args: secret, env: hidden)
  _ <= report(\"missing\", c)
  d <= proc.start(dir + \"/plain\", args: secret, env: hidden)
  _ <= report(\"not executable\", d)
  e <= proc.start(dir, args: secret, env: hidden)
  _ <= report(\"folder\", e)
  f <= proc.start(dir + \"/shebang\", args: secret, env: hidden)
  _ <= report(\"interpreter\", f)
  g <= proc.start(dir + \"/plain/x\", args: secret, env: hidden)
  _ <= report(\"under a file\", g)
  h <= proc.start(\"/bin/pwd\", args: secret, env: hidden, cwd: dir + \"/missing\")
  _ <= report(\"cwd missing\", h)
  i <= proc.start(\"/bin/pwd\", args: secret, env: hidden, cwd: dir + \"/plain\")
  _ <= report(\"cwd file\", i)
"
    );
    let vars = [("LSC_DIR", dir.to_str().unwrap())];
    let native = same(&build("failed", &source), &vars);
    let d = dir.display();
    assert_eq!(
        text(&native.stdout),
        format!(
            "no path: proc.start \"true\": not found: the child's environment has no PATH; \
give an absolute path, or env: [\"PATH=/usr/bin:/bin\"]\n\
not on path: proc.start \"lsc-no-such-start\": not found on the child's PATH\n\
missing: proc.start \"{d}/missing\": not found\n\
not executable: proc.start \"{d}/plain\": permission denied (EACCES)\n\
folder: proc.start \"{d}\": permission denied (EACCES)\n\
interpreter: proc.start \"{d}/shebang\": the file exists, but the interpreter it names was not found\n\
under a file: proc.start \"{d}/plain/x\": not found\n\
cwd missing: proc.start \"/bin/pwd\": cwd: missing or not a directory\n\
cwd file: proc.start \"/bin/pwd\": cwd: missing or not a directory\n"
        )
    );
    assert!(!text(&native.stdout).contains("SECRET_MARKER_574"));
    assert!(!text(&native.stderr).contains("SECRET_MARKER_574"));
}

/// A start that fails for a cause the program can't fix names the error
/// number, not a bare "I/O failed" (one hid an ETXTBSY
/// for 40 failures). A script still open for writing can't be executed on
/// Linux (ETXTBSY), on native and on node alike.
#[test]
#[cfg(target_os = "linux")]
fn a_start_of_a_script_still_open_for_writing_names_etxtbsy() {
    if !node_available() {
        return;
    }
    let dir = fresh("etxtbsy");
    let script = dir.join("busy.sh");
    let mut open = std::fs::File::create(&script).unwrap();
    std::io::Write::write_all(&mut open, b"#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let source = format!(
        "{HELPERS}
fn main[proc, env, log]():
  dir = env.get(\"LSC_DIR\") catch null ?: \"\"
  p <= proc.start(dir + \"/busy.sh\", args: [], env: [])
  _ <= report(\"busy\", p)
"
    );
    // `open` holds the script for writing through both runs.
    let native = same(&build("etxtbsy", &source), &[("LSC_DIR", dir.to_str().unwrap())]);
    drop(open);
    assert_eq!(
        text(&native.stdout),
        format!("busy: proc.start \"{}/busy.sh\": text file busy (ETXTBSY)\n", dir.display())
    );
}

/// A start whose error has no words of ours names its number, the same on
/// native and node: a script whose `#!` line runs through a regular file
/// fails with ENOTDIR (20), which no fixable cause names, so it reads
/// `": errno 20"`.
#[test]
#[cfg(target_os = "linux")]
fn a_start_error_with_no_words_names_its_number() {
    if !node_available() {
        return;
    }
    let dir = fresh("enotdir");
    std::fs::write(dir.join("plain"), "not a folder\n").unwrap();
    let script = dir.join("through.sh");
    std::fs::write(&script, format!("#!{}/plain/sh\n", dir.display())).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let source = format!(
        "{HELPERS}
fn main[proc, env, log]():
  dir = env.get(\"LSC_DIR\") catch null ?: \"\"
  p <= proc.start(dir + \"/through.sh\", args: [], env: [])
  _ <= report(\"through\", p)
"
    );
    let native = same(&build("enotdir", &source), &[("LSC_DIR", dir.to_str().unwrap())]);
    assert_eq!(
        text(&native.stdout),
        format!("through: proc.start \"{}/through.sh\": errno 20\n", dir.display())
    );
}

/// `proc.exec` names its errno as `proc.start` does, under its own name,
/// where no fixable cause applies: a script still open for writing is
/// ETXTBSY. Native only: node refuses `proc.exec`.
#[test]
#[cfg(target_os = "linux")]
fn an_exec_of_a_script_still_open_for_writing_names_etxtbsy() {
    let dir = fresh("exec-etxtbsy");
    let script = dir.join("busy.sh");
    let mut open = std::fs::File::create(&script).unwrap();
    std::io::Write::write_all(&mut open, b"#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let src = dir.join("exec.lsc");
    std::fs::write(
        &src,
        "fn main[proc, env, stdio]():
  dir = env.get(\"LSC_DIR\") catch null ?: \"\"
  failed <= proc.exec(dir + \"/busy.sh\", args: [])
  print(\"exec: \" + failed.message)
",
    )
    .unwrap();
    let exe = dir.join("exec");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let out = Command::new(&exe).env("LSC_DIR", &dir).output().unwrap();
    drop(open);
    assert_eq!(
        text(&out.stdout),
        format!("exec: proc.exec \"{}/busy.sh\": text file busy (ETXTBSY)\n", dir.display()),
        "{}",
        text(&out.stderr)
    );
}

/// A `cwd:` that this process may not search is named as `cwd:`'s fault,
/// not the executable's: native's `spawnFailure` and node's
/// `$procSpawnFailure` each check X_OK on the folder. Root searches any
/// folder, so the test returns early when the folder's entry is not denied.
#[test]
fn a_cwd_that_cannot_be_searched_is_named() {
    if !node_available() {
        return;
    }
    let dir = fresh("cwd-denied");
    // `locked` is 0600, inside the lane's target dir: searchable again
    // however the test ends.
    let readable = readable::Readable::new(&dir);
    let locked = dir.join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o600)).unwrap();
    let denied = std::fs::metadata(locked.join("x")).err().map(|e| e.kind());
    if denied != Some(std::io::ErrorKind::PermissionDenied) {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[proc, env, log]():
  dir = env.get(\"LSC_DIR\") catch null ?: \"\"
  p <= proc.start(\"/bin/pwd\", args: [], env: [], cwd: dir + \"/locked\")
  _ <= report(\"cwd denied\", p)
"
    );
    let native = same(&build("cwd-denied", &source), &[("LSC_DIR", dir.to_str().unwrap())]);
    assert_eq!(
        text(&native.stdout),
        "cwd denied: proc.start \"/bin/pwd\": cwd: permission denied (EACCES)\n"
    );
    drop(readable);
    assert_eq!(readable::unreadable(&dir), Vec::<PathBuf>::new(), "left unreadable");
}

/// `stdio.error.write(b)` writes the bytes unchanged, invalid UTF-8 and NUL
/// included, with no newline; `log.error` after it adds its own line.
#[test]
fn stderr_bytes_arrive_unchanged() {
    if !node_available() {
        return;
    }
    let source = "fn main[log, stdio.error]():
  print(\"before\")
  _ <= stdio.error.write(\"no newline\".bytes())
  _ <= stdio.error.write(Bytes.fromU32Be(4278255361))
  _ <= stdio.error.write(\"\".bytes())
  _ <= stdio.error.write(\"|\".bytes())
  log.error(\"line\")
  print(\"after\")
";
    let native = same(&build("errbytes", source), &[]);
    assert_eq!(text(&native.stdout), "before\nafter\n");
    let mut expected = b"no newline".to_vec();
    expected.extend_from_slice(&[0xff, 0x00, 0xff, 0x01]);
    expected.extend_from_slice(b"|line\n");
    assert_eq!(native.stderr, expected);
}

/// The parent's environment is authority: `inherit:` needs `env` as well as
/// `proc`, `stdio.error.write` takes `Bytes`, and `cwd:` takes a `String`.
#[test]
fn the_checker_guards_the_new_options() {
    for (source, error) in [
        (
            "fn main[proc]():\n  p <= proc.start(\"/bin/true\", args: [], inherit: true)\n",
            "`proc.start` with `inherit:` needs `env`; `main` does not hold it",
        ),
        ("fn main[stdio.error]():\n  _ <= stdio.error.write(\"text\")\n", "expected `Bytes`, found `str`"),
        (
            "fn main[proc]():\n  p <= proc.start(\"/bin/true\", args: [], cwd: 1)\n",
            "expected `str`, found `int`",
        ),
        (
            "fn main[proc]():\n  p <= proc.start(\"/bin/true\", args: [], cwd: \"/\", cwd: \"/tmp\")\n",
            "`cwd:` is given twice",
        ),
        ("fn main[log]():\n  xs = env.list()\n", "`env.list` needs `env`; `main` does not hold it"),
    ] {
        let dir = fresh("check");
        let src = dir.join("check.lsc");
        std::fs::write(&src, source).unwrap();
        let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", dir.join("check").to_str().unwrap()]);
        assert!(!out.status.success(), "{source}: built");
        assert!(text(&out.stderr).contains(error), "{source}: {}", text(&out.stderr));
    }
}
