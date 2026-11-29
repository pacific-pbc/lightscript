//! S1-03: `fs.makeDirs(path, mode:)`, which makes a directory and each
//! missing parent as `mkdir -p` does, and `fs.writeAtomic(path, data,
//! mode:)`, which writes a new file beside the path, syncs it, renames it
//! over the path and syncs the directory (docs/m11-files.md, "Directories"
//! and "Replacing a file whole"). Each program runs natively and on node
//! (plain and under `tests/golden_node.rs`'s poisoned prelude), each in a
//! fresh tree under this test's own temporary directory, with a set umask,
//! as tests/fs_write_ops.rs runs its programs. Standard output, standard
//! error and the exit status must match native's byte for byte, and each
//! tree is checked after its run: contents, links, modes from `stat`, and
//! that no new file of `writeAtomic`'s is left behind. The compile errors
//! for misusing either are here too.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;
#[path = "support/strace_tool.rs"]
mod strace_tool;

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

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

/// A fresh directory under this test binary's temporary directory, never
/// reused: no test removes anything it did not create.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fs_make_atomic")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", &source[from..from + len])).unwrap();
    out
}

/// The program's targets: native's executable, then, on Linux with
/// strace, the same executable with no fchmodat2, then node's scripts.
fn build(name: &str, source: &str) -> Vec<(&'static str, Vec<PathBuf>)> {
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    let mut targets = vec![("native", vec![native.clone()])];
    // Linux before 6.6 has no fchmodat2 (runtime/io.lsc's mode setters).
    // strace refuses it with ENOSYS, so their other routes run.
    if let Some(strace) = strace_refusing_fchmodat2() {
        let mut command = vec![strace];
        command.extend(REFUSE_FCHMODAT2.map(PathBuf::from));
        command.push(native);
        targets.push(("no-fchmodat2", command));
    }
    if !node_available() {
        eprintln!("{name}: node is not installed; native only");
        return targets;
    }
    let script = dir.join(format!("{name}.mjs"));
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
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    let node = node();
    targets.push(("node", vec![node.clone(), script.clone()]));
    targets.push(("poisoned", vec![node, poisoned(&script)]));
    targets
}

/// strace's arguments that make each fchmodat2 call fail with ENOSYS and
/// log nothing.
const REFUSE_FCHMODAT2: [&str; 8] =
    ["-f", "-qq", "-o", "/dev/null", "-e", "trace=fchmodat2", "-e", "inject=fchmodat2:error=ENOSYS"];

/// strace, where it knows fchmodat2 (tests/support/strace_tool.rs).
fn strace_refusing_fchmodat2() -> Option<PathBuf> {
    strace_tool::usable(&REFUSE_FCHMODAT2, "refuses fchmodat2")
}

/// Runs `command` (a program and its leading arguments) with `root` as its
/// last argument and working directory, under `umask` and after the shell
/// lines `setup`, with an empty environment; fails after 30 seconds.
fn run(command: &[PathBuf], root: &Path, umask: u32, setup: &str) -> Output {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg(format!("umask {umask:03o}; {setup}exec \"$@\""))
        .arg("sh")
        .args(command)
        .arg(root)
        .env_clear()
        .current_dir(root)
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

/// Runs `source` on every target, each in a fresh tree that `fixture`
/// makes, after the shell lines `setup`; each run's output must match
/// native's, which must be `expected`. `check` then inspects each tree,
/// which must hold no new file of `writeAtomic`'s.
fn same_after(
    name: &str,
    source: &str,
    umask: u32,
    setup: &str,
    fixture: impl Fn(&Path),
    expected: &str,
    check: impl Fn(&Path, &str),
) {
    let program = format!("{HELPERS}{source}");
    for (label, command) in build(name, &program) {
        let root = fresh(&format!("{name}-{label}"));
        fixture(&root);
        let out = run(&command, &root, umask, setup);
        assert_eq!(text(&out.stdout), expected, "{label}: standard output (stderr: {})", text(&out.stderr));
        assert_eq!(text(&out.stderr), "", "{label}: standard error");
        assert_eq!(out.status.code(), Some(0), "{label}: exit status (signal {:?})", out.status.signal());
        check(&root, label);
        let left = temporaries(&root);
        assert!(left.is_empty(), "{label}: writeAtomic left {left:?}");
        restore(&root);
    }
}

fn same(
    name: &str,
    source: &str,
    umask: u32,
    fixture: impl Fn(&Path),
    expected: &str,
    check: impl Fn(&Path, &str),
) {
    same_after(name, source, umask, "", fixture, expected, check);
}

/// Every name under `root` that looks like `writeAtomic`'s new file:
/// a leading `.` and `.tmp-` in it.
fn temporaries(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') && name.contains(".tmp-") {
                found.push(entry.path());
            }
            if entry.file_type().unwrap().is_dir() {
                pending.push(entry.path());
            }
        }
    }
    found
}

