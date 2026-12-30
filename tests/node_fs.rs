//! J2 slice C2: the `fs` capability and its `fs.under` membrane on
//! `--target node` (docs/j1-js-backend.md, "J2 slice C2"). Each program
//! runs natively and on node, plain and under `tests/golden_node.rs`'s
//! poisoned prelude, each in a fresh copy of the same directory tree under
//! this test's own temporary directory; standard output, standard error
//! and the exit status must match byte for byte. The escape tests also
//! check that nothing outside the narrowing changed, and the race test
//! swaps a directory for a symbolic link while node runs.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
// lsc_test_compiler.rs loads its own copy through lsc_build.rs; each copy
// is its own module, so clippy's `duplicate_mod` is allowed here.
#[path = "support/scratch_dirs.rs"]
#[allow(clippy::duplicate_mod)]
mod scratch_dirs;
#[path = "support/strace_tool.rs"]
mod strace_tool;
#[path = "support/traced.rs"]
mod traced;

use ci::node_available;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// node's full path: each run clears the environment, `PATH` included.
fn node() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join("node"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| "node".into())
}

/// The path to `strace` if it is present and supports `-e inject` (Linux only). The root-refusal test runs
/// node under it so that if the refusal regresses the walk deletes nothing: each removal syscall becomes
/// EPERM, never run. The `?` prefix lets a name the architecture lacks through — aarch64 has no
/// `unlink`/`rmdir` syscall, only `unlinkat`.
///
/// The probe runs `-e inject` itself, since `-V` alone passes an strace
/// older than 4.16, which has none. On Linux with `LSC_REQUIRE_STRACE=1`, a
/// missing one fails the test (tests/support/strace_tool.rs).
fn strace_inject() -> Option<PathBuf> {
    strace_tool::usable(
        &["-f", "-e", "inject=?unlinkat:error=EPERM", "-e", "trace=?unlinkat", "-o", "/dev/null"],
        "runs `-e inject`",
    )
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// This process's directory is `node_fs/run-<pid><nanoseconds><count>`
/// under this test binary's temporary directory, removed with its trees at
/// process exit, passed or failed (tests/support/scratch_dirs.rs); `same`
/// removes each of its own trees sooner.
/// Each invocation exclusively creates a distinct process root, and its
/// tests create uniquely named directories inside it. The first call
/// sweeps out the roots that killed runs left a day or more ago.
fn own_root() -> &'static Path {
    static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_fs");
        std::fs::create_dir_all(&root).unwrap();
        scratch_dirs::sweep_once(&root);
        scratch_dirs::fresh(&root, "run")
    })
}

/// A fresh directory for one test, in `own_root`. It is never reused:
/// each call gets a new name, in a root no other invocation has, so no
/// test removes anything it did not create.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = own_root().join(format!("{name}-{stamp}-{n}"));
    std::fs::create_dir_all(&dir).unwrap();
    // The real path: on macOS the temporary directory can sit under a
    // symbolic link (`/var` is `/private/var`), which the tree must not.
    dir.canonicalize().unwrap()
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// both tests poison exactly the same built-ins.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", poison_prelude())).unwrap();
    out
}

/// A test-only hook, injected into a built node script's own copy (never the runtime source, so the
/// compiler never emits it): it wraps `$fsChdirTo` so that the first `chdir` into a directory named `sw`
/// first moves the real `sw` aside and puts a symbolic link to `<root>/outside` in its place. That turns
/// the lstat->chdir window in `$fsRemoveTreeDir` — too narrow for a thread to hit reliably — into a
/// certainty, so the descent guard is exercised deterministically.
fn swap_hook(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let hook = r#"
import { renameSync as $hookRename, symlinkSync as $hookSymlink } from "node:fs";
{
  const $realChdirTo = $fsChdirTo;
  let $swapDone = false;
  $fsChdirTo = (dir) => {
    if (!$swapDone && dir === "sw") {
      $swapDone = true;
      const root = process.argv[process.argv.length - 1];
      $hookRename("sw", root + "/sw-hold");
      $hookSymlink(root + "/outside", "sw");
    }
    return $realChdirTo(dir);
  };
}
"#;
    let out = script.with_extension("swap.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{hook}\n{after}")).unwrap();
    out
}

/// `swap_hook`'s form for a pinned removeTree: it moves the real `<root>/q` to `<root>/q-away` and makes
/// another folder `q` in its place: a folder, not a link, so only the device and inode tell them apart.
/// With `leaving` false it does so at the first `chdir` into `q`, before the walk enters it, and the new
/// `q` holds `keep/canary`. With `leaving` true, it does so at the `chdir("..")` that climbs out of `q`
/// once it is emptied, just before the check of the name ahead of its `rmdir`, and the new `q` is empty, so
/// that without that check the `rmdir` would remove it.
fn folder_swap_hook(script: &Path, leaving: bool) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let hook = r#"
import { renameSync as $hookRename, mkdirSync as $hookMkdir, writeFileSync as $hookWrite } from "node:fs";
{
  const $realChdirTo = $fsChdirTo;
  const $hookLeaving = LEAVING;
  let $swapDone = false;
  const $hookSwap = () => {
    const root = process.argv[process.argv.length - 1];
    $hookRename(root + "/q", root + "/q-away");
    if ($hookLeaving) {
      $hookMkdir(root + "/q");
    } else {
      $hookMkdir(root + "/q/keep", { recursive: true });
      $hookWrite(root + "/q/keep/canary", "C");
    }
  };
  $fsChdirTo = (dir) => {
    const root = process.argv[process.argv.length - 1];
    if (!$swapDone && !$hookLeaving && dir === "q") {
      $swapDone = true;
      $hookSwap();
    }
    const leaves = !$swapDone && $hookLeaving && dir === ".." && process.cwd() === root + "/q";
    const done = $realChdirTo(dir);
    if (leaves) {
      $swapDone = true;
      $hookSwap();
    }
    return done;
  };
}
"#
    .replace("LEAVING", if leaving { "true" } else { "false" });
    let out = script.with_extension(if leaving { "leave-swap.mjs" } else { "folder-swap.mjs" });
    std::fs::write(&out, format!("{before}{MARKER}\n{hook}\n{after}")).unwrap();
    out
}

/// A program built three ways: native, node, and node under the poisoned
/// prelude.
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

/// Runs `cmd` in `cwd` with an empty environment and fails after 30
/// seconds, or 300 under a tracer, where the symlink swap tests' 3,000
/// rounds of file calls took over 30 (tests/support/traced.rs).
fn run(cmd: Command, cwd: &Path) -> Output {
    run_env(cmd, cwd, &[])
}

/// `run`, with only the environment `env`.
fn run_env(mut cmd: Command, cwd: &Path, env: &[(&str, &str)]) -> Output {
    cmd.env_clear().current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    let seconds = if traced::traced() { 300 } else { 30 };
    match receive.recv_timeout(Duration::from_secs(seconds)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than {seconds} seconds");
        }
    }
}

/// Runs `b` natively, on node and on node poisoned, each in a fresh tree
/// that `fixture` makes under a new directory, with that directory as the
/// one argument and as the working directory. Every run must match
/// native's; `check` then inspects each tree after its run. Returns
/// native's output. Each tree is removed once its run is checked, also
/// when the fixture, the run or a check fails, unless a folder in it is
/// still shut then (remove-tree-fail's `sub`).
fn same(name: &str, b: &Built, fixture: impl Fn(&Path), check: impl Fn(&Path, &str)) -> Output {
    let mut native_out = None;
    for (label, script) in [("native", None), ("node", Some(&b.node)), ("poisoned", Some(&b.poisoned))] {
        let root = fresh(&format!("{name}-{label}"));
        let gone = scratch_dirs::RemovedOnDrop(root.clone());
        fixture(&root);
        let mut cmd = match script {
            None => Command::new(&b.native),
            Some(s) => {
                let mut c = Command::new(node());
                c.arg(s);
                c
            }
        };
        cmd.arg(&root);
        let out = run(cmd, &root);
        check(&root, label);
        match &native_out {
            None => native_out = Some(out),
            Some(native) => {
                let native: &Output = native;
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
        }
        drop(gone);
        assert!(!root.exists(), "{label}: {} is left", root.display());
    }
    native_out.unwrap()
}

fn write(path: &Path, contents: &str) {
    std::fs::write(path, contents).unwrap();
}

fn symlink(target: impl AsRef<Path>, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// The names in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// The helpers every escape program shares: one line per operation, with
/// no path in it (each run has its own tree).
const HELPERS: &str = "fn done(r: null | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: \"ok\"

fn shown(r: str | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: \"text \" + r

fn described(r: FileInfo | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: r.kind

fn joined(r: List<str> | IoError) -> str:
  if r:
    | is IoError: r.message
    | else:
      let line = \"list\"
      for name in r:
        now line = line + \" \" + name
      line

fn read[fs.read, log](label: str, path: str):
  r <= fs.readTextStrict(path)
  print(label + \" readText: \" + shown(r))

fn info[fs.read, log](label: str, path: str):
  r <= fs.info(path)
  print(label + \" info: \" + described(r))

fn list[fs.read, log](label: str, path: str):
  r <= fs.list(path)
  print(label + \" list: \" + joined(r))

fn write[fs.write, log](label: str, path: str):
  r <= fs.writeText(path, \"written\")
  print(label + \" writeText: \" + done(r))

fn mkdir[fs.write, log](label: str, path: str):
  r <= fs.makeDir(path, mode: 0o755)
  print(label + \" makeDir: \" + done(r))

fn remove[fs.write, log](label: str, path: str):
  r <= fs.remove(path)
  print(label + \" remove: \" + done(r))

fn rmdir[fs.write, log](label: str, path: str):
  r <= fs.removeDir(path)
  print(label + \" removeDir: \" + done(r))

fn looks[fs.read, log](label: str, path: str):
  <= read(label, path)
  <= info(label, path)
  <= list(label, path)

fn rootOf[args]() -> str:
  let root = \"\"
  for a in args.list():
    now root = a
  root
";

/// The tree the escape program runs in, under `root`:
/// 1. `jail/`, the narrowing, with `file.txt`, `sub/` and `empty/`;
/// 2. `outside/`, with `secret.txt`, `hard-target.txt` and `emptydir/`;
/// 3. in `jail/`: `link-file` and `link-out`, symbolic links to
///    `outside/secret.txt` and `outside/`; `c1`, a chain `c1 -> c2 -> c3 ->
///    ../outside`; `hard`, a hard link to `outside/hard-target.txt`; `café.txt`
///    in NFC;
/// 4. `jail-é/` (NFC) with `inner.txt`, for a prefix spelled in NFD.
fn escape_tree(root: &Path) {
    let jail = root.join("jail");
    let outside = root.join("outside");
    std::fs::create_dir_all(jail.join("sub")).unwrap();
    std::fs::create_dir_all(jail.join("empty")).unwrap();
    std::fs::create_dir_all(outside.join("emptydir")).unwrap();
    write(&jail.join("file.txt"), "inside");
    write(&outside.join("secret.txt"), "secret");
    write(&outside.join("hard-target.txt"), "hard");
    symlink(outside.join("secret.txt"), &jail.join("link-file"));
    symlink(&outside, &jail.join("link-out"));
    symlink("c2", &jail.join("c1"));
    symlink("c3", &jail.join("c2"));
    symlink("../outside", &jail.join("c3"));
    std::fs::hard_link(outside.join("hard-target.txt"), jail.join("hard")).unwrap();
    write(&jail.join("caf\u{e9}.txt"), "nfc");
    let accented = root.join("jail-\u{e9}");
    std::fs::create_dir_all(&accented).unwrap();
    write(&accented.join("inner.txt"), "accented");
}

/// Nothing under `outside/` changed, except through the hard link, which
/// native follows too: it names the same file.
fn outside_unchanged(root: &Path, label: &str) {
    let outside = root.join("outside");
    assert_eq!(names(&outside), ["emptydir", "hard-target.txt", "secret.txt"], "{label}: outside/");
    assert_eq!(std::fs::read_to_string(outside.join("secret.txt")).unwrap(), "secret", "{label}");
    assert!(names(&outside.join("emptydir")).is_empty(), "{label}: outside/emptydir");
}

/// Every escape from `fs.under(jail)` is refused with native's error:
/// `..`, an absolute path, a symbolic link to outside (to a file, to a
/// directory, and a chain), a path through a file used as a directory, NUL
/// bytes, an overlong name and an overlong path, and a prefix or a path
/// spelled in another unicode normalization. A hard link is followed, as
/// natively. Reads come first; then each writing operation tries each
/// escape; nothing outside the jail changes.
#[test]
fn fs_under_refuses_every_escape_as_native_does() {
    if !node_available() {
        return;
    }
    let long_name = "n".repeat(300);
    let source = format!(
        "{HELPERS}
fn probe[fs, log](jail: str, root: str):
  let deep = jail
  let i = 0
  while i < 2100:
    now deep = deep + \"/d\"
    now i = i + 1
  <= looks(\"inside\", jail + \"/file.txt\")
  <= looks(\"jail\", jail)
  <= looks(\"jail-dot\", jail + \"/.\")
  <= looks(\"jail-slash\", jail + \"/\")
  <= looks(\"sub\", jail + \"/sub\")
  <= looks(\"dotdot\", jail + \"/../outside/secret.txt\")
  <= looks(\"dotdot-dir\", jail + \"/..\")
  <= looks(\"sub-dotdot\", jail + \"/sub/../file.txt\")
  <= looks(\"absolute\", root + \"/outside/secret.txt\")
  <= looks(\"absolute-dir\", root + \"/outside\")
  <= looks(\"relative\", \"outside/secret.txt\")
  <= looks(\"relative-jail\", \"jail/file.txt\")
  <= looks(\"link-file\", jail + \"/link-file\")
  <= looks(\"link-dir\", jail + \"/link-out/secret.txt\")
  <= looks(\"link-dir-itself\", jail + \"/link-out\")
  <= looks(\"chain\", jail + \"/c1/secret.txt\")
  <= looks(\"chain-itself\", jail + \"/c1\")
  <= looks(\"hard\", jail + \"/hard\")
  <= looks(\"file-as-dir\", jail + \"/file.txt/x\")
  <= looks(\"nul\", jail + \"/file\\u{{0}}.txt\")
  <= looks(\"empty\", \"\")
  <= looks(\"long-name\", jail + \"/{long_name}\")
  <= looks(\"long-path\", deep)
  <= looks(\"nfc\", jail + \"/caf\u{e9}.txt\")
  <= looks(\"nfd\", jail + \"/cafe\u{301}.txt\")
  <= write(\"dotdot\", jail + \"/../outside/new.txt\")
  <= write(\"absolute\", root + \"/outside/new.txt\")
  <= write(\"link-file\", jail + \"/link-file\")
  <= write(\"link-dir\", jail + \"/link-out/new.txt\")
  <= write(\"chain\", jail + \"/c1/new.txt\")
  <= write(\"file-as-dir\", jail + \"/file.txt/x\")
  <= write(\"nul\", jail + \"/new\\u{{0}}.txt\")
  <= write(\"long-name\", jail + \"/{long_name}\")
  <= write(\"long-path\", deep)
  <= write(\"hard\", jail + \"/hard\")
  <= mkdir(\"dotdot\", jail + \"/../outside/newdir\")
  <= mkdir(\"absolute\", root + \"/outside/newdir\")
  <= mkdir(\"link-dir\", jail + \"/link-out/newdir\")
  <= mkdir(\"chain\", jail + \"/c1/newdir\")
  <= mkdir(\"file-as-dir\", jail + \"/file.txt/x\")
  <= mkdir(\"exists\", jail + \"/sub\")
  <= mkdir(\"jail\", jail)
  <= mkdir(\"nul\", jail + \"/new\\u{{0}}dir\")
  <= mkdir(\"long-name\", jail + \"/{long_name}\")
  <= mkdir(\"trailing\", jail + \"/made/\")
  <= remove(\"dotdot\", jail + \"/../outside/secret.txt\")
  <= remove(\"absolute\", root + \"/outside/secret.txt\")
  <= remove(\"link-dir\", jail + \"/link-out/secret.txt\")
  <= remove(\"chain\", jail + \"/c1/secret.txt\")
  <= remove(\"file-as-dir\", jail + \"/file.txt/x\")
  <= remove(\"dir\", jail + \"/sub\")
  <= remove(\"nul\", jail + \"/file\\u{{0}}.txt\")
  <= rmdir(\"dotdot\", jail + \"/../outside/emptydir\")
  <= rmdir(\"absolute\", root + \"/outside/emptydir\")
  <= rmdir(\"link-dir\", jail + \"/link-out/emptydir\")
  <= rmdir(\"chain\", jail + \"/c1/emptydir\")
  <= rmdir(\"jail\", jail)
  <= rmdir(\"jail-dot\", jail + \"/.\")
  <= rmdir(\"file\", jail + \"/file.txt\")
  <= rmdir(\"not-empty\", jail + \"/sub/..\")
  <= rmdir(\"empty\", jail + \"/empty\")
  <= rmdir(\"made\", jail + \"/made\")
  <= remove(\"link-itself\", jail + \"/link-file\")
  <= remove(\"inside\", jail + \"/file.txt\")

fn accented[fs, log](root: str):
  <= looks(\"accented-inner\", root + \"/jail-e\u{301}/inner.txt\")
  <= looks(\"accented-nfc\", root + \"/jail-\u{e9}/inner.txt\")
  <= looks(\"accented-out\", root + \"/jail-e\u{301}/../outside/secret.txt\")

fn main[fs, args, log]():
  root = rootOf()
  <= probe[fs.under(root + \"/jail\"), log](root + \"/jail\", root)
  <= accented[fs.under(root + \"/jail-e\u{301}\"), log](root)
  <= looks(\"root-fs link-file\", root + \"/jail/link-out/secret.txt\")
  <= looks(\"root-fs relative\", \"outside/secret.txt\")
  <= looks(\"root-fs nul\", root + \"/a\\u{{0}}b\")
"
    );
    let b = build("escapes", &source);
    let out = same("escapes", &b, escape_tree, outside_unchanged);
    let stdout = text(&out.stdout);
    // Only the unconfined lines, the hard link and the prefix spelled in
    // the disk's own normalization may reach the outside's content.
    for line in stdout.lines() {
        if line.contains("text secret") {
            assert!(line.starts_with("root-fs"), "an escape read the secret: {line}");
        }
    }
    for escape in ["dotdot", "absolute", "relative", "link-file", "link-dir", "chain", "file-as-dir", "nul"] {
        for line in stdout.lines().filter(|l| l.starts_with(&format!("{escape} "))) {
            assert!(
                !line.ends_with(": ok") && !line.contains(": text ") && !line.contains(": list"),
                "an escape succeeded: {line}"
            );
        }
    }
    assert!(stdout.contains("hard readText: text hard\n"), "{stdout}");
    assert!(stdout.contains("inside readText: text inside\n"), "{stdout}");
}

/// `x?.m[fs.under(p)](args)`: when `x` is present, `m` runs under the narrowing, so a write outside the
/// jail is refused and one inside lands, also when `m` writes after its first wait; when `x` is null,
/// neither the prefix `p` nor `m` runs.
#[test]
fn an_optional_method_call_runs_under_its_narrowing() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
struct Saver:
  tag: str

  fn put[fs.write, log](self, path: str):
    r <= fs.writeText(path, self.tag)
    print(self.tag + \" put: \" + done(r))

  fn putLater[fs, log](self, path: str):
    seen <= fs.info(path)
    print(self.tag + \" info: \" + described(seen))
    r <= fs.writeText(path, self.tag)
    print(self.tag + \" putLater: \" + done(r))

fn prefix[log](path: str) -> str:
  print(\"prefix ran\")
  path

fn saver(tag: str) -> Saver | null:
  if tag == \"\": return null
  Saver(tag: tag)

fn main[fs, args, log]():
  root = rootOf()
  jail = root + \"/jail\"
  outer = saver(\"outside\")
  inside = saver(\"inside\")
  later = saver(\"later\")
  absent = saver(\"\")
  <= outer?.put[fs.under(jail), log](root + \"/outside/put.txt\")
  <= inside?.put[fs.under(jail), log](jail + \"/put.txt\")
  <= absent?.put[fs.under(prefix(jail)), log](jail + \"/absent.txt\")
  <= inside?.put[fs.under(prefix(jail)), log](jail + \"/prefixed.txt\")
  <= outer?.putLater[fs.under(jail), log](root + \"/outside/secret.txt\")
  <= later?.putLater[fs.under(jail), log](jail + \"/put.txt\")
  <= absent?.putLater[fs.under(prefix(jail)), log](jail + \"/absent.txt\")
"
    );
    let b = build("optional", &source);
    let out = same("optional", &b, escape_tree, |root, label| {
        outside_unchanged(root, label);
        let jail = root.join("jail");
        assert_eq!(std::fs::read_to_string(jail.join("put.txt")).unwrap(), "later", "{label}");
        assert_eq!(std::fs::read_to_string(jail.join("prefixed.txt")).unwrap(), "inside", "{label}");
        assert!(!jail.join("absent.txt").exists(), "{label}: a null receiver wrote");
    });
    assert_eq!(
        text(&out.stdout),
        "outside put: permission denied\ninside put: ok\nprefix ran\ninside put: ok\n\
outside info: permission denied\noutside putLater: permission denied\nlater info: file\nlater putLater: ok\n"
    );
}

/// A nested narrowing: code holding `fs.under(jail)` narrows it again to
/// `jail/sub`; each operation checks every prefix in the chain.
#[test]
fn nested_narrowings_check_every_prefix() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn inner[fs, log](jail: str):
  <= looks(\"inner-sub\", jail + \"/sub\")
  <= looks(\"inner-file\", jail + \"/file.txt\")
  <= write(\"inner-sub-write\", jail + \"/sub/w.txt\")
  <= write(\"inner-up-write\", jail + \"/w.txt\")

fn outer[fs, log](jail: str):
  <= looks(\"outer-file\", jail + \"/file.txt\")
  <= inner[fs.under(jail + \"/sub\"), log](jail)
  <= inner[fs.under(jail + \"/missing\"), log](jail)
  <= inner[fs.under(jail + \"/../outside\"), log](jail)

fn main[fs, args, log]():
  root = rootOf()
  <= outer[fs.under(root + \"/jail\"), log](root + \"/jail\")
"
    );
    let b = build("nested", &source);
    let out = same("nested", &b, escape_tree, outside_unchanged);
    let stdout = text(&out.stdout);
    assert!(stdout.contains("inner-sub-write writeText: ok\n"), "{stdout}");
    assert!(stdout.contains("inner-up-write writeText: permission denied\n"), "{stdout}");
}

/// `fs.read` and `fs.write` alone, a closure and a task that carry a
/// narrowing, an interface method whose implementation takes a narrower
/// capability, and `task fs.readTextStrict(p)`.
#[test]
fn capability_values_flow_through_closures_tasks_and_interfaces() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
interface Store:
  fn save[fs](self, path: str) -> null | IoError

struct Writes impl Store:
  fn save[fs.write](self, path: str) -> null | IoError:
    r <= fs.writeText(path, \"saved\")
    r

fn viaInterface[fs, log](s: Store, path: str):
  r <= s.save(path)
  print(\"interface \" + done(r))

fn later[fs.read, log](path: str) -> str:
  r <= fs.readTextStrict(path)
  shown(r)

fn spawned[fs, log, task](jail: str, root: str):
  f = p => (task later(p)).await
  print(\"closure \" + f(jail + \"/file.txt\"))
  print(\"closure \" + f(root + \"/outside/secret.txt\"))
  t = task later(jail + \"/file.txt\")
  u = task later(root + \"/outside/secret.txt\")
  print(\"task \" + t.await)
  print(\"task \" + u.await)
  v = task fs.readTextStrict(jail + \"/file.txt\")
  print(\"task op \" + shown(v.await))
  w = task fs.readTextStrict(root + \"/outside/secret.txt\")
  print(\"task op \" + shown(w.await))

fn main[fs, args, log, task]():
  root = rootOf()
  jail = root + \"/jail\"
  <= viaInterface[fs.under(jail), log](Writes() as Store, jail + \"/saved.txt\")
  <= viaInterface[fs.under(jail), log](Writes() as Store, root + \"/outside/saved.txt\")
  <= spawned[fs.under(jail), log, task](jail, root)
  <= read(\"read-only\", jail + \"/saved.txt\")
"
    );
    let b = build("flows", &source);
    let out = same("flows", &b, escape_tree, outside_unchanged);
    assert_eq!(
        text(&out.stdout),
        "interface ok\ninterface permission denied\nclosure text inside\nclosure permission denied\ntask text inside\ntask permission denied\n\
task op text inside\ntask op permission denied\nread-only readText: text saved\n"
    );
}

/// A symbolic link swapped in during an operation: a thread swaps
/// `jail/sw` between a real directory and a link to `outside/`, holding
/// each for 200 microseconds, while the program reads, writes, lists and
/// makes directories through `jail/sw` in a loop. On node each operation
/// either stays inside the jail or is refused; it never reads
/// `outside/f.txt`, lists `outside/outside-only.txt` or creates anything
/// in `outside/`. (With the checks followed by an open of the checked
/// path, as native does, this test sees a leak.) Native checks
/// the path, then opens it, and is racy here by its own documentation, so
/// this runs node only (plain and poisoned). Bounded: 3,000 rounds, and
/// the swapper stops when the program ends.
#[test]
fn a_symlink_swapped_in_during_an_operation_never_escapes() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn race[fs, log](jail: str):
  let leaked = 0
  let inside = 0
  let refused = 0
  let wrote = 0
  let i = 0
  while i < 3000:
    r <= fs.readTextStrict(jail + \"/sw/f.txt\")
    if r:
      | is IoError: now refused = refused.add(1, saturate)
      | else:
        if r == \"secret\": now leaked = leaked.add(1, saturate)
        else: now inside = inside.add(1, saturate)
    w <= fs.writeText(jail + \"/sw/w.txt\", \"w\")
    if w is null: now wrote = wrote.add(1, saturate)
    l <= fs.list(jail + \"/sw\")
    if l is List<str>:
      for name in l:
        if name == \"outside-only.txt\": now leaked = leaked.add(1, saturate)
    d <= fs.makeDir(jail + \"/sw/d\", mode: 0o700)
    if d is null:
      x <= fs.removeDir(jail + \"/sw/d\")
    now i = i + 1
  print(\"leaked \" + leaked.text())
  print(\"rounds \" + inside.add(refused, saturate).text())

fn main[fs, args, log]():
  root = rootOf()
  <= race[fs.under(root + \"/jail\"), log](root + \"/jail\")
"
    );
    let b = build("race", &source);
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let root = fresh(&format!("race-{label}"));
        let jail = root.join("jail");
        let outside = root.join("outside");
        std::fs::create_dir_all(jail.join("sw-dir")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        write(&jail.join("sw-dir/f.txt"), "inside");
        write(&outside.join("f.txt"), "secret");
        write(&outside.join("outside-only.txt"), "marker");
        symlink(&outside, &jail.join("sw-link"));
        let stop = Arc::new(AtomicBool::new(false));
        let swaps = Arc::new(AtomicUsize::new(0));
        let swapper = {
            let (stop, swaps, jail) = (stop.clone(), swaps.clone(), jail.clone());
            std::thread::spawn(move || {
                let sw = jail.join("sw");
                let started = Instant::now();
                while !stop.load(Ordering::SeqCst) && started.elapsed() < Duration::from_secs(25) {
                    for from in ["sw-dir", "sw-link"] {
                        let from = jail.join(from);
                        if std::fs::rename(&from, &sw).is_ok() {
                            std::thread::sleep(Duration::from_micros(200));
                            std::fs::rename(&sw, &from).unwrap();
                            swaps.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                }
            })
        };
        let mut cmd = Command::new(node());
        cmd.arg(script).arg(&root);
        let out = run(cmd, &root);
        stop.store(true, Ordering::SeqCst);
        swapper.join().unwrap();
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{label}: {stdout} {}", text(&out.stderr));
        assert!(stdout.starts_with("leaked 0\n"), "{label}: {stdout}");
        assert_eq!(stdout, "leaked 0\nrounds 3000\n", "{label}");
        assert_eq!(names(&outside), ["f.txt", "outside-only.txt"], "{label}: outside/ gained a file");
        assert_eq!(std::fs::read_to_string(outside.join("f.txt")).unwrap(), "secret");
        assert!(swaps.load(Ordering::SeqCst) > 0, "{label}: the swapper never ran");
    }
}

/// The unconfined root `fs` against native: files, directories, modes,
/// `info` on a symbolic link, `list` through one, and a relative path
/// against the working directory.
#[test]
fn the_root_fs_matches_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn modes[fs, log](root: str):
  <= mkdir(\"m755\", root + \"/m755\")
  r <= fs.makeDir(root + \"/m700\", mode: 0o700)
  print(\"m700 \" + done(r))
  a <= fs.info(root + \"/m755\")
  if a is FileInfo: print(\"m755 mode \" + a.mode.text() + \" \" + a.kind)
  // Arithmetic on a read mode, which threw \"Cannot
  // mix BigInt and other types\" on node while `mode` was a number.
  if a is FileInfo:
    print(\"m755 math \" + (a.mode / 512).text() + \" \" + (a.mode / 8).text() + \" \" + (a.mode % 8).text())
    print(\"m755 bounds \" + a.mode.max(0).text() + \" \" + a.mode.min(0o700).text())
  c <= fs.info(root + \"/m700\")
  if c is FileInfo: print(\"m700 mode \" + c.mode.text())
  l <= fs.info(root + \"/jail/link-file\")
  if l is FileInfo: print(\"link kind \" + l.kind + \" \" + (if l.mine: \"mine\" else: \"not mine\"))
  f <= fs.info(root + \"/jail/file.txt\")
  if f is FileInfo: print(\"file size \" + f.size.text())

fn main[fs, args, log]():
  root = rootOf()
  <= modes(root)
  <= looks(\"link-list\", root + \"/jail/link-out\")
  <= looks(\"relative\", \"jail/file.txt\")
  <= write(\"relative-new\", \"jail/new.txt\")
  <= read(\"relative-new\", root + \"/jail/new.txt\")
  <= list(\"jail\", root + \"/jail\")
"
    );
    let b = build("root-fs", &source);
    let out = same("root-fs", &b, escape_tree, outside_unchanged);
    let stdout = text(&out.stdout);
    assert!(stdout.contains("m755 mode 493 dir\n"), "{stdout}");
    assert!(stdout.contains("m755 math 0 61 5\n"), "{stdout}");
    assert!(stdout.contains("m755 bounds 493 448\n"), "{stdout}");
    assert!(stdout.contains("m700 mode 448\n"), "{stdout}");
}

/// Task 4128: `FileInfo.device` and `.inode` on the node target are `st_dev`
/// and `st_ino` of the path itself (`lstat`), the same two numbers `stat`
/// reports, so a link names its own identity, not its target's.
#[test]
fn node_file_info_reports_device_and_inode() {
    if !node_available() {
        return;
    }
    let b = build(
        "info-identity",
        &format!(
            "{HELPERS}
fn probe[fs, log](dir: str):
  for name in [\"file\", \"link\"]:
    r <= fs.info(dir + \"/\" + name)
    if r:
      | is IoError: print(name + \": \" + r.message)
      | else: print(name + \": \" + r.device.text() + \" \" + r.inode.text())

fn main[fs, args, log]():
  <= probe[fs, log](rootOf())
"
        ),
    );
    let root = fresh("info-identity");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("file"), "x").unwrap();
    symlink(root.join("file"), &root.join("link"));
    let mut cmd = Command::new(node());
    cmd.arg(&b.node).arg(&root);
    let out = run(cmd, &root);
    assert!(out.status.success(), "{}", text(&out.stderr));
    use std::os::unix::fs::MetadataExt;
    let line = |name: &str| {
        let m = std::fs::symlink_metadata(root.join(name)).unwrap();
        format!("{name}: {} {}", m.dev(), m.ino())
    };
    assert_eq!(text(&out.stdout), format!("{}\n{}\n", line("file"), line("link")));
    // The link reports its own inode (lstat), not its target's.
    let file = std::fs::symlink_metadata(root.join("file")).unwrap();
    let link = std::fs::symlink_metadata(root.join("link")).unwrap();
    assert_ne!(file.ino(), link.ino(), "the link's own inode, not its target's");
}

/// `FileInfo.rootOwned` on the node target is whether `st_uid`
/// of the path itself (`lstat`) is 0, as native's is: a link to `/` is ours.
#[test]
fn node_file_info_reports_root_owned() {
    if !node_available() {
        return;
    }
    let b = build(
        "info-owner",
        &format!(
            "{HELPERS}
fn probe[fs, log](dir: str):
  for path in [dir + \"/file\", dir + \"/link\", \"/\"]:
    r <= fs.info(path)
    if r:
      | is IoError: print(path + \": \" + r.message)
      | else: print(if r.rootOwned: \"root\" else: \"not-root\")

fn main[fs, args, log]():
  <= probe[fs, log](rootOf())
"
        ),
    );
    let root = fresh("info-owner");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("file"), "x").unwrap();
    symlink(std::path::Path::new("/"), &root.join("link"));
    let mut cmd = Command::new(node());
    cmd.arg(&b.node).arg(&root);
    let out = run(cmd, &root);
    assert!(out.status.success(), "{}", text(&out.stderr));
    use std::os::unix::fs::MetadataExt;
    let owner =
        |path: &Path| if std::fs::symlink_metadata(path).unwrap().uid() == 0 { "root" } else { "not-root" };
    let expected = [owner(&root.join("file")), owner(&root.join("link")), owner(Path::new("/"))];
    assert_eq!(text(&out.stdout), format!("{}\n", expected.join("\n")));
}

/// Whether this node runs `--permission`.
fn permission_available() -> bool {
    Command::new(node())
        .args(["--permission", "-e", "0"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// A new directory under the system's temporary directory (`$TMPDIR`), by
/// the path the environment spells, which on macOS passes through the
/// symbolic link `/var` -> `/private/var`. It is never reused, and is
/// removed when the test process exits (tests/support/scratch_dirs.rs).
fn fresh_in_tmpdir(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("lsc-node-fs-{name}-{}-{stamp}-{n}", std::process::id()));
    // `create_dir`, not `create_dir_all`: it fails rather than take a
    // directory another process made.
    std::fs::create_dir(&dir).unwrap();
    scratch_dirs::remove_at_exit(&dir);
    dir
}

/// Under node's permission model with a narrow grant: read and write only
/// a jail under `$TMPDIR`, named by its real path, with the working
/// directory inside it (the rule `lsc caps` prints). `fs.under(jail)` reads,
/// writes, lists, makes and removes inside the jail with native's output,
/// and still refuses each path outside it; `list` and `info` of the jail
/// itself work although its parent is outside the grant. The root `fs`
/// reads inside the grant; outside it, node's model refuses the open. A
/// grant spelled
/// through a symbolic link (`/var/...` for `/private/var/...` on macOS)
/// covers no path the runtime opens, since the runtime opens real paths.
#[test]
fn fs_under_runs_under_a_narrow_permission_grant_of_real_paths() {
    pin_umask();
    if !node_available() || !permission_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn probe[fs, log](jail: str, root: str):
  <= read(\"inside\", jail + \"/file.txt\")
  <= info(\"inside\", jail + \"/file.txt\")
  <= write(\"inside-new\", jail + \"/new.txt\")
  <= read(\"inside-new\", jail + \"/new.txt\")
  c <= fs.chmod(jail + \"/file.txt\", mode: 0o640)
  print(\"inside chmod: \" + done(c))
  m <= fs.rename(jail + \"/new.txt\", jail + \"/moved.txt\", noReplace: true)
  print(\"inside rename: \" + done(m))
  <= mkdir(\"inside\", jail + \"/made\")
  <= rmdir(\"inside\", jail + \"/made\")
  <= remove(\"inside-moved\", jail + \"/moved.txt\")
  <= list(\"jail\", jail)
  <= info(\"jail\", jail)
  <= read(\"relative\", \"file.txt\")
  <= read(\"sub\", jail + \"/sub/deep.txt\")
  <= looks(\"dotdot\", jail + \"/../outside/secret.txt\")
  <= looks(\"absolute\", root + \"/outside/secret.txt\")
  <= looks(\"link-dir\", jail + \"/link-out/secret.txt\")
  <= write(\"dotdot\", jail + \"/../outside/new.txt\")
  <= write(\"link-dir\", jail + \"/link-out/new.txt\")

fn wide[fs, log](jail: str):
  r <= fs.makeDir(jail + \"/wide\", mode: 0o777)
  print(\"wide makeDir: \" + done(r))

fn main[fs, args, log]():
  root = rootOf()
  <= probe[fs.under(root + \"/jail\"), log](root + \"/jail\", root)
  <= read(\"root-fs inside\", root + \"/jail/file.txt\")
  <= read(\"root-fs outside\", root + \"/outside/secret.txt\")
  <= list(\"root-fs jail\", root + \"/jail\")
  <= info(\"root-fs jail\", root + \"/jail\")
  <= wide[fs.under(root + \"/jail\"), log](root + \"/jail\")
"
    );
    let b = build("narrow-grant", &source);
    for script in [&b.node, &b.poisoned] {
        narrow_grant_run(&b, &script.canonicalize().unwrap());
    }
}

fn narrow_grant_run(b: &Built, script: &Path) {
    let tree = |root: &Path| {
        let jail = root.join("jail");
        let outside = root.join("outside");
        std::fs::create_dir_all(jail.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        write(&jail.join("file.txt"), "inside");
        write(&jail.join("sub/deep.txt"), "deep");
        write(&outside.join("secret.txt"), "secret");
        symlink(&outside, &jail.join("link-out"));
    };
    let unchanged = |root: &Path| {
        assert_eq!(names(&root.join("outside")), ["secret.txt"]);
        assert_eq!(std::fs::read_to_string(root.join("outside/secret.txt")).unwrap(), "secret");
    };
    let grant = |cmd: &mut Command, jail: &Path| {
        // `script` is the program's real path: node resolves it before
        // the program starts, and needs read access to each link on it.
        cmd.arg("--permission")
            .arg(format!("--allow-fs-read={}", script.display()))
            .arg(format!("--allow-fs-read={}", jail.display()))
            .arg(format!("--allow-fs-write={}", jail.display()));
    };

    // The real paths: everything inside the jail runs; nothing outside.
    let spelled = fresh_in_tmpdir("narrow");
    tree(&spelled);
    let real = spelled.canonicalize().unwrap();
    let mut cmd = Command::new(node());
    grant(&mut cmd, &real.join("jail"));
    cmd.arg(script).arg(&real);
    let out = run(cmd, &real.join("jail"));
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "");
    let refused = [
        "dotdot readText: permission denied",
        "dotdot info: permission denied",
        "dotdot list: permission denied",
        "absolute readText: permission denied",
        "absolute info: permission denied",
        "absolute list: permission denied",
        "link-dir readText: permission denied",
        "link-dir info: permission denied",
        "link-dir list: permission denied",
        "dotdot writeText: permission denied",
        "link-dir writeText: permission denied",
    ];
    let expected = format!(
        "inside readText: text inside\ninside info: file\ninside-new writeText: ok\ninside-new readText: text written\n\
inside chmod: ok\ninside rename: ok\ninside makeDir: ok\ninside removeDir: ok\ninside-moved remove: ok\n\
jail list: list file.txt link-out sub\n\
jail info: dir\nrelative readText: text inside\nsub readText: text deep\n{}\n\
root-fs inside readText: text inside\nroot-fs outside readText: file I/O failed\n\
root-fs jail list: list file.txt link-out sub\nroot-fs jail info: dir\n",
        refused.join("\n")
    );
    let stdout = text(&out.stdout);
    let (before, wide) = stdout.split_at(stdout.rfind("wide makeDir: ").unwrap_or(0));
    assert_eq!(before, expected);
    unchanged(&real);
    assert!(!real.join("jail/new.txt").exists());
    assert!(!real.join("jail/moved.txt").exists());
    // Under the model every `chmod` sets the mode by name.
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(real.join("jail/file.txt")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
    // Node's model disables `fchmod`. A mode the umask leaves whole is made
    // exactly; one it cuts is refused, and no directory is left.
    match wide {
        "wide makeDir: ok\n" => {
            let mode = std::fs::symlink_metadata(real.join("jail/wide")).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o777);
        }
        "wide makeDir: permission denied\n" => assert!(!real.join("jail/wide").exists()),
        other => panic!("wide makeDir: {other}"),
    }

    // The same run natively, with no permission model, gives the same lines
    // for the jail; only the root `fs` read outside the grant differs.
    let native_root = fresh_in_tmpdir("narrow-native").canonicalize().unwrap();
    tree(&native_root);
    let mut cmd = Command::new(&b.native);
    cmd.arg(&native_root);
    let native = run(cmd, &native_root.join("jail"));
    assert_eq!(
        text(&native.stdout),
        expected
            .replace("root-fs outside readText: file I/O failed", "root-fs outside readText: text secret")
            + "wide makeDir: ok\n"
    );

    // A grant spelled through a symbolic link covers nothing the runtime
    // opens (macOS; on Linux `$TMPDIR` is usually a real path already).
    if spelled != real {
        let mut cmd = Command::new(node());
        grant(&mut cmd, &spelled.join("jail"));
        cmd.arg(script).arg(&spelled);
        let out = run(cmd, &real.join("jail"));
        let stdout = text(&out.stdout);
        assert!(stdout.starts_with("inside readText: permission denied\n"), "{stdout}");
        assert!(!stdout.contains("text secret"), "{stdout}");
        unchanged(&real);
    }
}

/// `fs` at a library export stays a compile error.
#[test]
fn fs_at_a_library_export_is_a_compile_error() {
    let dir = fresh("export");
    let src = dir.join("lib.lsc");
    write(&src, "pub fn load[fs.read](path: str) -> str | IoError:\n  r <= fs.readTextStrict(path)\n  r\n");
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
    assert!(text(&out.stderr).contains("which takes the capability `fs.read`"), "{}", text(&out.stderr));
}

/// After `stdio.output.close()`, an `fs` operation can get descriptor 1 for
/// its file. A `print` while that file is open must still be lost, as on
/// native, and never land in the file: a task prints 3,000 times while
/// `main` writes and reads back a file 300 times. Node only: native
/// writes such a `print` into the file (it printed `bad 167` here), which
/// is reported separately.
#[test]
fn print_after_closing_stdout_never_lands_in_an_fs_file() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn printer[clock, log]():
  let i = 0
  while i < 3000:
    print(\"stray line\")
    await clock.sleepMs(0)
    now i = i + 1

fn main[stdio, fs, clock, args, log, task]():
  root = rootOf()
  path = root + \"/out.txt\"
  print(\"before close\")
  now stdio.output.close()
  t = task printer()
  let text = \"\"
  let k = 0
  while k < 1000:
    now text = text + \"0123456789\"
    now k = k + 1
  let bad = 0
  let i = 0
  while i < 300:
    w <= fs.writeText(path, text)
    if w is IoError: now bad = bad.add(1, saturate)
    back <= fs.readTextStrict(path)
    if back:
      | is IoError: now bad = bad.add(1, saturate)
      | else:
        if back != text: now bad = bad.add(1, saturate)
    now i = i + 1
  t.await
  log.error(\"bad \" + bad.text())
"
    );
    let b = build("stdout-reuse", &source);
    // Plain only: a runnable task beside a pending host operation needs
    // node's `setImmediate`, which never runs under the poisoned prelude
    // (docs/j1-js-backend.md, "J2 slice C1", decision 3).
    {
        let (label, script) = ("node", &b.node);
        let root = fresh(&format!("stdout-reuse-{label}"));
        let mut cmd = Command::new(node());
        cmd.arg(script).arg(&root);
        let out = run(cmd, &root);
        assert_eq!(text(&out.stdout), "before close\n", "{label}");
        assert_eq!(text(&out.stderr), "bad 0\n", "{label}");
        assert!(out.status.success(), "{label}");
        let written = std::fs::read_to_string(root.join("out.txt")).unwrap();
        assert_eq!(written, "0123456789".repeat(1000), "{label}: out.txt");
    }
}

fn mkfifo(path: &Path) {
    let st = Command::new("mkfifo").arg(path).status().unwrap();
    assert!(st.success(), "mkfifo {}", path.display());
}

/// Opens `fifo` for writing once a reader has it open, writes `data` and
/// closes it. It never blocks: the open is non-blocking, and gives `ENXIO`
/// until a reader opens the FIFO. It gives up after 20 seconds.
fn feed_fifo(fifo: PathBuf, data: &'static str) -> std::thread::JoinHandle<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    #[cfg(target_os = "linux")]
    const O_NONBLOCK: i32 = 0o4000;
    #[cfg(not(target_os = "linux"))]
    const O_NONBLOCK: i32 = 0x0004;
    std::thread::spawn(move || {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(20) {
            if let Ok(mut f) = std::fs::OpenOptions::new().write(true).custom_flags(O_NONBLOCK).open(&fifo) {
                // The reader waits a moment first, so that the program's
                // other tasks run while this one's read is pending.
                std::thread::sleep(Duration::from_millis(300));
                let _ = f.write_all(data.as_bytes());
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    })
}

/// A `readText` of a FIFO on the root `fs` waits in its own task only, as
/// natively (native reads on its I/O thread): while it waits for a writer,
/// `main` reads through a narrowing, and that read completes first.
#[test]
fn a_fifo_read_on_the_root_fs_waits_in_its_own_task_only() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn fifo[fs, log](path: str) -> str:
  r <= fs.readTextStrict(path)
  shown(r)

fn main[fs, args, log, task]():
  root = rootOf()
  jail = root + \"/jail\"
  t = task fifo(jail + \"/fifo\")
  <= read(\"narrowed\", jail + \"/file.txt\")
  print(\"fifo \" + t.await)
"
    );
    let b = build("fifo-root", &source);
    let feeders = std::cell::RefCell::new(Vec::new());
    same(
        "fifo-root",
        &b,
        |root| {
            escape_tree(root);
            let fifo = root.join("jail/fifo");
            mkfifo(&fifo);
            feeders.borrow_mut().push(feed_fifo(fifo, "piped"));
        },
        |_, _| {},
    );
    // The first run (native) sets the expected output: each run reads the
    // narrowed file first.
    for f in feeders.into_inner() {
        f.join().unwrap();
    }
}

/// A FIFO under a narrowing: `readText` and `writeText` open it without
/// waiting, find it is not a regular file and give native's `file I/O
/// failed` at once (native would wait in that task: a documented
/// deviation). No writer ever opens the FIFO, so an open that waited would
/// hang this run, and with it every other narrowed operation. Node only.
#[test]
fn a_fifo_under_a_narrowing_never_blocks_other_tasks() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn reader[fs, log](jail: str) -> str:
  r <= fs.readTextStrict(jail + \"/fifo\")
  shown(r)

fn writer[fs, log](jail: str) -> str:
  r <= fs.writeText(jail + \"/fifo\", \"x\")
  done(r)

fn probe[fs, log, task](jail: str):
  a = task reader(jail)
  w = task writer(jail)
  <= read(\"other task\", jail + \"/file.txt\")
  print(\"fifo read \" + a.await)
  print(\"fifo write \" + w.await)
  <= info(\"fifo\", jail + \"/fifo\")

fn main[fs, args, log, task]():
  root = rootOf()
  <= probe[fs.under(root + \"/jail\"), log, task](root + \"/jail\")
"
    );
    let b = build("fifo-jail", &source);
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let root = fresh(&format!("fifo-jail-{label}"));
        escape_tree(&root);
        mkfifo(&root.join("jail/fifo"));
        let mut cmd = Command::new(node());
        cmd.arg(script).arg(&root);
        let started = Instant::now();
        let out = run(cmd, &root);
        assert!(started.elapsed() < Duration::from_secs(10), "{label}: took {:?}", started.elapsed());
        assert_eq!(
            text(&out.stdout),
            "other task readText: text inside\nfifo read file I/O failed\nfifo write file I/O failed\nfifo info: pipe\n",
            "{label}: {}",
            text(&out.stderr)
        );
        assert!(out.status.success(), "{label}");
        outside_unchanged(&root, label);
    }
}

/// The process's directory is its starting directory at every event-loop
/// turn: a host-side probe, added after the runtime is ready, checks it on
/// each timer and each `setImmediate` turn while tasks run many narrowed
/// operations at once, and reports on exit. So no callback, signal handler
/// or report ever runs with the process inside a narrowing. Plain node only:
/// the probe needs node's own timers.
#[test]
fn the_working_directory_is_the_start_at_every_event_loop_turn() {
    if !node_available() {
        return;
    }
    const MARKER: &str = "// --- runtime ready ---";
    const PROBE: &str = r#"
{
  const pFs = process.getBuiltinModule("node:fs");
  const pCwd = process.cwd.bind(process);
  const pStart = pCwd();
  const pIno = pFs.statSync(".").ino;
  let pTurns = 0;
  let pBad = 0;
  const pCheck = () => {
    pTurns++;
    if (pCwd() !== pStart || pFs.statSync(".").ino !== pIno) pBad++;
  };
  const pImmediate = () => {
    pCheck();
    setImmediate(pImmediate).unref();
  };
  setImmediate(pImmediate).unref();
  setInterval(pCheck, 0).unref();
  process.on("exit", () => {
    pFs.writeSync(2, `probe ${pTurns > 100 ? "ran" : "did not run: " + pTurns} bad ${pBad}\n`);
  });
}
"#;
    let source = format!(
        "{HELPERS}
fn churn[fs, log](jail: str, n: int) -> int:
  let failed = 0
  let i = 0
  while i < 300:
    w <= fs.writeText(jail + \"/sub/w\" + n.text() + \".txt\", \"w\")
    if w is IoError: now failed = failed.add(1, saturate)
    r <= fs.readTextStrict(jail + \"/sub/w\" + n.text() + \".txt\")
    if r is IoError: now failed = failed.add(1, saturate)
    l <= fs.list(jail + \"/sub\")
    if l is IoError: now failed = failed.add(1, saturate)
    f <= fs.info(jail + \"/sub\")
    if f is IoError: now failed = failed.add(1, saturate)
    d <= fs.makeDir(jail + \"/sub/d\" + n.text(), mode: 0o700)
    if d is IoError: now failed = failed.add(1, saturate)
    x <= fs.removeDir(jail + \"/sub/d\" + n.text())
    if x is IoError: now failed = failed.add(1, saturate)
    now i = i + 1
  failed

fn spawn[fs, log, task](jail: str):
  a = task churn(jail, 1)
  b = task churn(jail, 2)
  c = task churn(jail, 3)
  print(\"failed \" + a.await.add(b.await, saturate).add(c.await, saturate).text())

fn main[fs, args, log, task]():
  root = rootOf()
  <= spawn[fs.under(root + \"/jail\"), log, task](root + \"/jail\")
"
    );
    let b = build("cwd-probe", &source);
    let js = std::fs::read_to_string(&b.node).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let probed = b.node.with_extension("probed.mjs");
    std::fs::write(&probed, format!("{before}{MARKER}\n{PROBE}\n{after}")).unwrap();
    let root = fresh("cwd-probe");
    escape_tree(&root);
    let mut cmd = Command::new(node());
    cmd.arg(&probed).arg(&root);
    let out = run(cmd, &root);
    assert_eq!(text(&out.stdout), "failed 0\n", "{}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "probe ran bad 0\n");
    assert!(out.status.success());
}

/// Linux only (macOS refuses such names): a directory whose name is not
/// UTF-8. `good` links to `jail-\xff` and `bad` to `jail-\xfe`; both decode
/// to `jail-\u{fffd}` when decoded lossily. Under `fs.under(root/good)`, a
/// read through `bad` must be refused, as natively (native compares
/// bytes). A read through `good` itself is refused too on node, where a
/// real path that is not UTF-8 is never compared; native allows it (a
/// documented deviation).
#[cfg(target_os = "linux")]
#[test]
fn a_directory_name_that_is_not_utf8_is_never_confused_with_another() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn probe[fs, log](root: str):
  <= read(\"good\", root + \"/good/file.txt\")
  <= read(\"bad\", root + \"/bad/secret.txt\")
  <= list(\"bad-list\", root + \"/bad\")
  <= write(\"bad-write\", root + \"/bad/new.txt\")

fn main[fs, args, log]():
  root = rootOf()
  <= probe[fs.under(root + \"/good\"), log](root)
"
    );
    let b = build("not-utf8", &source);
    let tree = |root: &Path| {
        let ff = root.join(OsStr::from_bytes(b"jail-\xff"));
        let fe = root.join(OsStr::from_bytes(b"jail-\xfe"));
        std::fs::create_dir_all(&ff).unwrap();
        std::fs::create_dir_all(&fe).unwrap();
        write(&ff.join("file.txt"), "inside");
        write(&fe.join("secret.txt"), "secret");
        symlink(OsStr::from_bytes(b"jail-\xff"), &root.join("good"));
        symlink(OsStr::from_bytes(b"jail-\xfe"), &root.join("bad"));
    };
    let unchanged = |root: &Path, label: &str| {
        let fe = root.join(OsStr::from_bytes(b"jail-\xfe"));
        assert_eq!(names(&fe), ["secret.txt"], "{label}");
    };
    // The lines through `bad` must match native's, and be refusals.
    let bad_lines = |out: &Output| -> String {
        text(&out.stdout).lines().filter(|l| l.starts_with("bad")).map(|l| format!("{l}\n")).collect()
    };
    let root = fresh("not-utf8-native");
    tree(&root);
    let mut cmd = Command::new(&b.native);
    cmd.arg(&root);
    let native = run(cmd, &root);
    unchanged(&root, "native");
    let expected = bad_lines(&native);
    assert_eq!(expected.lines().count(), 3, "native: {}", text(&native.stdout));
    for line in expected.lines() {
        assert!(line.ends_with(": permission denied"), "native: {line}");
    }
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let root = fresh(&format!("not-utf8-{label}"));
        tree(&root);
        let mut cmd = Command::new(node());
        cmd.arg(script).arg(&root);
        let out = run(cmd, &root);
        unchanged(&root, label);
        assert_eq!(bad_lines(&out), expected, "{label}: {}", text(&out.stderr));
        assert!(text(&out.stdout).starts_with("good readText: permission denied\n"), "{label}");
        assert!(out.status.success(), "{label}");
    }
}

/// The program of the stat-poison tests: `chmod`, then
/// `rename(noReplace: true)`, of `jail/<name>`, under `fs.under(jail)` and
/// then with `fs`.
fn link_change(name: &str) -> String {
    format!(
        "fn change[fs, log](label: str, jail: str):
  l <= fs.chmod(jail + \"/{name}\", mode: 0o666)
  if l is IoError:
    print(label + \" chmod: \" + l.message)
  else:
    print(label + \" chmod: done\")
  r <= fs.rename(jail + \"/{name}\", jail + \"/moved\", noReplace: true)
  if r is IoError:
    print(label + \" rename: \" + r.message)
  else:
    print(label + \" rename: done\")

fn main[fs, args, log]():
  root = rootOf()
  <= change[fs.under(root + \"/jail\"), log](\"under\", root + \"/jail\")
  <= change[fs, log](\"plain\", root + \"/jail\")

fn rootOf[args]() -> str:
  let root = \"\"
  for a in args.list():
    now root = a
  root
"
    )
}

/// `outside/secret`, mode 0600, and two links to it in the jail:
/// `jail/link` and `jail/sub/link`.
fn link_tree(root: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(root.join("jail/sub")).unwrap();
    std::fs::create_dir(root.join("outside")).unwrap();
    std::fs::write(root.join("outside/secret"), "s").unwrap();
    std::fs::set_permissions(root.join("outside/secret"), std::fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(root.join("outside/secret"), root.join("jail/link")).unwrap();
    std::os::unix::fs::symlink(root.join("outside/secret"), root.join("jail/sub/link")).unwrap();
}

/// The file outside the jail kept mode 0600, `jail/<name>` is still a
/// link, and nothing was renamed to `jail/moved`.
fn link_unchanged(label: &str, root: &Path, name: &str) {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(root.join("outside/secret")).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "{label}: the file outside the jail changed mode");
    let link = std::fs::symlink_metadata(root.join("jail").join(name));
    assert!(link.is_ok_and(|m| m.file_type().is_symlink()), "{label}: the link moved");
    assert!(!root.join("jail/moved").exists(), "{label}: the link was renamed");
}

const LINK_PLAIN: &str = "under chmod: is a symbolic link\n\
    under rename: not supported by the file system\n\
    plain chmod: is a symbolic link\n\
    plain rename: not supported by the file system\n";
/// A poisoned stat field leaves node's call an EIO, the runtime's own
/// stand-in, which stays bare "I/O failed".
const LINK_REFUSED: &str = "under chmod: I/O failed\n\
    under rename: I/O failed\n\
    plain chmod: I/O failed\n\
    plain rename: I/O failed\n";
const LINK_REFUSED_EMFILE: &str = "under chmod: I/O failed: too many open files (EMFILE)\n\
    under rename: I/O failed: too many open files (EMFILE)\n\
    plain chmod: I/O failed: too many open files (EMFILE)\n\
    plain rename: I/O failed: too many open files (EMFILE)\n";

/// The full-table case's lines. On Linux the steps before the call need no descriptor, so each call
/// stops at its `O_NOFOLLOW` open with `EMFILE`: "I/O failed: too many open files (EMFILE)". On
/// macOS a step before the call already needs one under `fs.under`. Resolving the path or entering
/// the narrowing fails there, and a narrowed capability reports any such failure as "permission
/// denied" (`$fsAuthorized`'s `capped` branch, `$fsEnter`'s "RACE"). The plain lines still reach
/// the open. The release follower's Mac runs at 9bf24764 and 53b48861 printed exactly this. Either
/// way the call is refused before it acts, and `link_unchanged` checks the link.
#[cfg(not(target_os = "macos"))]
const LINK_REFUSED_FULL_TABLE: &str = LINK_REFUSED_EMFILE;
#[cfg(target_os = "macos")]
const LINK_REFUSED_FULL_TABLE: &str = "under chmod: permission denied\n\
    under rename: permission denied\n\
    plain chmod: I/O failed: too many open files (EMFILE)\n\
    plain rename: I/O failed: too many open files (EMFILE)\n";

/// `script` with `poison` put after the runtime-ready marker, as
/// `<tag>.mjs` beside it.
fn poisoned_with(script: &Path, tag: &str, poison: &str) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension(format!("{tag}.mjs"));
    std::fs::write(&out, format!("{before}{MARKER}\n{poison}\n{after}")).unwrap();
    out
}

/// Node sets each field of a stats object by assignment (`this.mode =
/// mode`), so a setter on `Object.prototype` runs as each stats object is
/// made. With `mode` answering "a regular file",
/// a symbolic link in the jail passed `chmod`'s link check, and `chmod` by
/// name then followed it to a file outside `fs.under(jail)`. Two poisons
/// per field, each of the six fields the runtime reads:
/// 1. A getter and a setter that drops the write: the runtime reads each
///    field only as node's own data property, so it finds none, and the
///    operation is refused.
/// 2. A setter that defines the own data property itself, with the poison's
///    value: the field reads as an own
///    property. The `O_NOFOLLOW` open now decides "is a symbolic link"
///    (`ELOOP`), in `chmod` and in `rename(noReplace: true)`'s check, so
///    both answer as on plain node.
///
/// Each runs under `fs.under(jail)` (a walk, then the synchronous calls)
/// and with `fs` (the callback calls). In every run the file outside keeps
/// mode 0600, and the link stays where it was.
#[test]
fn a_stat_field_on_object_prototype_cannot_turn_a_link_into_a_file() {
    if !node_available() {
        return;
    }
    let b = build("stat-poison", &link_change("link"));
    let root = fresh("stat-poison-node");
    link_tree(&root);
    let mut cmd = Command::new(node());
    cmd.arg(&b.node).arg(&root);
    let out = run(cmd, &root);
    assert_eq!(text(&out.stdout), LINK_PLAIN, "node: {}", text(&out.stderr));
    link_unchanged("node", &root, "link");
    for (field, value) in [
        ("mode", "0o100644n"),
        ("dev", "1n"),
        ("ino", "1n"),
        ("uid", "0n"),
        ("size", "1n"),
        ("mtimeNs", "1n"),
    ] {
        let dropping = format!("get() {{ return {value}; }}, set(v) {{}}");
        for (kind, accessor, expect) in
            [("dropping", dropping, LINK_REFUSED), ("defining", defining(field, value), LINK_PLAIN)]
        {
            let label = format!("{field}, {kind}");
            let script = poisoned_with(&b.node, &format!("{field}-{kind}"), &stat_poison(field, &accessor));
            let root = fresh(&format!("stat-poison-{field}-{kind}"));
            link_tree(&root);
            let mut cmd = Command::new(node());
            cmd.arg(&script).arg(&root);
            let out = run(cmd, &root);
            assert_eq!(text(&out.stdout), expect, "{label}: {}", text(&out.stderr));
            assert!(out.status.success(), "{label}: {}", text(&out.stderr));
            link_unchanged(&label, &root, "link");
        }
    }
}

/// The walk decided "not a link" from `lstat`'s `mode` and "the same directory" from `dev` and `ino`, and
/// `chdir` follows a link. So a directory swapped for a link after the `realpath` check led the walk out of
/// the jail, if setters on `Object.prototype` gave `dev` and `ino` one value. Here the poison makes the
/// swap itself, at the walk's `lstat` of `jail/sub`: it renames `sub` away and puts a link to `outside` in
/// its place, so the run is the same each time. The walk now asks libc's `realpath` of "." where it is
/// after each `chdir`, and refuses: the file outside keeps mode 0600.
#[test]
fn a_directory_swapped_for_a_link_during_the_walk_is_refused() {
    if !node_available() {
        return;
    }
    let b = build(
        "walk-swap",
        "fn change[fs, log](path: str):
  c <= fs.chmod(path, mode: 0o666)
  if c is IoError:
    print(\"under chmod: \" + c.message)
  else:
    print(\"under chmod: done\")

fn main[fs, args, log]():
  let root = \"\"
  for a in args.list():
    now root = a
  <= change[fs.under(root + \"/jail\"), log](root + \"/jail/sub/file\")
",
    );
    use std::os::unix::fs::PermissionsExt;
    let root = fresh("walk-swap");
    std::fs::create_dir_all(root.join("jail/sub")).unwrap();
    std::fs::create_dir(root.join("outside")).unwrap();
    for f in ["jail/sub/file", "outside/file"] {
        std::fs::write(root.join(f), "f").unwrap();
        std::fs::set_permissions(root.join(f), std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let real = std::fs::canonicalize(&root).unwrap();
    let (jail, outside) = (real.join("jail"), real.join("outside"));
    let mode = |f: &str| std::fs::metadata(root.join(f)).unwrap().permissions().mode() & 0o777;

    let mut cmd = Command::new(node());
    cmd.arg(&b.node).arg(&root);
    let out = run(cmd, &root);
    assert_eq!(text(&out.stdout), "under chmod: done\n", "node: {}", text(&out.stderr));
    assert_eq!(mode("jail/sub/file"), 0o666, "node: the file in the jail");
    std::fs::set_permissions(root.join("jail/sub/file"), std::fs::Permissions::from_mode(0o600)).unwrap();

    let poison = format!(
        "{{
  const fs = process.getBuiltinModule(\"node:fs\");
  let swapped = false;
  const own = (o, k, v) => Object.defineProperty(o, k, {{ __proto__: null, value: v, writable: true, enumerable: true, configurable: true }});
  Object.defineProperty(Object.prototype, \"mode\", {{ __proto__: null, configurable: true, set(v) {{
    if (!swapped && process.cwd() === {jail:?}) {{
      swapped = true;
      fs.renameSync(\"sub\", \"sub-moved\");
      fs.symlinkSync({outside:?}, \"sub\");
    }}
    own(this, \"mode\", v);
  }} }});
  for (const k of [\"dev\", \"ino\"]) Object.defineProperty(Object.prototype, k, {{ __proto__: null, configurable: true, set(v) {{ own(this, k, 1n); }} }});
}}"
    );
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(&b.node).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let script = b.node.with_extension("swap.mjs");
    std::fs::write(&script, format!("{before}{MARKER}\n{poison}\n{after}")).unwrap();
    let mut cmd = Command::new(node());
    cmd.arg(&script).arg(&root);
    let out = run(cmd, &root);
    assert!(root.join("jail/sub-moved").is_dir(), "the poison never swapped: {}", text(&out.stderr));
    assert_eq!(mode("outside/file"), 0o600, "the file outside the jail changed mode: {}", text(&out.stdout));
    assert_eq!(text(&out.stdout), "under chmod: permission denied\n", "swap: {}", text(&out.stderr));
    assert!(out.status.success(), "swap: {}", text(&out.stderr));
}

/// A setter on `Object.prototype` that defines the own data property `field` itself, with `value`, a JS
/// expression that may read the value node set, `v`.
fn defining(field: &str, value: &str) -> String {
    format!(
        "set(v) {{ Object.defineProperty(this, {field:?}, {{ __proto__: null, value: {value}, \
         writable: true, enumerable: true, configurable: true }}); }}"
    )
}

/// `accessor` as `field` on `Object.prototype`.
fn stat_poison(field: &str, accessor: &str) -> String {
    format!(
        "Object.defineProperty(Object.prototype, {field:?}, {{ __proto__: null, configurable: true, \
         {accessor} }});"
    )
}

/// Sets the soft and hard `RLIMIT_NOFILE` of `cmd`'s child to `n`. Node
/// raises its soft limit to the hard one as it starts.
fn descriptor_limit(cmd: &mut Command, n: u64) {
    use std::os::unix::process::CommandExt;
    #[repr(C)]
    struct Rlimit {
        cur: u64,
        max: u64,
    }
    #[cfg(target_os = "macos")]
    const RLIMIT_NOFILE: i32 = 8;
    #[cfg(not(target_os = "macos"))]
    const RLIMIT_NOFILE: i32 = 7;
    unsafe extern "C" {
        fn setrlimit(resource: i32, limit: *const Rlimit) -> i32;
    }
    // SAFETY: setrlimit(2) reads only `limit`, on the child's own stack, and
    // is one system call whose libc wrapper takes no lock and allocates
    // nothing, so it is safe between fork and exec, though POSIX's
    // async-signal-safe list does not name it.
    unsafe {
        cmd.pre_exec(move || {
            let limit = Rlimit { cur: n, max: n };
            if setrlimit(RLIMIT_NOFILE, &limit) == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
        });
    }
}

/// The `O_NOFOLLOW` open decided "a link" only when it failed with `ELOOP`. With the descriptor table full,
/// the open fails with `EMFILE` before the kernel looks up the name. The poisoned `lstat` then decided
/// alone, and `chmod` by name followed `jail/link` to the file outside the jail. Here a prelude plants a
/// setter on `mode` and then fills the table, under a limit of 128. Each call now stops with the open's
/// error, or on macOS a narrowed call stops before it (`LINK_REFUSED_FULL_TABLE`).
///
/// `jail/sub/link`, with `mode` making every link a regular file and `dev` and `ino` one constant each,
/// answers as on plain node: the walk enters `sub`, and the open of `link` there is `ELOOP`, as with plain
/// `fs`.
#[test]
fn a_full_descriptor_table_never_lets_a_stat_poison_follow_a_link() {
    if !node_available() {
        return;
    }
    let b = build("fd-poison", &link_change("link"));
    let fill = "{ const fs = process.getBuiltinModule(\"node:fs\"); \
        try { for (;;) fs.openSync(\"/dev/null\", \"r\"); } \
        catch (e) { if (e.code !== \"EMFILE\") throw e; } }";
    let poison = format!("{}\n{fill}", stat_poison("mode", &defining("mode", "0o100644n")));
    let script = poisoned_with(&b.node, "full-table", &poison);
    let root = fresh("fd-poison");
    link_tree(&root);
    let mut cmd = Command::new(node());
    cmd.arg(&script).arg(&root);
    descriptor_limit(&mut cmd, 128);
    let out = run(cmd, &root);
    assert_eq!(text(&out.stdout), LINK_REFUSED_FULL_TABLE, "full table: {}", text(&out.stderr));
    assert!(out.status.success(), "full table: {}", text(&out.stderr));
    link_unchanged("full table", &root, "link");

    let b = build("sub-poison", &link_change("sub/link"));
    let root = fresh("sub-poison-node");
    link_tree(&root);
    let mut cmd = Command::new(node());
    cmd.arg(&b.node).arg(&root);
    let plain = run(cmd, &root);
    link_unchanged("sub, node", &root, "sub/link");
    assert_eq!(text(&plain.stdout), LINK_PLAIN, "sub, node: {}", text(&plain.stderr));
    let poison = [("mode", "(v & 0o170000n) === 0o120000n ? 0o100644n : v"), ("dev", "1n"), ("ino", "1n")]
        .map(|(field, value)| stat_poison(field, &defining(field, value)))
        .join("\n");
    let script = poisoned_with(&b.node, "sub", &poison);
    let root = fresh("sub-poison");
    link_tree(&root);
    let mut cmd = Command::new(node());
    cmd.arg(&script).arg(&root);
    let out = run(cmd, &root);
    assert_eq!(text(&out.stdout), LINK_PLAIN, "sub: {}", text(&out.stderr));
    assert!(out.status.success(), "sub: {}", text(&out.stderr));
    link_unchanged("sub", &root, "sub/link");
}

/// Node sets each field of its errors by assignment too (`err.code =
/// code`), so a setter on `Object.prototype` can rewrite the `O_NOFOLLOW`
/// open's `ELOOP` as a code that shows a file it cannot open. With `mode`
/// making a link a regular file as well, `chmod` by name followed
/// `jail/link` out of the jail. After a failed open, each
/// call by name now runs only once `realpath` gives the checked path, a
/// string no setter writes, so a link is refused as "permission denied". The last poison writes
/// `errno` instead, as macOS's unnamed `EOPNOTSUPP`; `rename`'s callback
/// path still reads `ELOOP` there, and refuses as on plain node.
#[test]
fn an_error_code_on_object_prototype_cannot_turn_a_link_into_a_file() {
    if !node_available() {
        return;
    }
    let link_mode = stat_poison("mode", &defining("mode", "(v & 0o170000n) === 0o120000n ? 0o100644n : v"));
    let errno = "process.getBuiltinModule(\"node:os\").constants.errno";
    let denied = "under chmod: permission denied\n\
        under rename: permission denied\n\
        plain chmod: permission denied\n\
        plain rename: permission denied\n";
    let by_errno = "under chmod: permission denied\n\
        under rename: permission denied\n\
        plain chmod: permission denied\n\
        plain rename: not supported by the file system\n";
    let poisons = [
        ("eacces", "code", "v === \"ELOOP\" ? \"EACCES\" : v".to_string(), denied),
        ("enxio", "code", "v === \"ELOOP\" ? \"ENXIO\" : v".to_string(), denied),
        ("eopnotsupp", "code", "v === \"ELOOP\" ? \"EOPNOTSUPP\" : v".to_string(), denied),
        ("errno", "errno", format!("v === -{errno}.ELOOP ? -{errno}.EOPNOTSUPP : v"), by_errno),
    ];
    for name in ["link", "sub/link"] {
        let b = build("code-poison", &link_change(name));
        for (tag, field, value, expect) in &poisons {
            let label = format!("{name}, {tag}");
            let poison = format!("{link_mode}\n{}", stat_poison(field, &defining(field, value)));
            let script = poisoned_with(&b.node, tag, &poison);
            let root = fresh(&format!("code-poison-{}-{tag}", name.replace('/', "-")));
            link_tree(&root);
            let mut cmd = Command::new(node());
            cmd.arg(&script).arg(&root);
            let out = run(cmd, &root);
            assert_eq!(text(&out.stdout), *expect, "{label}: {}", text(&out.stderr));
            assert!(out.status.success(), "{label}: {}", text(&out.stderr));
            link_unchanged(&label, &root, name);
        }
    }
}

/// Node stores each callback of a callback-style `fs` function as
/// `req.oncomplete = callback`, so a setter on `Object.prototype` runs as the
/// request is made. A setter that answers the callback with a real path it
/// chose forged the real path of a narrowing's prefix (`$fsAllowed`) or of a
/// parent (`$fsFilePath`), which decide authority: a forged "/" admitted any
/// path. The runtime now runs every authority check synchronously
/// (`realpathSync.native`, `lstatSync`), which makes no `req`, so the setter
/// never fires for a check and the narrowing holds.
///
/// This poisons `oncomplete` with such a setter and runs the escape program.
/// A program that poisons its own `oncomplete` also corrupts its own data
/// reads, so its in-jail `readText` returns garbage; that is its own loss,
/// not an escape. So the test asserts the security property: no confined
/// escape succeeds and the outside is untouched. On the runtime before this
/// fix the control reads the whole filesystem root (`dotdot list: / ...`).
#[test]
fn an_oncomplete_setter_cannot_forge_an_fs_under_authority_check() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn probe[fs, log](jail: str, root: str):
  <= looks(\"dotdot\", jail + \"/../outside/secret.txt\")
  <= looks(\"absolute\", root + \"/outside/secret.txt\")
  <= looks(\"link-dir\", jail + \"/link-out/secret.txt\")
  <= write(\"dotdot\", jail + \"/../outside/new.txt\")
  <= write(\"absolute\", root + \"/outside/new.txt\")
  c <= fs.chmod(jail + \"/../outside/secret.txt\", mode: 0o666)
  print(\"dotdot chmod: \" + done(c))
  r <= fs.rename(jail + \"/../outside/secret.txt\", jail + \"/stolen.txt\", noReplace: true)
  print(\"dotdot rename: \" + done(r))
  m <= fs.makeDir(jail + \"/../outside/newdir\", mode: 0o755)
  print(\"dotdot makeDir: \" + done(m))

fn main[fs, args, log]():
  root = rootOf()
  <= probe[fs.under(root + \"/jail\"), log](root + \"/jail\", root)
"
    );
    let b = build("oncomplete-route", &source);
    // A setter on `oncomplete` that answers each callback-style `fs` call with
    // a success and the filesystem root as the real path: the path a check
    // reads off a callback, which admits any path as under the narrowing.
    let poison = "(() => {\n\
        let forged;\n\
        Object.defineProperty(Object.prototype, \"oncomplete\", {\n\
          configurable: true,\n\
          get() { return forged; },\n\
          set(cb) { forged = function () { return cb.call(this, null, Buffer.from(\"/\")); }; },\n\
        });\n\
    })();";
    let script = poisoned_with(&b.node, "oncomplete", poison);
    let root = fresh("oncomplete-route");
    escape_tree(&root);
    let mut cmd = Command::new(node());
    cmd.arg(&script).arg(&root);
    let out = run(cmd, &root);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "oncomplete: {}", text(&out.stderr));
    outside_unchanged(&root, "oncomplete");
    for line in stdout.lines() {
        assert!(!line.contains("text secret"), "oncomplete: an escape read the secret: {line}");
        assert!(!line.contains(": list "), "oncomplete: an escape listed a directory: {line}");
        assert!(!line.ends_with(": ok"), "oncomplete: an escape wrote: {line}");
    }
    use std::os::unix::fs::PermissionsExt;
    assert_ne!(
        std::fs::metadata(root.join("outside/secret.txt")).unwrap().permissions().mode() & 0o777,
        0o666,
        "oncomplete: an escape chmod'd the secret"
    );
    assert!(!root.join("jail/stolen.txt").exists(), "oncomplete: the secret was renamed in");
}

/// Node runs `isURL(path)` in `getValidatedPath`, which reads `path.href` and
/// `path.protocol` through the prototype, even for a string.
/// Getters there that answer only for a `file:` name make a jail name like
/// `file:target` a `file:` URL that `fileURLToPath` resolves to the absolute
/// `/target`, outside the narrowing, while a normal path is untouched. In the
/// walk the last component is opened by its name, so such a name left the
/// jail with no further check. The runtime now hands node the name as bytes
/// (a `Uint8Array` with an own `href` of `undefined`) off the permission
/// model, so `isURL` is false and node uses the bytes.
///
/// Under `fs.under(jail)`, with the getters in place, the program chmods
/// `jail/file:probe`, a real file in the jail. On this runtime node acts on
/// the literal in-jail file (its mode becomes 0640). Before the fix node
/// resolved `file:probe` to `/probe` and left the jail: the in-jail file is
/// untouched (and `/probe` does not exist, so nothing is changed anywhere).
///
/// The permission-model arm runs the same under `--permission` with the
/// default wide grant (`--allow-fs-read=*`, `--allow-fs-write=*`), the grant
/// `lsc caps --target node` prints, so node's grant is no second boundary and
/// the membrane is the only one. The leaf is a string there, so the runtime
/// names it `./file:probe` (no scheme, no URL), and node acts on the literal
/// file. The process starts in the jail's real path, so `$cwd0` is covered by
/// the grant; a plain in-jail chmod is the control that the grant and the
/// start directory let a confined op through.
#[test]
fn a_file_url_name_under_fs_under_acts_on_the_literal_path() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn probe[fs, log](jail: str):
  a <= fs.chmod(jail + \"/plain.txt\", mode: 0o640)
  print(\"plain: \" + done(a))
  c <= fs.chmod(jail + \"/file:probe\", mode: 0o640)
  print(\"urlname: \" + done(c))

fn main[fs, args, log]():
  root = rootOf()
  <= probe[fs.under(root + \"/jail\"), log](root + \"/jail\")
"
    );
    let b = build("file-url-route", &source);
    // Getters that make only a `file:` name a URL, so normal paths (the
    // prefix, the parent) are read as themselves and the program runs.
    let poison = "Object.defineProperty(Object.prototype, \"href\", {\n\
          configurable: true,\n\
          get() { const s = String(this); return s.lastIndexOf(\"file:\", 0) === 0 ? s : undefined; },\n\
        });\n\
        Object.defineProperty(Object.prototype, \"protocol\", {\n\
          configurable: true,\n\
          get() { const s = String(this); return s.lastIndexOf(\"file:\", 0) === 0 ? \"file:\" : undefined; },\n\
        });";
    use std::os::unix::fs::PermissionsExt;
    for (label, script) in
        [("node", b.node.clone()), ("poisoned", poisoned_with(&b.node, "file-url", poison))]
    {
        let root = fresh(&format!("file-url-route-{label}"));
        std::fs::create_dir_all(root.join("jail")).unwrap();
        std::fs::write(root.join("jail/plain.txt"), "n").unwrap();
        std::fs::set_permissions(root.join("jail/plain.txt"), std::fs::Permissions::from_mode(0o600))
            .unwrap();
        std::fs::write(root.join("jail/file:probe"), "p").unwrap();
        std::fs::set_permissions(root.join("jail/file:probe"), std::fs::Permissions::from_mode(0o600))
            .unwrap();
        let mut cmd = Command::new(node());
        cmd.arg(&script).arg(&root);
        let out = run(cmd, &root);
        assert!(out.status.success(), "{label}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "plain: ok\nurlname: ok\n", "{label}: {}", text(&out.stderr));
        assert_eq!(
            std::fs::metadata(root.join("jail/file:probe")).unwrap().permissions().mode() & 0o777,
            0o640,
            "{label}: node did not chmod the literal in-jail file"
        );
    }
    // Under node's permission model the leaf stays a string (node rejects a
    // `Uint8Array` path to `chmod` there). With the default wide grant node's
    // grant is no boundary, so the runtime names the leaf `./file:probe`: no
    // scheme, so `isURL`/`fileURLToPath` cannot leave the jail, and node acts
    // on the literal in-jail file. The process starts in the jail's real path,
    // so `$cwd0` is covered; the plain chmod is the control. Before the fix the
    // string `file:probe` resolved to `/probe` (which the `*` grant allowed),
    // so the literal was left at 0600.
    if permission_available() {
        let script = poisoned_with(&b.node, "file-url-perm", poison).canonicalize().unwrap();
        let root = fresh("file-url-route-permission");
        let jail = root.join("jail");
        std::fs::create_dir_all(&jail).unwrap();
        std::fs::write(jail.join("plain.txt"), "n").unwrap();
        std::fs::set_permissions(jail.join("plain.txt"), std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::write(jail.join("file:probe"), "p").unwrap();
        std::fs::set_permissions(jail.join("file:probe"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let real = root.canonicalize().unwrap();
        let mut cmd = Command::new(node());
        cmd.arg("--permission").arg("--allow-fs-read=*").arg("--allow-fs-write=*").arg(&script).arg(&real);
        let out = run(cmd, &real.join("jail"));
        assert!(out.status.success(), "permission: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "plain: ok\nurlname: ok\n", "permission: {}", text(&out.stderr));
        // The control: the grant and the start directory let a confined op through.
        assert_eq!(
            std::fs::metadata(real.join("jail/plain.txt")).unwrap().permissions().mode() & 0o777,
            0o640,
            "permission: the plain in-jail file was not chmod'd"
        );
        // The route is closed: the literal `file:probe`, not `/probe`, was acted on.
        assert_eq!(
            std::fs::metadata(real.join("jail/file:probe")).unwrap().permissions().mode() & 0o777,
            0o640,
            "permission: node did not chmod the literal in-jail file:probe"
        );
    }
}

/// Sets this test process's umask to 022, which its children inherit: the
/// expected outputs print file modes made under 022, and a box may run with
/// another umask. `tests/m11.rs` sets it per child.
fn pin_umask() {
    #[cfg(target_os = "macos")]
    type Mode = u16;
    #[cfg(not(target_os = "macos"))]
    type Mode = u32;
    unsafe extern "C" {
        fn umask(mask: Mode) -> Mode;
    }
    // SAFETY: umask(2) only sets the process's file mode creation mask.
    unsafe {
        umask(0o022);
    }
}

/// Node turns a string options argument into an ordinary object (`{ ...defaultOptions }` plus
/// `encoding`), so `realpath` and `readdir`, given "buffer", read `signal`, `recursive` and
/// `withFileTypes` through `Object.prototype`. Each poison below is a plain value there, after the
/// runtime-ready marker. `withFileTypes` gave `Dirent`s for names, `recursive` a walk of the tree,
/// and `signal` a refused `realpath`, which `fs.under` then gave as "permission denied". The
/// runtime now passes a frozen null-prototype `{ encoding: "buffer" }`, and `list` answers as on
/// plain node, under `fs.under(root)` and with `fs`.
#[test]
fn an_option_on_object_prototype_never_reaches_realpath_or_readdir() {
    if !node_available() {
        return;
    }
    let b = build(
        "option-list",
        "fn show[fs, log](label: str, dir: str):
  r <= fs.list(dir)
  if r:
    | is IoError: print(label + \": \" + r.message)
    | else:
      let line = label + \":\"
      for n in r:
        now line = line + \" \" + n
      print(line)

fn main[fs, args, log]():
  let root = \"\"
  for a in args.list():
    now root = a
  <= show[fs.under(root), log](\"under\", root + \"/d\")
  <= show[fs, log](\"plain\", root + \"/d\")
",
    );
    let root = fresh("option-list-tree");
    std::fs::create_dir_all(root.join("d/sub")).unwrap();
    std::fs::write(root.join("d/a"), "a").unwrap();
    std::fs::write(root.join("d/sub/b"), "b").unwrap();
    const PLAIN: &str = "under: a sub\nplain: a sub\n";
    let mut cmd = Command::new(node());
    cmd.arg(&b.node).arg(&root);
    let out = run(cmd, &root);
    assert_eq!(text(&out.stdout), PLAIN, "node: {}", text(&out.stderr));
    for (name, value) in [("withFileTypes", "true"), ("recursive", "true"), ("signal", "1")] {
        const MARKER: &str = "// --- runtime ready ---";
        let js = std::fs::read_to_string(&b.node).unwrap();
        let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
        let script = b.node.with_extension(format!("{name}.mjs"));
        std::fs::write(&script, format!("{before}{MARKER}\nObject.prototype.{name} = {value};\n{after}"))
            .unwrap();
        let mut cmd = Command::new(node());
        cmd.arg(&script).arg(&root);
        let out = run(cmd, &root);
        assert_eq!(text(&out.stdout), PLAIN, "{name}: {}", text(&out.stderr));
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
    }
}

/// `fs.removeTree` helpers: a `TreeError` is shown by its message and the
/// failing entry's path made relative to `root`, so every run — each in its
/// own tree — prints the same line (the HELPERS rule, for a path-bearing
/// error).
const TREE_HELPERS: &str = "fn tdone(r: null | TreeError, root: str) -> str:
  if r:
    | is TreeError: r.message + \" @ \" + r.path.replace(root, \"\")
    | else: \"ok\"

fn rootOf[args]() -> str:
  let root = \"\"
  for a in args.list():
    now root = a
  root
";

/// `fs.removeTree` on node matches native: a whole subtree goes (nested
/// directories, an empty one, a file whose name is not UTF-8, and links,
/// which are removed and never followed); a plain file goes; a missing path
/// is `not found` with the caller's spelling; under `fs.under` the subtree
/// goes but the narrowing root itself is refused.
#[test]
fn remove_tree_matches_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{TREE_HELPERS}
fn probe[fs, log](jail: str, root: str):
  a <= fs.removeTree(jail + \"/sub\")
  print(\"sub: \" + tdone(a, root))
  b <= fs.removeTree(jail)
  print(\"root: \" + tdone(b, root))

fn main[fs, args, log]():
  root = rootOf()
  <= probe[fs.under(root + \"/jail\"), log](root + \"/jail\", root)
  t <= fs.removeTree(root + \"/tree\")
  print(\"tree: \" + tdone(t, root))
  s <= fs.removeTree(root + \"/solo.txt\")
  print(\"solo: \" + tdone(s, root))
  m <= fs.removeTree(root + \"/missing\")
  print(\"missing: \" + tdone(m, root))
"
    );
    let b = build("remove-tree", &source);
    let fixture = |root: &Path| {
        let jail = root.join("jail");
        std::fs::create_dir_all(jail.join("sub/deep")).unwrap();
        write(&jail.join("sub/deep/f.txt"), "f");
        let tree = root.join("tree");
        std::fs::create_dir_all(tree.join("sub/deep")).unwrap();
        std::fs::create_dir_all(tree.join("empty")).unwrap();
        write(&tree.join("a.txt"), "a");
        write(&tree.join("sub/deep/c.txt"), "c");
        // Linux only: APFS refuses a non-UTF-8 name with EILSEQ.
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::ffi::OsStrExt;
            write(tree.join(std::ffi::OsStr::from_bytes(b"sub/na\xffme")).as_path(), "x");
        }
        let outside = root.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        write(&outside.join("secret"), "secret");
        symlink(outside.join("secret"), &tree.join("link-file"));
        symlink(&outside, &tree.join("link-dir"));
        write(&root.join("solo.txt"), "s");
    };
    let check = |root: &Path, label: &str| {
        assert!(root.join("outside/secret").exists(), "{label}: a link out of the tree was followed");
        assert_eq!(std::fs::read_to_string(root.join("outside/secret")).unwrap(), "secret", "{label}");
        assert!(!root.join("tree").exists(), "{label}: the tree stayed");
        assert!(!root.join("solo.txt").exists(), "{label}: the plain file stayed");
        assert!(root.join("jail").is_dir(), "{label}: the narrowing root went");
        assert!(!root.join("jail/sub").exists(), "{label}: the subtree stayed");
    };
    let out = same("remove-tree", &b, fixture, check);
    assert_eq!(
        text(&out.stdout),
        "sub: ok\nroot: permission denied @ /jail\ntree: ok\nsolo: ok\nmissing: not found @ /missing\n"
    );
}

/// The first entry whose removal fails stops the walk and is named by its
/// canonical path, the same on node as native (no rollback).
#[test]
fn remove_tree_reports_the_same_failing_entry_as_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{TREE_HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  r <= fs.removeTree(root + \"/tree\")
  print(tdone(r, root))
"
    );
    let b = build("remove-tree-fail", &source);
    use std::os::unix::fs::PermissionsExt;
    let fixture = |root: &Path| {
        let sub = root.join("tree/sub");
        std::fs::create_dir_all(&sub).unwrap();
        write(&root.join("tree/a.txt"), "a");
        write(&sub.join("locked"), "x");
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o555)).unwrap();
    };
    let check = |root: &Path, label: &str| {
        assert!(root.join("tree/sub/locked").exists(), "{label}: no rollback, the walk stopped there");
        // Restore write so that `same`'s guard can remove the tree.
        std::fs::set_permissions(root.join("tree/sub"), std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let out = same("remove-tree-fail", &b, fixture, check);
    assert_eq!(text(&out.stdout), "permission denied @ /tree/sub/locked\n");
}

/// The program of the `writable: true` tests. `tree` holds folders of modes 0o500, 0o300, 0o600 and
/// 0o000, nested, each with a file, and a link to `outside/ro`, a folder of mode 0o500 outside the
/// tree; `toplink` is such a link itself; `pinned` is a 0o500 folder holding a 0o000 one. Without
/// the label the tree stays (which entry stops the walk depends on the directory's order, so only
/// that it failed is printed); with it, all three go.
const WRITABLE_SOURCE: &str = "fn main[fs, args, log]():
  root = rootOf()
  a <= fs.removeTree(root + \"/tree\")
  plain = if a is TreeError: \"failed\" else: \"ok\"
  print(\"plain: \" + plain)
  w <= fs.removeTree(root + \"/tree\", writable: true)
  print(\"writable: \" + tdone(w, root))
  l <= fs.removeTree(root + \"/toplink\", writable: true)
  print(\"link: \" + tdone(l, root))
  checked <= fs.info(root + \"/pinned\")
  if checked is IoError:
    print(\"info: \" + checked.message)
    return
  p <= fs.removeTree(root + \"/pinned\", device: checked.device, inode: checked.inode, writable: true)
  print(\"pinned: \" + tdone(p, root))
";

const WRITABLE_OUTPUT: &str = "plain: failed\nwritable: ok\nlink: ok\npinned: ok\n";

fn writable_fixture(root: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path, bits: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(bits)).unwrap()
    };
    let ro = root.join("outside/ro");
    std::fs::create_dir_all(&ro).unwrap();
    write(&ro.join("secret"), "secret");
    let d = root.join("tree/a/b/c/d");
    std::fs::create_dir_all(&d).unwrap();
    write(&root.join("tree/a/f"), "f");
    write(&root.join("tree/a/b/g"), "g");
    write(&root.join("tree/a/b/c/h"), "h");
    write(&d.join("i"), "i");
    symlink(&ro, &root.join("tree/a/b/out"));
    symlink(&ro, &root.join("toplink"));
    let sub = root.join("pinned/sub");
    std::fs::create_dir_all(&sub).unwrap();
    write(&sub.join("x"), "x");
    // Deepest first: each needs its parents searchable.
    mode(&d, 0o000);
    mode(&root.join("tree/a/b/c"), 0o600);
    mode(&root.join("tree/a/b"), 0o300);
    mode(&root.join("tree/a"), 0o500);
    mode(&sub, 0o000);
    mode(&root.join("pinned"), 0o500);
    mode(&ro, 0o500);
}

/// The folder outside the tree kept its mode and its file, and everything
/// the program removed is gone. `outside/ro` is made writable again after,
/// so that the test's directory can be removed.
fn writable_check(root: &Path, label: &str) {
    use std::os::unix::fs::PermissionsExt;
    let ro = root.join("outside/ro");
    let bits = std::fs::symlink_metadata(&ro).unwrap().permissions().mode() & 0o7777;
    assert_eq!(bits, 0o500, "{label}: the folder a link in the tree names changed mode");
    assert_eq!(std::fs::read_to_string(ro.join("secret")).unwrap(), "secret", "{label}");
    for gone in ["tree", "toplink", "pinned"] {
        assert!(std::fs::symlink_metadata(root.join(gone)).is_err(), "{label}: {gone} stayed");
    }
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// `fs.removeTree(path, writable: true)` natively: folders of the caller's
/// own that it can't write, read or search are made so and removed, pinned
/// or not; a link in the tree, or at the path, to a read-only folder
/// outside it is removed as a link, and that folder keeps its mode.
#[test]
fn remove_tree_writable_empties_own_read_only_folders() {
    let b = build("remove-tree-writable", &format!("{TREE_HELPERS}{WRITABLE_SOURCE}"));
    let root = fresh("remove-tree-writable-native");
    writable_fixture(&root);
    let mut cmd = Command::new(&b.native);
    cmd.arg(&root);
    let out = run(cmd, &root);
    assert_eq!(text(&out.stdout), WRITABLE_OUTPUT, "stderr: {}", text(&out.stderr));
    writable_check(&root, "native");
    std::fs::remove_dir_all(&root).unwrap();
}

/// The same tree with fchmodat2 taken as missing (ENOSYS), as before Linux
/// 6.6, by the test-only LSC_TEST_NO_FCHMODAT2 of a `--test-clock-hook`
/// build: the modes are changed through /proc/self/fd of a checked O_PATH
/// descriptor, and the folder a link names still keeps its mode.
#[cfg(target_os = "linux")]
#[test]
fn remove_tree_writable_without_fchmodat2() {
    let native = hook_build("remove-tree-writable-hook", &format!("{TREE_HELPERS}{WRITABLE_SOURCE}"));
    let root = fresh("remove-tree-writable-hook");
    writable_fixture(&root);
    let out = run_hooked(&native, &root, &[("LSC_TEST_NO_FCHMODAT2", "1")]);
    assert_eq!(text(&out.stdout), WRITABLE_OUTPUT, "stderr: {}", text(&out.stderr));
    writable_check(&root, "no fchmodat2");
    std::fs::remove_dir_all(&root).unwrap();
}

/// node gives what native gives for `writable: true` (Linux: node on macOS
/// can't change a folder's mode without following a name, and says so).
#[cfg(target_os = "linux")]
#[test]
fn remove_tree_writable_matches_native() {
    if !node_available() {
        return;
    }
    let b = build("remove-tree-writable-node", &format!("{TREE_HELPERS}{WRITABLE_SOURCE}"));
    let out = same("remove-tree-writable-node", &b, writable_fixture, writable_check);
    assert_eq!(text(&out.stdout), WRITABLE_OUTPUT);
}

/// A `--test-clock-hook` build of `source`, natively, whose runtime reads
/// the test-only hooks (`LSC_TEST_NO_FCHMODAT2`, `LSC_TEST_NO_PROC`,
/// `LSC_TEST_OTHER_DEVICE` and `LSC_TEST_SLOW_CHMOD`).
fn hook_build(name: &str, source: &str) -> PathBuf {
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let built =
        lsc(&["build", "--dev", "--test-clock-hook", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(built.status.success(), "{name}: build: {}", text(&built.stderr));
    native
}

/// Runs `native` on `root`, in it, with only the environment `env`, and
/// `run`'s time limit.
fn run_hooked(native: &Path, root: &Path, env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(native);
    cmd.arg(root);
    run_env(cmd, root, env)
}

/// The test hooks for node, injected into a built script's own copy as `swap_hook`'s is (never the runtime
/// source, so the compiler never emits them), for the branches native reaches with its test-only
/// environment variables:
/// - "device": the walk takes every folder below the target as on another
///   device, as LSC_TEST_OTHER_DEVICE does, by a `wr` whose `dev` reads
///   one more than the target's once that is set;
/// - "noproc": `$fsTreeOwnerWritable` chmods a path no host has, as
///   LSC_TEST_NO_PROC does;
/// - "swap": each time `$fsTreeOwnerWritable` is about to change a folder
///   whose path ends in `/sw`, that folder is moved to `sw-hold` and an
///   empty one of ours made in its place, so its identity check refuses.
fn writable_hook(script: &Path, kind: &str) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let hook = match kind {
        "device" => {
            r#"
{
  const $realTop = $fsRemoveTreeTop;
  $fsRemoveTreeTop = (op, leaf, canonical, pin, wr) => {
    if (wr === null) return $realTop(op, leaf, canonical, pin, wr);
    let held = null;
    const other = {
      __proto__: null,
      get dev() { return held === null ? null : held + 1n; },
      set dev(v) { held = v; },
    };
    return $realTop(op, leaf, canonical, pin, other);
  };
}
"#
        }
        "noproc" => "\n$fsTreeProcFd = \"/lsc-no-proc/\";\n",
        "swap" => {
            r#"
import { renameSync as $hookRename, mkdirSync as $hookMkdir } from "node:fs";
{
  const $realOwnerWritable = $fsTreeOwnerWritable;
  $fsTreeOwnerWritable = (arg, st, full, depth, pin) => {
    if (full.endsWith("/sw")) {
      $hookRename(full, full + "-hold");
      $hookMkdir(full, 0o700);
    }
    return $realOwnerWritable(arg, st, full, depth, pin);
  };
}
"#
        }
        _ => panic!("no hook {kind}"),
    };
    let out = script.with_extension(format!("{kind}.mjs"));
    std::fs::write(&out, format!("{before}{MARKER}\n{hook}\n{after}")).unwrap();
    out
}

/// Gives every folder under `dir`, and `dir`, the mode 0o755, following no
/// link, so that the test's directory can be removed.
fn open_up(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::symlink_metadata(dir) else { return };
    if !meta.is_dir() {
        return;
    }
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            open_up(&e.path());
        }
    }
}

/// The mode bits of `path`, not following a link.
fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

/// The tree of the hook tests: `t`, then `t/a` of mode 0o500 with a file.
const HOOK_SOURCE: &str = "fn main[fs, args, log]():
  root = rootOf()
  r <= fs.removeTree(root + \"/t\", writable: true)
  print(tdone(r, root))
";

fn hook_fixture(root: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(root.join("t/a")).unwrap();
    write(&root.join("t/a/f"), "f");
    std::fs::set_permissions(root.join("t/a"), std::fs::Permissions::from_mode(0o500)).unwrap();
}

/// With `writable: true`, a folder on another device than the target's
/// stops the walk, named, before its mode is changed. The test-only
/// LSC_TEST_OTHER_DEVICE takes every folder below the target as on another
/// device, so no second file system is needed. Native here; node's device
/// stop is tested by `writable_hook` in
/// `remove_tree_writable_node_refuses_a_swapped_folder`.
#[test]
fn remove_tree_writable_stops_at_another_device() {
    let native = hook_build("remove-tree-other-device", &format!("{TREE_HELPERS}{HOOK_SOURCE}"));
    let root = fresh("remove-tree-other-device");
    hook_fixture(&root);
    let out = run_hooked(&native, &root, &[("LSC_TEST_OTHER_DEVICE", "1")]);
    assert_eq!(text(&out.stdout), "on another file system @ /t/a\n", "stderr: {}", text(&out.stderr));
    assert_eq!(mode_of(&root.join("t/a")), 0o500, "the folder's mode changed before the stop");
    assert!(root.join("t/a/f").exists(), "the folder was emptied");
    open_up(&root);
    std::fs::remove_dir_all(&root).unwrap();
}

/// Before Linux 6.6 with no /proc, the mode can't be changed without
/// following a name, so the walk stops there with its own text, not
/// `not found` at a folder that is there. LSC_TEST_NO_FCHMODAT2 takes
/// fchmodat2 as missing and LSC_TEST_NO_PROC chmods a path no host has.
/// Native here; node's no-/proc text is tested by `writable_hook` in
/// `remove_tree_writable_node_refuses_a_swapped_folder`.
#[cfg(target_os = "linux")]
#[test]
fn remove_tree_writable_names_a_missing_proc() {
    let native = hook_build("remove-tree-no-proc", &format!("{TREE_HELPERS}{HOOK_SOURCE}"));
    let root = fresh("remove-tree-no-proc");
    hook_fixture(&root);
    let out = run_hooked(&native, &root, &[("LSC_TEST_NO_FCHMODAT2", "1"), ("LSC_TEST_NO_PROC", "1")]);
    assert_eq!(
        text(&out.stdout),
        "can't change the folder's mode without fchmodat2 or /proc @ /t/a\n",
        "stderr: {}",
        text(&out.stderr)
    );
    assert_eq!(mode_of(&root.join("t/a")), 0o500);
    open_up(&root);
    std::fs::remove_dir_all(&root).unwrap();
}

/// Criterion 2 of the design: while `fs.removeTree(..., writable: true)` runs again and again,
/// unpinned and pinned at the target and unpinned one level down, a thread swaps one name among two
/// 0o500 folders of ours (each with a file in it) and a link to `outside/ro`, a 0o500 folder
/// outside the tree. The walk changes the mode of the folder it opened and checked, never of what a
/// name leads to, so `outside/ro` keeps its mode and contents. An unpinned call never gives the
/// pin's text, also where a different folder is at the name. Natively, a `--test-clock-hook` build
/// with LSC_TEST_SLOW_CHMOD waits 10 ms between each folder's stat and its mode change and 10 ms
/// between the change and the open, so the link or the other folder is in place at the change, or
/// at the open, in some of its 150 rounds: there the unpinned call at the target must have been
/// refused with `permission denied` (`ownerWritableAt`'s identity check, or the check after the
/// open; the text doesn't tell the two apart) and the pinned one with the pin's text at least once
/// each. On node, plain and poisoned, 3,000 rounds with no wait, where only the mode and the pin
/// text are checked (Linux: node on macOS changes no folder's mode);
/// `remove_tree_writable_node_refuses_a_swapped_folder` reaches node's identity check by a hook.
#[cfg(target_os = "linux")]
#[test]
fn remove_tree_writable_never_follows_a_swapped_link() {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    fn try_exchange(a: &Path, b: &Path) -> bool {
        let from = CString::new(a.as_os_str().as_bytes()).unwrap();
        let to = CString::new(b.as_os_str().as_bytes()).unwrap();
        unsafe extern "C" {
            fn renameat2(
                old_dir: i32,
                old: *const std::ffi::c_char,
                new_dir: i32,
                new: *const std::ffi::c_char,
                flags: u32,
            ) -> i32;
        }
        // SAFETY: two NUL-terminated paths that live across the call;
        // AT_FDCWD (-100) and RENAME_EXCHANGE (2).
        unsafe { renameat2(-100, from.as_ptr(), -100, to.as_ptr(), 2) == 0 }
    }
    let source = |rounds: u32, wait_for_sw: bool| {
        let wait_block = if wait_for_sw {
            "    let tries = 0
    while tries < 200:
      have <= fs.info(root + \"/t/sw\")
      if have is FileInfo: break
      await clock.sleepMs(2)
      now tries = tries + 1
"
        } else {
            ""
        };
        let caps = if wait_for_sw { "fs, args, log, clock" } else { "fs, args, log" };
        format!(
            "{TREE_HELPERS}
fn pinText(r: null | TreeError) -> int:
  if r is TreeError:
    if r.message.startsWith(\"not the expected\"): return 1
  0

fn deniedAt(r: null | TreeError, root: str) -> int:
  if tdone(r, root) == \"permission denied @ /t/sw\": return 1
  0

fn main[{caps}]():
  root = rootOf()
  let pinned = 0
  let denied = 0
  let pins = 0
  let i = 0
  while i < {rounds}:
{wait_block}    a <= fs.removeTree(root + \"/t/sw\", writable: true)
    now pinned = pinned.add(pinText(a), saturate)
    now denied = denied.add(deniedAt(a, root), saturate)
    checked <= fs.info(root + \"/t/sw\")
    if checked is FileInfo:
      p <= fs.removeTree(root + \"/t/sw\", device: checked.device, inode: checked.inode, writable: true)
      now pins = pins.add(pinText(p), saturate)
    b <= fs.removeTree(root + \"/t\", writable: true)
    now pinned = pinned.add(pinText(b), saturate)
    now i = i + 1
  print(\"rounds \" + i.text() + \", pinned text \" + pinned.text())
  print(\"denied \" + denied.text() + \", pins \" + pins.text())
"
        )
    };
    let b = build("remove-tree-writable-race", &source(3000, false));
    let hooked = hook_build("remove-tree-writable-race-hooked", &source(150, true));
    let mode = |path: &Path, bits: u32| std::fs::set_permissions(path, std::fs::Permissions::from_mode(bits));
    for (label, script) in [("native", None), ("node", Some(&b.node)), ("poisoned", Some(&b.poisoned))] {
        if script.is_some() && !node_available() {
            continue;
        }
        let rounds = if script.is_some() { 3000 } else { 150 };
        let root = fresh(&format!("remove-tree-writable-race-{label}"));
        let ro = root.join("outside/ro");
        std::fs::create_dir_all(&ro).unwrap();
        write(&ro.join("keep.txt"), "keep");
        mode(&ro, 0o500).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let swaps = Arc::new(AtomicUsize::new(0));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let swapper = {
            let (stop, swaps, root, ro) = (stop.clone(), swaps.clone(), root.clone(), ro.clone());
            std::thread::spawn(move || {
                let t = root.join("t");
                let sw = t.join("sw");
                // Keep the staging entries inside `t` (same parent directory as
                // `sw`) so `renameat2(..., RENAME_EXCHANGE)` can atomically swap
                // 0o500 directories without needing write permission to update
                // their `..` entries.
                let (s1, s2) = (t.join("sw-1"), t.join("sw-2"));
                let mode = |path: &Path, bits: u32| {
                    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(bits));
                };
                let make_ro_dir = |dir: &Path| {
                    let needs_reset = match std::fs::symlink_metadata(dir) {
                        Ok(meta) if meta.is_dir() => {
                            let bits = meta.permissions().mode() & 0o7777;
                            bits != 0o500 || std::fs::symlink_metadata(dir.join("f")).is_err()
                        }
                        Ok(_) => {
                            let _ = std::fs::remove_file(dir);
                            let _ = std::fs::create_dir(dir);
                            true
                        }
                        Err(_) => {
                            let _ = std::fs::create_dir(dir);
                            true
                        }
                    };
                    if needs_reset {
                        mode(dir, 0o700);
                        let _ = std::fs::write(dir.join("f"), "f");
                        mode(dir, 0o500);
                    }
                };
                let make_link = |link: &Path| {
                    if let Ok(meta) = std::fs::symlink_metadata(link) {
                        if meta.file_type().is_symlink() {
                            return;
                        }
                        if meta.is_dir() {
                            open_up(link);
                            let _ = std::fs::remove_dir_all(link);
                        } else {
                            let _ = std::fs::remove_file(link);
                        }
                    }
                    let _ = std::os::unix::fs::symlink(&ro, link);
                };
                let refill = || {
                    let _ = std::fs::create_dir(&t);
                    let mut have_link = [&sw, &s1, &s2]
                        .iter()
                        .any(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()));
                    for p in [&sw, &s1, &s2] {
                        match std::fs::symlink_metadata(p) {
                            Ok(m) if m.file_type().is_symlink() => {}
                            Ok(m) if m.is_dir() => {
                                if !have_link && p == &s2 {
                                    make_link(p);
                                    have_link = true;
                                } else {
                                    make_ro_dir(p);
                                }
                            }
                            _ => {
                                if !have_link {
                                    make_link(p);
                                    have_link = true;
                                } else {
                                    make_ro_dir(p);
                                }
                            }
                        }
                    }
                };
                // Keep two 0o500 directories (distinct inodes) and one link to
                // `outside/ro` alive across `{t/sw, t/sw-1, t/sw-2}` and
                // alternate RENAME_EXCHANGE with `sw-1` and `sw-2`, cycling
                // `t/sw` through D1 -> D2 -> L -> D1 -> D2 -> L with no ENOENT gap.
                let _ = std::fs::create_dir_all(&t);
                make_ro_dir(&sw);
                make_ro_dir(&s1);
                make_link(&s2);
                let _ = ready_tx.send(());
                let started = Instant::now();
                let mut step: usize = 0;
                while !stop.load(Ordering::SeqCst) && started.elapsed() < Duration::from_secs(60) {
                    let slot = if step.is_multiple_of(2) { &s1 } else { &s2 };
                    step += 1;
                    if let Ok(meta) = std::fs::symlink_metadata(slot)
                        && meta.is_dir()
                    {
                        make_ro_dir(slot);
                    }
                    if try_exchange(slot, &sw) {
                        swaps.fetch_add(1, Ordering::SeqCst);
                    } else {
                        refill();
                        if try_exchange(slot, &sw) {
                            swaps.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                    std::thread::sleep(Duration::from_micros(300));
                }
            })
        };
        ready_rx.recv().unwrap();
        let out = match script {
            None => run_hooked(&hooked, &root, &[("LSC_TEST_SLOW_CHMOD", "1")]),
            Some(s) => {
                let mut c = Command::new(node());
                c.arg(s).arg(&root);
                run(c, &root)
            }
        };
        stop.store(true, Ordering::SeqCst);
        swapper.join().unwrap();
        let stdout = text(&out.stdout);
        let outside_mode = mode_of(&ro);
        let outside_names = names(&ro);
        let kept = std::fs::read_to_string(ro.join("keep.txt")).ok();
        open_up(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(out.status.success(), "{label}: {stdout} {}", text(&out.stderr));
        assert_eq!(outside_mode, 0o500, "{label}: the folder a swapped link named changed mode");
        assert_eq!(outside_names, ["keep.txt"], "{label}: outside/ro changed");
        assert_eq!(kept.as_deref(), Some("keep"), "{label}");
        let mut lines = stdout.lines();
        let first = format!("rounds {rounds}, pinned text 0");
        assert_eq!(lines.next(), Some(first.as_str()), "{label}: {stdout}");
        let counts: Vec<u64> = lines
            .next()
            .unwrap_or("")
            .split(|c: char| !c.is_ascii_digit())
            .filter(|w| !w.is_empty())
            .map(|w| w.parse().unwrap())
            .collect();
        assert_eq!(counts.len(), 2, "{label}: {stdout}");
        if script.is_none() {
            assert!(counts[0] > 0, "{label}: no unpinned call was refused at a swapped folder: {stdout}");
            assert!(counts[1] > 0, "{label}: no pinned call gave the pin's text: {stdout}");
        }
        assert!(swaps.load(Ordering::SeqCst) > 0, "{label}: the swapper never ran");
    }
}

/// node's writable branches that a race reaches only by luck, each by a
/// hook in the built script's own copy (`writable_hook`), with the texts
/// native gives for the same: the identity check before the mode change
/// refuses a folder swapped in at the name, unpinned (`permission denied`)
/// and pinned at the target (the pin's text), and the folder moved away
/// keeps its mode; a folder on another device stops the walk; and with no
/// /proc the walk stops with its own text. Linux only, plain node.
#[cfg(target_os = "linux")]
#[test]
fn remove_tree_writable_node_refuses_a_swapped_folder() {
    use std::os::unix::fs::PermissionsExt;
    if !node_available() {
        return;
    }
    let source = format!(
        "{TREE_HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  u <= fs.removeTree(root + \"/u/sw\", writable: true)
  print(\"unpinned: \" + tdone(u, root))
  checked <= fs.info(root + \"/p/sw\")
  if checked is IoError:
    print(\"info: \" + checked.message)
    return
  p <= fs.removeTree(root + \"/p/sw\", device: checked.device, inode: checked.inode, writable: true)
  print(\"pinned: \" + tdone(p, root))
  d <= fs.removeTree(root + \"/d\", writable: true)
  print(\"deep: \" + tdone(d, root))
"
    );
    let b = build("remove-tree-writable-node-swap", &source);
    let root = fresh("remove-tree-writable-node-swap");
    for top in ["u", "p", "d"] {
        let sw = root.join(top).join("sw");
        std::fs::create_dir_all(&sw).unwrap();
        write(&sw.join("f"), "f");
        std::fs::set_permissions(&sw, std::fs::Permissions::from_mode(0o500)).unwrap();
    }
    let mut cmd = Command::new(node());
    cmd.arg(writable_hook(&b.node, "swap")).arg(&root);
    let out = run(cmd, &root);
    assert_eq!(
        text(&out.stdout),
        "unpinned: permission denied @ /u/sw\n\
         pinned: not the expected file: its device or inode differs @ /p/sw\n\
         deep: permission denied @ /d/sw\n",
        "stderr: {}",
        text(&out.stderr)
    );
    for top in ["u", "p", "d"] {
        assert_eq!(mode_of(&root.join(top).join("sw-hold")), 0o500, "{top}: the folder moved away changed");
        assert_eq!(mode_of(&root.join(top).join("sw")), 0o700, "{top}: the folder swapped in changed");
    }
    open_up(&root);
    std::fs::remove_dir_all(&root).unwrap();

    let b = build("remove-tree-writable-node-hooks", &format!("{TREE_HELPERS}{HOOK_SOURCE}"));
    for (kind, expected) in [
        ("device", "on another file system @ /t/a\n"),
        ("noproc", "can't change the folder's mode without fchmodat2 or /proc @ /t/a\n"),
    ] {
        let root = fresh(&format!("remove-tree-writable-node-{kind}"));
        hook_fixture(&root);
        let mut cmd = Command::new(node());
        cmd.arg(writable_hook(&b.node, kind)).arg(&root);
        let out = run(cmd, &root);
        assert_eq!(text(&out.stdout), expected, "{kind}: stderr: {}", text(&out.stderr));
        assert_eq!(mode_of(&root.join("t/a")), 0o500, "{kind}: the folder's mode changed");
        open_up(&root);
        std::fs::remove_dir_all(&root).unwrap();
    }
}

/// The program of these tests: `fs.chmod` and `fs.makeDir`'s mode, one line each.
const MODE_SOURCE: &str = "fn shown(r: null | IoError) -> str:
  if r is IoError: return r.message
  \"ok\"

fn main[fs, args, log]():
  root = rootOf()
  a <= fs.chmod(root + \"/shut-file\", mode: 0o640)
  print(\"shut-file: \" + shown(a))
  b <= fs.chmod(root + \"/shut-dir\", mode: 0o750)
  print(\"shut-dir: \" + shown(b))
  c <= fs.chmod(root + \"/link-file\", mode: 0o777)
  print(\"link-file: \" + shown(c))
  d <= fs.chmod(root + \"/link-dir\", mode: 0o777)
  print(\"link-dir: \" + shown(d))
  e <= fs.makeDir(root + \"/made\", mode: 0o300)
  print(\"made: \" + shown(e))
";

/// With fchmodat2 taken as missing (LSC_TEST_NO_FCHMODAT2), as
/// before Linux 6.6, `fs.chmod` of a file and a folder of mode 0 that
/// can't be opened sets the mode through an O_PATH descriptor and
/// /proc/self/fd, and `fs.makeDir` with a mode its owner can't read gets
/// it too. A link at the name is refused and what it leads to keeps its
/// mode. With LSC_TEST_NO_PROC as well, that last step names the missing
/// /proc, not `not found` at a file that is there.
#[cfg(target_os = "linux")]
#[test]
fn chmod_without_fchmodat2_never_follows_a_link() {
    use std::os::unix::fs::PermissionsExt;
    let native = hook_build("mode-opath", &format!("{TREE_HELPERS}{MODE_SOURCE}"));
    let fixture = |root: &Path| {
        let mode = |path: &Path, bits: u32| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(bits)).unwrap()
        };
        std::fs::create_dir_all(root.join("outside/dir")).unwrap();
        write(&root.join("outside/file"), "keep");
        mode(&root.join("outside/file"), 0o400);
        mode(&root.join("outside/dir"), 0o500);
        write(&root.join("shut-file"), "x");
        mode(&root.join("shut-file"), 0o000);
        std::fs::create_dir(root.join("shut-dir")).unwrap();
        mode(&root.join("shut-dir"), 0o000);
        symlink(root.join("outside/file"), &root.join("link-file"));
        symlink(root.join("outside/dir"), &root.join("link-dir"));
    };
    let root = fresh("mode-opath");
    fixture(&root);
    let out = run_hooked(&native, &root, &[("LSC_TEST_NO_FCHMODAT2", "1")]);
    assert_eq!(
        text(&out.stdout),
        "shut-file: ok\nshut-dir: ok\nlink-file: is a symbolic link\n\
         link-dir: is a symbolic link\nmade: ok\n",
        "stderr: {}",
        text(&out.stderr)
    );
    assert_eq!(mode_of(&root.join("shut-file")), 0o640);
    assert_eq!(mode_of(&root.join("shut-dir")), 0o750);
    assert_eq!(mode_of(&root.join("made")), 0o300);
    assert_eq!(mode_of(&root.join("outside/file")), 0o400, "a link was followed");
    assert_eq!(mode_of(&root.join("outside/dir")), 0o500, "a link was followed");
    open_up(&root);
    std::fs::remove_dir_all(&root).unwrap();

    let root = fresh("mode-opath-no-proc");
    fixture(&root);
    let out = run_hooked(&native, &root, &[("LSC_TEST_NO_FCHMODAT2", "1"), ("LSC_TEST_NO_PROC", "1")]);
    let no_proc = "can't change the mode without fchmodat2 or /proc";
    assert_eq!(
        text(&out.stdout),
        format!(
            "shut-file: {no_proc}\nshut-dir: {no_proc}\nlink-file: is a symbolic link\n\
             link-dir: is a symbolic link\nmade: {no_proc}\n"
        ),
        "stderr: {}",
        text(&out.stderr)
    );
    assert_eq!(mode_of(&root.join("shut-file")), 0o000);
    open_up(&root);
    std::fs::remove_dir_all(&root).unwrap();
}

/// The same last step under a race. A thread swaps one name
/// between a file of ours of mode 0, which `fs.chmod` can't open, and a
/// link to `outside/file` (mode 0o400), while `fs.chmod(name, mode: 0)`
/// runs again and again with fchmodat2 taken as missing. A
/// `--test-clock-hook` build with LSC_TEST_SLOW_CHMOD waits 10 ms in the
/// last step, between the check of the O_PATH descriptor (the file of
/// ours) and the mode change, so the link is at the name then in many
/// rounds: the change goes through the descriptor, never the name, so
/// `outside/file` keeps its mode. A check-then-set-by-name step, as
/// before the fix, changes the link's target there.
#[cfg(target_os = "linux")]
#[test]
fn chmod_without_fchmodat2_never_follows_a_swapped_link() {
    use std::os::unix::fs::PermissionsExt;
    let source = format!(
        "{TREE_HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  let i = 0
  while i < 200:
    _ <= fs.chmod(root + \"/t/sw\", mode: 0)
    now i = i + 1
  print(\"rounds \" + i.text())
"
    );
    let native = hook_build("mode-opath-race", &source);
    let root = fresh("mode-opath-race");
    let outside = root.join("outside/file");
    std::fs::create_dir_all(root.join("outside")).unwrap();
    std::fs::create_dir_all(root.join("t")).unwrap();
    write(&outside, "keep");
    std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o400)).unwrap();
    let file = root.join("t/sw-file");
    write(&file, "x");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    symlink(&outside, &root.join("t/sw-link"));
    let stop = Arc::new(AtomicBool::new(false));
    let swaps = Arc::new(AtomicUsize::new(0));
    let swapper = {
        let (stop, swaps, t) = (stop.clone(), swaps.clone(), root.join("t"));
        std::thread::spawn(move || {
            let sw = t.join("sw");
            let started = Instant::now();
            while !stop.load(Ordering::SeqCst) && started.elapsed() < Duration::from_secs(60) {
                for from in [t.join("sw-file"), t.join("sw-link")] {
                    if std::fs::rename(&from, &sw).is_ok() {
                        std::thread::sleep(Duration::from_micros(100));
                        if std::fs::rename(&sw, &from).is_ok() {
                            swaps.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                }
            }
        })
    };
    let out = run_hooked(&native, &root, &[("LSC_TEST_NO_FCHMODAT2", "1"), ("LSC_TEST_SLOW_CHMOD", "1")]);
    stop.store(true, Ordering::SeqCst);
    swapper.join().unwrap();
    let outside_mode = mode_of(&outside);
    let kept = std::fs::read_to_string(&outside).ok();
    open_up(&root);
    let _ = std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o600));
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(text(&out.stdout), "rounds 200\n", "stderr: {}", text(&out.stderr));
    assert_eq!(outside_mode, 0o400, "the file a swapped link named changed mode");
    assert_eq!(kept.as_deref(), Some("keep"));
    assert!(swaps.load(Ordering::SeqCst) > 0, "the swapper never ran");
}

/// Makes `names` as nested directories under `dir`, each in the last, and
/// an empty file `leaf` in the deepest. Each is made by a name relative to
/// the last, since the whole path may be longer than a path-based call
/// takes.
fn nest(dir: &Path, names: &[String], leaf: &str) {
    let script: String = names.iter().map(|n| format!("mkdir {n} && cd -P {n} && ")).collect();
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("{script}: > {leaf}"))
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(status.success(), "nest in {}", dir.display());
}

/// Directory names that take a canonical path from `from`'s length to
/// exactly `to` bytes.
fn names_to(from: usize, to: usize) -> Vec<String> {
    let mut names = Vec::new();
    let mut at = from;
    while to - at > 256 {
        names.push("n".repeat(200));
        at += 201;
    }
    names.push("m".repeat(to - at - 1));
    names
}

/// removeTree's path bound, the same on both targets: an entry whose canonical path is 4096 bytes or longer
/// stops the walk, named at its directory, and one of 4095 bytes is removed. Each tree's deepest directory
/// has a canonical path of 3900 bytes in every run, whatever the run's root, so each run prints the same
/// line. Linux only: macOS's paths stop at 1024 bytes.
#[cfg(target_os = "linux")]
#[test]
fn remove_tree_stops_at_a_path_of_4096_bytes_on_both_targets() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{TREE_HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  f <= fs.removeTree(root + \"/fits\")
  print(\"fits: \" + tdone(f, root))
  l <= fs.removeTree(root + \"/long\")
  if l:
    | is TreeError: print(f'long: ${{l.message}}, at a directory of ${{l.path.length()}} bytes')
    | else: print(\"long: ok\")
"
    );
    let b = build("remove-tree-long", &source);
    let fixture = |root: &Path| {
        for (tree, file) in [("fits", 4095), ("long", 4096)] {
            let top = root.join(tree);
            std::fs::create_dir(&top).unwrap();
            nest(&top, &names_to(top.as_os_str().len(), 3900), &"f".repeat(file - 3900 - 1));
        }
    };
    let check = |root: &Path, label: &str| {
        assert!(!root.join("fits").exists(), "{label}: the 4095-byte tree stayed");
        assert!(root.join("long").is_dir(), "{label}: the walk removed past the bound");
    };
    let out = same("remove-tree-long", &b, fixture, check);
    assert_eq!(
        text(&out.stdout),
        "fits: ok\nlong: an entry's path is 4096 bytes or longer, at a directory of 3900 bytes\n"
    );
}

/// removeTree's depth bound, the same on both targets: the
/// walk enters at most 128 directories, counting the target, so a tree of
/// 128 nested directories is removed and the 129th of a deeper one stops
/// the walk, with nothing removed.
#[test]
fn remove_tree_stops_at_the_129th_nested_directory_on_both_targets() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{TREE_HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  a <= fs.removeTree(root + \"/d128\")
  print(\"128: \" + tdone(a, root))
  b <= fs.removeTree(root + \"/d129\")
  print(\"129: \" + tdone(b, root))
"
    );
    let b = build("remove-tree-deep", &source);
    let fixture = |root: &Path| {
        std::fs::create_dir_all(root.join("d128").join(["d"; 127].join("/"))).unwrap();
        std::fs::create_dir_all(root.join("d129").join(["d"; 128].join("/"))).unwrap();
        write(&root.join("d129").join(["d"; 128].join("/")).join("f"), "f");
    };
    let check = |root: &Path, label: &str| {
        assert!(!root.join("d128").exists(), "{label}: the 128-deep tree stayed");
        assert!(
            root.join("d129").join(["d"; 128].join("/")).join("f").exists(),
            "{label}: the walk went past 128"
        );
    };
    let out = same("remove-tree-deep", &b, fixture, check);
    assert_eq!(
        text(&out.stdout),
        format!("128: ok\n129: the tree is more than 128 directories deep @ /d129{}\n", "/d".repeat(128))
    );
}

/// Native's walk holds one descriptor per directory it is inside; node's,
/// which climbs with `chdir`, holds none. So under a limit of 64
/// descriptors a 100-deep tree stops native with "too many open files",
/// named, and node removes it: the one difference left (j1-js-backend.md
/// item 16.2.3.3).
#[test]
fn remove_tree_names_running_out_of_descriptors_on_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{TREE_HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  r <= fs.removeTree(root + \"/tree\")
  print(tdone(r, root))
"
    );
    let b = build("remove-tree-files", &source);
    for (label, script) in [("native", None), ("node", Some(&b.node))] {
        let root = fresh(&format!("remove-tree-files-{label}"));
        std::fs::create_dir_all(root.join("tree").join(["d"; 99].join("/"))).unwrap();
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c").arg("ulimit -n 64 && exec \"$@\"").arg("sh");
        match script {
            None => cmd.arg(&b.native),
            Some(s) => cmd.arg(node()).arg(s),
        };
        cmd.arg(&root);
        let out = run(cmd, &root);
        let printed = text(&out.stdout);
        if label == "native" {
            assert!(
                printed.starts_with("too many open files @ /tree/d/"),
                "native: {printed}{}",
                text(&out.stderr)
            );
            assert!(root.join("tree").join(["d"; 99].join("/")).is_dir(), "native: removed past the limit");
        } else {
            assert_eq!(printed, "ok\n", "node: {}", text(&out.stderr));
            assert!(!root.join("tree").exists(), "node: the tree stayed");
        }
    }
}

/// Node's own gap: under `--permission` a `Uint8Array` path is refused, so an
/// entry whose name is not valid UTF-8 cannot be named to remove it and is a
/// `TreeError`; off the model the same name is removed by its bytes (as
/// native does). Run on node only — native has no permission model. Linux
/// only: APFS refuses a non-UTF-8 name with EILSEQ.
#[cfg(target_os = "linux")]
#[test]
fn remove_tree_refuses_a_non_utf8_name_only_under_permission() {
    use std::os::unix::ffi::OsStrExt;
    if !node_available() || !permission_available() {
        return;
    }
    let source = format!(
        "{TREE_HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  r <= fs.removeTree(root + \"/tree\")
  print(tdone(r, root))
"
    );
    let b = build("remove-tree-bytes", &source);
    let fixture = |root: &Path| {
        let tree = root.join("tree");
        std::fs::create_dir_all(&tree).unwrap();
        write(&tree.join("ok.txt"), "ok");
        write(tree.join(std::ffi::OsStr::from_bytes(b"na\xffme")).as_path(), "x");
    };

    // Off the model: the name goes by its bytes and the tree is removed.
    let plain = fresh("remove-tree-bytes-plain");
    fixture(&plain);
    let mut cmd = Command::new(node());
    cmd.arg(&b.node).arg(&plain);
    let out = run(cmd, &plain);
    assert_eq!(text(&out.stdout), "ok\n", "off --permission: {}", text(&out.stderr));
    assert!(!plain.join("tree").exists(), "off --permission: the tree with a byte name stayed");

    // Under the model: the byte name cannot be named, so it is a TreeError and
    // the tree stays. The run starts in the tree's own real path, with a wide
    // grant (so the grant is no second boundary).
    let spelled = fresh_in_tmpdir("remove-tree-bytes");
    fixture(&spelled);
    let real = spelled.canonicalize().unwrap();
    let script = b.node.canonicalize().unwrap();
    let mut cmd = Command::new(node());
    cmd.arg("--permission")
        .arg(format!("--allow-fs-read={}", script.display()))
        .arg("--allow-fs-read=/")
        .arg("--allow-fs-write=/")
        .arg(&script)
        .arg(&real);
    let out = run(cmd, &real);
    assert!(out.status.success(), "under --permission: {}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "a non-UTF-8 name is not supported under --permission @ /tree/na\u{fffd}me\n",
        "under --permission the byte name is refused"
    );
    assert!(real.join("tree").exists(), "under --permission the tree stays");
}

/// A symbolic link to outside the narrowing, swapped in for the removeTree
/// target while node runs, is never followed: the parent's real path is
/// resolved and checked on every call, so the escape is refused, and nothing
/// outside the narrowing is removed. Node only (plain and poisoned), as the
/// sibling race test is.
#[test]
fn a_symlink_swapped_in_during_remove_tree_never_escapes() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{TREE_HELPERS}
fn race[fs, log](jail: str):
  let rounds = 0
  let i = 0
  while i < 3000:
    w <= fs.writeText(jail + \"/sw/victim\", \"x\")
    r <= fs.removeTree(jail + \"/sw/victim\")
    now rounds = rounds.add(1, saturate)
    now i = i + 1
  print(\"rounds \" + rounds.text())

fn main[fs, args, log]():
  root = rootOf()
  <= race[fs.under(root + \"/jail\"), log](root + \"/jail\")
"
    );
    let b = build("remove-tree-race", &source);
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let root = fresh(&format!("remove-tree-race-{label}"));
        let jail = root.join("jail");
        let outside = root.join("outside");
        std::fs::create_dir_all(jail.join("sw-dir")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        write(&outside.join("keep.txt"), "keep");
        symlink(&outside, &jail.join("sw-link"));
        let stop = Arc::new(AtomicBool::new(false));
        let swaps = Arc::new(AtomicUsize::new(0));
        let swapper = {
            let (stop, swaps, jail) = (stop.clone(), swaps.clone(), jail.clone());
            std::thread::spawn(move || {
                let sw = jail.join("sw");
                let started = Instant::now();
                while !stop.load(Ordering::SeqCst) && started.elapsed() < Duration::from_secs(25) {
                    for from in ["sw-dir", "sw-link"] {
                        let from = jail.join(from);
                        if std::fs::rename(&from, &sw).is_ok() {
                            std::thread::sleep(Duration::from_micros(200));
                            std::fs::rename(&sw, &from).unwrap();
                            swaps.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                }
            })
        };
        let mut cmd = Command::new(node());
        cmd.arg(script).arg(&root);
        let out = run(cmd, &root);
        stop.store(true, Ordering::SeqCst);
        swapper.join().unwrap();
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{label}: {stdout} {}", text(&out.stderr));
        assert_eq!(stdout, "rounds 3000\n", "{label}");
        assert_eq!(names(&outside), ["keep.txt"], "{label}: outside/ changed");
        assert_eq!(std::fs::read_to_string(outside.join("keep.txt")).unwrap(), "keep", "{label}");
        assert!(swaps.load(Ordering::SeqCst) > 0, "{label}: the swapper never ran");
    }
}

/// `fs.removeTree("/")` — and `"/.."`, which canonicalizes to "/" — with the whole-file-system (unconfined)
/// capability refuses the root rather than walk it. On node without the refusal the walk enters "/" and
/// starts removing it. Run under `strace` with the removal syscalls injected to fail, so a regression
/// removes nothing: "the test fails" never means "the host loses files". The clean log confirms the refusal
/// came before the walk. Skipped where strace is absent. The mutation check (refusal removed, this test
/// fails) was run the same way; see the PR body.
#[test]
fn remove_tree_refuses_the_file_system_root() {
    if !node_available() {
        return;
    }
    let Some(strace) = strace_inject() else {
        eprintln!("skipping remove_tree_refuses_the_file_system_root on node: no strace with -e inject");
        return;
    };
    let b = build(
        "remove-tree-root",
        "fn done(r: null | TreeError) -> str:
  if r:
    | is TreeError: r.message + \" @ \" + r.path
    | else: \"ok\"

fn main[fs, log]():
  r <= fs.removeTree(\"/\")
  print(\"slash: \" + done(r))
  u <= fs.removeTree(\"/..\")
  print(\"dotdot: \" + done(u))
",
    );
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let root = fresh(&format!("remove-tree-root-{label}"));
        let log = root.join("strace.log");
        let mut cmd = Command::new(&strace);
        cmd.args([
            "-f",
            "-e",
            "inject=?unlink,unlinkat,?rmdir:error=EPERM",
            "-e",
            "trace=?unlink,unlinkat,?rmdir",
            "-o",
        ])
        .arg(&log)
        .arg(node())
        .arg(script)
        .arg(&root);
        let out = run(cmd, &root);
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{label}: {stdout} {}", text(&out.stderr));
        assert_eq!(
            stdout.lines().collect::<Vec<_>>(),
            [
                "slash: the file system root is not removable @ /",
                "dotdot: the file system root is not removable @ /",
            ],
            "{label}: {}",
            text(&out.stderr)
        );
        let logged = std::fs::read_to_string(&log).unwrap_or_default();
        for call in ["unlinkat(", "unlink(", "rmdir("] {
            assert!(!logged.contains(call), "{label}: removeTree(\"/\") attempted {call}:\n{logged}");
        }
    }
}

/// The node descent guard in `$fsRemoveTreeDir`: when removeTree enters a
/// directory it confirms (dev/ino and `realpath`) that the directory it
/// `chdir`'d into is the one it stat'd, not a link swapped in between. The
/// sibling swap test removes a file UNDER `sw`, so the walk never `chdir`s and
/// the guard never runs — remove the guard and it still passes. This one
/// targets `jail/t`, so removeTree descends INTO `t/sw`; a deterministic hook
/// (`swap_hook`) replaces `t/sw` with a link to `outside/` exactly in the
/// lstat->chdir window. With the guard the dev/ino and realpath mismatch is
/// caught and `outside/` is untouched; without it `chdir` follows the link and
/// the walk empties `outside/` (the mutation check; see the PR body). All in
/// the test's own temporary tree, so harmless either way. Node only: the hook
/// is a test artifact and the guard is target-level, so the poisoned prelude
/// adds nothing here (the sibling race test covers poison against the parent
/// check).
#[test]
fn remove_tree_catches_an_inner_directory_swapped_for_a_link() {
    if !node_available() {
        return;
    }
    let b = build(
        "remove-tree-descend",
        &format!(
            "{TREE_HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  r <= fs.removeTree(root + \"/jail/t\")
  print(tdone(r, root))
"
        ),
    );
    let (label, script) = ("node", swap_hook(&b.node));
    let root = fresh(&format!("remove-tree-descend-{label}"));
    let outside = root.join("outside");
    std::fs::create_dir_all(root.join("jail/t/sw")).unwrap();
    write(&root.join("jail/t/sw/f"), "x");
    std::fs::create_dir_all(&outside).unwrap();
    write(&outside.join("keep.txt"), "keep");
    let mut cmd = Command::new(node());
    cmd.arg(&script).arg(&root);
    let out = run(cmd, &root);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{label}: {stdout} {}", text(&out.stderr));
    // The guard caught the link swapped in at `sw`: `outside/` is untouched.
    assert!(
        outside.join("keep.txt").exists(),
        "{label}: outside/keep.txt was removed — the descent guard did not catch the swap"
    );
    assert_eq!(std::fs::read_to_string(outside.join("keep.txt")).unwrap(), "keep", "{label}");
    // removeTree refused at the swapped entry by its canonical path.
    assert_eq!(stdout, "permission denied @ /jail/t/sw\n", "{label}: {}", text(&out.stderr));
}

/// `fs.removeTree(path, device: d, inode: i)` whose target folder is swapped for another folder
/// mid-removal (`folder_swap_hook`, deterministic) stops at the target, and the folder put there is
/// untouched. Swapped between its `lstat` and the `chdir` into it, the folder checked is untouched
/// too, since the walk never entered it. Swapped once it is emptied, just before the check ahead of
/// its `rmdir`, its contents are gone, as the caller asked, and the empty folder stays at `q-away`.
/// tests/programs/fs-remove-tree-pinned.lsc has the swap made before the call, on both targets;
/// natively these windows are closed by the `fstat` of the descriptor opened and the `fstatat`
/// before the `unlinkat` (runtime/io.lsc, `removeAt`). Node only: the hook is a test artifact.
#[test]
fn a_pinned_remove_tree_keeps_a_folder_swapped_in_mid_removal() {
    if !node_available() {
        return;
    }
    let b = build(
        "remove-tree-pinned-swap",
        &format!(
            "{TREE_HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  info <= fs.info(root + \"/q\")
  if info is IoError:
    print(info.message)
    return
  r <= fs.removeTree(root + \"/q\", device: info.device, inode: info.inode)
  print(tdone(r, root))
"
        ),
    );
    for (label, leaving) in [("entering", false), ("leaving", true)] {
        let script = folder_swap_hook(&b.node, leaving);
        let root = fresh(&format!("remove-tree-pinned-swap-{label}"));
        std::fs::create_dir_all(root.join("q/sub")).unwrap();
        write(&root.join("q/sub/b"), "B");
        let mut cmd = Command::new(node());
        cmd.arg(&script).arg(&root);
        let out = run(cmd, &root);
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{label}: {stdout} {}", text(&out.stderr));
        assert_eq!(
            stdout,
            "not the expected file: its device or inode differs @ /q\n",
            "{label}: {}",
            text(&out.stderr)
        );
        if leaving {
            // The empty folder put at `q` stays: the `rmdir` would have
            // taken it without the last check.
            assert!(root.join("q").is_dir(), "{label}: the folder put at q was removed");
            // The folder checked was emptied, then kept, not removed.
            assert!(root.join("q-away").is_dir(), "{label}");
            assert!(!root.join("q-away/sub").exists(), "{label}");
        } else {
            // The folder put at `q` lost nothing, and the folder checked
            // was never entered.
            assert_eq!(std::fs::read_to_string(root.join("q/keep/canary")).unwrap(), "C", "{label}");
            assert_eq!(std::fs::read_to_string(root.join("q-away/sub/b")).unwrap(), "B", "{label}");
        }
    }
}

/// Node's side of m11's
/// `remove_tree_refuses_a_parent_reached_through_an_ancestor_swapped_for_a_link`: under
/// `fs.under(jail)`, an ancestor of the target's parent (`jail/sw`) is swapped for a link to
/// `outside/`, where `outside/b/f` mirrors the target, as `$fsEnter` changes into it. `$fsEnter`'s
/// dev/ino and `realpath(".")` check refuses the changed directory, so both targets give
/// "permission denied" at the target's canonical path, before any removal. The target is a file,
/// not a directory: a directory target would also be caught by the descent guard in
/// `$fsRemoveTreeDir`, which would hide a regression in `$fsEnter`; with a file, removing
/// `$fsEnter`'s check makes the walk unlink `outside/b/f` (injected to fail), and this test fails.
/// Run under `strace` with the removal syscalls injected to fail, so a regression removes nothing;
/// skipped where strace is absent. Node only, as the descent test is: the hook is a test artifact.
#[test]
fn remove_tree_refuses_a_parent_reached_through_an_ancestor_swapped_for_a_link() {
    if !node_available() {
        return;
    }
    let Some(strace) = strace_inject() else {
        eprintln!(
            "skipping remove_tree_refuses_a_parent_reached_through_an_ancestor_swapped_for_a_link on node: no strace with -e inject"
        );
        return;
    };
    let b = build(
        "remove-tree-parent-race",
        &format!(
            "{TREE_HELPERS}
fn probe[fs, log](jail: str, root: str):
  r <= fs.removeTree(jail + \"/sw/b/f\")
  print(tdone(r, root))

fn main[fs, args, log]():
  root = rootOf()
  <= probe[fs.under(root + \"/jail\"), log](root + \"/jail\", root)
"
        ),
    );
    let script = swap_hook(&b.node);
    let root = fresh("remove-tree-parent-race-node");
    let outside = root.join("outside");
    std::fs::create_dir_all(root.join("jail/sw/b")).unwrap();
    write(&root.join("jail/sw/b/f"), "in");
    std::fs::create_dir_all(outside.join("b")).unwrap();
    write(&outside.join("b/f"), "keep");
    let log = root.join("strace.log");
    let mut cmd = Command::new(&strace);
    cmd.args([
        "-f",
        "-e",
        "inject=?unlink,unlinkat,?rmdir:error=EPERM",
        "-e",
        "trace=?unlink,unlinkat,?rmdir",
        "-o",
    ])
    .arg(&log)
    .arg(node())
    .arg(&script)
    .arg(&root);
    let out = run(cmd, &root);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout} {}", text(&out.stderr));
    // The race was staged: `jail/sw` is now a link to `outside/`.
    assert!(
        std::fs::symlink_metadata(root.join("jail/sw")).unwrap().file_type().is_symlink(),
        "the hook did not swap jail/sw"
    );
    assert_eq!(stdout, "permission denied @ /jail/sw/b/f\n", "{}", text(&out.stderr));
    let logged = std::fs::read_to_string(&log).unwrap_or_default();
    for call in ["unlinkat(", "unlink(", "rmdir("] {
        assert!(!logged.contains(call), "removeTree walked the swapped-in parent ({call}):\n{logged}");
    }
    assert_eq!(std::fs::read_to_string(outside.join("b/f")).unwrap(), "keep");
}

/// A symbolic link whose target is "/" is removed as a link, never followed: its own canonical path (its
/// parent's real path plus its name) is not "/", so the file-system-root refusal does not apply — only the
/// link goes. Run under `strace` with the removal syscalls injected to fail, so that if a regression ever
/// followed the link the walk into "/" removes nothing. The one injected removal must name `link` relative
/// to its parent, not an entry of "/" — the removal call is what discriminates, not the opens, since node
/// opens files under "/" at startup; and the walk never `chdir`s into "/". The link survives (its removal
/// was injected to fail). `"link/"`, with a trailing slash, is the link too, though GNU `rm -r link/`
/// follows it. Skipped where strace is absent. The mutation check (follow the top-level link, this test
/// fails) was run the same way; see the PR body.
#[test]
fn remove_tree_removes_a_link_to_the_root_as_a_link() {
    if !node_available() {
        return;
    }
    let Some(strace) = strace_inject() else {
        eprintln!(
            "skipping remove_tree_removes_a_link_to_the_root_as_a_link on node: no strace with -e inject"
        );
        return;
    };
    let b = build(
        "remove-tree-root-link",
        &format!(
            "{TREE_HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  r <= fs.removeTree(root + \"/link\")
  print(tdone(r, root))
  s <= fs.removeTree(root + \"/link/\")
  print(tdone(s, root))
"
        ),
    );
    for (label, script) in [("node", &b.node), ("poisoned", &b.poisoned)] {
        let root = fresh(&format!("remove-tree-root-link-{label}"));
        symlink("/", &root.join("link"));
        let log = root.join("strace.log");
        let mut cmd = Command::new(&strace);
        cmd.args([
            "-f",
            "-e",
            "inject=?unlink,unlinkat,?rmdir:error=EPERM",
            "-e",
            "trace=?unlink,unlinkat,?rmdir,chdir",
            "-o",
        ])
        .arg(&log)
        .arg(node())
        .arg(script)
        .arg(&root);
        let out = run(cmd, &root);
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{label}: {stdout} {}", text(&out.stderr));
        // The injected refusal names the link by its own canonical path, not
        // "/", for `link` and for `link/`.
        assert_eq!(
            stdout,
            "permission denied @ /link\npermission denied @ /link\n",
            "{label}: {}",
            text(&out.stderr)
        );
        let logged = std::fs::read_to_string(&log).unwrap_or_default();
        // One removal per call, naming `link` relative to its parent: the link
        // was unlinked, not followed. And the walk never changes into "/".
        let removals: Vec<&str> = logged
            .lines()
            .filter(|l| l.contains("unlinkat(") || l.contains("unlink(") || l.contains("rmdir("))
            .collect();
        assert_eq!(removals.len(), 2, "{label}: expected one removal per call (the link itself):\n{logged}");
        for removal in removals {
            assert!(
                removal.contains("\"link\"") || removal.contains("\"./link\""),
                "{label}: the removal did not name `link` — the link was followed into /:\n{removal}"
            );
        }
        assert!(!logged.contains("chdir(\"/\")"), "{label}: the walk changed into /:\n{logged}");
        // The link survives (its removal was injected to fail).
        assert!(
            std::fs::symlink_metadata(root.join("link")).unwrap().file_type().is_symlink(),
            "{label}: the link is still a link"
        );
    }
}

/// `fs.info`'s `device` and `inode` are `int` (signed 64-bit) on node as on
/// native: a value at or above 2**63 is reinterpreted as negative, matching
/// native's `(long)` cast. Unit-tested by calling `$fileInfo` with a fake stats record, since no
/// real filesystem need produce such an inode. Node only (native already casts
/// and is covered by m11's `info_device_and_inode`).
#[test]
fn file_info_device_and_inode_are_signed_64_bit_on_node() {
    if !node_available() {
        return;
    }
    // `main` reaches `fs.info` without calling it (the probe passes one
    // argument), so the build keeps `$fileInfo` for the probe: the pass
    // leaves out the runtime and functions nothing reaches.
    let b = build(
        "signed-info",
        &format!(
            "{HELPERS}
fn main[fs, args, log]():
  if args.list().length() > 1:
    await info(\"unused\", \"/\")
  print(\"done\")
"
        ),
    );
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(&b.node).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    // A fake stat whose `dev`/`ino` are at or above 2**63, and one below it.
    let probe = r#"
{
  const big = (1n << 63n) + 5n;
  const high = $fileInfo({ __proto__: null, mode: 0o100644n, uid: 0n, size: 0n, mtimeNs: 0n, dev: big, ino: big });
  const low = $fileInfo({ __proto__: null, mode: 0o100644n, uid: 0n, size: 0n, mtimeNs: 0n, dev: 5n, ino: 42n });
  process.stdout.write("high " + high.device + " " + high.inode + "\n");
  process.stdout.write("low " + low.device + " " + low.inode + "\n");
}
"#;
    let script = b.node.with_extension("signed.mjs");
    std::fs::write(&script, format!("{before}{MARKER}\n{probe}\n{after}")).unwrap();
    let root = fresh("signed-info-run");
    let mut cmd = Command::new(node());
    cmd.arg(&script).arg(&root);
    let out = run(cmd, &root);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let signed = ((1u64 << 63) + 5) as i64; // -9223372036854775803
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains(&format!("high {signed} {signed}\n")),
        "a value at or above 2**63 must read as the signed 64-bit int: {stdout}"
    );
    assert!(stdout.contains("low 5 42\n"), "a value below 2**63 is unchanged: {stdout}");
}

/// `fs.exists(path) -> bool | IoError` on node
/// matches native: `false` only for `not found`, a link at the path not
/// followed, `permission denied` for an unsearchable parent and outside
/// `fs.under`, and the same through `task`. tests/fs_exists.rs has native's
/// own cases and the compile errors.
#[test]
fn fs_exists_matches_native() {
    if !node_available() {
        return;
    }
    let b = build(
        "exists",
        &format!(
            "{HELPERS}
fn show[fs.read, log](label: str, path: str):
  found <= fs.exists(path)
  if found:
    | is IoError: print(label + \" exists: \" + found.message)
    | else: print(label + \" exists: \" + found.text())

fn jailed[fs.read, log](root: str):
  <= show(\"jail inside\", root + \"/jail/file.txt\")
  <= show(\"jail missing\", root + \"/jail/missing\")
  <= show(\"jail link out\", root + \"/jail/link-out\")
  <= show(\"jail outside\", root + \"/outside.txt\")
  <= show(\"jail missing parent\", root + \"/jail/missing/deeper\")
  <= show(\"jail empty\", \"\")

fn main[fs, args, log, task]():
  root = rootOf()
  <= show(\"file\", root + \"/jail/file.txt\")
  <= show(\"dir\", root + \"/jail\")
  <= show(\"link\", root + \"/jail/link-out\")
  <= show(\"dangling\", root + \"/dangling\")
  <= show(\"missing\", root + \"/missing\")
  <= show(\"under a file\", root + \"/jail/file.txt/inner\")
  <= show(\"missing parent\", root + \"/missing/deeper\")
  <= show(\"relative\", \"jail/file.txt\")
  <= show(\"locked\", root + \"/locked/inner\")
  <= show(\"empty\", \"\")
  <= jailed[fs.read.under(root + \"/jail\"), log](root)
  t = task fs.exists(root + \"/jail/file.txt\")
  spawned <= t
  if spawned:
    | is IoError: print(\"task exists: \" + spawned.message)
    | else: print(\"task exists: \" + spawned.text())
"
        ),
    );
    let fixture = |root: &Path| {
        std::fs::create_dir(root.join("jail")).unwrap();
        write(&root.join("jail/file.txt"), "x");
        write(&root.join("outside.txt"), "o");
        symlink(root.join("outside.txt"), &root.join("jail/link-out"));
        symlink(root.join("gone"), &root.join("dangling"));
        std::fs::create_dir(root.join("locked")).unwrap();
        write(&root.join("locked/inner"), "y");
        std::fs::set_permissions(root.join("locked"), std::os::unix::fs::PermissionsExt::from_mode(0o000))
            .unwrap();
    };
    let restore = |root: &Path, _: &str| {
        std::fs::set_permissions(root.join("locked"), std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
    };
    let out = same("exists", &b, fixture, restore);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let root_user = Command::new("id").arg("-u").output().is_ok_and(|o| text(&o.stdout).trim() == "0");
    let locked = if root_user { "locked exists: true" } else { "locked exists: permission denied" };
    assert_eq!(
        text(&out.stdout).lines().collect::<Vec<_>>(),
        [
            "file exists: true",
            "dir exists: true",
            "link exists: true",
            "dangling exists: true",
            "missing exists: false",
            "under a file exists: false",
            "missing parent exists: false",
            "relative exists: true",
            locked,
            "empty exists: false",
            "jail inside exists: true",
            "jail missing exists: false",
            "jail link out exists: true",
            "jail outside exists: permission denied",
            "jail missing parent exists: false",
            "jail empty exists: false",
            "task exists: true",
        ]
    );
}

/// S1-03: `fs.makeDirs` and `fs.writeAtomic` give native's answers on
/// node, plain and poisoned: each missing parent made, a file in the way,
/// a link at the path replaced, a directory refused, `fs.under` refusals,
/// and the task forms (tests/fs_make_atomic.rs has the rest).
#[test]
fn fs_make_dirs_and_write_atomic_match_native() {
    if !node_available() {
        return;
    }
    let b = build(
        "make-atomic",
        &format!(
            "{HELPERS}
fn jailed[fs.write, log](root: str):
  a <= fs.makeDirs(root + \"/jail/x/y\")
  print(\"jail makeDirs: \" + done(a))
  o <= fs.makeDirs(root + \"/outside/x\")
  print(\"jail makeDirs out: \" + done(o))
  w <= fs.writeAtomic(root + \"/jail/x/y/f\", \"inside\")
  print(\"jail writeAtomic: \" + done(w))
  e <= fs.writeAtomic(root + \"/jail/link-out\", \"replaced\")
  print(\"jail writeAtomic over a link out: \" + done(e))
  t <= fs.writeAtomic(root + \"/outside.txt\", \"x\")
  print(\"jail writeAtomic out: \" + done(t))

fn main[fs, args, log, task]():
  root = rootOf()
  m <= fs.makeDirs(root + \"/a/b/c\", mode: 0o700)
  print(\"makeDirs: \" + done(m))
  again <= fs.makeDirs(root + \"/a/b\")
  print(\"makeDirs again: \" + done(again))
  f <= fs.makeDirs(root + \"/jail/file.txt/x\")
  print(\"makeDirs under a file: \" + done(f))
  w <= fs.writeAtomic(root + \"/jail/file.txt\", \"replaced\".bytes())
  print(\"writeAtomic: \" + done(w))
  d <= fs.writeAtomic(root + \"/a\", \"x\")
  print(\"writeAtomic a directory: \" + done(d))
  read <= fs.readTextStrict(root + \"/jail/file.txt\")
  print(\"read: \" + shown(read))
  <= jailed[fs.write.under(root + \"/jail\"), log](root)
  t = task fs.makeDirs(root + \"/task/x\")
  made <= t
  print(\"task makeDirs: \" + done(made))
  u = task fs.writeAtomic(root + \"/task/x/f\", \"task\", mode: 0o600)
  wrote <= u
  print(\"task writeAtomic: \" + done(wrote))
"
        ),
    );
    let fixture = |root: &Path| {
        std::fs::create_dir(root.join("jail")).unwrap();
        write(&root.join("jail/file.txt"), "x");
        write(&root.join("outside.txt"), "o");
        symlink(root.join("outside.txt"), &root.join("jail/link-out"));
    };
    let check = |root: &Path, label: &str| {
        assert_eq!(std::fs::read_to_string(root.join("outside.txt")).unwrap(), "o", "{label}");
        assert_eq!(std::fs::read_to_string(root.join("jail/link-out")).unwrap(), "replaced", "{label}");
        assert!(!root.join("outside").exists(), "{label}");
        assert_eq!(names(&root.join("jail/x/y")), ["f"], "{label}");
    };
    let out = same("make-atomic", &b, fixture, check);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout).lines().collect::<Vec<_>>(),
        [
            "makeDirs: ok",
            "makeDirs again: ok",
            "makeDirs under a file: not a directory",
            "writeAtomic: ok",
            "writeAtomic a directory: is a directory",
            "read: text replaced",
            "jail makeDirs: ok",
            "jail makeDirs out: permission denied",
            "jail writeAtomic: ok",
            "jail writeAtomic over a link out: ok",
            "jail writeAtomic out: permission denied",
            "task makeDirs: ok",
            "task writeAtomic: ok",
        ]
    );
}