/// Makes each directory under `root` searchable and writable again, so the
/// tree can be read and removed.
fn restore(root: &Path) {
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn write(path: &Path, contents: &str, bits: u32) {
    std::fs::write(path, contents).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(bits)).unwrap();
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn is_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

fn is_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// The names in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Whether this process runs as root, which writes in a read-only
/// directory.
fn is_root() -> bool {
    Command::new("id").arg("-u").output().is_ok_and(|o| text(&o.stdout).trim() == "0")
}

const HELPERS: &str = concat!(
    "fn shown(r: null | IoError) -> str:
  if r:
    | is IoError: r.message + \" (\" + kindOf(r) + \")\"
    | else: \"ok\"

fn rootOf[args]() -> str:
  let root = \"\"
  for a in args.list():
    now root = a
  root

",
    kind_of!()
);

/// Each missing parent is made, a directory already there (or a link to
/// one) is fine, and something else in the way is "already exists" at the
/// path itself and "not a directory" at a parent. Without `mode:` each new
/// directory is 0777 less the umask, as `mkdir -p` makes it.
#[test]
fn make_dirs_makes_each_missing_parent() {
    same(
        "dirs",
        "fn main[fs, args, log, task]():
  d = rootOf()
  a <= fs.makeDirs(d + \"/a/b/c\")
  print(\"deep: \" + shown(a))
  b <= fs.makeDirs(d + \"/a/b/c\")
  print(\"again: \" + shown(b))
  c <= fs.makeDirs(d + \"/a//b/c2//\")
  print(\"slashes: \" + shown(c))
  h <= fs.makeDirs(d + \"/have\")
  print(\"existing: \" + shown(h))
  f <= fs.makeDirs(d + \"/file\")
  print(\"a file: \" + shown(f))
  u <= fs.makeDirs(d + \"/file/x/y\")
  print(\"under a file: \" + shown(u))
  l <= fs.makeDirs(d + \"/to-dir/sub\")
  print(\"through a link: \" + shown(l))
  k <= fs.makeDirs(d + \"/to-dir\")
  print(\"a link to a directory: \" + shown(k))
  t <= fs.makeDirs(d + \"/to-file\")
  print(\"a link to a file: \" + shown(t))
  g <= fs.makeDirs(d + \"/dangling/x\")
  print(\"under a dangling link: \" + shown(g))
  r <= fs.makeDirs(\"rel/x\")
  print(\"relative: \" + shown(r))
  z <= fs.makeDirs(d + \"/z/../y/w\")
  print(\"dotdot: \" + shown(z))
  e <= fs.makeDirs(\"\")
  print(\"empty: \" + shown(e))
  let wide = 0o1000
  w <= fs.makeDirs(d + \"/w\", mode: wide)
  print(\"mode out of range: \" + shown(w))
  spawned = task fs.makeDirs(d + \"/task/x\")
  s <= spawned
  print(\"task: \" + shown(s))
",
        0o027,
        |root| {
            write(&root.join("file"), "file", 0o644);
            std::fs::create_dir(root.join("have")).unwrap();
            std::fs::set_permissions(root.join("have"), std::fs::Permissions::from_mode(0o700)).unwrap();
            std::os::unix::fs::symlink(root.join("have"), root.join("to-dir")).unwrap();
            std::os::unix::fs::symlink(root.join("file"), root.join("to-file")).unwrap();
            std::os::unix::fs::symlink(root.join("gone"), root.join("dangling")).unwrap();
        },
        "deep: ok\nagain: ok\nslashes: ok\nexisting: ok\na file: already exists (exists)\n\
under a file: not a directory (notDir)\nthrough a link: ok\na link to a directory: ok\n\
a link to a file: already exists (exists)\nunder a dangling link: not a directory (notDir)\n\
relative: ok\ndotdot: ok\nempty: the path is empty (notFound)\nmode out of range: mode must be in 0..0o777 (invalid)\n\
task: ok\n",
        |root, label| {
            for made in
                ["a", "a/b", "a/b/c", "a/b/c2", "have/sub", "rel", "rel/x", "z", "y", "y/w", "task", "task/x"]
            {
                assert!(is_dir(&root.join(made)), "{label}: {made} is not a directory");
                assert_eq!(mode(&root.join(made)), 0o750, "{label}: {made}: 0777 less the umask");
            }
            assert_eq!(mode(&root.join("have")), 0o700, "{label}: an existing directory keeps its mode");
            assert_eq!(read(&root.join("file")), "file", "{label}");
            assert!(is_link(&root.join("to-dir")) && is_link(&root.join("to-file")), "{label}");
            assert!(is_link(&root.join("dangling")), "{label}");
            assert!(!root.join("gone").exists() && !root.join("w").exists(), "{label}");
            assert_eq!(
                names(root),
                ["a", "dangling", "file", "have", "rel", "task", "to-dir", "to-file", "y", "z"],
                "{label}"
            );
        },
    );
}

/// With `mode:`, each directory `makeDirs` makes has exactly that mode,
/// whatever the umask; one already there keeps its own.
#[test]
fn make_dirs_gives_each_new_directory_the_mode() {
    for umask in [0o077, 0o000] {
        same(
            &format!("dirs-mode-{umask:o}"),
            "fn main[fs, args, log]():
  d = rootOf()
  a <= fs.makeDirs(d + \"/m/n/o\", mode: 0o751)
  print(\"mode: \" + shown(a))
  b <= fs.makeDirs(d + \"/have/p/q\", mode: 0o705)
  print(\"below an existing one: \" + shown(b))
  let bits = 0o700
  c <= fs.makeDirs(d + \"/v\", mode: bits)
  print(\"variable: \" + shown(c))
  e <= fs.makeDirs(d + \"/plain/x\")
  print(\"no mode: \" + shown(e))
",
            umask,
            |root| {
                std::fs::create_dir(root.join("have")).unwrap();
                std::fs::set_permissions(root.join("have"), std::fs::Permissions::from_mode(0o750)).unwrap();
            },
            "mode: ok\nbelow an existing one: ok\nvariable: ok\nno mode: ok\n",
            |root, label| {
                for made in ["m", "m/n", "m/n/o"] {
                    assert_eq!(mode(&root.join(made)), 0o751, "{label}: {made}");
                }
                assert_eq!(mode(&root.join("have")), 0o750, "{label}: have");
                for made in ["have/p", "have/p/q"] {
                    assert_eq!(mode(&root.join(made)), 0o705, "{label}: {made}");
                }
                assert_eq!(mode(&root.join("v")), 0o700, "{label}: v");
                for made in ["plain", "plain/x"] {
                    assert_eq!(mode(&root.join(made)), 0o777 & !umask, "{label}: {made}");
                }
            },
        );
    }
}

/// Under `fs.under`, each level is checked as `makeDir` checks its path: a
/// directory outside is refused, missing or not, a link inside that leads
/// outside counts as something in the way, never as a directory, and
/// nothing outside changes.
#[test]
fn make_dirs_under_a_narrowing() {
    same(
        "dirs-under",
        "fn work[fs.write, log](d: str):
  i <= fs.makeDirs(d + \"/jail/a/b\")
  print(\"inside: \" + shown(i))
  r <= fs.makeDirs(d + \"/jail\")
  print(\"the root: \" + shown(r))
  o <= fs.makeDirs(d + \"/outside/x\")
  print(\"outside: \" + shown(o))
  m <= fs.makeDirs(d + \"/nothing/x\")
  print(\"missing outside: \" + shown(m))
  e <= fs.makeDirs(d + \"/jail/escape/x\")
  print(\"through a link out: \" + shown(e))
  l <= fs.makeDirs(d + \"/jail/escape\")
  print(\"a link out: \" + shown(l))
  k <= fs.makeDirs(d + \"/jail/inner/z\")
  print(\"through a link inside: \" + shown(k))
  t <= fs.makeDirs(d + \"/jail/../outside/y\")
  print(\"dotdot out: \" + shown(t))

fn main[fs, args, log]():
  d = rootOf()
  <= work[fs.write.under(d + \"/jail\"), log](d)
",
        0o022,
        |root| {
            std::fs::create_dir_all(root.join("jail/kept")).unwrap();
            std::fs::create_dir(root.join("outside")).unwrap();
            write(&root.join("outside/secret"), "secret", 0o644);
            std::os::unix::fs::symlink(root.join("outside"), root.join("jail/escape")).unwrap();
            std::os::unix::fs::symlink(root.join("jail/kept"), root.join("jail/inner")).unwrap();
        },
        "inside: ok\nthe root: ok\noutside: permission denied (sandbox)\n\
missing outside: permission denied (sandbox)\nthrough a link out: permission denied (sandbox)\n\
a link out: already exists (exists)\nthrough a link inside: ok\ndotdot out: permission denied (sandbox)\n",
        |root, label| {
            assert_eq!(names(&root.join("outside")), ["secret"], "{label}");
            assert_eq!(names(root), ["jail", "outside"], "{label}");
            assert!(is_dir(&root.join("jail/a/b")) && is_dir(&root.join("jail/kept/z")), "{label}");
            assert!(is_link(&root.join("jail/escape")), "{label}");
        },
    );
}

/// The new contents replace the file whole: a new file, a file already
/// there, a link at the path (replaced, never followed), and `Bytes`. The
/// new file's mode is `mode:` exactly, or 0666 less the umask; the old
/// file's mode is not kept. A directory, a missing parent and a read-only
/// directory are refused, each leaving no new file behind.
#[test]
fn write_atomic_replaces_the_file_whole() {
    let protected = if is_root() {
        "a read-only directory: ok"
    } else {
        "a read-only directory: permission denied (permission)"
    };
    same(
        "atomic",
        "fn main[fs, args, log, task]():
  d = rootOf()
  n <= fs.writeAtomic(d + \"/new\", \"new\")
  print(\"new: \" + shown(n))
  o <= fs.writeAtomic(d + \"/old\", \"replaced\")
  print(\"replace: \" + shown(o))
  b <= fs.writeAtomic(d + \"/bytes\", \"bytes\".bytes(), mode: 0o600)
  print(\"bytes: \" + shown(b))
  m <= fs.writeAtomic(d + \"/moded\", \"moded\", mode: 0o604)
  print(\"mode: \" + shown(m))
  l <= fs.writeAtomic(d + \"/link\", \"link\")
  print(\"a link: \" + shown(l))
  e <= fs.writeAtomic(d + \"/empty\", \"\")
  print(\"empty data: \" + shown(e))
  x <= fs.writeAtomic(d + \"/dir\", \"x\")
  print(\"a directory: \" + shown(x))
  s <= fs.writeAtomic(d + \"/dir/\", \"x\")
  print(\"a trailing slash: \" + shown(s))
  p <= fs.writeAtomic(d + \"/missing/x\", \"x\")
  print(\"a missing parent: \" + shown(p))
  u <= fs.writeAtomic(d + \"/old/x\", \"x\")
  print(\"under a file: \" + shown(u))
  r <= fs.writeAtomic(d + \"/ro/f\", \"x\")
  print(\"a read-only directory: \" + shown(r))
  z <= fs.writeAtomic(\"\", \"x\")
  print(\"empty path: \" + shown(z))
  let wide = 0o1000
  w <= fs.writeAtomic(d + \"/w\", \"w\", mode: wide)
  print(\"mode out of range: \" + shown(w))
  let long = \"a\"
  let i = 0
  while i < 124:
    now long = long + \"\u{e9}\"
    now i = i + 1
  g <= fs.writeAtomic(d + \"/\" + long, \"long\")
  print(\"a 249-byte name: \" + shown(g))
  rel <= fs.writeAtomic(\"relative\", \"relative\")
  print(\"relative: \" + shown(rel))
  spawned = task fs.writeAtomic(d + \"/task\", \"task\")
  t <= spawned
  print(\"task: \" + shown(t))
",
        0o022,
        |root| {
            write(&root.join("old"), "old", 0o640);
            write(&root.join("moded"), "old", 0o666);
            write(&root.join("target"), "target", 0o644);
            std::os::unix::fs::symlink(root.join("target"), root.join("link")).unwrap();
            std::fs::create_dir(root.join("dir")).unwrap();
            std::fs::create_dir(root.join("ro")).unwrap();
            write(&root.join("ro/f"), "f", 0o644);
            std::fs::set_permissions(root.join("ro"), std::fs::Permissions::from_mode(0o555)).unwrap();
        },
        &format!(
            "new: ok\nreplace: ok\nbytes: ok\nmode: ok\na link: ok\nempty data: ok\n\
a directory: is a directory (isDir)\na trailing slash: is a directory (isDir)\n\
a missing parent: not found (notFound)\nunder a file: not found (notFound)\n{protected}\n\
empty path: the path is empty (notFound)\nmode out of range: mode must be in 0..0o777 (invalid)\n\
a 249-byte name: ok\nrelative: ok\ntask: ok\n"
        ),
        |root, label| {
            assert_eq!(read(&root.join("new")), "new", "{label}");
            assert_eq!(mode(&root.join("new")), 0o644, "{label}: 0666 less the umask");
            assert_eq!(read(&root.join("old")), "replaced", "{label}");
            assert_eq!(mode(&root.join("old")), 0o644, "{label}: the old file's mode is not kept");
            assert_eq!(read(&root.join("bytes")), "bytes", "{label}");
            assert_eq!(mode(&root.join("bytes")), 0o600, "{label}");
            assert_eq!(read(&root.join("moded")), "moded", "{label}");
            assert_eq!(mode(&root.join("moded")), 0o604, "{label}");
            assert!(is_file(&root.join("link")), "{label}: the link is replaced");
            assert_eq!(read(&root.join("link")), "link", "{label}");
            assert_eq!(read(&root.join("target")), "target", "{label}: the link is not followed");
            assert_eq!(std::fs::metadata(root.join("empty")).unwrap().len(), 0, "{label}");
            assert!(is_dir(&root.join("dir")) && names(&root.join("dir")).is_empty(), "{label}");
            if !is_root() {
                assert_eq!(names(&root.join("ro")), ["f"], "{label}");
                assert_eq!(read(&root.join("ro/f")), "f", "{label}");
            }
            assert!(!root.join("w").exists() && !root.join("missing").exists(), "{label}");
            let long = format!("a{}", "\u{e9}".repeat(124));
            assert_eq!(read(&root.join(long)), "long", "{label}");
            assert_eq!(read(&root.join("relative")), "relative", "{label}");
            assert_eq!(read(&root.join("task")), "task", "{label}");
        },
    );
}

/// Without `mode:` the new file is 0666 less the umask; with it, exactly
/// the mode, whatever the umask.
#[test]
fn write_atomic_modes_whatever_the_umask() {
    for umask in [0o077, 0o000] {
        same(
            &format!("atomic-mode-{umask:o}"),
            "fn main[fs, args, log]():
  d = rootOf()
  a <= fs.writeAtomic(d + \"/plain\", \"a\")
  print(\"plain: \" + shown(a))
  b <= fs.writeAtomic(d + \"/moded\", \"b\", mode: 0o640)
  print(\"mode: \" + shown(b))
  c <= fs.writeAtomic(d + \"/old\", \"c\", mode: 0o600)
  print(\"over a wider file: \" + shown(c))
",
            umask,
            |root| write(&root.join("old"), "old", 0o666),
            "plain: ok\nmode: ok\nover a wider file: ok\n",
            |root, label| {
                assert_eq!(mode(&root.join("plain")), 0o666 & !umask, "{label}");
                assert_eq!(mode(&root.join("moded")), 0o640, "{label}");
                assert_eq!(mode(&root.join("old")), 0o600, "{label}");
                assert_eq!(read(&root.join("old")), "c", "{label}");
            },
        );
    }
}

/// Under `fs.under`, the path is checked as the writes with options check
/// it: outside is refused, a link at the path inside is replaced (never
/// followed), the narrowing's own root is not replaced, and a missing
/// parent inside is "not found", as with no narrowing.
#[test]
fn write_atomic_under_a_narrowing() {
    same(
        "atomic-under",
        "fn work[fs.write, log](d: str):
  i <= fs.writeAtomic(d + \"/jail/in\", \"replaced\")
  print(\"inside: \" + shown(i))
  o <= fs.writeAtomic(d + \"/outside/secret\", \"x\")
  print(\"outside: \" + shown(o))
  e <= fs.writeAtomic(d + \"/jail/escape/secret\", \"x\")
  print(\"through a link out: \" + shown(e))
  l <= fs.writeAtomic(d + \"/jail/to-secret\", \"link replaced\")
  print(\"a link out: \" + shown(l))
  r <= fs.writeAtomic(d + \"/jail\", \"x\")
  print(\"the root: \" + shown(r))
  m <= fs.writeAtomic(d + \"/jail/missing/x\", \"x\")
  print(\"missing inside: \" + shown(m))
  t <= fs.writeAtomic(d + \"/jail/../outside/new\", \"x\")
  print(\"dotdot out: \" + shown(t))

fn main[fs, args, log]():
  d = rootOf()
  <= work[fs.write.under(d + \"/jail\"), log](d)
",
        0o022,
        |root| {
            std::fs::create_dir(root.join("jail")).unwrap();
            std::fs::create_dir(root.join("outside")).unwrap();
            write(&root.join("jail/in"), "in", 0o644);
            write(&root.join("outside/secret"), "secret", 0o644);
            std::os::unix::fs::symlink(root.join("outside/secret"), root.join("jail/to-secret")).unwrap();
            std::os::unix::fs::symlink(root.join("outside"), root.join("jail/escape")).unwrap();
        },
        "inside: ok\noutside: permission denied (sandbox)\nthrough a link out: permission denied (sandbox)\n\
a link out: ok\nthe root: permission denied (sandbox)\nmissing inside: not found (notFound)\n\
dotdot out: permission denied (sandbox)\n",
        |root, label| {
            assert_eq!(names(&root.join("outside")), ["secret"], "{label}");
            assert_eq!(read(&root.join("outside/secret")), "secret", "{label}");
            assert_eq!(read(&root.join("jail/in")), "replaced", "{label}");
            assert!(is_file(&root.join("jail/to-secret")), "{label}: the link is replaced");
            assert_eq!(read(&root.join("jail/to-secret")), "link replaced", "{label}");
            assert!(is_dir(&root.join("jail")), "{label}");
            assert_eq!(names(root), ["jail", "outside"], "{label}");
        },
    );
}

/// A write that fails part way, here past the file size limit (`ulimit
/// -f`, with SIGXFSZ ignored so the write gives EFBIG), leaves the old file
/// as it was and removes the new one; `writeText` in the same place leaves
/// the part it wrote. EFBIG has no kind, so `writeAtomic` names it;
/// `writeText`'s "file I/O failed" names no errno.
#[test]
fn a_failed_write_leaves_the_old_file_and_no_new_one() {
    same_after(
        "atomic-fails",
        "fn main[fs, args, log]():
  d = rootOf()
  let data = \"0123456789abcdef\"
  let i = 0
  while i < 12:
    now data = data + data
    now i = i + 1
  a <= fs.writeAtomic(d + \"/old\", data)
  print(\"writeAtomic: \" + shown(a))
  b <= fs.writeAtomic(d + \"/new\", data.bytes(), mode: 0o600)
  print(\"writeAtomic of a new file: \" + shown(b))
  c <= fs.writeText(d + \"/partial\", data)
  print(\"writeText: \" + shown(c))
",
        0o022,
        "trap '' XFSZ; ulimit -f 16; ",
        |root| write(&root.join("old"), "old", 0o640),
        "writeAtomic: I/O failed: file too large (EFBIG) (other)\n\
writeAtomic of a new file: I/O failed: file too large (EFBIG) (other)\n\
writeText: file I/O failed (other)\n",
        |root, label| {
            assert_eq!(read(&root.join("old")), "old", "{label}: the old file is as it was");
            assert_eq!(mode(&root.join("old")), 0o640, "{label}");
            assert!(!root.join("new").exists(), "{label}");
            assert!(std::fs::metadata(root.join("partial")).unwrap().len() < 65536, "{label}");
            assert_eq!(names(root), ["old", "partial"], "{label}");
        },
    );
}

/// A file handle's write past the file size limit (`ulimit -f`, SIGXFSZ
/// ignored) fails with EFBIG, which no kind names: the handle's error names
/// it, as an `fs` call's does, on native and node (where a handle's used to say
/// a bare "I/O failed").
#[test]
fn a_handle_write_past_the_size_limit_names_efbig() {
    same_after(
        "handle-efbig",
        "fn main[fs, args, log]():
  d = rootOf()
  let data = \"0123456789abcdef\"
  let i = 0
  while i < 12:
    now data = data + data
    now i = i + 1
  f <= fs.open(d + \"/held\", write: true, create: true)
  if f is IoError:
    print(\"open: \" + f.message)
    return
  w <= f.writeAt(0, data.bytes())
  print(\"writeAt: \" + shown(w))
  now f.close()
",
        0o022,
        "trap '' XFSZ; ulimit -f 16; ",
        |_root| {},
        "writeAt: I/O failed: file too large (EFBIG) (other)\n",
        |root, label| {
            assert!(std::fs::metadata(root.join("held")).unwrap().len() <= 16384, "{label}");
        },
    );
}

/// Tasks that make overlapping trees, and that replace one file, at once
/// all succeed: each name `writeAtomic` draws is new, and the file ends
/// whole, as one of them wrote it.
#[test]
fn calls_at_once_all_succeed() {
    same(
        "at-once",
        "fn main[fs, args, log, task]():
  d = rootOf()
  a = task fs.makeDirs(d + \"/c/x/y/z\")
  b = task fs.makeDirs(d + \"/c/x/y/w\")
  c = task fs.makeDirs(d + \"/c/x/y/z\")
  e = task fs.makeDirs(d + \"/c/x/v\")
  f = task fs.writeAtomic(d + \"/file\", \"first\")
  g = task fs.writeAtomic(d + \"/file\", \"second\")
  h = task fs.writeAtomic(d + \"/file\", \"third\")
  ra <= a
  rb <= b
  rc <= c
  re <= e
  rf <= f
  rg <= g
  rh <= h
  print(shown(ra) + \" \" + shown(rb) + \" \" + shown(rc) + \" \" + shown(re))
  print(shown(rf) + \" \" + shown(rg) + \" \" + shown(rh))
",
        0o022,
        |_| {},
        "ok ok ok ok\nok ok ok\n",
        |root, label| {
            for made in ["c/x/y/z", "c/x/y/w", "c/x/v"] {
                assert!(is_dir(&root.join(made)), "{label}: {made}");
            }
            let file = read(&root.join("file"));
            assert!(["first", "second", "third"].contains(&file.as_str()), "{label}: {file}");
        },
    );
}

/// The same under `fs.under`, where a level whose parent another task has
/// just made used to be refused as outside the narrowing (`permission
/// denied`, kind "sandbox") in about one round in four natively: the check
/// found the parent missing, and then found it there as it walked up.
/// Three tasks make two overlapping four-level trees, 50 rounds over.
#[test]
fn calls_at_once_under_a_narrowing_all_succeed() {
    same(
        "at-once-under",
        "fn work[fs.write, log, task](d: str):
  let failed = 0
  let i = 0
  while i < 50:
    base = d + \"/jail/r\" + i.text()
    a = task fs.makeDirs(base + \"/a/b/c/d\")
    b = task fs.makeDirs(base + \"/a/b/c/d\")
    c = task fs.makeDirs(base + \"/a/b/c/e\")
    ra <= a
    rb <= b
    rc <= c
    s = shown(ra) + \" \" + shown(rb) + \" \" + shown(rc)
    if s != \"ok ok ok\":
      print(\"round \" + i.text() + \": \" + s)
      now failed = failed + 1
    now i = i + 1
  print(\"rounds failed: \" + failed.text())

fn main[fs, args, log, task]():
  d = rootOf()
  <= work[fs.write.under(d + \"/jail\"), log, task](d)
",
        0o022,
        |root| std::fs::create_dir(root.join("jail")).unwrap(),
        "rounds failed: 0\n",
        |root, label| {
            assert_eq!(names(root), ["jail"], "{label}");
            assert_eq!(names(&root.join("jail")).len(), 50, "{label}");
            for i in 0..50 {
                for made in ["a/b/c/d", "a/b/c/e"] {
                    let path = root.join(format!("jail/r{i}/{made}"));
                    assert!(is_dir(&path), "{label}: {}", path.display());
                }
            }
        },
    );
}

/// Under node's permission model, which disables `fsync`, `writeAtomic`
/// fails with its own message, of kind "unsupported", and leaves the old
/// file and no new one; `makeDirs` makes a mode the umask leaves whole and
/// refuses one it would narrow, as `makeDir` does there.
#[test]
fn node_permission_model() {
    let permission = Command::new(node())
        .args(["--permission", "-e", "0"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !node_available() || !permission {
        return;
    }
    let source = format!(
        "{HELPERS}fn main[fs, args, log]():
  d = rootOf()
  a <= fs.writeAtomic(d + \"/old\", \"new\")
  print(\"writeAtomic: \" + shown(a))
  b <= fs.makeDirs(d + \"/a/b\")
  print(\"makeDirs: \" + shown(b))
  c <= fs.makeDirs(d + \"/m/n\", mode: 0o700)
  print(\"makeDirs, mode kept: \" + shown(c))
  e <= fs.makeDirs(d + \"/wide\", mode: 0o777)
  print(\"makeDirs, mode narrowed: \" + shown(e))
"
    );
    let targets = build("permission", &source);
    for (label, command) in targets.iter().filter(|(label, _)| matches!(*label, "node" | "poisoned")) {
        let root = fresh(&format!("permission-{label}"));
        write(&root.join("old"), "old", 0o644);
        let script = command[1].canonicalize().unwrap();
        let full = vec![
            command[0].clone(),
            format!("--allow-fs-read={}", script.display()).into(),
            format!("--allow-fs-read={}", root.display()).into(),
            format!("--allow-fs-write={}", root.display()).into(),
            "--permission".into(),
            script,
        ];
        let out = run(&full, &root, 0o022, "");
        assert_eq!(
            text(&out.stdout),
            "writeAtomic: sync is disabled under node --permission (unsupported)\nmakeDirs: ok\n\
makeDirs, mode kept: ok\nmakeDirs, mode narrowed: permission denied (permission)\n",
            "{label}: {}",
            text(&out.stderr)
        );
        assert_eq!(read(&root.join("old")), "old", "{label}");
        assert!(temporaries(&root).is_empty(), "{label}: {:?}", temporaries(&root));
        assert_eq!(mode(&root.join("m/n")), 0o700, "{label}");
        assert!(!root.join("wide").exists(), "{label}");
    }
}

/// `lsc check` of `source`, which must fail; returns stderr.
fn check_fails(dir: &Path, source: &str) -> String {
    let src = dir.join("bad.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    assert!(!out.status.success(), "lsc check passed:\n{source}");
    text(&out.stderr)
}

/// Each misuse is a compile error that says what to write instead.
#[test]
fn misuse_says_what_to_write() {
    let dir = fresh("errors");
    let cases: &[(&str, &[&str])] = &[
        (
            "x <= fs.writeAtomic(\"p\", 5)",
            &[
                "`fs.writeAtomic` writes a `str` or `Bytes`, found `int`",
                "help: pass the file's whole contents",
            ],
        ),
        (
            "x <= fs.writeAtomic(\"p\")",
            &[
                "`fs.writeAtomic` takes 2 arguments before its options, found 1",
                "help: write `fs.writeAtomic(path, data)`",
            ],
        ),
        (
            "x <= fs.makeDirs(\"p\", 0o700)",
            &[
                "`fs.makeDirs` takes 1 arguments before its options, found 2",
                "help: write `fs.makeDirs(path)`, or `fs.makeDirs(path, mode: 0o700)`",
            ],
        ),
        (
            "x <= fs.makeDirs(\"p\", recursive: true)",
            &[
                "unexpected argument label `recursive`",
                "help: `fs.makeDirs` always makes the missing parents",
            ],
        ),
        (
            "x <= fs.makeDirs(\"p\", exist_ok: true)",
            &["help: `fs.makeDirs` always makes the missing parents"],
        ),
        (
            "x <= fs.writeAtomic(\"p\", \"x\", sync: true)",
            &[
                "unexpected argument label `sync`",
                "help: `fs.writeAtomic` always syncs the new file and its directory",
            ],
        ),
        (
            "x <= fs.writeAtomic(\"p\", \"x\", createNew: true)",
            &["unexpected argument label `createNew`", "`fs.writeText(path, text, createNew: true)`"],
        ),
        ("x <= fs.writeAtomic(\"p\", \"x\", append: true)", &["`fs.appendText(path, text)`"]),
        ("x <= fs.makeDirs(\"p\", perm: 0o700)", &["help: the label is `mode:`"]),
        ("x <= fs.makeDirs(\"p\", mode: 0o1000)", &["`mode:` must be in 0..511"]),
        ("x <= fs.writeAtomic(\"p\", \"x\", mode: -1)", &["`mode:` must be in 0..511"]),
        ("fs.makeDirs(\"p\")", &["`fs.makeDirs` waits for I/O; write `x <= fs.makeDirs(...)`"]),
        (
            "fs.writeAtomic(\"p\", \"x\")",
            &["`fs.writeAtomic` waits for I/O; write `x <= fs.writeAtomic(...)`"],
        ),
    ];
    for (body, needles) in cases {
        let source = format!("fn main[fs]():\n  {body}\n");
        let stderr = check_fails(&dir, &source);
        for needle in *needles {
            assert!(stderr.contains(needle), "{needle:?} not in:\n{stderr}\n{source}");
        }
    }
    // `fs.read` alone writes nothing.
    for call in ["fs.makeDirs(\"p\")", "fs.writeAtomic(\"p\", \"x\")"] {
        let source = format!("fn f[fs.read]():\n  x <= {call}\nfn main[fs](): <= f()\n");
        let stderr = check_fails(&dir, &source);
        let name = &call[..call.find('(').unwrap()];
        assert!(stderr.contains(&format!("`{name}` needs `fs.write`; `f` does not hold it")), "{stderr}");
    }
    // Names from other languages point at `makeDirs` and `writeAtomic`.
    for name in ["mkdirAll", "mkdirs", "mkdirp", "makedirs", "ensureDir", "createDirAll"] {
        let source = format!("fn main[fs]():\n  x <= fs.{name}(\"p\")\n");
        let stderr = check_fails(&dir, &source);
        assert!(stderr.contains(&format!("unknown capability operation `fs.{name}`")), "{stderr}");
        assert!(stderr.contains("help: write `fs.makeDirs(path)`"), "{name}: {stderr}");
    }
    for name in ["atomicWrite", "writeFileAtomic", "replaceFile", "safeWrite"] {
        let source = format!("fn main[fs]():\n  x <= fs.{name}(\"p\", \"x\")\n");
        let stderr = check_fails(&dir, &source);
        assert!(stderr.contains("help: write `fs.writeAtomic(path, data)`"), "{name}: {stderr}");
    }
    // Both are well typed with what they give.
    let ok = dir.join("ok.lsc");
    std::fs::write(
        &ok,
        "fn main[fs]() -> null | IoError:\n  m <= fs.makeDirs(\"p\", mode: 0o700)\n  m!\n  w <= fs.writeAtomic(\"p/x\", \"y\".bytes(), mode: 0o600)\n  w!\n  null\n",
    )
    .unwrap();
    let out = lsc(&["check", "--dev", ok.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("not yet on the node target"), "{}", text(&out.stderr));
}

/// `lsc doc fs` documents both, with their defaults.
#[test]
fn lsc_doc_fs_documents_make_dirs_and_write_atomic() {
    let out = lsc(&["doc", "fs"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let page = text(&out.stdout);
    for needle in [
        "fs.makeDirs(path)",
        "fs.makeDirs(path, mode: m)",
        "fs.writeAtomic(path, data)",
        "fs.writeAtomic(path, data, mode: m)",
        "0777 less the umask",
        "0666 less the umask",
        "F_FULLFSYNC",
        "`f.lock` and `f.unlock` are a compile error",
    ] {
        assert!(page.contains(needle), "{needle:?} not in `lsc doc fs`:\n{page}");
    }
}
